#[cfg(target_os = "linux")]
use crate::error::SysError;
#[cfg(target_os = "linux")]
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventBackend {
    Iocp,
    Epoll,
    IoUring,
}

#[cfg(target_os = "linux")]
pub(crate) const IORING_OP_RECV: u8 = 27;
#[cfg(target_os = "linux")]
pub(crate) const IORING_OP_SEND: u8 = 26;
#[cfg(target_os = "linux")]
pub(crate) const IORING_ENTER_GETEVENTS: u32 = 1;
#[cfg(target_os = "linux")]
pub(crate) const IORING_ENTER_EXT_ARG: u32 = 8;
#[cfg(target_os = "linux")]
pub(crate) const IORING_REGISTER_BUFFERS: u32 = 0;
#[cfg(target_os = "linux")]
pub(crate) const IORING_UNREGISTER_BUFFERS: u32 = 1;
#[cfg(target_os = "linux")]
pub(crate) const IORING_OFF_SQ_RING: u64 = 0;
#[cfg(target_os = "linux")]
pub(crate) const IORING_OFF_CQ_RING: u64 = 0x0800_0000;
#[cfg(target_os = "linux")]
pub(crate) const IORING_OFF_SQES: u64 = 0x1000_0000;
#[cfg(target_os = "linux")]
pub(crate) const SQE_BYTES: usize = 64;
#[cfg(target_os = "linux")]
pub(crate) const CQE_BYTES: usize = 16;
#[cfg(target_os = "linux")]
pub(crate) const GETEVENTS_ARG_BYTES: u32 = 24;
#[cfg(target_os = "linux")]
pub(crate) const EAGAIN: i32 = 11;
#[cfg(target_os = "linux")]
pub(crate) const EBADF: i32 = 9;
#[cfg(target_os = "linux")]
pub(crate) const EINVAL: i32 = 22;
#[cfg(target_os = "linux")]
pub(crate) const EINTR: i32 = 4;
#[cfg(target_os = "linux")]
pub(crate) const ETIME: i32 = 62;

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug)]
pub struct IoVec {
    pub base: *mut u8,
    pub len: usize,
}

#[cfg(target_os = "linux")]
pub struct IoUring {
    pub(crate) fd: usize,
    pub(crate) sq_ring: *mut u8,
    pub(crate) sq_ring_sz: usize,
    pub(crate) cq_ring: *mut u8,
    pub(crate) cq_ring_sz: usize,
    pub(crate) sqes: *mut u8,
    pub(crate) sqes_sz: usize,
    pub(crate) sq_entries: u32,
    pub(crate) sq_head_off: u32,
    pub(crate) sq_tail_off: u32,
    pub(crate) sq_mask_off: u32,
    pub(crate) sq_array_off: u32,
    pub(crate) cq_head_off: u32,
    pub(crate) cq_tail_off: u32,
    pub(crate) cq_mask_off: u32,
    pub(crate) cqes_off: u32,
    pub(crate) prepared: u32,
    pub(crate) completions: VecDeque<(u64, i32)>,
}

#[cfg(target_os = "linux")]
fn ring_lengths(setup: &crate::ffi::RingSetup) -> (usize, usize, usize) {
    let sq_entries = usize::try_from(setup.sq_entries).unwrap_or(0);
    let cq_entries = usize::try_from(setup.cq_entries).unwrap_or(0);
    let sq_array = usize::try_from(setup.sq_array).unwrap_or(0);
    let cqes = usize::try_from(setup.cqes).unwrap_or(0);
    let sq_ring = sq_array.saturating_add(sq_entries.saturating_mul(4));
    let cq_ring = cqes.saturating_add(cq_entries.saturating_mul(CQE_BYTES));
    let sqes = sq_entries.saturating_mul(SQE_BYTES);
    (sq_ring, cq_ring, sqes)
}

#[cfg(target_os = "linux")]
fn release_setup(fd: usize, rings: [(*mut u8, usize); 3]) {
    unsafe {
        crate::ffi::uring_munmap(rings[2].0, rings[2].1);
        crate::ffi::uring_munmap(rings[1].0, rings[1].1);
        crate::ffi::uring_munmap(rings[0].0, rings[0].1);
    }
    crate::ffi::uring_close(fd);
}

#[cfg(target_os = "linux")]
impl IoUring {
    pub fn new(entries: u32) -> Result<Self, SysError> {
        crate::ffi::ensure_init()?;
        if entries == 0 {
            return Err(SysError::new("io_uring_setup", EINVAL));
        }
        let setup = crate::ffi::uring_setup(entries)?;
        let fd = setup.fd;
        let (sq_ring_sz, cq_ring_sz, sqes_sz) = ring_lengths(&setup);
        let mapped = std::ptr::null_mut::<u8>();
        let sq_ring = match unsafe { crate::ffi::uring_mmap(fd, sq_ring_sz, IORING_OFF_SQ_RING) } {
            Ok(pointer) => pointer,
            Err(error) => {
                crate::ffi::uring_close(fd);
                return Err(error);
            }
        };
        let cq_ring = match unsafe { crate::ffi::uring_mmap(fd, cq_ring_sz, IORING_OFF_CQ_RING) } {
            Ok(pointer) => pointer,
            Err(error) => {
                release_setup(fd, [(sq_ring, sq_ring_sz), (mapped, 0), (mapped, 0)]);
                return Err(error);
            }
        };
        let sqes = match unsafe { crate::ffi::uring_mmap(fd, sqes_sz, IORING_OFF_SQES) } {
            Ok(pointer) => pointer,
            Err(error) => {
                release_setup(
                    fd,
                    [(sq_ring, sq_ring_sz), (cq_ring, cq_ring_sz), (mapped, 0)],
                );
                return Err(error);
            }
        };
        Ok(Self {
            fd,
            sq_ring,
            sq_ring_sz,
            cq_ring,
            cq_ring_sz,
            sqes,
            sqes_sz,
            sq_entries: setup.sq_entries,
            sq_head_off: setup.sq_head,
            sq_tail_off: setup.sq_tail,
            sq_mask_off: setup.sq_mask,
            sq_array_off: setup.sq_array,
            cq_head_off: setup.cq_head,
            cq_tail_off: setup.cq_tail,
            cq_mask_off: setup.cq_mask,
            cqes_off: setup.cqes,
            prepared: 0,
            completions: VecDeque::new(),
        })
    }

    pub const fn raw(&self) -> usize {
        self.fd
    }

    pub const fn sq_entries(&self) -> u32 {
        self.sq_entries
    }
}

#[cfg(target_os = "linux")]
impl Drop for IoUring {
    fn drop(&mut self) {
        release_setup(
            self.fd,
            [
                (self.sq_ring, self.sq_ring_sz),
                (self.cq_ring, self.cq_ring_sz),
                (self.sqes, self.sqes_sz),
            ],
        );
    }
}

pub fn io_uring_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        IoUring::new(32).is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn preferred_backend() -> EventBackend {
    #[cfg(windows)]
    {
        EventBackend::Iocp
    }
    #[cfg(target_os = "linux")]
    {
        if io_uring_supported() {
            EventBackend::IoUring
        } else {
            EventBackend::Epoll
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        EventBackend::Epoll
    }
}
