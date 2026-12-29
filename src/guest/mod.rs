//! The engine wired to Loog.
//!
//! Keys arrive through `loog:input/hooks`: every key of Normal mode by capture, and the few
//! rules in `keymaps/vim.json`. A key is computed from a copy of the focused document's
//! text and caret, and the result goes back through `loog:editor/write`. One write is
//! unanswered at a time; the keys that arrive meanwhile wait their turn.

mod keys;
mod session;
mod status;
mod write;

use session::State;

wit_bindgen::generate!({
    path: "wit",
    world: "extension-workspace",
    generate_all,
});

use exports::loog::extension::guest::Guest;
use loog::editor::selection;
use loog::editor::write as writes;
use loog::extension::host;
use loog::extension::types::{HostError, Inbound, RoundStatus, StorageScope};
use std::cell::RefCell;

const TOGGLE: &str = "loog.vim.toggle";
const CAPTURE: &str = "loog.vim.keys";
const ENABLED: &str = "enabled";

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct Extension;

impl Guest for Extension {
    fn dispatch(batch: Vec<Inbound>) -> Result<RoundStatus, HostError> {
        STATE.with(|state| {
            let state = &mut *state.borrow_mut();
            if !state.loaded {
                state.loaded = true;
                if host::storage_get(StorageScope::User, ENABLED).as_deref() == Some("true") {
                    state.set_on(true);
                }
            }
            for message in batch {
                match message {
                    Inbound::RunCommand(context) if context.command == TOGGLE => {
                        let on = !state.on;
                        state.set_on(on);
                        let value = if on { "true" } else { "false" };
                        if let Err(error) = host::storage_set(StorageScope::User, ENABLED, value) {
                            host::log(1, &format!("cannot remember it: {}", error.message));
                        }
                    }
                    Inbound::DocumentOpened(reference) | Inbound::DocumentResync(reference) => {
                        state.document(&reference);
                    }
                    Inbound::DocumentChanged(change) => {
                        state.version(change.document, change.lifecycle, change.to_version);
                    }
                    Inbound::DocumentClosed(reference) => {
                        state.documents.remove(&reference.document);
                    }
                    _ => {}
                }
            }
            for event in selection::poll() {
                state.selection(event);
            }
            for outcome in writes::poll() {
                state.outcome(outcome.ticket, outcome.status);
            }
            for event in loog::input::hooks::poll() {
                if state.on {
                    state.queue.push_back((event.keys, false));
                }
            }
            state.run();
        });
        Ok(RoundStatus::Idle)
    }
}

export!(Extension);
