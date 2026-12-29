/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Sanderling: hands the machine code of a site's scripts on to the next process that has pages of
//! it, by way of the browser (`code_store.rs` in the constellation).

use std::sync::Once;

use js::{give_machine_code, take_machine_code_later};
use servo_base::generic_channel::{self, GenericSharedMemory};
use servo_base::id::{PipelineId, WebViewId};
use servo_config::opts;
use servo_constellation_traits::{ScriptToConstellationMessage, ScriptToConstellationSender};
use servo_url::ServoUrl;

/// How much the browser takes.
const MOST: usize = 4 << 20;

/// To be called for each page before it loads. The first one asks the browser what there is, so that
/// the answer is there when the first script comes.
pub(crate) fn ask(
    browser: &ScriptToConstellationSender,
    webview: WebViewId,
    page: PipelineId,
    url: &ServoUrl,
) {
    static ASKED: Once = Once::new();
    if !opts::get().multiprocess || !matches!(url.scheme(), "http" | "https") {
        return;
    }
    ASKED.call_once(|| {
        let Some((sender, receiver)) = generic_channel::channel::<Option<GenericSharedMemory>>()
        else {
            return;
        };
        let question = ScriptToConstellationMessage::GetMachineCode(sender);
        if browser.send((webview, page, question)).is_err() {
            return;
        }
        // SAFETY: the browser gives only what a process of the same program gave for this site, and
        // nobody else has this copy.
        unsafe {
            take_machine_code_later(Box::new(move || {
                let code = receiver.recv().ok()??;
                Some(Box::new(Code(code)))
            }))
        };
    });
}

/// Gives what is new to the browser. The pages that ran the scripts have to be there still.
pub(crate) fn store(browser: &ScriptToConstellationSender, webview: WebViewId, page: PipelineId) {
    if !opts::get().multiprocess {
        return;
    }
    if let Some(code) = give_machine_code(MOST) {
        let code = GenericSharedMemory::from_vec(code);
        let message = ScriptToConstellationMessage::StoreMachineCode(code);
        _ = browser.send((webview, page, message));
    }
}

struct Code(GenericSharedMemory);

impl AsRef<[u8]> for Code {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}
