//! Visual block: the characters between two columns of some lines.

use super::*;

/// The column of `at` in its line, in characters.
fn column(text: &str, at: usize) -> usize {
    text[line_start(text, at)..at].chars().count()
}

/// The offset of `column` in the line at `line`, or the line's end if it is shorter.
fn place(text: &str, line: usize, column: usize) -> usize {
    text[line..line_end(text, line)]
        .char_indices()
        .nth(column)
        .map_or_else(|| line_end(text, line), |(found, _)| line + found)
}

impl Vim {
    /// The part of each line the block takes, top to bottom. A line that ends before the
    /// block has none.
    pub fn block(&self, text: &str) -> Vec<Range<usize>> {
        if self.mode != Mode::VisualBlock {
            return Vec::new();
        }
        let (anchor, cursor) = (floor(text, self.anchor), floor(text, self.cursor));
        let (a, c) = (column(text, anchor), column(text, cursor));
        let to_end = self.column == Some(usize::MAX);
        let (left, right) = (a.min(c), a.max(c));
        let last = line_start(text, anchor.max(cursor));
        let mut line = line_start(text, anchor.min(cursor));
        let mut ranges = Vec::new();
        loop {
            let from = place(text, line, left);
            let to = if to_end {
                line_end(text, line)
            } else {
                place(text, line, right + 1)
            };
            if column(text, from) == left {
                ranges.push(from..to);
            }
            if line >= last {
                return ranges;
            }
            let Some(next) = next_line(text, line) else {
                return ranges;
            };
            line = next;
        }
    }

    /// Gives the anchor the caret's column and the caret the anchor's.
    pub(super) fn swap_block_columns(&mut self, text: &str) {
        let (anchor, cursor) = (floor(text, self.anchor), floor(text, self.cursor));
        let (a, c) = (column(text, anchor), column(text, cursor));
        self.anchor = place(text, line_start(text, anchor), c);
        self.cursor = place(text, line_start(text, cursor), a);
        self.column = None;
    }

    pub(super) fn block_command(
        &mut self,
        text: &str,
        key: char,
        keys: &mut impl Iterator<Item = char>,
    ) -> Option<Parsed> {
        // `D` and `C` take from the block's left edge to the ends of its lines.
        let key = match key {
            'X' => 'd',
            'D' | 'C' => {
                self.column = Some(usize::MAX);
                key.to_ascii_lowercase()
            }
            other => other,
        };
        if !matches!(
            key,
            'd' | 'x' | 'y' | 'c' | 's' | 'I' | 'A' | 'r' | '~' | 'u' | 'U' | '>' | '<'
        ) {
            return None;
        }
        let ranges = self.block(text);
        let Some(top) = ranges.first().map(|r| r.start) else {
            self.mode = Mode::Normal;
            return Some(Some(Step::Nothing));
        };
        let with = if key == 'r' {
            match keys.next() {
                Some(with) => Some(with),
                None => return Some(None),
            }
        } else {
            None
        };
        let to_end = self.column == Some(usize::MAX);
        self.column = None;
        self.mode = Mode::Normal;
        let taken: Vec<&str> = ranges.iter().map(|r| &text[r.clone()]).collect();
        if matches!(key, 'd' | 'x' | 'y' | 'c' | 's') {
            self.store_block(taken.join(newline(text)));
        }
        Some(Some(match key {
            'y' => moved(normal_caret(text, top)),
            'd' | 'x' | 'c' | 's' => {
                let mut taken_before = 0;
                let carets: Vec<usize> = ranges
                    .iter()
                    .map(|r| {
                        let at = r.start - taken_before;
                        taken_before += r.len();
                        at
                    })
                    .collect();
                let edits: Vec<_> = ranges
                    .iter()
                    .filter(|r| !r.is_empty())
                    .map(|r| (r.clone(), String::new()))
                    .collect();
                if matches!(key, 'c' | 's') {
                    self.carets = Some(carets);
                    self.enter_insert(edits, top)
                } else {
                    let mut result = text.to_owned();
                    for (range, _) in edits.iter().rev() {
                        result.replace_range(range.clone(), "");
                    }
                    Step::Change {
                        caret: normal_caret(&result, top),
                        edits,
                        group: None,
                    }
                }
            }
            'I' | 'A' => {
                let carets: Vec<usize> = ranges
                    .iter()
                    .map(|r| if key == 'I' { r.start } else { r.end })
                    .collect();
                let first = carets[0];
                let _ = to_end;
                self.carets = Some(carets);
                self.enter_insert(Vec::new(), first)
            }
            '>' | '<' => {
                let bottom = ranges.last().map_or(top, |r| r.start);
                let count = text[line_start(text, top)..line_start(text, bottom)]
                    .matches('\n')
                    .count();
                self.shift(text, top, count + 1, key == '>', 1)
            }
            _ => {
                let edits: Vec<_> = ranges
                    .iter()
                    .filter(|r| !r.is_empty())
                    .map(|r| {
                        let new: String = text[r.clone()]
                            .chars()
                            .map(|c| match (with, key) {
                                (Some(with), _) => with.to_string(),
                                (None, 'u') => c.to_lowercase().collect(),
                                (None, 'U') => c.to_uppercase().collect(),
                                (None, _) => command::swap_case(c),
                            })
                            .collect::<Vec<String>>()
                            .concat();
                        (r.clone(), new)
                    })
                    .collect();
                Step::Change {
                    edits,
                    caret: top,
                    group: None,
                }
            }
        }))
    }

    /// `p` of a block: its lines go into the lines from the caret's, at the caret's column.
    pub(super) fn paste_block(
        &mut self,
        text: &str,
        caret: usize,
        block: &str,
        before_it: bool,
    ) -> Step {
        let at = if before_it || line_end(text, caret) == caret {
            caret
        } else {
            after(text, caret)
        };
        let wanted = column(text, at);
        let line = newline(text);
        let mut start = line_start(text, caret);
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        let mut rest = String::new();
        let mut more = true;
        for piece in block.split(line) {
            if !more {
                // The text ends before the block does: it grows.
                rest = format!("{rest}{line}{}{piece}", " ".repeat(wanted));
                continue;
            }
            let into = place(text, start, wanted);
            let short = wanted - column(text, into);
            edits.push((into..into, format!("{}{piece}", " ".repeat(short))));
            match next_line(text, start) {
                Some(next) => start = next,
                None => more = false,
            }
        }
        if !rest.is_empty() {
            let end = line_end(text, start);
            match edits.iter_mut().find(|(range, _)| range.start == end) {
                Some((_, new)) => new.push_str(&rest),
                None => edits.push((end..end, rest)),
            }
        }
        Step::Change {
            edits,
            caret: at,
            group: None,
        }
    }
}
