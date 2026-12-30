/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! Intersect paths in an append-only clip tree. Zero denotes the root.

/// A larger index cannot occur on the smaller index's path. Move just that
/// cursor until the two paths meet, without measuring either path's depth.
#[inline]
pub(crate) fn intersect(mut a: u32, mut b: u32, parent: impl Fn(u32) -> u32) -> u32 {
    while a != b {
        if a == 0 || b == 0 {
            return 0;
        }
        if a > b {
            a = parent(a);
        } else {
            b = parent(b);
        }
    }
    a
}

/// Consecutive primitives often use different leaves under the same node.
/// After a node has contributed, adding it again cannot change the result.
/// Once only the root is shared, the remaining leaves cannot change it either.
#[inline]
pub(crate) fn shared(mut nodes: impl Iterator<Item = u32>, combine: impl Fn(u32, u32) -> u32) -> Option<u32> {
    let mut previous = nodes.next()?;
    let mut common = previous;
    while common != 0 {
        let Some(node) = nodes.next() else { break };
        if node != previous {
            common = combine(common, node);
            previous = node;
        }
    }
    Some(common)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent reference using the complete ancestor sets.
    fn path(parents: &[u32], mut id: u32) -> u64 {
        let mut bits = 1;
        while id != 0 {
            bits |= 1 << id;
            id = parents[id as usize];
        }
        bits
    }

    fn enumerate(parents: &mut [u32], next: usize) -> usize {
        if next < parents.len() {
            return (0..next).map(|p| {
                parents[next] = p as u32;
                enumerate(parents, next + 1)
            }).sum();
        }
        for a in 0..parents.len() as u32 {
            for b in 0..parents.len() as u32 {
                let shared = path(parents, a) & path(parents, b);
                assert_eq!(intersect(a, b, |i| parents[i as usize]), 63 - shared.leading_zeros());
            }
        }
        1
    }

    #[test]
    fn every_pair_on_every_ordered_tree_of_eight_nodes() {
        assert_eq!(enumerate(&mut [0; 8], 1), 5040);
    }

    #[test]
    fn groups_match_intersection_of_all_paths() {
        let parents = [0, 0, 1, 1, 2, 3, 3, 4, 0];
        let join = |a, b| intersect(a, b, |i| parents[i as usize]);
        assert_eq!(shared(std::iter::empty(), join), None);
        for a in 0..9 {
            for b in 0..9 {
                for c in 0..9 {
                    let nodes = [a, a, b, b, c, a, b, a];
                    let bits = path(&parents, a) & path(&parents, b) & path(&parents, c);
                    assert_eq!(shared(nodes.iter().copied(), join), Some(63 - bits.leading_zeros()));
                }
            }
        }
    }

    #[test]
    fn ignores_repeats_and_stops_at_root() {
        let nodes = [7, 7, 7, 0].iter().copied().chain(std::iter::once_with(|| unreachable!()));
        assert_eq!(shared(nodes, |a, b| {
            assert_eq!((a, b), (7, 0));
            0
        }), Some(0));
    }

    #[test]
    fn stays_below_the_meeting_point() {
        assert_eq!(intersect(41, 41, |_| unreachable!()), 41);
        assert_eq!(intersect(0, 99, |_| unreachable!()), 0);
        let ancestor = intersect(10_000, 9_999, |id| {
            assert!(id > 9_996);
            if id == 9_999 { 9_996 } else { id - 2 }
        });
        assert_eq!(ancestor, 9_996);
    }
}
