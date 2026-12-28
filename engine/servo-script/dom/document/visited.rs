/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: which links `:visited` matches.
//!
//! In early browsers, a page could find out where people had been from how its links looked. So
//! here a link only counts as visited if the site that shows it knows of the visit anyway: it is
//! one of the site's own pages, or somebody followed a link to it on the site. What is in the
//! browser's history does not matter. Frames from other sites see no link as visited.
//!
//! As in other browsers, only colors can depend on it, and scripts are told the ones for links
//! that were not visited.
//!
//! The list is in memory, and goes away with the process of the site.

use std::cell::RefCell;
use std::hash::BuildHasher;

use html5ever::local_name;
use js::context::NoGC;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use servo_url::{ImmutableOrigin, ServoUrl};
use stylo_dom::ElementState;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::{Node, NodeTraits};
use crate::event_loop::script_thread::ScriptThread;

thread_local! {
    /// Hashes of the addresses, by the site that knows about the visits.
    static VISITED: RefCell<FxHashMap<ImmutableOrigin, FxHashSet<u64>>> = Default::default();
}

fn hash(url: &ServoUrl) -> u64 {
    FxBuildHasher.hash_one(url.as_str())
}

/// The site that the document belongs to, unless it is in a frame of another one.
fn site(document: &Document) -> Option<ImmutableOrigin> {
    let origin = document.origin().immutable().clone();
    if !origin.is_tuple() {
        return None;
    }
    let context = document.browsing_context()?;
    let mut ancestor = context.parent();
    while let Some(context) = ancestor {
        // There is no document if it is in another process.
        if *context.document()?.origin().immutable() != origin {
            return None;
        }
        ancestor = context.parent();
    }
    Some(origin)
}

/// The site of `document` gets to know that somebody went to `url`.
pub(crate) fn note(no_gc: &NoGC, document: &Document, url: &ServoUrl) {
    if !matches!(url.scheme(), "http" | "https") {
        return;
    }
    let Some(origin) = site(document) else {
        return;
    };
    let is_new = VISITED.with(|visited| {
        let mut visited = visited.borrow_mut();
        visited.entry(origin.clone()).or_default().insert(hash(url))
    });
    if !is_new {
        return;
    }
    for document in ScriptThread::all_documents() {
        if site(&document).as_ref() != Some(&origin) {
            continue;
        }
        for node in document
            .upcast::<Node>()
            .traverse_preorder(ShadowIncluding::Yes)
        {
            if let Some(element) = node.downcast::<Element>() {
                if element.state().contains(ElementState::UNVISITED) && links_to(element, url) {
                    set(no_gc, element, true);
                }
            }
        }
    }
}

fn links_to(link: &Element, url: &ServoUrl) -> bool {
    address(link).is_some_and(|address| address == *url)
}

fn address(link: &Element) -> Option<ServoUrl> {
    let href = link.get_attribute_string_value(&local_name!("href"))?;
    link.owner_document().encoding_parse_a_url(&href).ok()
}

/// Has to be called when a link gets an address, another one, or loses it.
pub(crate) fn address_changed(no_gc: &NoGC, link: &Element, has_address: bool) {
    if !has_address {
        link.set_state(no_gc, ElementState::VISITED_OR_UNVISITED, false);
        return;
    }
    // Most pages have many links, and most of those lead somewhere new. So the address is only
    // looked at if the site knows of a visit at all.
    let is_visited = VISITED.with(|visited| {
        let visited = visited.borrow();
        if visited.is_empty() {
            return false;
        }
        site(&link.owner_document())
            .and_then(|origin| visited.get(&origin))
            .is_some_and(|known| address(link).is_some_and(|url| known.contains(&hash(&url))))
    });
    set(no_gc, link, is_visited);
}

fn set(no_gc: &NoGC, link: &Element, is_visited: bool) {
    let was_visited = link.state().contains(ElementState::VISITED);
    link.set_state(no_gc, ElementState::VISITED, is_visited);
    link.set_state(no_gc, ElementState::UNVISITED, !is_visited);
    if was_visited != is_visited {
        // Selectors match both kinds of links alike, so this does not follow from them.
        link.restyle_with_descendants(no_gc);
    }
}
