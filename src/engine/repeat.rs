//! `.`, `q` and `@`. Both play keys again. What is typed in Insert mode goes to the editor,
//! not here, so it is read off the text when the insert ends and recorded as keys.

use super::*;

/// Keys one `.` or `@` may play, so that a macro that runs itself ends.
const LIMIT: usize = 10_000;

/// The keys that type `text`.
fn typed(text: &str) -> impl Iterator<Item = String> + '_ {
    text.chars().filter(|&c| c != '\r').map(|c| match c {
        '\n' => "enter".to_owned(),
        '\t' => "tab".to_owned(),
        c => c.to_string(),
    })
}

/// Where an insert began: in the text, and among the recorded keys.
#[derive(Clone, Copy, Default)]
pub(super) struct Insert {
    at: usize,
    command: usize,
    recorded: usize,
}

/// What playing and recording remember.
#[derive(Clone, Default)]
pub(super) struct Repeat {
    /// The keys of the command under way.
    command: Vec<String>,
    /// Whether it changed the text.
    changed: bool,
    /// Set by the commands `.` does not repeat.
    pub(super) skip: bool,
    /// The keys of the last change.
    last: Vec<String>,
    /// Keys still to arrive that are being played.
    playing: usize,
    macros: HashMap<char, Vec<String>>,
    recording: Option<(char, Vec<String>)>,
    played: Option<char>,
    insert: Insert,
}

impl Vim {
    /// Whether no command is under way.
    pub(super) fn idle(&self) -> bool {
        self.mode == Mode::Normal
            && self.pending.is_empty()
            && self.line.is_none()
            && self.confirm.is_none()
    }

    /// The register being recorded into.
    pub(super) fn recording(&self) -> Option<char> {
        self.repeat.recording.as_ref().map(|(name, _)| *name)
    }

    /// Notes `key` before it acts. Returns the mode it was pressed in.
    pub(super) fn record(&mut self, key: &str) -> Mode {
        let idle = self.idle();
        let repeat = &mut self.repeat;
        let playing = repeat.playing > 0;
        repeat.playing = repeat.playing.saturating_sub(1);
        if idle {
            repeat.command.clear();
            repeat.changed = false;
            repeat.skip = false;
        }
        repeat.command.push(key.to_owned());
        if let Some((_, keys)) = &mut repeat.recording {
            // The `q` that ends a recording is not part of it.
            if !playing && !(idle && key == "q") {
                keys.push(key.to_owned());
            }
        }
        self.mode
    }

    /// Notes what the key did.
    pub(super) fn recorded(&mut self, mode: Mode, step: &Step, text: &str, caret: usize) {
        let inserting = |mode| matches!(mode, Mode::Insert);
        if let Step::Change {
            edits, caret: to, ..
        } = step
        {
            self.repeat.changed |= !edits.is_empty();
            if !inserting(mode) && inserting(self.mode) {
                self.repeat.changed = true;
                self.repeat.insert = Insert {
                    at: *to,
                    command: self.repeat.command.len(),
                    recorded: self.repeat.recording.as_ref().map_or(0, |(_, k)| k.len()),
                };
            }
        }
        self.repeat.changed |= matches!(step, Step::ReadClipboard) || self.mode == Mode::Replace;
        if inserting(mode) && !inserting(self.mode) {
            let insert = self.repeat.insert;
            let written = text.get(insert.at..caret).unwrap_or_default();
            let keys: Vec<String> = typed(written).chain(["escape".to_owned()]).collect();
            self.repeat.command.truncate(insert.command);
            self.repeat.command.extend(keys.iter().cloned());
            if let Some((_, recording)) = &mut self.repeat.recording {
                if self.repeat.playing == 0 && recording.len() >= insert.recorded {
                    recording.truncate(insert.recorded);
                    recording.extend(keys);
                }
            }
        }
        if self.idle() && self.repeat.changed && !self.repeat.skip {
            self.repeat.last.clone_from(&self.repeat.command);
            self.repeat.changed = false;
        }
    }

    fn play(&mut self, keys: &[String], times: usize) -> Step {
        let total = keys.len().saturating_mul(times);
        if total == 0 || self.repeat.playing.saturating_add(total) > LIMIT {
            return Step::Nothing;
        }
        self.repeat.playing += total;
        Step::Keys(
            std::iter::repeat_n(keys, times)
                .flatten()
                .cloned()
                .collect(),
        )
    }

    /// `.`
    pub(super) fn again(&mut self, times: usize) -> Step {
        self.repeat.skip = true;
        let keys = self.repeat.last.clone();
        self.play(&keys, times.min(1000))
    }

    /// `q` and the key after it, or the `q` that stops.
    pub(super) fn toggle_recording(&mut self, keys: &mut impl Iterator<Item = char>) -> Parsed {
        self.repeat.skip = true;
        if let Some((name, recorded)) = self.repeat.recording.take() {
            self.repeat.macros.insert(name, recorded);
            return Some(Step::Nothing);
        }
        let name = keys.next()?;
        if name.is_ascii_alphanumeric() {
            self.repeat.recording = Some((name, Vec::new()));
        }
        Some(Step::Nothing)
    }

    /// `@a` and `@@`.
    pub(super) fn play_macro(&mut self, name: char, times: usize) -> Step {
        self.repeat.skip = true;
        let name = if name == '@' {
            self.repeat.played
        } else {
            Some(name)
        };
        let Some(keys) = name.and_then(|name| self.repeat.macros.get(&name).cloned()) else {
            return Step::Nothing;
        };
        self.repeat.played = name;
        self.play(&keys, times.min(1000))
    }
}
