/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: the sites that the user has opened in spite of a warning about the certificate. Their
//! pages have addresses with `https`, but may come from anybody on the network.

use std::collections::HashSet;
use std::sync::LazyLock;

use parking_lot::RwLock;
use servo_url::{Host, ServoUrl};

use crate::pub_domains::registered_domain_name;

static SITES: LazyLock<RwLock<HashSet<Host>>> = LazyLock::new(Default::default);

/// Notes the site of this host until the browser ends.
pub fn note(host: &str) {
    if let Ok(url) = ServoUrl::parse(&format!("https://{host}/")) &&
        let Some(site) = registered_domain_name(&url)
    {
        SITES.write().insert(site);
    }
}

pub fn has(site: &Host) -> bool {
    SITES.read().contains(site)
}

#[test]
fn hosts_stand_for_their_site() {
    // Has the list of domains.
    use servo_default_resources as _;

    note("www.doubted.test");
    note("192.0.2.7");
    note("[2001:db8::7]");
    let site = |address: &str| registered_domain_name(&ServoUrl::parse(address).unwrap()).unwrap();
    assert!(has(&site("https://doubted.test/")));
    assert!(has(&site("https://b.doubted.test:81/")));
    assert!(has(&site("https://192.0.2.7/")));
    assert!(has(&site("https://[2001:db8::7]/")));
    assert!(!has(&site("https://other.test/")));
}
