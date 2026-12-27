/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: where in the code an error ended the thread of a page that runs in a process of its
//! own. That process cannot write it down itself.

use std::sync::OnceLock;

/// Only set in a content process.
static LAST: OnceLock<fn() -> Option<String>> = OnceLock::new();

/// Call this once at the start of a content process. `last` says what is known about the last
/// panic of the thread that calls it.
pub fn describe_with(last: fn() -> Option<String>) {
    _ = LAST.set(last);
}

pub fn last() -> Option<String> {
    LAST.get()?()
}
