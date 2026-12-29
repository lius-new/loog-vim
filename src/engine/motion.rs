//! Where the motion keys go.

use super::*;

impl Vim {
    pub(super) fn motion(
        &mut self,
        text: &str,
        caret: usize,
        key: char,
        count: Option<usize>,
        keys: &mut impl Iterator<Item = char>,
    ) -> Option<Option<(usize, Span)>> {
        use Span::{Exclusive, Inclusive, Lines};
        let times = count.unwrap_or(1).min(text.len() + 1);
        let start = line_start(text, caret);
        let end = line_end(text, caret);
        let repeat = |step: &dyn Fn(usize) -> usize| (0..times).fold(caret, |at, _| step(at));
        let found = match key {
            'h' => (
                repeat(&|at| if at > start { before(text, at) } else { at }),
                Exclusive,
            ),
            'l' | ' ' => (
                repeat(&|at| if at < end { after(text, at) } else { at }),
                Exclusive,
            ),
            'j' | 'k' => {
                let column = *self
                    .column
                    .get_or_insert_with(|| text[start..caret].chars().count());
                let mut line = start;
                for _ in 0..times {
                    let next = if key == 'j' {
                        next_line(text, line)
                    } else {
                        previous_line(text, line)
                    };
                    let Some(next) = next else { break };
                    line = next;
                }
                if line == start {
                    return Some(None);
                }
                (at_column(text, line, column), Lines)
            }
            '+' | '-' => {
                let mut line = start;
                for _ in 0..times {
                    let next = if key == '+' {
                        next_line(text, line)
                    } else {
                        previous_line(text, line)
                    };
                    line = next.unwrap_or(line);
                }
                (first_non_blank(text, line), Lines)
            }
            '0' => (start, Exclusive),
            '^' => (first_non_blank(text, caret), Exclusive),
            '$' => {
                let mut line = start;
                for _ in 1..times {
                    line = next_line(text, line).unwrap_or(line);
                }
                self.column = Some(usize::MAX);
                if line_end(text, line) == line {
                    (line, Exclusive)
                } else {
                    (last_of_line(text, line), Inclusive)
                }
            }
            'g' | 'G' => {
                if key == 'g' && keys.next()? != 'g' {
                    return Some(None);
                }
                let number = count.unwrap_or(if key == 'g' { 1 } else { usize::MAX });
                let mut line = 0;
                for _ in 1..number {
                    let Some(next) = next_line(text, line) else {
                        break;
                    };
                    line = next;
                }
                (first_non_blank(text, line), Lines)
            }
            'w' | 'W' => (repeat(&|at| word_forward(text, at, key == 'W')), Exclusive),
            'b' | 'B' => (repeat(&|at| word_back(text, at, key == 'B')), Exclusive),
            'e' | 'E' => (repeat(&|at| word_end(text, at, key == 'E')), Inclusive),
            'f' | 'F' | 't' | 'T' => {
                let wanted = keys.next()?;
                self.find = Some((key, wanted));
                return Some(find(text, caret, key, wanted, times, false));
            }
            ';' | ',' => {
                let Some((kind, wanted)) = self.find else {
                    return Some(None);
                };
                let kind = match (key, kind) {
                    (';', kind) => kind,
                    (_, kind) if kind.is_lowercase() => kind.to_ascii_uppercase(),
                    (_, kind) => kind.to_ascii_lowercase(),
                };
                return Some(find(text, caret, kind, wanted, times, true));
            }
            '%' => {
                let line = &text[caret..end];
                let Some(at) = line.find(['(', ')', '[', ']', '{', '}']) else {
                    return Some(None);
                };
                return Some(matching(text, caret + at).map(|to| (to, Inclusive)));
            }
            '{' | '}' => {
                let empty = |line: usize| line_end(text, line) == line;
                let mut line = start;
                for _ in 0..times {
                    let step = |line| {
                        if key == '}' {
                            next_line(text, line)
                        } else {
                            previous_line(text, line)
                        }
                    };
                    let mut left = !empty(line);
                    loop {
                        let Some(next) = step(line) else {
                            let to = if key == '}' { text.len() } else { 0 };
                            return Some(Some((to, Exclusive)));
                        };
                        line = next;
                        if !empty(line) {
                            left = true;
                        } else if left {
                            break;
                        }
                    }
                }
                (line, Exclusive)
            }
            'n' | 'N' => {
                let to = self.next_match(text, caret, key == 'N', times);
                return Some(to.map(|to| (to, Exclusive)));
            }
            '\'' | '`' => {
                let name = keys.next()?;
                let exact = key == '`';
                let span = if exact { Span::Exclusive } else { Span::Lines };
                return Some(self.mark_here(text, name, exact).map(|at| (at, span)));
            }
            _ => return Some(None),
        };
        Some(Some(found))
    }
}

pub(super) fn find(
    text: &str,
    caret: usize,
    kind: char,
    wanted: char,
    times: usize,
    again: bool,
) -> Option<(usize, Span)> {
    let forward = kind.is_lowercase();
    let till = kind.eq_ignore_ascii_case(&'t');
    let mut at = caret;
    // Repeating `t` next to its character goes on to the one after.
    if again && till {
        if forward && at < line_end(text, at) {
            at = after(text, at);
        } else if !forward && at > line_start(text, at) {
            at = before(text, at);
        }
    }
    for _ in 0..times {
        at = if forward {
            let from = after(text, at);
            let end = line_end(text, caret);
            if from > end {
                return None;
            }
            from + text[from..end].find(wanted)?
        } else {
            text[line_start(text, caret)..at].rfind(wanted)? + line_start(text, caret)
        };
    }
    if till {
        at = if forward {
            before(text, at)
        } else {
            after(text, at)
        };
    }
    let span = if forward {
        Span::Inclusive
    } else {
        Span::Exclusive
    };
    Some((at, span))
}
