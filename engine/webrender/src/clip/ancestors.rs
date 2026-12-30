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
