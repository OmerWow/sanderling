/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Added for Sanderling: guesses which link is about to be opened, and learns from how that went.
//!
//! Between coming to a link and pressing the button of the mouse, people take a few tenths of a
//! second. The page can be on its way by then, but most links that the mouse passes are not opened.
//! How long it stays tells them apart, though not at the same time for everybody, nor on every
//! site. So for some lengths of time, this counts how often a click followed when the mouse was over
//! a link for that long. A page is fetched after the shortest one that is worth it, and not at all
//! where none is.
//!
//! The counts of all sites together are kept on the disk, ten numbers that say nothing about where
//! anybody was. Those of single sites are forgotten with the end of the browser. Private windows
//! have no part in this.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use log::error;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use servo_base::cross_process_instant::CrossProcessInstant;
use servo_base::id::WebViewId;
use servo_url::{ImmutableOrigin, ServoUrl};
use url::Position;

const FILE_NAME: &str = "link_guesses.json";

/// How long the mouse may be over a link until its page is fetched.
const WAITS: [Duration; 5] = [
    Duration::from_millis(40),
    Duration::from_millis(80),
    Duration::from_millis(150),
    Duration::from_millis(250),
    Duration::from_millis(400),
];

/// How often a click follows after those times, before anything is known. A guess as well, so that
/// it begins with 150 ms.
const CLICKS: [f32; WAITS.len()] = [0.1, 0.2, 0.4, 0.5, 0.55];

/// At least this part of the pages that are fetched must be opened.
const WORTH_IT: f32 = 0.25;

/// How much the links before count after one more: about the last 30 make the answer.
const FADING: f32 = 0.97;

/// After as many links as this, what was seen counts as much as what was thought before.
const EXPERIENCE: f32 = 15.0;

/// The same for a single site.
const EXPERIENCE_WITH_SITE: f32 = 5.0;

/// The page is fetched anew if the click comes later. The same as `EARLY_PAGE_LIMIT` in
/// `http_cache.rs`.
const PAGE_LIMIT: Duration = Duration::from_secs(5);

const MAX_SITES: usize = 200;

static IS_OFF: AtomicBool = AtomicBool::new(false);

/// Pages are only fetched when the button of the mouse is down.
pub fn turn_off() {
    turn(false);
}

pub fn turn(is_on: bool) {
    IS_OFF.store(!is_on, Ordering::Relaxed);
}

/// How often a click followed, and how often not.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Count {
    clicked: f32,
    left: f32,
}

/// One for each of [`WAITS`].
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Counts([Count; WAITS.len()]);

impl Counts {
    fn add(&mut self, time: Duration, is_clicked: bool) {
        for (wait, count) in WAITS.iter().zip(&mut self.0) {
            if *wait <= time {
                count.clicked *= FADING;
                count.left *= FADING;
                *(if is_clicked {
                    &mut count.clicked
                } else {
                    &mut count.left
                }) += 1.0;
            }
        }
    }

    /// How likely a click is after each of the times. Without experience it is what is `known`.
    fn chances(&self, known: [f32; WAITS.len()], experience: f32) -> [f32; WAITS.len()] {
        std::array::from_fn(|index| {
            let count = self.0[index];
            (count.clicked + known[index] * experience) / (count.clicked + count.left + experience)
        })
    }
}

/// The mouse is over a link.
struct Hover {
    number: u64,
    address: String,
    site: ImmutableOrigin,
    /// When the browser saw it, which a busy page can be late to say.
    since: CrossProcessInstant,
    fetched: Option<Instant>,
}

/// The page of a link that may be fetched after a while.
#[derive(Clone, Copy)]
pub(crate) struct Guess {
    pub(crate) wait: Duration,
    tab: WebViewId,
    number: u64,
}

pub(crate) struct LinkGuesses {
    file: Option<PathBuf>,
    everywhere: Counts,
    sites: FxHashMap<ImmutableOrigin, Counts>,
    hovers: FxHashMap<WebViewId, Hover>,
    /// The last page that was fetched for a tab and not opened, for when the mouse comes back.
    unused: FxHashMap<WebViewId, (String, Instant)>,
    last_number: u64,
}

impl LinkGuesses {
    /// None if they are turned off.
    pub(crate) fn load(folder: Option<&Path>) -> Option<Self> {
        if IS_OFF.load(Ordering::Relaxed) {
            return None;
        }
        let file = folder.map(|folder| folder.join(FILE_NAME));
        let everywhere = (file.as_ref())
            .and_then(|file| fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Some(Self {
            file,
            everywhere: everywhere.unwrap_or_default(),
            sites: FxHashMap::default(),
            hovers: FxHashMap::default(),
            unused: FxHashMap::default(),
            last_number: 0,
        })
    }

    /// The mouse has come to a link. After the time in the answer, [`Self::is_still_there`] says
    /// whether to fetch the page.
    pub(crate) fn come(
        &mut self,
        tab: WebViewId,
        url: &ServoUrl,
        since: CrossProcessInstant,
    ) -> Option<Guess> {
        self.end(tab, false, since);
        // Sites should not use links for anything but pages, but do. Most of those have parameters.
        if url.query().is_some() {
            return None;
        }
        let address = address(url);
        let fetched = (self.unused.get(&tab))
            .filter(|(unused, at)| *unused == address && at.elapsed() < PAGE_LIMIT)
            .map(|(_, at)| *at);
        self.last_number += 1;
        let site = url.origin();
        let wait = self.wait(&site);
        self.hovers.insert(
            tab,
            Hover {
                number: self.last_number,
                address,
                site,
                since,
                fetched,
            },
        );
        Some(Guess {
            wait: wait?.saturating_sub(time_between(since, CrossProcessInstant::now())),
            tab,
            number: self.last_number,
        })
    }

    fn wait(&self, site: &ImmutableOrigin) -> Option<Duration> {
        let everywhere = self.everywhere.chances(CLICKS, EXPERIENCE);
        let counts = self.sites.get(site).copied().unwrap_or_default();
        let chances = counts.chances(everywhere, EXPERIENCE_WITH_SITE);
        let index = chances.iter().position(|chance| *chance >= WORTH_IT)?;
        Some(WAITS[index])
    }

    /// Whether the mouse has been over the link since then. The page is fetched if so.
    pub(crate) fn is_still_there(&mut self, guess: Guess) -> bool {
        match self.hovers.get_mut(&guess.tab) {
            // Not when the button is down already, or the page is there from the last time.
            Some(hover) if hover.number == guess.number && hover.fetched.is_none() => {
                hover.fetched = Some(Instant::now());
                true
            },
            _ => false,
        }
    }

    pub(crate) fn leave(&mut self, tab: WebViewId, time: CrossProcessInstant) {
        self.end(tab, false, time);
    }

    /// The button of the mouse is down on a link. Returns whether its page is on the way already.
    pub(crate) fn press(&mut self, tab: WebViewId, url: &ServoUrl) -> bool {
        let Some(hover) = self.hovers.get_mut(&tab) else {
            return false;
        };
        if hover.address != address(url) {
            return false;
        }
        let is_fetched = hover.fetched.is_some_and(|at| at.elapsed() < PAGE_LIMIT);
        hover.fetched.get_or_insert_with(Instant::now);
        is_fetched
    }

    /// A tab opens a page, by a link or otherwise.
    pub(crate) fn open(&mut self, tab: WebViewId, url: &ServoUrl) {
        if let Some(hover) = self.hovers.get(&tab) {
            let is_clicked = hover.address == address(url);
            self.end(tab, is_clicked, CrossProcessInstant::now());
        }
        self.unused.remove(&tab);
    }

    fn end(&mut self, tab: WebViewId, is_clicked: bool, time: CrossProcessInstant) {
        let Some(hover) = self.hovers.remove(&tab) else {
            return;
        };
        if let Some(at) = hover.fetched {
            self.unused.insert(tab, (hover.address, at));
        }
        let time = time_between(hover.since, time);
        self.everywhere.add(time, is_clicked);
        if self.sites.len() >= MAX_SITES && !self.sites.contains_key(&hover.site) {
            self.sites.clear();
        }
        self.sites
            .entry(hover.site)
            .or_default()
            .add(time, is_clicked);
    }

    pub(crate) fn clear(&mut self) {
        self.everywhere = Counts::default();
        self.sites.clear();
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
    }

    pub(crate) fn save(&self) {
        let Some(file) = &self.file else { return };
        if self.everywhere == Counts::default() {
            return;
        }
        let written = serde_json::to_vec(&self.everywhere)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(file, bytes));
        if let Err(problem) = written {
            error!("Could not save how links are used: {problem}");
        }
    }
}

fn time_between(start: CrossProcessInstant, end: CrossProcessInstant) -> Duration {
    (end - start).try_into().unwrap_or_default()
}

/// Without the part of the page.
fn address(url: &ServoUrl) -> String {
    url[..Position::AfterQuery].to_owned()
}
