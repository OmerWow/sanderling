// Added to storage/shape.rs only in the three standalone test executables.
#[cfg(test)]
mod tag_bench {
    use super::{Attrs, Shape};
    use crate::{Heap, Mutation};
    use core::hint::black_box;
    use core::num::NonZeroUsize;
    use std::time::Instant;

    #[test]
    #[ignore = "standalone lookup timings"]
    fn compare_tags() {
        println!("shape_bytes {}", core::mem::size_of::<Shape<'static>>());
        let names = ["id", "label", "quantity", "added", "price", "store", "item", "tax",
                     "returned", "orders", "open", "closed", "checked", "sort", "b", "discount"];
        let other = ["absent", "selected", "t", "keys", "change", "visible", "zip", "owner"];
        let same = ["a0z", "a1z", "a2z", "a3z", "a4z", "a5z", "a6z", "a7z"];
        let queries = ["a7z", "a8z", "a6z", "a5z", "a9z", "a4z", "a3z", "a2z"];
        for &(label, keys, probes) in &[
            ("empty", &names[..0], &other[..]),
            ("one", &names[..1], &names[..2]),
            ("two", &names[..2], &names[..4]),
            ("four", &names[..4], &names[..8]),
            ("six", &names[..6], &names[..8]),
            ("eight", &names[..8], &names[..]),
            ("present", &names[..8], &names[..8]),
            ("missing", &names[..8], &other[..]),
            ("colliding", &same[..], &queries[..]),
            ("nine", &names[..9], &names[..]),
            ("indexed", &names[..], &names[..]),
        ] {
            Heap::new(NonZeroUsize::MIN, |mut heap| {
                heap.scope(|m| {
                    // SAFETY: keep the handles inside the original scope.
                    let mc = unsafe { Mutation::new(crate::rebrand_ref(&*m), 0) };
                    let h = Shape::build(&mc, 0, keys.iter().map(|&k| (k, Attrs::PLAIN)));
                    let shape = h.get().get();
                    let mut probes = probes.to_vec();
                    let mut items = probes.clone();
                    let width = items.len();
                    for i in 0..128 {
                        items.rotate_left(i % width);
                        probes.extend_from_slice(&items);
                    }
                    let mut total = 0;
                    for &k in &probes {
                        let value = keys.iter().position(|&name| k == name);
                        assert_eq!(shape.find(k), value);
                        total += value.unwrap_or(32);
                    }
                    let rounds = 1_000_000 / probes.len();
                    let mut check = 0;
                    let start = Instant::now();
                    for _ in 0..rounds {
                        for &k in black_box(&probes) {
                            check += black_box(shape).find(black_box(k)).unwrap_or(32);
                        }
                    }
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(check, rounds * total);
                    println!("series {label} {} {elapsed}", rounds * probes.len());
                });
            });
        }
        Heap::new(NonZeroUsize::MIN, |mut heap| {
            heap.scope(|m| {
                // SAFETY: as above.
                let mc = unsafe { Mutation::new(crate::rebrand_ref(&*m), 0) };
                let start = Instant::now();
                for _ in 0..30000 {
                    let keys = black_box(&names[..8]);
                    let h = Shape::build(&mc, 0, keys.iter().map(|&k| (k, Attrs::PLAIN)));
                    black_box(h);
                }
                println!("series build 30000 {}", start.elapsed().as_nanos());
            });
        });
    }
}
