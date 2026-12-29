//! `/`, `?`, `n`, `N`, `*` and `#`, over Vim's way of writing patterns.

use super::*;
use regex::{Regex, RegexBuilder};

#[derive(Clone)]
pub(super) struct Search {
    pub(super) pattern: String,
    forward: bool,
}

/// Highlights past this many are not asked for.
const MARKS: usize = 10_000;

/// Vim's "magic" pattern as the pattern of the `regex` crate, and `\c` or `\C` if given.
fn translate(pattern: &str) -> (String, Option<bool>) {
    let mut out = String::new();
    let mut ignore = None;
    let mut characters = pattern.chars();
    let mut class = false;
    while let Some(c) = characters.next() {
        if class {
            class = c != ']';
            out.push(c);
            if c == '\\' {
                out.extend(characters.next());
            }
            continue;
        }
        match c {
            '\\' => match characters.next() {
                Some('<' | '>') => out.push_str("\\b"),
                Some('=') => out.push('?'),
                Some('c') => ignore = Some(true),
                Some('C') => ignore = Some(false),
                // Special to Vim only when escaped.
                Some(c @ ('(' | ')' | '{' | '}' | '|' | '+' | '?')) => out.push(c),
                Some(c) => {
                    out.push('\\');
                    out.push(c);
                }
                None => out.push_str("\\\\"),
            },
            '(' | ')' | '{' | '}' | '|' | '+' | '?' => {
                out.push('\\');
                out.push(c);
            }
            '[' => {
                class = true;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    (out, ignore)
}

impl Vim {
    pub(super) fn regex(&self, pattern: &str) -> Option<Regex> {
        let (translated, ignore) = translate(pattern);
        let smart = self.options.smartcase && pattern.chars().any(char::is_uppercase);
        RegexBuilder::new(&translated)
            .case_insensitive(ignore.unwrap_or(self.options.ignorecase && !smart))
            .multi_line(true)
            .crlf(true)
            .build()
            .ok()
    }

    /// The match after `at`, or before it, going around the ends.
    fn find_from(&self, text: &str, at: usize, regex: &Regex, forward: bool) -> Option<usize> {
        let starts = || regex.find_iter(text).map(|found| found.start());
        if forward {
            starts()
                .find(|&start| start > at)
                .or_else(|| starts().next())
        } else {
            starts()
                .take_while(|&start| start < at)
                .last()
                .or_else(|| starts().last())
        }
    }

    /// Where the `times`th match of the last search is from `from`.
    pub(super) fn next_match(
        &self,
        text: &str,
        from: usize,
        against: bool,
        times: usize,
    ) -> Option<usize> {
        let last = self.last_search.as_ref()?;
        let regex = self.regex(&last.pattern)?;
        (0..times.min(1000)).try_fold(floor(text, from), |at, _| {
            self.find_from(text, at, &regex, last.forward != against)
        })
    }

    pub(super) fn search(&mut self, text: &str, caret: usize, typed: &str, forward: bool) -> Step {
        let pattern = if typed.is_empty() {
            self.last_search.as_ref().map(|last| last.pattern.clone())
        } else {
            Some(typed.to_owned())
        };
        let Some(pattern) = pattern else {
            return Step::Nothing;
        };
        self.last_search = Some(Search { pattern, forward });
        if let Some((operator, from)) = self.line_operator.take() {
            return match self.next_match(text, from, false, 1) {
                Some(to) => self.apply(text, operator, from.min(to)..from.max(to)),
                None => {
                    self.message = Some("Pattern not found".into());
                    Step::Nothing
                }
            };
        }
        self.push_jump(text, caret);
        self.jump(text, caret, false, 1)
    }

    /// `n`, or `N` with `against`.
    pub(super) fn jump(&mut self, text: &str, caret: usize, against: bool, times: usize) -> Step {
        let Some(last) = self.last_search.clone() else {
            return Step::Nothing;
        };
        self.marked = true;
        let from = if self.visual() { self.cursor } else { caret };
        let Some(at) = self.next_match(text, from, against, times) else {
            self.message = Some(format!("Pattern not found: {}", last.pattern));
            return Step::Nothing;
        };
        self.column = None;
        self.cursor = normal_caret(text, at);
        moved(self.cursor)
    }

    /// `*` and `#`: the word under or after the caret.
    pub(super) fn search_word(&mut self, text: &str, caret: usize, forward: bool) -> Step {
        let mut at = caret;
        let end = line_end(text, caret);
        while at < end && class_at(text, at, false) != 1 {
            at = after(text, at);
        }
        if at >= end {
            return Step::Nothing;
        }
        while at > line_start(text, at) && class_at(text, before(text, at), false) == 1 {
            at = before(text, at);
        }
        let word = &text[at..after(text, run_end(text, at, false))];
        self.last_search = Some(Search {
            pattern: format!("\\<{word}\\>"),
            forward,
        });
        self.jump(text, at, false, 1)
    }

    /// Whether [`Vim::marks`] may have anything.
    pub fn marking(&self) -> bool {
        matches!(self.line, Some(('/' | '?', _))) || (self.marked && self.options.hlsearch)
    }

    /// What to show as found: the pattern being typed, else the last one searched.
    pub fn marks(&self, text: &str) -> Vec<Range<usize>> {
        let pattern = match &self.line {
            Some(('/' | '?', typed)) => typed.as_str(),
            _ if self.marked && self.options.hlsearch => {
                self.last_search.as_ref().map_or("", |last| &last.pattern)
            }
            _ => "",
        };
        if pattern.is_empty() {
            return Vec::new();
        }
        let Some(regex) = self.regex(pattern) else {
            return Vec::new();
        };
        regex
            .find_iter(text)
            .map(|found| found.range())
            .filter(|range| !range.is_empty())
            .take(MARKS)
            .collect()
    }
}
