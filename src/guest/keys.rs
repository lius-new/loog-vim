//! A waiting key: run through the engine and sent to Loog as a write.

use super::loog::editor::selection::{Caret, Range};
use super::loog::editor::write::{self, Action, Change, Edit, Request};
use super::loog::extension::host;
use super::session::{Pending, State};
use crate::engine::{Group, Mode, Step};

impl State {
    /// Runs waiting keys until one has to wait for Loog.
    pub(super) fn run(&mut self) {
        if let Some((document, version)) = self.awaiting {
            if self.documents.get(&document).is_some_and(|d| d.1 < version) {
                return;
            }
            self.awaiting = None;
        }
        while self.pending.is_none() && self.awaiting.is_none() {
            let Some((key, retried)) = self.queue.pop_front() else {
                return;
            };
            self.key(key, retried);
        }
    }

    pub(super) fn key(&mut self, key: String, retried: bool) {
        let Some(document) = self.focused else {
            return;
        };
        let Some(&(lifecycle, version)) = self.documents.get(&document) else {
            return;
        };
        if let Err(error) = self.read(document, version) {
            host::log(1, &format!("cannot read the document: {}", error.message));
            return;
        }
        let Some((_, version, text)) = &self.text else {
            return;
        };
        let version = *version;
        let before = self.vim.clone();
        let step = self.vim.press(text, self.caret, &key);
        let mut edits = Vec::new();
        let mut history = false;
        let action = match step {
            Step::Nothing => None,
            Step::Change {
                edits: changed,
                caret,
                group,
            } => {
                let moves = !changed.is_empty() || group.is_some() || caret != self.caret;
                edits = changed;
                moves.then(|| {
                    Action::Change(Change {
                        edits: edits
                            .iter()
                            .map(|(range, new)| Edit {
                                range: Range {
                                    start: range.start as u64,
                                    end: range.end as u64,
                                },
                                text: new.clone(),
                            })
                            .collect(),
                        selections: vec![Caret {
                            range: Range {
                                start: caret as u64,
                                end: caret as u64,
                            },
                            reversed: false,
                        }],
                        group: group.map(|group| match group {
                            Group::Open => write::Group::Open,
                            Group::Close => write::Group::Close,
                        }),
                    })
                })
            }
            Step::Undo(times) | Step::Redo(times) => {
                history = true;
                let redo = matches!(step, Step::Redo(_));
                // A count is that many single steps.
                for _ in 1..times.min(100) {
                    let again = if redo { "ctrl+r" } else { "u" };
                    self.queue.push_front((again.into(), false));
                }
                Some(if redo { Action::Redo } else { Action::Undo })
            }
        };
        let left_insert = before.mode == Mode::Insert && self.vim.mode == Mode::Normal;
        let entered_insert = before.mode == Mode::Normal && self.vim.mode == Mode::Insert;
        let Some(action) = action else {
            if left_insert || entered_insert {
                self.publish();
            }
            return;
        };
        match write::submit(&Request {
            document,
            lifecycle,
            version,
            action,
        }) {
            Ok(ticket) => {
                self.pending = Some(Pending {
                    ticket,
                    document,
                    before,
                    key,
                    edits,
                    history,
                    retried,
                });
                // The keys after Escape have to be captured at once.
                if left_insert {
                    self.publish();
                }
            }
            Err(error) => {
                host::log(2, &format!("cannot write: {error}"));
                self.vim = before;
                self.queue.clear();
            }
        }
    }
}
