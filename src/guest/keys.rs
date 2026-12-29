//! A waiting key: run through the engine and sent to Loog as a write.

use super::loog::commands::registry as commands;
use super::loog::editor::selection::{Caret, Range};
use super::loog::editor::write::Place;
use super::loog::editor::write::{self, Action, Change, Edit, Request};
use super::loog::extension::host;
use super::loog::extension::types::StorageScope;
use super::session::{Pending, State};
use super::{MARKS, VIMRC};
use crate::engine::{Group, Mapped, Mode, Reveal, Step, Vim, Window};

impl State {
    /// `:source` asked from the menu: the text has not been read for a key.
    pub(super) fn source_focused(&mut self) {
        let Some(document) = self.focused else {
            return;
        };
        let Some(&(_, version)) = self.documents.get(&document) else {
            return;
        };
        if let Err(error) = self.read(document, version) {
            host::log(1, &format!("cannot read the document: {}", error.message));
            return;
        }
        self.source();
    }

    /// `:source`: the focused document is the vimrc from now on.
    fn source(&mut self) {
        let Some((_, _, text)) = &self.text else {
            return;
        };
        self.vimrc = text.clone();
        self.vim.source(&self.vimrc);
        if let Err(error) = host::storage_set(StorageScope::User, VIMRC, &self.vimrc) {
            host::log(1, &format!("cannot remember the vimrc: {}", error.message));
        }
    }

    /// The selection the editor should show once `edits` are made.
    fn target(
        &self,
        edits: &[(std::ops::Range<usize>, String)],
        caret: usize,
    ) -> (usize, usize, bool) {
        let Some((_, _, text)) = &self.text else {
            return (caret, caret, false);
        };
        // Visual mode changes no text while it lasts.
        match self.vim.selection(text).filter(|_| edits.is_empty()) {
            Some((range, reversed)) => (range.start, range.end, reversed && !range.is_empty()),
            None => (caret, caret, false),
        }
    }

    /// Runs waiting keys until one has to wait for Loog.
    pub(super) fn run(&mut self) {
        if let Some((document, version)) = self.awaiting {
            if self.documents.get(&document).is_some_and(|d| d.1 < version) {
                return;
            }
            self.awaiting = None;
        }
        while self.pending.is_none() && self.awaiting.is_none() {
            let Some((key, retried, mapped)) = self.queue.pop_front() else {
                return;
            };
            if !mapped && !retried {
                match self.vim.mapped(&key) {
                    Mapped::Wait => continue,
                    Mapped::Keys(keys) => {
                        for key in keys.into_iter().rev() {
                            self.queue.push_front((key, false, true));
                        }
                        continue;
                    }
                    Mapped::Pass => {}
                }
            }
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
        if let Some(path) = self.paths.get(&document) {
            self.vim.set_file(path);
        }
        let before = self.vim.clone();
        let step = self.vim.press(text, self.caret, &key);
        self.send(document, lifecycle, version, step, before, key, retried);
    }

    /// Sends what a step asks of the document.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send(
        &mut self,
        document: u64,
        lifecycle: u64,
        version: u64,
        step: Step,
        before: Vim,
        key: String,
        retried: bool,
    ) {
        if let Some(text) = self.vim.take_copy() {
            // A copy changes no version; the write after it need not wait.
            if let Err(error) = write::submit(&Request {
                document,
                lifecycle,
                version,
                action: Action::Copy(text),
            }) {
                host::log(2, &format!("cannot copy: {error}"));
            }
        }
        let reveal = self.vim.take_reveal();
        if let Some(marks) = self.vim.take_marks() {
            self.kept = marks;
            if let Err(error) = host::storage_set(StorageScope::User, MARKS, &self.kept) {
                host::log(1, &format!("cannot remember the marks: {}", error.message));
            }
        }
        let mut paste = false;
        let mut edits = Vec::new();
        let mut history = false;
        let action = match step {
            Step::Nothing => None,
            Step::Source => {
                self.source();
                None
            }
            Step::Command(name) => {
                if let Err(error) = commands::execute(&format!("host.{name}"), "") {
                    host::log(2, &format!("cannot run {name}: {error}"));
                }
                None
            }
            Step::Window(window) => Some(match window {
                Window::Open { path, line, column } => Action::Open(Place {
                    path,
                    line: line as u32,
                    column: column as u32,
                }),
                Window::Save => Action::Save,
                Window::SaveAll => Action::SaveAll,
                Window::Close => Action::Close,
                Window::SaveAndClose => Action::SaveAndClose,
                Window::Discard => Action::DiscardAndClose,
            }),
            Step::ReadClipboard => {
                paste = true;
                Some(Action::ReadClipboard)
            }
            Step::Change {
                edits: changed,
                caret,
                group,
            } => {
                edits = changed;
                let (start, end, reversed) = self.target(&edits, caret);
                let moves = !edits.is_empty()
                    || group.is_some()
                    || reveal.is_some()
                    || (start, end, reversed) != self.shown;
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
                                start: start as u64,
                                end: end as u64,
                            },
                            reversed,
                        }],
                        reveal: reveal.map(|reveal| match reveal {
                            Reveal::Top => write::Reveal::Top,
                            Reveal::Center => write::Reveal::Center,
                            Reveal::Bottom => write::Reveal::Bottom,
                        }),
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
                    self.queue.push_front((again.into(), false, true));
                }
                Some(if redo { Action::Redo } else { Action::Undo })
            }
        };
        let left_insert = before.mode == Mode::Insert && self.vim.mode != Mode::Insert;
        // The mode or what the status bar says.
        let turned = before.mode != self.vim.mode || before.status() != self.vim.status();
        let Some(action) = action else {
            if turned {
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
                    paste,
                    retried,
                });
                // The keys after Escape have to be captured at once. Typing goes back to
                // the editor only once an insert has begun.
                if left_insert || (turned && self.vim.mode != Mode::Insert) {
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
