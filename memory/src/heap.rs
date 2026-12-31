//! What a thread has for itself: pages with free blocks of each size.

use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering::*};

use crate::page::{Kind, Page, damaged};
use crate::region::{Lock, REGION, SLICE};
use crate::{sizes, spare};

/// After how many visits to [`Heap::find`] to look for empty pages that were kept.
const SWEEP: u32 = 1024;
/// After how many new pages to look after the heap of a thread that has ended.
const LOOK: u32 = 16;

/// Never moves and never goes away. When its thread ends, the next one takes it over.
#[repr(C)]
pub struct Heap {
    /// The first page of each size. It is never null, so that nothing has to be checked.
    first: [Cell<*const Page>; sizes::COUNT],
    /// The same heads indexed by the request rounded up to eight bytes.
    /// Only set_first changes them. Walk the lists through first, once per class.
    direct: [Cell<*const Page>; sizes::SMALL / 8 + 1],
    last: [Cell<*const Page>; sizes::COUNT],
    /// Pages that were full until another thread freed one of their blocks.
    woken: AtomicPtr<Page>,
    next_left: Cell<*const Heap>,
    visits: Cell<u32>,
    new_pages: Cell<u32>,
}

/// What nobody writes to can be shared.
struct Shared<T>(T);
// SAFETY: see above. Nothing is ever done with these but reading.
unsafe impl<T> Sync for Shared<T> {}

static EMPTY_PAGE: Shared<Page> = Shared(Page::EMPTY);
static EMPTY_HEAP: Shared<Heap> = Shared(Heap::new());

/// The heaps of threads that have ended.
static LEFT: Lock<Left> = Lock::new(Left(null()));
struct Left(*const Heap);

/// For threads that are ending and have given their heap away already.
static LAST: Lock<Left> = Lock::new(Left(null()));

thread_local! {
    static HEAP: Cell<&'static Heap> = const { Cell::new(&EMPTY_HEAP.0) };
    static IS_ENDING: Cell<bool> = const { Cell::new(false) };
    static ENDING: Ending = const { Ending };
}

/// Runs when a thread ends.
struct Ending;

impl Drop for Ending {
    fn drop(&mut self) {
        IS_ENDING.set(true);
        let heap = HEAP.replace(&EMPTY_HEAP.0);
        if !heap.is_nobodys() {
            heap.collect();
            heap.give_pieces();
            heap.leave();
        }
    }
}

/// The heap of this thread, or the empty one.
#[inline(always)]
pub fn mine() -> &'static Heap {
    HEAP.get()
}

impl Heap {
    const fn new() -> Self {
        Self {
            first: [const { Cell::new(&raw const EMPTY_PAGE.0) }; sizes::COUNT],
            direct: [const { Cell::new(&raw const EMPTY_PAGE.0) }; sizes::SMALL / 8 + 1],
            last: [const { Cell::new(null()) }; sizes::COUNT],
            woken: AtomicPtr::new(null_mut()),
            next_left: Cell::new(null()),
            visits: Cell::new(0),
            new_pages: Cell::new(0),
        }
    }

    fn is_nobodys(&self) -> bool {
        std::ptr::eq(self, &raw const EMPTY_HEAP.0)
    }

    #[inline(always)]
    pub fn allocate(&'static self, size: usize) -> *mut u8 {
        let page = if size <= sizes::SMALL {
            self.direct[size.div_ceil(8)].get()
        } else {
            self.first[sizes::class(size)].get()
        };
        // SAFETY: both tables refer to the same list head or the empty page.
        // Only this thread can unlink a page, updating both before recycling it.
        let block = unsafe { &*page }.pop();
        if block.is_null() { self.allocate_slowly(sizes::class(size)) } else { block }
    }

    #[cold]
    #[inline(never)]
    fn allocate_slowly(&'static self, class: usize) -> *mut u8 {
        if !self.is_nobodys() {
            return self.find(class);
        }
        if !IS_ENDING.get() {
            // First of all, so that whatever this allocates finds its heap.
            let Some(heap) = Heap::adopt().or_else(Heap::create) else {
                return null_mut();
            };
            HEAP.set(heap);
            // Sees to it that `Ending` runs.
            let _ = ENDING.try_with(|_| ());
            return heap.find(class);
        }
        let mut last = LAST.lock();
        if last.0.is_null() {
            match Heap::create() {
                Some(heap) => last.0 = heap,
                None => return null_mut(),
            }
        }
        // SAFETY: heaps stay, and this one is only used with the lock.
        unsafe { &*last.0 }.find(class)
    }

    fn create() -> Option<&'static Heap> {
        const { assert!(size_of::<Heap>() <= SLICE) };
        let page = Page::new_large(size_of::<Heap>(), 1);
        if page.is_null() {
            return None;
        }
        let heap = REGION.start(page).cast::<Heap>();
        // SAFETY: the page is large enough, and this is the only one to know of it.
        unsafe {
            heap.write(Heap::new());
            Some(&*heap)
        }
    }

    /// The heap of a thread that has ended.
    fn adopt() -> Option<&'static Heap> {
        let mut left = LEFT.lock();
        // SAFETY: heaps stay. Whoever takes one out of the list has it for itself.
        let heap = unsafe { left.0.as_ref() }?;
        left.0 = heap.next_left.get();
        Some(heap)
    }

    fn leave(&'static self) {
        let mut left = LEFT.lock();
        self.next_left.set(left.0);
        left.0 = self;
    }

    /// Finds a free block. Null if the system has no more memory.
    fn find(&self, class: usize) -> *mut u8 {
        let visits = self.visits.get().wrapping_add(1);
        self.visits.set(visits);
        if visits.is_multiple_of(SWEEP) {
            self.sweep();
        }
        if let Some(block) = self.find_in_list(class) {
            return block;
        }
        if !self.woken.load(Relaxed).is_null() {
            self.hear();
            if let Some(block) = self.find_in_list(class) {
                return block;
            }
        }
        let new_pages = self.new_pages.get().wrapping_add(1);
        self.new_pages.set(new_pages);
        if new_pages.is_multiple_of(LOOK)
            && let Some(heap) = Heap::adopt()
        {
            heap.collect();
            heap.leave();
        }
        // SAFETY: null, or a new page.
        let Some(page) = (unsafe { Page::new_blocks(self, class).as_ref() }) else {
            return null_mut();
        };
        self.link_first(page);
        page.divide();
        page.pop()
    }

    fn find_in_list(&self, class: usize) -> Option<*mut u8> {
        loop {
            let page = self.first[class].get();
            if std::ptr::eq(page, &raw const EMPTY_PAGE.0) {
                return None;
            }
            // SAFETY: pages in the list are there.
            let page = unsafe { &*page };
            if !page.has_free() {
                page.collect();
                if !page.has_free() && !page.take_pieces() && !page.divide() {
                    if page.set_full() {
                        self.unlink(page);
                    }
                    continue;
                }
            }
            return Some(page.pop());
        }
    }

    /// Frees a block of this thread's.
    ///
    /// # Safety
    /// The block is in the page, was given out, and nobody uses it any more. The page is this
    /// heap's, and the heap this thread's.
    #[inline(always)]
    pub unsafe fn free(&self, page: &Page, block: *mut u8) {
        // SAFETY: the caller's.
        if unsafe { page.push(block) } {
            self.after_free(page);
        }
    }

    /// The page was full until now, or has no block in use any more.
    #[cold]
    #[inline(never)]
    fn after_free(&self, page: &Page) {
        if page.is_underflown() {
            damaged();
        }
        if page.is_full() {
            page.clear_full();
            self.link_last(page);
        }
        self.drop_if_unused(page);
    }

    /// Gives the page back if it has no block in use. The last one of its size stays for a while:
    /// otherwise a block that comes and goes would take a page each time.
    fn drop_if_unused(&self, page: &Page) {
        if !page.is_unused() {
            return;
        }
        let is_only_one = page.next.get().is_null() && page.previous.get().is_null();
        if is_only_one {
            page.kept.set(self.visits.get());
            return;
        }
        self.unlink(page);
        // SAFETY: nothing leads to it any more.
        unsafe { spare::keep(page) };
    }

    /// Another thread has freed a block of a page that was full.
    pub fn wake(&self, page: &Page) {
        let mut first = self.woken.load(Relaxed);
        loop {
            page.next_woken.store(first, Relaxed);
            let new = std::ptr::from_ref(page).cast_mut();
            match self.woken.compare_exchange_weak(first, new, AcqRel, Relaxed) {
                Ok(_) => return,
                Err(now) => first = now,
            }
        }
    }

    /// Puts the pages that have been woken into their lists again.
    fn hear(&self) {
        let mut next = self.woken.swap(null_mut(), AcqRel);
        // SAFETY: pages stay until `clear_waking`.
        while let Some(page) = unsafe { next.as_ref() } {
            next = page.next_woken.load(Relaxed);
            if !page.clear_waking() {
                continue;
            }
            if page.is_full() {
                page.clear_full();
                self.link_last(page);
            }
            page.collect();
            self.drop_if_unused(page);
        }
    }

    /// Gives back pages that have been empty for some time.
    fn sweep(&self) {
        for first in &self.first {
            // SAFETY: the first page is always there.
            let page = unsafe { &*first.get() };
            let is_old = self.visits.get().wrapping_sub(page.kept.get()) >= SWEEP;
            if page.block_size() > 0 && is_old {
                page.collect();
                self.drop_even_if_only_one(page);
            }
        }
    }

    fn drop_even_if_only_one(&self, page: &Page) {
        if page.is_unused() {
            self.unlink(page);
            // SAFETY: nothing leads to it any more.
            unsafe { spare::keep(page) };
        }
    }

    /// Gives back all pages without a block in use.
    pub fn collect(&self) {
        if self.is_nobodys() {
            return;
        }
        self.hear();
        for first in &self.first {
            let mut next = first.get();
            // SAFETY: pages in the list are there, and the next one is read before one goes.
            while let Some(page) = unsafe { next.as_ref() } {
                next = page.next.get();
                if page.block_size() > 0 {
                    page.collect();
                    self.drop_even_if_only_one(page);
                }
            }
        }
    }

    /// Gives back parts of pages, see [`Page::give_pieces`]. After [`Heap::collect`].
    fn give_pieces(&self) {
        for first in &self.first {
            // SAFETY: pages in the list are there.
            let mut next = unsafe { first.get().as_ref() };
            while let Some(page) = next {
                if page.block_size() > 0 {
                    page.give_pieces();
                }
                // SAFETY: as above.
                next = unsafe { page.next.get().as_ref() };
            }
        }
    }

    /// A class covers the requests above its predecessor's size through its
    /// own size. Zero-byte requests also belong to the first class.
    fn set_first(&self, class: usize, page: *const Page) {
        self.first[class].set(page);
        let high = sizes::size(class);
        if high <= sizes::SMALL {
            let low = if class == 0 { 0 } else { sizes::size(class - 1) / 8 + 1 };
            for head in &self.direct[low..=high / 8] {
                head.set(page);
            }
        }
    }

    fn link_first(&self, page: &Page) {
        let class = usize::from(page.class.get());
        let next = self.first[class].get();
        page.previous.set(null());
        if std::ptr::eq(next, &raw const EMPTY_PAGE.0) {
            page.next.set(null());
            self.last[class].set(page);
        } else {
            page.next.set(next);
            // SAFETY: it is in the list.
            unsafe { &*next }.previous.set(page);
        }
        self.set_first(class, page);
    }

    fn link_last(&self, page: &Page) {
        let class = usize::from(page.class.get());
        let last = self.last[class].get();
        // SAFETY: null, or in the list.
        match unsafe { last.as_ref() } {
            None => self.link_first(page),
            Some(last) => {
                last.next.set(page);
                page.previous.set(last);
                page.next.set(null());
                self.last[class].set(page);
            },
        }
    }

    fn unlink(&self, page: &Page) {
        let class = usize::from(page.class.get());
        let (next, previous) = (page.next.get(), page.previous.get());
        // SAFETY: null, or in the list.
        match unsafe { next.as_ref() } {
            Some(next) => next.previous.set(previous),
            None => self.last[class].set(previous),
        }
        // SAFETY: as above.
        match unsafe { previous.as_ref() } {
            Some(previous) => previous.next.set(next),
            None if next.is_null() => self.set_first(class, &raw const EMPTY_PAGE.0),
            None => self.set_first(class, next),
        }
        page.next.set(null());
        page.previous.set(null());
    }
}

/// Frees a block that is not of this thread's heap.
///
/// # Safety
/// The block is in the page, was given out, and nobody uses it any more.
#[inline(never)]
pub unsafe fn free_elsewhere(page: &Page, block: *mut u8) {
    match page.kind() {
        // SAFETY: the caller's.
        Kind::Large => unsafe { spare::keep(page) },
        Kind::Blocks => {
            // Heaps stay, but the page may not.
            let heap = page.heap();
            // SAFETY: the caller's.
            if unsafe { page.push_remote(block) } {
                // SAFETY: pages with blocks have a heap.
                unsafe { &*heap }.wake(page);
            }
        },
        Kind::Free | Kind::Inner => damaged(),
    }
}

/// Gives back what this thread and those that have ended do not need.
pub fn collect() {
    mine().collect();
    mine().give_pieces();
    let mut left = {
        let mut left = LEFT.lock();
        std::mem::replace(&mut left.0, null())
    };
    // SAFETY: heaps stay, and these have been taken out of the list.
    while let Some(heap) = unsafe { left.as_ref() } {
        left = heap.next_left.get();
        heap.collect();
        heap.give_pieces();
        heap.leave();
    }
    {
        let last = LAST.lock();
        // SAFETY: only used with the lock.
        if let Some(heap) = unsafe { last.0.as_ref() } {
            heap.collect();
            heap.give_pieces();
        }
    }
    // Last, as the others put their pages there.
    spare::collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_requests_follow_the_current_head() {
        let heap = Heap::new();
        let a = Page::EMPTY;
        let b = Page::EMPTY;
        let empty = &raw const EMPTY_PAGE.0;
        for class in 0..sizes::COUNT {
            let check = |head: *const Page| {
                assert_eq!(heap.first[class].get(), head);
                for bytes in 0..=sizes::SMALL {
                    let index = sizes::class(bytes);
                    let expected = if index == class { head } else { empty };
                    assert_eq!(heap.direct[bytes.div_ceil(8)].get(), expected, "{class} {bytes}");
                }
            };
            check(empty);
            a.class.set(class as u8);
            b.class.set(class as u8);
            heap.link_last(&a);
            check(&a);
            heap.link_first(&b);
            check(&b);
            heap.unlink(&b);
            check(&a);
            heap.unlink(&a);
            check(empty);
        }
    }
}
