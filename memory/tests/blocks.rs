//! Takes, changes and frees blocks in every order, from many threads, and checks that no two of them
//! ever share a byte.

use std::alloc::{GlobalAlloc, Layout};
use std::sync::mpsc::channel;
use std::thread;

use sanderling_memory::{Allocator, collect, is_ours, size_of_block};

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

/// Always the same numbers, so that a failure can be repeated.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 8) as usize
    }

    fn size(&mut self) -> usize {
        let most = match self.next() % 100 {
            0..70 => 256,
            70..90 => 4 << 10,
            90..98 => 100 << 10,
            _ => 3 << 20,
        };
        1 + self.next() % most
    }
}

struct Block {
    start: *mut u8,
    layout: Layout,
    mark: u8,
}

// SAFETY: a block may be used and freed by any thread.
unsafe impl Send for Block {}

impl Block {
    fn new(numbers: &mut Numbers) -> Self {
        let align = 1 << if numbers.next() % 16 == 0 { numbers.next() % 19 } else { 3 };
        let layout = Layout::from_size_align(numbers.size(), align).unwrap();
        let is_zeroed = numbers.next() % 4 == 0;
        let start = unsafe {
            if is_zeroed { ALLOCATOR.alloc_zeroed(layout) } else { ALLOCATOR.alloc(layout) }
        };
        assert!(!start.is_null() && start.addr() % align == 0);
        assert!(size_of_block(start.addr()) >= layout.size());
        assert!(size_of_block(start.addr() + layout.size() - 1) >= layout.size());
        let mut block = Self { start, layout, mark: 0 };
        if is_zeroed {
            block.check(layout.size());
        }
        block.fill(numbers);
        block
    }

    fn fill(&mut self, numbers: &mut Numbers) {
        self.mark = numbers.next() as u8;
        unsafe { self.start.write_bytes(self.mark, self.layout.size()) };
    }

    fn check(&self, bytes: usize) {
        let held = unsafe { std::slice::from_raw_parts(self.start, bytes) };
        assert!(held.iter().all(|&byte| byte == self.mark), "{:?} was changed", self.layout);
    }

    fn resize(&mut self, numbers: &mut Numbers) {
        // Mostly a little more, as lists do.
        let size = match numbers.next() % 4 {
            0 => numbers.size(),
            1 => self.layout.size() / 2 + 1,
            _ => self.layout.size() * 2,
        };
        self.start = unsafe { ALLOCATOR.realloc(self.start, self.layout, size) };
        let kept = size.min(self.layout.size());
        self.layout = Layout::from_size_align(size, self.layout.align()).unwrap();
        assert!(self.start.addr().is_multiple_of(self.layout.align()));
        self.check(kept);
        self.fill(numbers);
    }

    fn free(self) {
        self.check(self.layout.size());
        unsafe { ALLOCATOR.dealloc(self.start, self.layout) };
    }
}

fn mix(numbers: &mut Numbers, rounds: usize, mut pass: impl FnMut(Block) -> Option<Block>) {
    let mut blocks = Vec::new();
    for round in 0..rounds {
        let at = if blocks.is_empty() { 0 } else { numbers.next() % blocks.len() };
        match numbers.next() % 16 {
            // Grows for a while, then shrinks, so that pages fill up and empty.
            0..10 if round / 5000 % 2 == 0 => blocks.push(Block::new(numbers)),
            0..4 => blocks.push(Block::new(numbers)),
            _ if blocks.is_empty() => {},
            14 if blocks[at].layout.size() < 2 << 20 => blocks[at].resize(numbers),
            15 => {
                let block = blocks.swap_remove(at);
                blocks.extend(pass(block));
            },
            _ => blocks.swap_remove(at).free(),
        }
        if round % 20_000 == 0 {
            collect();
        }
    }
    blocks.into_iter().for_each(Block::free);
}

#[test]
fn one_thread() {
    mix(&mut Numbers(0x1234_5678_9abc_def1), 200_000, Some);
}

#[test]
fn blocks_go_around_between_threads() {
    let count = 8;
    let (senders, receivers): (Vec<_>, Vec<_>) = (0..count).map(|_| channel::<Block>()).unzip();
    let threads: Vec<_> = receivers
        .into_iter()
        .enumerate()
        .map(|(i, receiver)| {
            let next = senders[(i + 1) % count].clone();
            thread::spawn(move || {
                let mut numbers = Numbers(0xdead_beef + i as u64 * 7919);
                mix(&mut numbers, 60_000, |block| {
                    let _ = next.send(block);
                    receiver.try_iter().next()
                });
                drop(next);
                receiver.iter().for_each(Block::free);
            })
        })
        .collect();
    drop(senders);
    threads.into_iter().for_each(|thread| thread.join().unwrap());
}

/// Parts of pages go back to the system and are taken again all the time, while other threads free
/// blocks beside them.
#[test]
fn pieces_come_and_go() {
    let count = 4;
    let (senders, receivers): (Vec<_>, Vec<_>) = (0..count).map(|_| channel::<Block>()).unzip();
    let threads: Vec<_> = receivers
        .into_iter()
        .enumerate()
        .map(|(i, receiver)| {
            let next = senders[(i + 1) % count].clone();
            thread::spawn(move || {
                let mut numbers = Numbers(0xfeed + i as u64 * 104_729);
                let mut passed = 0;
                mix(&mut numbers, 60_000, |block| {
                    passed += 1;
                    if passed % 8 == 0 {
                        collect();
                    }
                    let _ = next.send(block);
                    receiver.try_iter().next()
                });
                drop(next);
                receiver.iter().for_each(Block::free);
            })
        })
        .collect();
    drop(senders);
    threads.into_iter().for_each(|thread| thread.join().unwrap());
}

/// One thread makes blocks and another frees them all, so that pages are full and wake up again.
#[test]
fn pages_wake_up() {
    let (sender, receiver) = std::sync::mpsc::sync_channel::<Block>(20_000);
    let maker = thread::spawn(move || {
        let mut numbers = Numbers(77);
        for _ in 0..300_000 {
            let layout = Layout::from_size_align(1 + numbers.next() % 512, 8).unwrap();
            let mut block = Block { start: unsafe { ALLOCATOR.alloc(layout) }, layout, mark: 0 };
            block.fill(&mut numbers);
            sender.send(block).unwrap();
        }
    });
    receiver.iter().for_each(Block::free);
    maker.join().unwrap();
}

#[test]
fn threads_come_and_go() {
    let mut numbers = Numbers(4242);
    let mut left = Vec::new();
    for round in 0..300 {
        let threads: Vec<_> = (0..4)
            .map(|i| {
                thread::spawn(move || {
                    let mut numbers = Numbers(round * 4 + i + 1);
                    (0..200).map(|_| Block::new(&mut numbers)).collect::<Vec<_>>()
                })
            })
            .collect();
        for thread in threads {
            left.extend(thread.join().unwrap());
        }
        while left.len() > 500 {
            let at = numbers.next() % left.len();
            left.swap_remove(at).free();
        }
    }
    left.into_iter().for_each(Block::free);
}

/// Values of a thread are dropped after its heap has been given away, and may still allocate.
#[test]
fn allocates_while_a_thread_ends() {
    struct Late(Vec<String>);
    impl Drop for Late {
        fn drop(&mut self) {
            let more: Vec<_> = self.0.iter().map(|text| text.repeat(3)).collect();
            assert_eq!(more[99], "999999");
        }
    }
    thread_local!(static LATE: std::cell::RefCell<Option<Late>> = const { std::cell::RefCell::new(None) });
    for _ in 0..100 {
        thread::spawn(|| {
            LATE.with_borrow_mut(|late| *late = Some(Late((0..100).map(|i| i.to_string()).collect())));
        })
        .join()
        .unwrap();
    }
}

#[test]
fn any_address_may_be_asked_for() {
    let local = 0u64;
    for address in [0, 1, 4096, usize::MAX, (&raw const local).addr(), i32::MAX as usize] {
        assert_eq!(size_of_block(address), 0);
        assert!(!is_ours(address));
    }
    for size in [1, 100, 5000, 70_000, 1 << 20] {
        let block = vec![0u8; size];
        let inside = (&raw const block[size / 2]).addr();
        assert!(size_of_block(inside) >= size && is_ours(inside));
    }
}

#[test]
fn too_much_is_refused() {
    for size in [1 << 45, isize::MAX as usize - 8] {
        let layout = Layout::from_size_align(size, 8).unwrap();
        assert!(unsafe { ALLOCATOR.alloc(layout) }.is_null());
    }
    let mut block = vec![7u8; 1 << 20];
    assert!(block.try_reserve_exact(1 << 45).is_err());
    assert!(block.iter().all(|&byte| byte == 7));
}

#[test]
fn as_c_libraries_use_it() {
    use sanderling_memory::{c_free, malloc, realloc};
    unsafe {
        c_free(std::ptr::null_mut());
        assert!(malloc(usize::MAX).is_null());
        let mut block = realloc(std::ptr::null_mut(), 0).cast::<u8>();
        for size in [1usize, 17, 1000, 100_000, 5_000_000, 200, 3] {
            block = realloc(block.cast(), size).cast();
            assert!(block.addr() % 16 == 0);
            block.write_bytes(1, size);
        }
        c_free(block.cast());
    }
}
