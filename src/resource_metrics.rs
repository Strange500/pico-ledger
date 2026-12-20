use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};

use embedded_alloc::LlffHeap;

pub(crate) struct MeasuredHeap {
    heap: LlffHeap,
    peak: AtomicUsize,
    largest_failed_request: AtomicUsize,
}

impl MeasuredHeap {
    pub(crate) const fn empty() -> Self {
        Self {
            heap: LlffHeap::empty(),
            peak: AtomicUsize::new(0),
            largest_failed_request: AtomicUsize::new(0),
        }
    }

    #[allow(unsafe_code)]
    pub(crate) unsafe fn init(&self, address: usize, size: usize) {
        // SAFETY: the caller passes the dedicated backing region exactly once at boot.
        unsafe { self.heap.init(address, size) };
    }

    pub(crate) fn peak(&self) -> usize {
        self.peak.load(Ordering::Relaxed)
    }

    pub(crate) fn largest_failed_request(&self) -> usize {
        self.largest_failed_request.load(Ordering::Relaxed)
    }
}

// SAFETY: allocation and deallocation use the same underlying LlffHeap. The
// counters do not take or return ownership of any allocation.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for MeasuredHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // Keep the sample with its allocation even if an interrupt allocates
        // memory. The underlying allocator supports nested critical sections.
        critical_section::with(|_| {
            // SAFETY: the GlobalAlloc caller provides the required layout.
            let pointer = unsafe { self.heap.alloc(layout) };
            if pointer.is_null() {
                self.largest_failed_request
                    .fetch_max(layout.size(), Ordering::Relaxed);
            } else {
                self.peak.fetch_max(self.heap.used(), Ordering::Relaxed);
            }
            pointer
        })
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller passes a live allocation and its matching layout.
        unsafe { self.heap.dealloc(pointer, layout) };
    }
}
