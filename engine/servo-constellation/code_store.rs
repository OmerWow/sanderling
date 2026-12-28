/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: machine code of the scripts of sites, for the next process that has pages of the site.
//!
//! A process that runs pages compiles the functions that run often, and ends some time after its
//! last page. Whoever comes back to the site then would wait for the same functions again. So the
//! process gives their code to the browser, which has it for the next one while it runs itself.
//!
//! This is code that a process runs without a look at it. A page that has taken over its process
//! can put anything here. It must only ever get to processes of the same site, which such a page
//! can harm anyway: [`crate::gateway`] says which site a process is of, and the process has no say
//! in that. The browser never looks into the code either.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;
use servo_url::Host;

/// How much there is for one site at most. Processes give no more (`machine_code.rs` in script).
pub(crate) const MOST_FOR_A_SITE: usize = 4 << 20;

/// How much there is for all sites. Those that were used last stay.
const MOST: usize = 48 << 20;

static IS_ON: AtomicBool = AtomicBool::new(true);

static GIVEN: AtomicUsize = AtomicUsize::new(0);

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);

#[derive(Default)]
struct Store {
    sites: HashMap<Host, Stored>,
    /// Those that had a process with stored code which crashed. That can be the fault of the code.
    distrusted: HashSet<Host>,
    /// How often something was asked for or put here.
    clock: u64,
}

struct Stored {
    code: Arc<Vec<u8>>,
    last: u64,
}

impl Store {
    fn put(&mut self, site: Host, code: &[u8]) {
        if code.is_empty() || code.len() > MOST_FOR_A_SITE || self.distrusted.contains(&site) {
            return;
        }
        self.clock += 1;
        let stored = Stored {
            // A copy: whoever gave the memory can still write to it.
            code: Arc::new(code.to_vec()),
            last: self.clock,
        };
        self.sites.insert(site, stored);
        while self.size() > MOST {
            let oldest = self.sites.iter().min_by_key(|(_, stored)| stored.last);
            let Some(site) = oldest.map(|(site, _)| site.clone()) else {
                return;
            };
            self.sites.remove(&site);
        }
    }

    fn size(&self) -> usize {
        self.sites.values().map(|stored| stored.code.len()).sum()
    }

    fn get(&mut self, site: &Host) -> Option<Arc<Vec<u8>>> {
        self.clock += 1;
        let stored = self.sites.get_mut(site)?;
        stored.last = self.clock;
        Some(stored.code.clone())
    }

    fn distrust(&mut self, site: Host) {
        self.sites.remove(&site);
        self.distrusted.insert(site);
    }
}

pub(crate) fn put(site: Host, code: &[u8]) {
    if IS_ON.load(Ordering::Relaxed) {
        STORE.lock().put(site, code);
    }
}

pub(crate) fn get(site: &Host) -> Option<Arc<Vec<u8>>> {
    let code = STORE.lock().get(site)?;
    GIVEN.fetch_add(1, Ordering::Relaxed);
    Some(code)
}

/// How many processes got code. For tests.
pub fn processes_with_stored_machine_code() -> usize {
    GIVEN.load(Ordering::Relaxed)
}

/// To be called when a process of this site that got stored code has crashed.
pub(crate) fn distrust(site: Host) {
    STORE.lock().distrust(site);
}

/// Forgets the code of all sites: it says which ones were visited.
pub fn forget_machine_code() {
    STORE.lock().sites.clear();
}

/// No process gets any code from another one any more.
pub fn turn_off_stored_machine_code() {
    IS_ON.store(false, Ordering::Relaxed);
    forget_machine_code();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(name: &str) -> Host {
        Host::Domain(name.to_owned())
    }

    #[test]
    fn a_site_has_what_was_put_there_last() {
        let mut store = Store::default();
        store.put(site("a.com"), &[1]);
        store.put(site("a.com"), &[2, 3]);
        store.put(site("b.com"), &[4]);
        store.put(site("b.com"), &[]);
        assert_eq!(**store.get(&site("a.com")).unwrap(), [2, 3]);
        assert_eq!(**store.get(&site("b.com")).unwrap(), [4]);
        assert!(store.get(&site("c.com")).is_none());
    }

    #[test]
    fn there_is_room_for_the_sites_that_were_used_last() {
        let mut store = Store::default();
        let large = vec![7; MOST_FOR_A_SITE];
        let sites: Vec<_> = (0..=MOST / MOST_FOR_A_SITE)
            .map(|n| site(&format!("{n}.com")))
            .collect();
        for each in &sites {
            store.put(each.clone(), &large);
            assert!(store.get(&sites[0]).is_some());
        }
        assert!(store.get(&sites[1]).is_none());
        assert!(sites[2..].iter().all(|each| store.get(each).is_some()));
        store.put(site("too-large.com"), &vec![7; MOST_FOR_A_SITE + 1]);
        assert!(store.get(&site("too-large.com")).is_none());
    }

    #[test]
    fn nothing_is_kept_for_a_site_whose_process_crashed() {
        let mut store = Store::default();
        store.put(site("a.com"), &[1]);
        store.distrust(site("a.com"));
        store.put(site("a.com"), &[1]);
        assert!(store.get(&site("a.com")).is_none());
    }
}
