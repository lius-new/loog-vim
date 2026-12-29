//! `d`, `c` and `y`, over a range or whole lines.

use super::*;

impl Vim {
    pub(super) fn operator(
        &mut self,
        text: &str,
        caret: usize,
        operator: char,
        count: Option<usize>,
        keys: &mut impl Iterator<Item = char>,
    ) -> Parsed {
        let mut key = keys.next()?;
        let second = read_count(&mut key, keys)?;
        let count = match (count, second) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(1).saturating_mul(b.unwrap_or(1))),
        };
        self.column = None;
        if key == operator {
            return Some(self.apply_lines(text, operator, caret, count.unwrap_or(1)));
        }
        if matches!(key, 'i' | 'a') {
            let object = keys.next()?;
            return Some(match text_object(text, caret, key == 'a', object) {
                Some((range, false)) => self.apply(text, operator, range),
                Some((range, true)) => {
                    let lines = text[range.clone()].matches('\n').count() + 1;
                    self.apply_lines(text, operator, range.start, lines)
                }
                None => Step::Nothing,
            });
        }
        // The operator waits for what is searched.
        if matches!(key, '/' | '?') {
            self.line_operator = Some((operator, caret));
            self.open_line(key, "");
            return Some(Step::Nothing);
        }
        // `cw` on a word changes to its end and leaves the blank after it.
        if operator == 'c' && matches!(key, 'w' | 'W') && !blank_at(text, caret) {
            let big = key == 'W';
            let mut last = run_end(text, caret, big);
            for _ in 1..count.unwrap_or(1) {
                last = word_end(text, last, big);
            }
            return Some(self.apply(text, operator, caret..after(text, last)));
        }
        let Some((mut to, span)) = self.motion(text, caret, key, count, keys)? else {
            return Some(Step::Nothing);
        };
        // The last word of a line is taken without the line break.
        if matches!(key, 'w' | 'W') {
            let mut from = caret;
            for _ in 1..count.unwrap_or(1) {
                from = word_forward(text, from, key == 'W');
            }
            if to > line_end(text, from) && line_end(text, from) > line_start(text, from) {
                to = line_end(text, from);
            }
        }
        Some(match span {
            Span::Lines => {
                let (first, last) = (caret.min(to), caret.max(to));
                let count = text[line_start(text, first)..line_start(text, last)]
                    .matches('\n')
                    .count();
                self.apply_lines(text, operator, first, count + 1)
            }
            Span::Exclusive => self.apply(text, operator, caret.min(to)..caret.max(to)),
            Span::Inclusive => {
                let last = caret.max(to);
                let end = if last < text.len() {
                    after(text, last)
                } else {
                    last
                };
                self.apply(text, operator, caret.min(to)..end)
            }
        })
    }

    /// Where a motion goes. The outer `None` asks for more keys, the inner one says the
    /// keys are no motion or it cannot be made.
    pub(super) fn apply(&mut self, text: &str, operator: char, range: Range<usize>) -> Step {
        if matches!(operator, '>' | '<' | '=') {
            let last = before(text, range.end).max(range.start);
            let first = line_start(text, range.start);
            let count = text[first..line_start(text, last)].matches('\n').count() + 1;
            return self.apply_lines(text, operator, first, count);
        }
        if matches!(operator, 'u' | 'U' | '~') {
            return self.recase(text, operator, range);
        }
        if range.is_empty() && operator != 'c' {
            return Step::Nothing;
        }
        if !range.is_empty() {
            self.store(text[range.clone()].to_owned(), false);
        }
        let at = range.start;
        match operator {
            'y' => Step::Change {
                edits: Vec::new(),
                caret: normal_caret(text, at),
                group: None,
            },
            'd' => {
                let result = replaced(text, &range, "");
                change(range, String::new(), normal_caret(&result, at))
            }
            _ => {
                let edits = if range.is_empty() {
                    Vec::new()
                } else {
                    vec![(range, String::new())]
                };
                self.enter_insert(edits, at)
            }
        }
    }

    /// An operator on `count` lines from the one with `caret`.
    pub(super) fn apply_lines(
        &mut self,
        text: &str,
        operator: char,
        caret: usize,
        count: usize,
    ) -> Step {
        let first = line_start(text, caret);
        let mut last = first;
        for _ in 1..count {
            let Some(next) = next_line(text, last) else {
                break;
            };
            last = next;
        }
        let end = line_end(text, last);
        let line = newline(text);
        match operator {
            '>' | '<' => return self.shift(text, first, count, operator == '>', 1),
            'u' | 'U' | '~' => return self.recase(text, operator, first..end),
            // The lines are selected first, then the editor's formatter is asked.
            '=' => {
                self.mode = Mode::VisualLine;
                self.anchor = first;
                self.cursor = last;
                self.follow = Some(FORMAT.into());
                return moved(first);
            }
            _ => {}
        }
        if text.is_empty() && operator != 'c' {
            return Step::Nothing;
        }
        self.store(format!("{}{line}", &text[first..end]), true);
        match operator {
            'y' => Step::Change {
                edits: Vec::new(),
                caret: normal_caret(text, caret),
                group: None,
            },
            'd' => {
                let range = if text[end..].starts_with(line) {
                    first..end + line.len()
                } else {
                    // The last line goes with the break before it.
                    first.saturating_sub(line.len())..end
                };
                let result = replaced(text, &range, "");
                let at = normal_caret(&result, range.start.min(result.len()));
                let at = if range.start < first {
                    line_start(&result, at)
                } else {
                    at
                };
                change(range, String::new(), first_non_blank(&result, at))
            }
            _ => {
                let from = first_non_blank(text, first);
                let edits = if from == end {
                    Vec::new()
                } else {
                    vec![(from..end, String::new())]
                };
                self.enter_insert(edits, from)
            }
        }
    }
}
