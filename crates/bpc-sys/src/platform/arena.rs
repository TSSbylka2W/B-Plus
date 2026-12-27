use core::cell::UnsafeCell;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
use super::unix::{release_pages, reserve_pages};
#[cfg(windows)]
use super::win_api::{release_pages, reserve_pages};

const PAGE: usize = 4096;
const CHUNK: usize = 65_536;
const WORDS: usize = 64;
const MAX_CHUNKS: usize = 24;
const LARGE_HEADER: usize = 64;
const LARGE_MAGIC: usize = 0x4C41_5247_4550_3031;
const CLASSES: [usize; 8] = [16, 32, 64, 128, 256, 512, 1024, 4096];

#[derive(Clone, Copy)]
struct Chunk {
    base: usize,
    slot: usize,
    shift: usize,
    used: [u64; WORDS],
}

impl Chunk {
    const fn empty() -> Self {
        Self {
            base: 0,
            slot: 0,
            shift: 0,
            used: [0; WORDS],
        }
    }
}

struct State {
    chunks: [Chunk; MAX_CHUNKS],
    count: usize,
}

impl State {
    const fn new() -> Self {
        Self {
            chunks: [Chunk::empty(); MAX_CHUNKS],
            count: 0,
        }
    }
}

struct Allocator {
    lock: AtomicBool,
    state: UnsafeCell<State>,
}

unsafe impl Sync for Allocator {}

static ALLOCATOR: Allocator = Allocator {
    lock: AtomicBool::new(false),
    state: UnsafeCell::new(State::new()),
};

fn slot_for(bytes: usize) -> Option<usize> {
    CLASSES.iter().copied().find(|&slot| bytes <= slot)
}

fn acquire(allocator: &Allocator) {
    while allocator
        .lock
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

fn release(allocator: &Allocator) {
    allocator.lock.store(false, Ordering::Release);
}

unsafe fn init_chunk(chunk: *mut Chunk, base: usize, slot: usize) {
    unsafe {
        let shift = usize::try_from(slot.trailing_zeros()).unwrap_or(0);
        (*chunk).base = base;
        (*chunk).slot = slot;
        (*chunk).shift = shift;
        let used = ptr::addr_of_mut!((*chunk).used).cast::<u64>();
        let mut word = 0;
        while word < WORDS {
            used.add(word).write(u64::MAX);
            word += 1;
        }
        let slots = CHUNK >> shift;
        let full = slots / WORDS;
        let remainder = slots % WORDS;
        let mut word = 0;
        while word < full {
            used.add(word).write(0);
            word += 1;
        }
        if remainder != 0 {
            let valid = (1_u64 << remainder) - 1;
            used.add(full).write(!valid);
        }
    }
}

unsafe fn claim_slot(chunk: *mut Chunk) -> Option<usize> {
    unsafe {
        let used = ptr::addr_of_mut!((*chunk).used).cast::<u64>();
        let mut word_index = 0;
        while word_index < WORDS {
            let word = used.add(word_index).read();
            let free = !word;
            if free != 0 {
                let bit = usize::try_from(free.trailing_zeros()).unwrap_or(0);
                used.add(word_index).write(word | (1_u64 << bit));
                return Some(word_index * 64 + bit);
            }
            word_index += 1;
        }
    }
    None
}

unsafe fn release_slot(chunk: *mut Chunk, slot_index: usize) {
    let word_index = slot_index / 64;
    let bit = slot_index % 64;
    if word_index >= WORDS {
        return;
    }
    unsafe {
        let used = ptr::addr_of_mut!((*chunk).used).cast::<u64>();
        let word = used.add(word_index).read();
        used.add(word_index).write(word & !(1_u64 << bit));
    }
}

fn slab_alloc(slot: usize, bytes: usize, zeroed: bool) -> *mut u8 {
    acquire(&ALLOCATOR);
    let state = unsafe { &mut *ALLOCATOR.state.get() };
    let chunks = ptr::addr_of_mut!(state.chunks).cast::<Chunk>();
    let mut index = 0;
    while index < state.count {
        let chunk = unsafe { chunks.add(index) };
        if unsafe { (*chunk).slot } == slot
            && let Some(slot_index) = unsafe { claim_slot(chunk) }
        {
            let base = unsafe { (*chunk).base };
            release(&ALLOCATOR);
            let pointer = (base + slot_index * slot) as *mut u8;
            if zeroed {
                unsafe {
                    ptr::write_bytes(pointer, 0, bytes);
                }
            }
            return pointer;
        }
        index += 1;
    }
    if state.count >= MAX_CHUNKS {
        release(&ALLOCATOR);
        return ptr::null_mut();
    }
    let base = reserve_pages(CHUNK);
    if base.is_null() {
        release(&ALLOCATOR);
        return ptr::null_mut();
    }
    let chunk = unsafe { chunks.add(state.count) };
    unsafe {
        init_chunk(chunk, base.addr(), slot);
    }
    state.count += 1;
    let Some(slot_index) = (unsafe { claim_slot(chunk) }) else {
        release(&ALLOCATOR);
        return ptr::null_mut();
    };
    release(&ALLOCATOR);
    let pointer = (base.addr() + slot_index * slot) as *mut u8;
    if zeroed {
        unsafe {
            ptr::write_bytes(pointer, 0, bytes);
        }
    }
    pointer
}

fn large_alloc(bytes: usize) -> *mut u8 {
    let Some(padded) = bytes
        .checked_add(LARGE_HEADER)
        .and_then(|value| value.checked_add(PAGE - 1))
    else {
        return ptr::null_mut();
    };
    let total = padded & !(PAGE - 1);
    let base = reserve_pages(total);
    if base.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let header = base.addr() as *mut usize;
        header.write(LARGE_MAGIC);
        header.add(1).write(total);
        base.add(LARGE_HEADER)
    }
}

fn release_large(pointer: *mut u8) {
    let Some(header_address) = pointer.addr().checked_sub(LARGE_HEADER) else {
        return;
    };
    let header = header_address as *mut usize;
    let magic = unsafe { header.read() };
    if magic != LARGE_MAGIC {
        return;
    }
    let total = unsafe { header.add(1).read() };
    release_pages(header.cast::<u8>(), total);
}

pub fn alloc(bytes: usize, zeroed: bool) -> *mut u8 {
    let request = bytes.max(1);
    let Some(slot) = slot_for(request) else {
        return large_alloc(request);
    };
    let pointer = slab_alloc(slot, request, zeroed);
    if !pointer.is_null() {
        return pointer;
    }
    let pointer = large_alloc(request);
    if zeroed && !pointer.is_null() {
        // SAFETY: `large_alloc` returned a non-null allocation of at least `request` writable bytes.
        unsafe {
            ptr::write_bytes(pointer, 0, request);
        }
    }
    pointer
}

pub fn free(pointer: *mut u8) {
    if pointer.is_null() {
        return;
    }
    let address = pointer.addr();
    acquire(&ALLOCATOR);
    let state = unsafe { &mut *ALLOCATOR.state.get() };
    let chunks = ptr::addr_of_mut!(state.chunks).cast::<Chunk>();
    let mut index = 0;
    while index < state.count {
        let chunk = unsafe { chunks.add(index) };
        let base = unsafe { (*chunk).base };
        let slot = unsafe { (*chunk).slot };
        let shift = unsafe { (*chunk).shift };
        if address >= base && address < base + CHUNK {
            let offset = address - base;
            if offset & (slot - 1) == 0 {
                unsafe {
                    release_slot(chunk, offset >> shift);
                }
            }
            release(&ALLOCATOR);
            return;
        }
        index += 1;
    }
    release(&ALLOCATOR);
    release_large(pointer);
}
