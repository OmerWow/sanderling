//! What happens after a mistake elsewhere in the program: it stops, before the memory allocator
//! hands out an address that somebody else has chosen.

use std::alloc::{GlobalAlloc, Layout};
use std::process::Command;

use sanderling_memory::{Allocator, collect};

const LAYOUT: Layout = Layout::new::<[u64; 6]>();

fn run(what: &str) {
    unsafe {
        let block = Allocator.alloc(LAYOUT);
        match what {
            "written after free" => {
                Allocator.dealloc(block, LAYOUT);
                block.cast::<usize>().write_volatile(0x4141_4141_4141);
            },
            "written after free, then collected" => {
                // Not the last one, or the page would go as a whole.
                std::hint::black_box(Allocator.alloc(LAYOUT));
                Allocator.dealloc(block, LAYOUT);
                block.cast::<usize>().write_volatile(0x4141_4141_4141);
                collect();
            },
            "freed twice" => {
                let layout = Layout::from_size_align(1 << 20, 8).unwrap();
                let block = Allocator.alloc(layout);
                Allocator.dealloc(block, layout);
                Allocator.dealloc(block, layout);
            },
            "nothing wrong" => Allocator.dealloc(block, LAYOUT),
            _ => unreachable!(),
        }
        for _ in 0..1000 {
            std::hint::black_box(Allocator.alloc(LAYOUT));
        }
        collect();
    }
}

#[test]
fn a_changed_link_stops_the_program() {
    if let Ok(what) = std::env::var("SANDERLING_MEMORY_MISTAKE") {
        return run(&what);
    }
    for (what, works) in [
        ("nothing wrong", true),
        ("written after free", false),
        ("freed twice", false),
        ("written after free, then collected", false),
    ] {
        let program = std::env::current_exe().unwrap();
        let status = Command::new(program).env("SANDERLING_MEMORY_MISTAKE", what).output().unwrap();
        assert_eq!(status.status.success(), works, "{what}");
    }
}
