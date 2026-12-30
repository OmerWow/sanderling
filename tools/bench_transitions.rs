// Included only in the test build of the three copies of storage/shape.rs.
#[cfg(test)]
mod transition_bench {
    use super::{Attrs, Shape, ShapeSide};
    use crate::{Heap, Mutation};
    use core::hint::black_box;
    use core::num::NonZeroUsize;
    use std::time::Instant;

    #[test]
    #[ignore = "standalone transition timings"]
    fn compare_shapes() {
        println!("side_bytes {}", core::mem::size_of::<ShapeSide<'static>>());
        let short = ["id", "name", "value", "x", "y", "key", "text", "valid"];
        let long = ["identifier", "lastUpdate", "displayName", "description", "ownerName",
                    "latitude", "longitude", "selected"];
        for (label, keys, width) in [("short", short, 1), ("wide", long, 1),
                                     ("fork", short, 2), ("many", short, 8)] {
            Heap::new(NonZeroUsize::MIN, |mut heap| {
                heap.scope(|m| {
                    // SAFETY: the mutation and its handles stay within this heap scope.
                    let mc = unsafe { Mutation::new(crate::rebrand_ref(&*m), 0) };
                    let root = Shape::empty(&mc);
                    let base = root.get().get();
                    let expected: Vec<_> = keys[..width].iter().map(|&name| {
                        let mut at = base.child(&mc, name, Attrs::PLAIN);
                        for &key in &keys[width..] {
                            at = at.get().get().child(&mc, key, Attrs::PLAIN);
                        }
                        at.id()
                    }).collect();
                    let count = if width == 8 { 1_200_000 } else { 150_000 };
                    let started = Instant::now();
                    for i in 0..count {
                        let branch = i % width;
                        let mut at = base.child(&mc, black_box(keys[branch]), Attrs::PLAIN);
                        for &key in &keys[width..] {
                            at = at.get().get().child(&mc, black_box(key), Attrs::PLAIN);
                        }
                        assert_eq!(black_box(at.id()), expected[branch]);
                    }
                    println!("series {label} {} {}", count * (9-width), started.elapsed().as_nanos());
                });
            });
        }
        Heap::new(NonZeroUsize::MIN, |mut heap| {
            heap.scope(|m| {
                // SAFETY: as above.
                let mc = unsafe { Mutation::new(crate::rebrand_ref(&*m), 0) };
                let started = Instant::now();
                let n = 4096;
                for _ in 0..n {
                    let mut at = Shape::empty(&mc);
                    for &key in &short {
                        at = at.get().get().child(&mc, black_box(key), Attrs::PLAIN);
                    }
                    assert_eq!(black_box(at.get().get().len()), short.len());
                }
                println!("series fresh {} {}", n * short.len(), started.elapsed().as_nanos());
            });
        });
    }
}
