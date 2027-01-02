use crate::error::SysError;
use crate::uring::{
    CQE_BYTES, EAGAIN, EBADF, EINTR, EINVAL, GETEVENTS_ARG_BYTES, IORING_ENTER_EXT_ARG,
    IORING_ENTER_GETEVENTS, IORING_OP_RECV, IORING_OP_SEND, IORING_REGISTER_BUFFERS,
    IORING_UNREGISTER_BUFFERS, IoUring, IoVec, SQE_BYTES,
};
use std::time::Duration;

fn pointer_to_u64<T>(pointer: *mut T) -> u64 {
    u64::try_from(pointer as usize).unwrap_or(0)
}

impl IoUring {
    fn read_ring_u32(base: *const u8, offset: u32) -> u32 {
        let address = (base as usize).saturating_add(offset as usize);
        unsafe { std::ptr::read_volatile(std::ptr::with_exposed_provenance::<u32>(address)) }
    }

    fn write_ring_u32(base: *mut u8, offset: u32, value: u32) {
        let address = (base as usize).saturating_add(offset as usize);
        unsafe {
            std::ptr::write_volatile(std::ptr::with_exposed_provenance_mut::<u32>(address), value);
        }
    }

    fn write_sqe_fields(sqe: *mut u8, opcode: u8, fd: i32, address: u64, len: u32, user_data: u64) {
        let base = sqe as usize;
        unsafe {
            std::ptr::write_bytes(sqe, 0, SQE_BYTES);
            std::ptr::write_volatile(sqe, opcode);
            std::ptr::write_volatile(
                std::ptr::with_exposed_provenance_mut::<i32>(base.saturating_add(4)),
                fd,
            );
            std::ptr::write_volatile(
                std::ptr::with_exposed_provenance_mut::<u64>(base.saturating_add(16)),
                address,
            );
            std::ptr::write_volatile(
                std::ptr::with_exposed_provenance_mut::<u32>(base.saturating_add(24)),
                len,
            );
            std::ptr::write_volatile(
                std::ptr::with_exposed_provenance_mut::<u64>(base.saturating_add(32)),
                user_data,
            );
        }
    }

    fn prepare_sqe(
        &mut self,
        opcode: u8,
        fd: i32,
        address: u64,
        len: u32,
        user_data: u64,
    ) -> Result<(), SysError> {
        if self.prepared >= self.sq_entries {
            return Err(SysError::new("io_uring_sqe", EAGAIN));
        }
        let tail = Self::read_ring_u32(self.sq_ring, self.sq_tail_off);
        let index = tail.wrapping_add(self.prepared);
        let mask = Self::read_ring_u32(self.sq_ring, self.sq_mask_off);
        let slot = index & mask;
        let sqe_address =
            (self.sqes as usize).saturating_add((slot as usize).saturating_mul(SQE_BYTES));
        let sqe = std::ptr::with_exposed_provenance_mut::<u8>(sqe_address);
        Self::write_sqe_fields(sqe, opcode, fd, address, len, user_data);
        let array_address = (self.sq_ring as usize)
            .saturating_add(self.sq_array_off as usize)
            .saturating_add((slot as usize).saturating_mul(4));
        unsafe {
            std::ptr::write_volatile(
                std::ptr::with_exposed_provenance_mut::<u32>(array_address),
                slot,
            );
        }
        self.prepared = self.prepared.saturating_add(1);
        Ok(())
    }

    pub fn recv(
        &mut self,
        fd: usize,
        buffer: *mut u8,
        len: u32,
        user_data: u64,
    ) -> Result<(), SysError> {
        let raw_fd = i32::try_from(fd).map_err(|_| SysError::new("io_uring_recv", EBADF))?;
        self.prepare_sqe(
            IORING_OP_RECV,
            raw_fd,
            pointer_to_u64(buffer),
            len,
            user_data,
        )
    }

    pub fn send(
        &mut self,
        fd: usize,
        buffer: *const u8,
        len: u32,
        user_data: u64,
    ) -> Result<(), SysError> {
        let raw_fd = i32::try_from(fd).map_err(|_| SysError::new("io_uring_send", EBADF))?;
        self.prepare_sqe(
            IORING_OP_SEND,
            raw_fd,
            pointer_to_u64(buffer.cast_mut()),
            len,
            user_data,
        )
    }

    fn flush_tail(&mut self) -> u32 {
        let tail = Self::read_ring_u32(self.sq_ring, self.sq_tail_off);
        let next = tail.wrapping_add(self.prepared);
        if self.prepared > 0 {
            Self::write_ring_u32(self.sq_ring, self.sq_tail_off, next);
            self.prepared = 0;
        }
        next
    }

    pub fn submit(&mut self) -> Result<u32, SysError> {
        let tail = self.flush_tail();
        let head = Self::read_ring_u32(self.sq_ring, self.sq_head_off);
        let to_submit = tail.wrapping_sub(head);
        let result = crate::ffi::uring_enter(self.fd, to_submit, 0, 0, 0, 0)?;
        let width = u32::try_from(result).unwrap_or(0);
        self.harvest();
        Ok(width)
    }

    fn timespec_bytes(timeout: Duration) -> [u8; 16] {
        let seconds = i64::try_from(timeout.as_secs()).unwrap_or(i64::MAX);
        let nanos = i64::from(timeout.subsec_nanos());
        let mut bytes = [0_u8; 16];
        bytes[0..8].copy_from_slice(&seconds.to_ne_bytes());
        bytes[8..16].copy_from_slice(&nanos.to_ne_bytes());
        bytes
    }

    fn enter_wait(
        &self,
        to_submit: u32,
        min_complete: u32,
        timeout: Option<Duration>,
    ) -> Result<(), SysError> {
        let mut timespec = timeout.map_or([0_u8; 16], Self::timespec_bytes);
        let mut getevents = [0_u64; 3];
        let (flags, arg, arg_size) = if timeout.is_some() {
            getevents[2] = pointer_to_u64(&raw mut timespec);
            (
                IORING_ENTER_GETEVENTS | IORING_ENTER_EXT_ARG,
                pointer_to_u64(getevents.as_mut_ptr()),
                GETEVENTS_ARG_BYTES,
            )
        } else {
            (IORING_ENTER_GETEVENTS, 0, 0)
        };
        loop {
            match crate::ffi::uring_enter(self.fd, to_submit, min_complete, flags, arg, arg_size) {
                Ok(_) => return Ok(()),
                Err(error) if error.code() == EINTR => {}
                Err(error) if error.code() == crate::uring::ETIME => return Ok(()),
                Err(error) => return Err(error),
            }
        }
    }

    pub fn wait(
        &mut self,
        min_complete: u32,
        timeout: Option<Duration>,
    ) -> Result<usize, SysError> {
        let tail = self.flush_tail();
        let head = Self::read_ring_u32(self.sq_ring, self.sq_head_off);
        let to_submit = tail.wrapping_sub(head);
        self.enter_wait(to_submit, min_complete, timeout)?;
        Ok(self.harvest())
    }

    fn harvest(&mut self) -> usize {
        let mut head = Self::read_ring_u32(self.cq_ring, self.cq_head_off);
        let tail = Self::read_ring_u32(self.cq_ring, self.cq_tail_off);
        let mask = Self::read_ring_u32(self.cq_ring, self.cq_mask_off);
        let mut harvested = 0_usize;
        while head != tail {
            let slot = head & mask;
            let cqe_address = (self.cq_ring as usize)
                .saturating_add(self.cqes_off as usize)
                .saturating_add((slot as usize).saturating_mul(CQE_BYTES));
            let (user_data, result) = unsafe {
                (
                    std::ptr::read_volatile(std::ptr::with_exposed_provenance::<u64>(cqe_address)),
                    std::ptr::read_volatile(std::ptr::with_exposed_provenance::<i32>(
                        cqe_address.saturating_add(8),
                    )),
                )
            };
            self.completions.push_back((user_data, result));
            head = head.wrapping_add(1);
            harvested = harvested.saturating_add(1);
        }
        Self::write_ring_u32(self.cq_ring, self.cq_head_off, head);
        harvested
    }

    pub fn pop_completion(&mut self) -> Option<(u64, i32)> {
        self.harvest();
        self.completions.pop_front()
    }

    pub fn next_completion(
        &mut self,
        timeout: Option<Duration>,
    ) -> Result<Option<(u64, i32)>, SysError> {
        if let Some(completion) = self.pop_completion() {
            return Ok(Some(completion));
        }
        if self.wait(1, timeout)? == 0 {
            return Ok(None);
        }
        Ok(self.pop_completion())
    }

    pub fn register_buffers(&mut self, buffers: &[IoVec]) -> Result<(), SysError> {
        let entries: Vec<[u64; 2]> = buffers
            .iter()
            .map(|buffer| {
                [
                    pointer_to_u64(buffer.base),
                    u64::try_from(buffer.len).unwrap_or(0),
                ]
            })
            .collect();
        let count =
            u32::try_from(entries.len()).map_err(|_| SysError::new("io_uring_register", EINVAL))?;
        crate::ffi::uring_register(
            self.fd,
            IORING_REGISTER_BUFFERS,
            pointer_to_u64(entries.as_ptr().cast_mut()),
            count,
        )
    }

    pub fn unregister_buffers(&mut self) -> Result<(), SysError> {
        crate::ffi::uring_register(self.fd, IORING_UNREGISTER_BUFFERS, 0, 0)
    }
}
