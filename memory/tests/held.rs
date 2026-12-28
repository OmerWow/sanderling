//! Large blocks are taken for zero when they are new from the system. Alone in its program, so that
//! its pages come back as large blocks.

use std::alloc::{GlobalAlloc, Layout};

use sanderling_memory::{Allocator, collect};

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

/// A page that was used to its end, then only a little, still holds the rest from the first time.
#[test]
fn forgets_nothing_that_it_holds() {
    let (small, large) =
        (Layout::from_size_align(64, 8).unwrap(), Layout::from_size_align(200 << 10, 8).unwrap());
    for round in 0..50 {
        let blocks: Vec<_> = (0..200_000).map(|_| unsafe { ALLOCATOR.alloc(small) }).collect();
        for &block in &blocks {
            unsafe { block.write_bytes(0xa5, 64) };
        }
        blocks.iter().for_each(|&block| unsafe { ALLOCATOR.dealloc(block, small) });
        // From another thread, whose heap uses each page for one block.
        std::thread::spawn(move || unsafe {
            let layouts = (1..60).map(|i| Layout::from_size_align(i * 16, 8).unwrap());
            let blocks: Vec<_> = layouts.map(|layout| (ALLOCATOR.alloc(layout), layout)).collect();
            blocks.into_iter().for_each(|(block, layout)| ALLOCATOR.dealloc(block, layout));
        })
        .join()
        .unwrap();
        collect();
        let blocks: Vec<_> = (0..60)
            .map(|_| unsafe {
                let block = ALLOCATOR.alloc_zeroed(large);
                let held = std::slice::from_raw_parts(block, large.size());
                assert!(held.iter().all(|&byte| byte == 0), "round {round}");
                block
            })
            .collect();
        blocks.iter().for_each(|&block| unsafe { ALLOCATOR.dealloc(block, large) });
        collect();
    }
}
