//! The extensions of Chrome and Brave on the settings page, and moving them here. The library does
//! the work, see `sanderling::extensions::Mover`. Here is what waits, and what the page shows.
//!
//! All windows share this. Extensions are moved one after another, because some have a lot of data.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use sanderling::extensions::{Found, Moved, Prepared};
use serde_json::{Value, json};
use servo::EventLoopWaker;

use super::Browser;
use crate::import::{self, Source};

/// The folder of a profile and the id of an extension in it.
type Key = (PathBuf, String);

#[derive(Default)]
pub struct Moves {
    /// None until the page has asked.
    profiles: RefCell<Option<Vec<Profile>>>,
    is_looking: RefCell<bool>,
    waiting: RefCell<VecDeque<Job>>,
    now: RefCell<Option<Job>>,
    /// How moves have ended, for the page.
    ended: RefCell<BTreeMap<Key, Result<String, String>>>,
    news: Arc<Mutex<Vec<News>>>,
}

struct Profile {
    source: Source,
    found: Result<Vec<Found>, String>,
}

#[derive(Clone)]
struct Job {
    key: Key,
    browser: &'static str,
}

/// From other threads.
enum News {
    Looked(Vec<Profile>),
    Prepared(Box<Result<Prepared, String>>),
}

impl Moves {
    fn is_busy(&self) -> bool {
        *self.is_looking.borrow() || self.now.borrow().is_some()
    }
}

impl Browser {
    /// What the page shows below the extensions that are here.
    pub(super) fn extension_moves(&self) -> Value {
        let moves = &self.shared.moves;
        let profiles = moves.profiles.borrow();
        let Some(profiles) = &*profiles else {
            return json!({ "is_looking": *moves.is_looking.borrow(), "profiles": [] });
        };
        let all = profiles.iter().enumerate().map(|(index, profile)| {
            let browser = profile.source.browser.name;
            let is_only = !profiles
                .iter()
                .enumerate()
                .any(|(other, it)| other != index && it.source.browser.name == browser);
            let found = profile.found.as_ref();
            let folder = profile.source.folder();
            let items = found.map_or(&[][..], Vec::as_slice).iter().map(|found| {
                let mut item = json!(found);
                let key = (folder.clone(), found.id.clone());
                item["state"] = self.state_of(&key).into();
                match moves.ended.borrow().get(&key) {
                    Some(Ok(note)) => item["result"] = note.as_str().into(),
                    Some(Err(error)) => item["error"] = error.as_str().into(),
                    None => {}
                }
                item
            });
            json!({
                "browser": browser,
                "name": (!is_only).then_some(&profile.source.name),
                "items": items.collect::<Vec<_>>(),
                "error": found.err(),
            })
        });
        json!({
            "is_looking": *moves.is_looking.borrow(),
            "profiles": all.collect::<Vec<_>>(),
        })
    }

    /// Null for one that is only in the other browser.
    fn state_of(&self, key: &Key) -> Option<&'static str> {
        let moves = &self.shared.moves;
        if moves
            .now
            .borrow()
            .as_ref()
            .is_some_and(|job| job.key == *key)
        {
            Some("moving")
        } else if moves.waiting.borrow().iter().any(|job| job.key == *key) {
            Some("waiting")
        } else {
            self.extensions.is_there(&key.1).then_some("here")
        }
    }

    /// Looks what the other browsers have. The page keeps what it shows until that is known.
    pub(super) fn look_for_extensions(&self) {
        let moves = &self.shared.moves;
        if moves.is_busy() {
            return;
        }
        *moves.is_looking.borrow_mut() = true;
        let mover = self.extensions.mover();
        self.on_another_thread(move || {
            let profiles = import::find().into_iter().map(|source| Profile {
                found: mover.list(&source.folder()),
                source,
            });
            // Other profiles may be there without ever having been used.
            let has_any = |it: &Profile| it.found.as_ref().map_or(true, |found| !found.is_empty());
            News::Looked(profiles.filter(has_any).collect())
        });
    }

    fn on_another_thread(&self, work: impl FnOnce() -> News + Send + 'static) {
        let (news, waker) = (self.shared.moves.news.clone(), self.waker.clone());
        thread::spawn(move || {
            let new = work();
            let mut news = news.lock().unwrap_or_else(PoisonError::into_inner);
            news.push(new);
            waker.wake();
        });
    }

    /// Moves an extension of the profile with this number, or all that are not here yet.
    pub(super) fn move_extensions(&self, profile: usize, id: Option<&str>) {
        let moves = &self.shared.moves;
        {
            let profiles = moves.profiles.borrow();
            let Some(profile) = profiles.as_ref().and_then(|all| all.get(profile)) else {
                return;
            };
            let folder = profile.source.folder();
            for found in profile
                .found
                .iter()
                .flatten()
                .filter(|found| found.can_move)
            {
                let key = (folder.clone(), found.id.clone());
                let is_wanted = match (id, self.state_of(&key)) {
                    (_, Some("moving" | "waiting")) => false,
                    (Some(id), _) => found.id == id,
                    (None, state) => state.is_none(),
                };
                if is_wanted {
                    moves.ended.borrow_mut().remove(&key);
                    let browser = profile.source.browser.name;
                    moves.waiting.borrow_mut().push_back(Job { key, browser });
                }
            }
        }
        self.start_next_move();
    }

    fn start_next_move(&self) {
        let moves = &self.shared.moves;
        self.shared.are_settings_stale.set(true);
        if moves.now.borrow().is_some() {
            return;
        }
        let Some(job) = moves.waiting.borrow_mut().pop_front() else {
            return;
        };
        let (mover, (folder, id)) = (self.extensions.mover(), job.key.clone());
        *moves.now.borrow_mut() = Some(job);
        self.on_another_thread(move || News::Prepared(Box::new(mover.prepare(&folder, &id))));
    }

    /// Takes in what has come from other threads, and moves that are done.
    pub(super) fn update_moves(&mut self) {
        let shared = self.shared.clone();
        let moves = &shared.moves;
        let news = std::mem::take(&mut *moves.news.lock().unwrap_or_else(PoisonError::into_inner));
        for new in news {
            match new {
                News::Looked(profiles) => {
                    *moves.is_looking.borrow_mut() = false;
                    *moves.profiles.borrow_mut() = Some(profiles);
                    shared.are_settings_stale.set(true);
                }
                News::Prepared(prepared) => {
                    let browser = moves.now.borrow().as_ref().map(|job| job.browser);
                    let begun = prepared.and_then(|prepared| {
                        let from = browser.unwrap_or("another browser");
                        self.extensions
                            .begin_move(prepared, from, &self.forgetter())
                    });
                    if let Err(error) = begun {
                        self.move_ended(Err(error));
                    }
                }
            }
        }
        for Moved { id, result } in self.extensions.take_moved() {
            if result.is_err()
                && let Err(error) = self.remove_extension(&id)
            {
                eprintln!("sanderling: {error}");
            }
            let is_expected = moves
                .now
                .borrow()
                .as_ref()
                .is_some_and(|job| job.key.1 == id);
            match result {
                result if is_expected => self.move_ended(result.map(|skipped| match skipped {
                    0 => "Moved, with everything it had saved.".to_owned(),
                    1 => "Moved. One saved item could not be brought over.".to_owned(),
                    many => format!("Moved. {many} saved items could not be brought over."),
                })),
                // One that was cut off when the browser closed.
                Err(error) => self.say("An extension could not be moved here", error),
                Ok(_) => {}
            }
        }
    }

    fn move_ended(&self, result: Result<String, String>) {
        let moves = &self.shared.moves;
        if let Some(job) = moves.now.take() {
            moves.ended.borrow_mut().insert(job.key, result);
        }
        self.start_next_move();
    }
}
