/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: hides elements of pages, for the ad blocker. There are lists with thousands of
//! class names and ids to hide everywhere. A stylesheet with all of them would cost each page time
//! and memory. Instead, script asks about each name once, when the page first uses it, and makes a
//! stylesheet of the few that are to be hidden.

use std::hash::Hasher;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use rustc_hash::FxHasher;
use serde::{Deserialize, Serialize};
use servo_base::id::WebViewId;
use url::Url;

/// Something about an element that can be a reason to hide it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Feature<'a> {
    Class(&'a str),
    Id(&'a str),
    /// The `href` attribute of a link, as it is written in the page.
    Link(&'a str),
    /// An attribute that one of [`Names::attributes`] matches, by its place there.
    Attribute(usize),
    /// An element with one of the names in [`Names::elements`], by its place there.
    Element(usize),
}

/// Tells whether an attribute can be a reason to hide its element.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct AttributeTest {
    /// In lower case. None are all elements.
    pub element: Option<Box<str>>,
    /// In lower case.
    pub name: Box<str>,
    pub part: Part,
    pub value: Box<str>,
}

/// Where in an attribute the text has to be.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Part {
    /// Every value is right.
    Any,
    Whole,
    Start,
    End,
    Somewhere,
}

impl AttributeTest {
    /// Whether the value of an attribute with this name is right. Does not tell upper from lower
    /// case, which matters in some attributes only.
    pub fn matches(&self, value: &str) -> bool {
        let (value, text) = (value.as_bytes(), self.value.as_bytes());
        let Some(rest) = value.len().checked_sub(text.len()) else {
            return self.part == Part::Any;
        };
        match self.part {
            Part::Any => true,
            Part::Whole => value.eq_ignore_ascii_case(text),
            Part::Start => value[..text.len()].eq_ignore_ascii_case(text),
            Part::End => value[rest..].eq_ignore_ascii_case(text),
            Part::Somewhere => {
                text.is_empty() ||
                    value
                        .windows(text.len())
                        .any(|part| part.eq_ignore_ascii_case(text))
            },
        }
    }
}

/// What a page shows from another address.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum Content {
    /// Asked before the frame is loaded, which does not happen if it is blocked.
    Frame,
    /// Asked after an image could not be loaded.
    Image,
}

pub trait PageFilter: Send + Sync {
    /// What to hide in a page or frame at this address. None for nothing. `is_top_level` is false
    /// for frames.
    fn hiding_for(
        &self,
        webview: WebViewId,
        url: &Url,
        is_top_level: bool,
    ) -> Option<Arc<dyn Hiding>>;

    /// Whether something at `url` is blocked in this page.
    fn blocks(&self, webview: WebViewId, page: &Url, url: &Url, content: Content) -> bool;
}

/// What to hide in one page.
pub trait Hiding: Send + Sync {
    /// Adds the selectors that are for this page only.
    fn selectors(&self, add: &mut dyn FnMut(&str));

    /// A script to run in the page before its own, for pages that test for an ad blocker.
    fn script(&self) -> Option<&str>;

    /// Whether [`Hiding::blocks_script`] can be true for some text.
    fn blocks_some_scripts(&self) -> bool;

    /// Whether not to run a script that has its text in the page.
    fn blocks_script(&self, text: &str) -> bool;

    /// Adds the selectors to hide that an element with this feature can match.
    fn selectors_for(&self, feature: Feature, add: &mut dyn FnMut(&str));

    /// All that [`Hiding::selectors_for`] can find something for, in short. None if it finds
    /// nothing on this page. See `remote_page_filter`.
    fn names(&self) -> Option<Arc<Names>>;
}

/// Tells which features the lists have something for, in 4 bytes for each. It can be wrong in one
/// of 300,000 cases, and then says yes.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Names {
    version: u64,
    /// The hashes, in order.
    classes: Box<[u32]>,
    ids: Box<[u32]>,
    links: Prefixes,
    id_starts: Prefixes,
    /// The page tests these itself, and asks once about each that matches.
    attributes: Box<[AttributeTest]>,
    elements: Box<[Box<str>]>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Prefixes {
    /// All lengths in bytes that there are, in order.
    lengths: Box<[u32]>,
    hashes: Box<[u32]>,
}

impl Names {
    /// The links and the last ones are how addresses and ids start.
    pub fn new<'a>(
        classes: impl IntoIterator<Item = &'a str>,
        ids: impl IntoIterator<Item = &'a str>,
        links: impl IntoIterator<Item = &'a str>,
        id_starts: impl IntoIterator<Item = &'a str>,
        attributes: Vec<AttributeTest>,
        elements: Vec<Box<str>>,
    ) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let hashes = |names: &mut dyn Iterator<Item = &'a str>| {
            in_order(names.map(|name| hash(name.as_bytes())))
        };
        Self {
            version: LAST.fetch_add(1, Ordering::Relaxed) + 1,
            classes: hashes(&mut classes.into_iter()),
            ids: hashes(&mut ids.into_iter()),
            links: Prefixes::new(links),
            id_starts: Prefixes::new(id_starts),
            attributes: attributes.into(),
            elements: elements.into(),
        }
    }

    pub fn attributes(&self) -> &[AttributeTest] {
        &self.attributes
    }

    /// Names of elements that HTML does not have, in lower case. The same one can be there twice.
    pub fn elements(&self) -> &[Box<str>] {
        &self.elements
    }

    /// Another one for each that was made in this process, and never 0.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn may_have(&self, feature: Feature) -> bool {
        let has = |hashes: &[u32], name: &str| hashes.binary_search(&hash(name.as_bytes())).is_ok();
        match feature {
            Feature::Class(name) => has(&self.classes, name),
            Feature::Id(name) => has(&self.ids, name) || self.id_starts.may_start(name),
            Feature::Link(address) => self.links.may_start(address),
            Feature::Attribute(place) => place < self.attributes.len(),
            Feature::Element(place) => place < self.elements.len(),
        }
    }
}

impl Prefixes {
    fn new<'a>(prefixes: impl IntoIterator<Item = &'a str>) -> Self {
        let (lengths, hashes): (Vec<_>, Vec<_>) = prefixes
            .into_iter()
            .map(|prefix| (prefix.len() as u32, hash(prefix.as_bytes())))
            .unzip();
        Self {
            lengths: in_order(lengths.into_iter()),
            hashes: in_order(hashes.into_iter()),
        }
    }

    fn may_start(&self, text: &str) -> bool {
        self.lengths
            .iter()
            .map_while(|length| text.as_bytes().get(..*length as usize))
            .any(|start| self.hashes.binary_search(&hash(start)).is_ok())
    }
}

fn hash(name: &[u8]) -> u32 {
    let mut hasher = FxHasher::default();
    hasher.write(name);
    let hash = hasher.finish();
    (hash ^ (hash >> 32)) as u32
}

fn in_order(numbers: impl Iterator<Item = u32>) -> Box<[u32]> {
    let mut numbers: Vec<u32> = numbers.collect();
    numbers.sort_unstable();
    numbers.dedup();
    numbers.into()
}

static FILTER: RwLock<Option<Arc<dyn PageFilter>>> = RwLock::new(None);
/// So that pages do not need the lock when there is no filter.
static HAS_FILTER: AtomicBool = AtomicBool::new(false);

/// The filter is for the whole process.
pub fn set(filter: Option<Arc<dyn PageFilter>>) {
    let has_filter = filter.is_some();
    *FILTER.write().unwrap_or_else(PoisonError::into_inner) = filter;
    HAS_FILTER.store(has_filter, Ordering::Release);
}

pub fn get() -> Option<Arc<dyn PageFilter>> {
    HAS_FILTER
        .load(Ordering::Acquire)
        .then(|| {
            FILTER
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let names = Names::new(
            ["ad", "b"],
            ["x"],
            ["https://a.b/", "//c"],
            ["gpt-"],
            Vec::new(),
            vec!["ad-box".into()],
        );
        for (feature, is_there) in [
            (Feature::Class("ad"), true),
            (Feature::Class("a"), false),
            (Feature::Class("x"), false),
            (Feature::Id("x"), true),
            (Feature::Id("ad"), false),
            (Feature::Id("gpt-1"), true),
            (Feature::Id("gpt"), false),
            (Feature::Link("https://a.b/"), true),
            (Feature::Link("https://a.b/c"), true),
            (Feature::Link("//c"), true),
            (Feature::Link("https://a.c/"), false),
            // The third byte is in the middle of a character.
            (Feature::Link("//é"), false),
            (Feature::Link(""), false),
            (Feature::Element(0), true),
            (Feature::Element(1), false),
            (Feature::Attribute(0), false),
        ] {
            assert_eq!(names.may_have(feature), is_there, "{feature:?}");
        }
        let others = Names::new([], [], [], [], Vec::new(), Vec::new());
        assert_ne!(names.version(), others.version());
    }

    #[test]
    fn attributes() {
        for (part, value, is_right) in [
            (Part::Any, "", true),
            (Part::Any, "x", true),
            (Part::Whole, "ad", true),
            (Part::Whole, "AD", true),
            (Part::Whole, "ads", false),
            (Part::Start, "ads", true),
            (Part::Start, "bad", false),
            (Part::Start, "a", false),
            // The second byte is in the middle of a character.
            (Part::Start, "aé", false),
            (Part::End, "bad", true),
            (Part::End, "ads", false),
            (Part::Somewhere, "bads", true),
            (Part::Somewhere, "a d", false),
            (Part::Somewhere, "", false),
        ] {
            let test = AttributeTest {
                element: None,
                name: "name".into(),
                part,
                value: "ad".into(),
            };
            assert_eq!(test.matches(value), is_right, "{part:?} {value}");
        }
    }
}
