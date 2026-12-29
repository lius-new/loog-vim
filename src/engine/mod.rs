//! Vim's modes over a text. Nothing here knows about the host: a key, the
//! text and the caret go in, a [`Step`] comes out. All offsets are bytes of the text.

mod block;
mod command;
mod config;
mod confirm;
mod edit;
mod ex;
mod line;
mod motion;
mod object;
mod operator;
mod places;
mod register;
mod repeat;
mod search;
#[cfg(test)]
mod tests;
mod text;
mod visual;

use std::collections::HashMap;
use std::ops::Range;

pub use config::Mapped;
pub use ex::Window;

use config::{Mapping, Options};
use confirm::Confirm;
use object::{matching, text_object};
use places::Mark;
use register::{Paste, Register};
use repeat::Repeat;
use search::Search;
use text::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
    VisualBlock,
    /// `R`: typing goes over what is there.
    Replace,
}

/// Whether a change opens or closes an undo step that typing belongs to as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Open,
    Close,
}

/// What a key asks of the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    Change {
        edits: Vec<(Range<usize>, String)>,
        /// In the text after the edits.
        caret: usize,
        group: Option<Group>,
    },
    Undo(usize),
    Redo(usize),
    /// Answer with [`Vim::pasted`].
    ReadClipboard,
    Window(Window),
    /// An application command, without `host.`.
    Command(&'static str),
    /// `:action`: an application command the person named.
    Run(String),
    /// `:source`: the document is a vimrc.
    Source,
    /// `.` and `@`: press these, without mapping them.
    Keys(Vec<String>),
    /// `H` `M` `L`: find out what the view shows, then call [`Vim::viewed`].
    ViewLine(char),
}

/// Where the view puts the caret after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reveal {
    Top,
    Center,
    Bottom,
}

/// How a motion's ends count for an operator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Span {
    Exclusive,
    Inclusive,
    Lines,
}

#[derive(Clone, Default)]
pub struct Vim {
    pub mode: Mode,
    /// The keys of a command that is not complete.
    pending: Vec<char>,
    unnamed: Register,
    registers: HashMap<char, Register>,
    /// The register the command being read names.
    chosen: Option<char>,
    /// Text for the clipboard, until [`Vim::take_copy`].
    copy: Option<String>,
    paste_wanted: Option<Paste>,
    reveal: Option<Reveal>,
    /// The two ends of the visual selection.
    anchor: usize,
    cursor: usize,
    /// Lines the view shows, for `ctrl+d` and `ctrl+u`; 0 until known.
    rows: usize,
    /// The last `f`, `F`, `t` or `T`, for `;` and `,`.
    find: Option<(char, char)>,
    /// The column `j` and `k` aim for.
    column: Option<usize>,
    /// The line being typed, and what opened it.
    line: Option<(char, String)>,
    message: Option<String>,
    last_search: Option<Search>,
    /// Whether matches of the last search stay marked.
    marked: bool,
    /// The lines selected when `:` was typed in Visual mode.
    selected_lines: Option<(usize, usize)>,
    options: Options,
    mappings: Vec<Mapping>,
    /// Keys that may yet be a mapping.
    held: Vec<String>,
    leader: String,
    /// What typed in Insert mode leaves it.
    escapes: Vec<String>,
    /// The path of the text.
    file: String,
    line_marks: HashMap<(String, char), Mark>,
    file_marks: HashMap<char, Mark>,
    marks_changed: bool,
    repeat: Repeat,
    /// Every caret of the next step, where there is more than one.
    carets: Option<Vec<usize>>,
    /// What `R` went over, for `backspace`.
    covered: Vec<String>,
    /// A key to press once the step is made.
    follow: Option<String>,
    /// The operator and caret waiting for a search.
    line_operator: Option<(char, usize)>,
    confirm: Option<Confirm>,
    history: [Vec<String>; 2],
    history_at: usize,
    jumps: Vec<Mark>,
    jump_at: usize,
    last_visual: Option<(usize, usize, Mode)>,
}

/// `ctrl+w` as a character among the keys of a command.
const CTRL_W: char = '\u{17}';
const CTRL_A: char = '\u{1}';
const CTRL_V: char = '\u{16}';
const CTRL_X: char = '\u{18}';

/// The key that formats what `=` selected.
const FORMAT: &str = "vim:format";

/// `None` while more keys are needed.
type Parsed = Option<Step>;

impl Vim {
    /// Handles one key: a typed character as itself, anything else by its name
    /// (`escape`, `left`, `ctrl+r`).
    pub fn press(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let caret = floor(text, caret);
        self.message = None;
        if key == FORMAT {
            self.mode = Mode::Normal;
            return Step::Command("editor.format_selections");
        }
        let mode = self.record(key);
        let step = if self.confirm.is_some() {
            self.answer(text, key)
        } else if self.line.is_some() {
            self.line_key(text, caret, key)
        } else {
            match mode {
                Mode::Insert => self.insert(text, caret, key),
                Mode::Replace => self.replacing(text, caret, key),
                _ => self.normal(text, caret, key),
            }
        };
        self.recorded(mode, &step, text, caret);
        step
    }

    /// The other carets of the last step, with its own first.
    pub fn take_carets(&mut self) -> Option<Vec<usize>> {
        self.carets.take()
    }

    pub fn take_follow(&mut self) -> Option<String> {
        self.follow.take()
    }

    /// `H`, `M` or `L` of a view that shows `rows` lines from `top`. A selection
    /// follows the caret.
    pub fn viewed(&mut self, text: &str, which: char, top: usize, rows: usize) -> Step {
        let starts: Vec<usize> =
            std::iter::successors(Some(0), |&at| next_line(text, at)).collect();
        let last = top + rows.saturating_sub(1);
        let line = match which {
            'H' => top,
            'M' => (top + last.min(starts.len() - 1)) / 2,
            _ => last,
        };
        let caret = normal_caret(
            text,
            first_non_blank(text, starts[line.min(starts.len() - 1)]),
        );
        if self.visual() {
            self.cursor = caret;
        }
        moved(caret)
    }

    /// Whether typed text may leave Insert mode.
    pub fn listens(&self) -> bool {
        self.mode == Mode::Insert && !self.escapes.is_empty()
    }

    /// Typed text that a mapping of Insert mode ends with, such as `imap jk <Esc>`.
    pub fn typed_escape(&mut self, text: &str, caret: usize) -> Option<Step> {
        if self.mode != Mode::Insert {
            return None;
        }
        let caret = floor(text, caret);
        let written = self
            .escapes
            .iter()
            .find(|written| text[..caret].ends_with(*written))?;
        let at = caret - written.len();
        self.mode = Mode::Normal;
        let step = Step::Change {
            edits: vec![(at..caret, String::new())],
            caret: if at > line_start(text, at) {
                before(text, at)
            } else {
                at
            },
            group: Some(Group::Close),
        };
        self.recorded(Mode::Insert, &step, text, at);
        Some(step)
    }

    /// Text a step wants on the clipboard.
    pub fn take_copy(&mut self) -> Option<String> {
        self.copy.take()
    }

    /// Where a step wants the view to put the caret.
    pub fn take_reveal(&mut self) -> Option<Reveal> {
        self.reveal.take()
    }

    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows;
    }

    /// Keys typed before the editor took typing back arrive here as well.
    fn insert(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let typed = |range: Range<usize>, new: &str| {
            let caret = range.start + new.len();
            Step::Change {
                edits: vec![(range, new.to_owned())],
                caret,
                group: None,
            }
        };
        match key {
            "ctrl+w" => delete_word_before(text, caret),
            "escape" | "ctrl+[" => {
                self.mode = Mode::Normal;
                let caret = if caret > line_start(text, caret) {
                    before(text, caret)
                } else {
                    caret
                };
                Step::Change {
                    edits: Vec::new(),
                    caret,
                    group: Some(Group::Close),
                }
            }
            "enter" => typed(caret..caret, newline(text)),
            "tab" => typed(caret..caret, "\t"),
            "backspace" if caret > 0 => typed(before(text, caret)..caret, ""),
            _ if key.chars().count() == 1 => typed(caret..caret, key),
            _ => Step::Nothing,
        }
    }

    /// Normal and Visual mode.
    fn normal(&mut self, text: &str, caret: usize, key: &str) -> Step {
        // Shift and a key that moves selects, as it does without Vim.
        if let Some(moving) = key.strip_prefix("shift+")
            && matches!(
                moving,
                "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
            )
        {
            self.pending.clear();
            if !self.visual() {
                let caret = floor(text, caret);
                self.start_visual(caret, Mode::Visual);
            }
            return self.normal(text, self.cursor, moving);
        }
        let key = match key {
            "escape" | "ctrl+[" => {
                self.pending.clear();
                self.remember_visual();
                if !self.visual() {
                    return Step::Nothing;
                }
                self.mode = Mode::Normal;
                return moved(normal_caret(text, self.cursor));
            }
            "ctrl+d" | "ctrl+u" => {
                self.pending.clear();
                let half = self.view_rows() / 2;
                return self.page(text, caret, key == "ctrl+d", half);
            }
            "pageup" | "pagedown" => {
                self.pending.clear();
                let whole = self.view_rows().saturating_sub(1);
                return self.page(text, caret, key == "pagedown", whole);
            }
            "ctrl+r" => {
                self.pending.clear();
                return Step::Redo(1);
            }
            "ctrl+o" | "ctrl+i" | "tab" => {
                self.pending.clear();
                return self.travel(text, caret, key != "ctrl+o");
            }
            "ctrl+a" => CTRL_A,
            "ctrl+x" => CTRL_X,
            "ctrl+v" => CTRL_V,
            "ctrl+w" => CTRL_W,
            "left" | "backspace" => 'h',
            "right" => 'l',
            "up" => 'k',
            "down" => 'j',
            "home" => '0',
            "end" => '$',
            "enter" => '+',
            "delete" => 'x',
            _ => {
                let mut characters = key.chars();
                match (characters.next(), characters.next()) {
                    (Some(character), None) => character,
                    _ => return Step::Nothing,
                }
            }
        };
        self.pending.push(key);
        let keys = self.pending.clone();
        let mut keys = keys.into_iter();
        self.remember_visual();
        let step = if self.visual() {
            self.visual_command(text, &mut keys)
        } else {
            self.command(text, caret, &mut keys)
        };
        match step {
            Some(step) => {
                self.pending.clear();
                step
            }
            None => Step::Nothing,
        }
    }

    fn remember_visual(&mut self) {
        if self.visual() {
            self.last_visual = Some((self.anchor, self.cursor, self.mode));
        }
    }

    /// Lines the view shows, as far as is known.
    fn view_rows(&self) -> usize {
        if self.rows == 0 { 30 } else { self.rows }
    }

    fn page(&mut self, text: &str, caret: usize, down: bool, lines: usize) -> Step {
        let from = if self.visual() { self.cursor } else { caret };
        let key = if down { 'j' } else { 'k' };
        let mut none = std::iter::empty();
        let Some(Some((to, _))) =
            self.motion(text, floor(text, from), key, Some(lines.max(1)), &mut none)
        else {
            return Step::Nothing;
        };
        self.cursor = normal_caret(text, to);
        self.reveal = Some(Reveal::Center);
        moved(self.cursor)
    }
}

/// `Ctrl+W` of Insert mode: the blanks and the word before the caret, or the line break
/// when the caret starts its line.
fn delete_word_before(text: &str, caret: usize) -> Step {
    let start = line_start(text, caret);
    let mut from = caret;
    if from == start {
        if let Some(previous) = previous_line(text, from) {
            from = line_end(text, previous);
        }
    } else {
        while from > start && blank_at(text, before(text, from)) {
            from = before(text, from);
        }
        if from > start {
            let kind = class_at(text, before(text, from), false);
            while from > start && class_at(text, before(text, from), false) == kind {
                from = before(text, from);
            }
        }
    }
    if from == caret {
        return Step::Nothing;
    }
    change(from..caret, String::new(), from)
}

/// The count before a command, leaving the first key after it in `key`.
fn read_count(key: &mut char, keys: &mut impl Iterator<Item = char>) -> Option<Option<usize>> {
    let mut count: Option<usize> = None;
    while key.is_ascii_digit() && (*key != '0' || count.is_some()) {
        let digit = *key as usize - '0' as usize;
        count = Some((count.unwrap_or(0) * 10 + digit).min(1_000_000));
        *key = keys.next()?;
    }
    Some(count)
}

/// A step that only moves the caret.
fn moved(caret: usize) -> Step {
    Step::Change {
        edits: Vec::new(),
        caret,
        group: None,
    }
}

fn change(range: Range<usize>, text: String, caret: usize) -> Step {
    Step::Change {
        edits: vec![(range, text)],
        caret,
        group: None,
    }
}

pub fn replaced(text: &str, range: &Range<usize>, new: &str) -> String {
    let mut result = text.to_owned();
    result.replace_range(range.clone(), new);
    result
}
