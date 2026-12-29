//! `>` `<`, `gu` `gU` `g~`, `Ctrl+A` `Ctrl+X`, `R` and `gJ`.

use super::*;

impl Vim {
    /// One step of indentation: what `set` says, else what the text already does.
    pub(super) fn indent_unit(&self, text: &str) -> String {
        let spaces = self.options.shiftwidth;
        if self.options.expandtab == Some(false) {
            return "\t".into();
        }
        let mut smallest = None;
        for line in text.lines().take(2000) {
            if line.starts_with('\t') && self.options.expandtab.is_none() {
                return "\t".into();
            }
            let width = line.len() - line.trim_start_matches(' ').len();
            // One space is more likely alignment, as before a comment's `*`.
            if width > 1 && width < line.len() {
                smallest = Some(smallest.map_or(width, |found: usize| found.min(width)));
            }
        }
        " ".repeat(spaces.or(smallest).unwrap_or(4))
    }

    /// `>` or `<` on `count` lines from the one with `first`, `levels` times.
    pub(super) fn shift(
        &mut self,
        text: &str,
        first: usize,
        count: usize,
        out: bool,
        levels: usize,
    ) -> Step {
        let unit = self.indent_unit(text);
        let start = line_start(text, first);
        let mut line = start;
        let mut edits = Vec::new();
        for _ in 0..count {
            let end = line_end(text, line);
            if out {
                if end > line {
                    edits.push((line..line, unit.repeat(levels.min(100))));
                }
            } else {
                let mut to = line;
                for _ in 0..levels {
                    let rest = &text[to..end];
                    to += if rest.starts_with('\t') {
                        1
                    } else {
                        rest.len()
                            .min(rest.len() - rest.trim_start_matches(' ').len())
                            .min(unit.len().max(1).max(if unit == "\t" { 4 } else { 0 }))
                    };
                }
                if to > line {
                    edits.push((line..to, String::new()));
                }
            }
            let Some(next) = next_line(text, line) else {
                break;
            };
            line = next;
        }
        if edits.is_empty() {
            return moved(normal_caret(text, first_non_blank(text, start)));
        }
        // Only the first line's edit moves where its first word is.
        let mut result = text.to_owned();
        for (range, new) in edits.iter().rev() {
            result.replace_range(range.clone(), new);
        }
        Step::Change {
            caret: normal_caret(&result, first_non_blank(&result, start)),
            edits,
            group: None,
        }
    }

    /// `gu`, `gU` and `g~` over `range`.
    pub(super) fn recase(&mut self, text: &str, how: char, range: Range<usize>) -> Step {
        let new: String = text[range.clone()]
            .chars()
            .map(|c| match how {
                'u' => c.to_lowercase().collect(),
                'U' => c.to_uppercase().collect(),
                _ => command::swap_case(c),
            })
            .collect::<Vec<String>>()
            .concat();
        let result = replaced(text, &range, &new);
        let at = normal_caret(&result, range.start);
        change(range, new, at)
    }

    /// `Ctrl+A` and `Ctrl+X`: the number at or after the caret, on its line.
    pub(super) fn add(&mut self, text: &str, caret: usize, by: i64) -> Step {
        let (start, end) = (line_start(text, caret), line_end(text, caret));
        let line = &text[start..end];
        let digits = |c: char| c.is_ascii_digit();
        let mut at = caret - start;
        // Inside a number, the whole of it.
        if line[at..].starts_with(digits) {
            at = line[..at].trim_end_matches(digits).len();
        }
        let Some(found) = line[at..].find(digits) else {
            return Step::Nothing;
        };
        let mut from = at + found;
        let to = line[from..]
            .find(|c: char| !digits(c))
            .map_or(line.len(), |found| from + found);
        if line[..from].ends_with('-') {
            from -= 1;
        }
        let Ok(number) = line[from..to].parse::<i64>() else {
            return Step::Nothing;
        };
        let written = line[from..to].trim_start_matches('-');
        let number = number.saturating_add(by);
        // Leading zeros keep their width.
        let new = if written.len() > 1 && written.starts_with('0') && number >= 0 {
            format!("{number:0width$}", width = written.len())
        } else {
            number.to_string()
        };
        let caret = start + from + new.len() - 1;
        change(start + from..start + to, new, caret)
    }

    /// A key of `R`: it goes over what is there; `backspace` puts that back.
    pub(super) fn replacing(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let end = line_end(text, caret);
        match key {
            "escape" | "ctrl+[" => {
                self.mode = Mode::Normal;
                self.covered.clear();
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
            "backspace" => match self.covered.pop() {
                Some(old) if caret > 0 => {
                    let from = before(text, caret);
                    change(from..caret, old, from)
                }
                _ => moved(before(text, caret)),
            },
            "left" => moved(before(text, caret).max(line_start(text, caret))),
            "right" => moved(after(text, caret).min(end)),
            "enter" => {
                self.covered.push(String::new());
                let new = newline(text).to_owned();
                let at = caret + new.len();
                change(caret..caret, new, at)
            }
            _ => {
                let typed = if key == "tab" { "\t" } else { key };
                if typed.chars().count() != 1 {
                    return Step::Nothing;
                }
                let to = if caret < end {
                    after(text, caret)
                } else {
                    caret
                };
                self.covered.push(text[caret..to].to_owned());
                change(caret..to, typed.to_owned(), caret + typed.len())
            }
        }
    }
}

/// `gJ`: joins lines as they are.
pub(super) fn join_as_is(text: &str, caret: usize, breaks: usize) -> Step {
    let mut edits = Vec::new();
    let mut end = line_end(text, caret);
    for _ in 0..breaks {
        let Some(next) = next_line(text, end) else {
            break;
        };
        edits.push((end..next, String::new()));
        end = line_end(text, next);
    }
    match edits.first() {
        None => Step::Nothing,
        Some((first, _)) => Step::Change {
            caret: first.start,
            edits,
            group: None,
        },
    }
}
