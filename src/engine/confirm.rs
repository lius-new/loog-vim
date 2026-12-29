//! `:s` with the `c` flag: each match is shown and asked about.

use super::*;
use regex::Regex;

#[derive(Clone)]
pub(super) struct Confirm {
    regex: Regex,
    with: String,
    every: bool,
    /// The match shown.
    at: Range<usize>,
    /// Where the lines asked for end.
    end: usize,
    count: usize,
}

impl Vim {
    pub(super) fn confirming(
        &mut self,
        text: &str,
        regex: Regex,
        with: String,
        every: bool,
        span: Range<usize>,
    ) -> Step {
        let found = regex
            .find_at(text, span.start)
            .filter(|found| found.start() <= span.end);
        let Some(found) = found else {
            self.message = Some("Pattern not found".into());
            return Step::Nothing;
        };
        let confirm = Confirm {
            at: found.range(),
            regex,
            with,
            every,
            end: span.end,
            count: 0,
        };
        let caret = confirm.at.start;
        self.confirm = Some(confirm);
        moved(normal_caret(text, caret))
    }

    /// What the status bar asks.
    pub(super) fn question(&self) -> Option<String> {
        let confirm = self.confirm.as_ref()?;
        Some(format!(
            "Replace with {}? (y/n/a/q/l)",
            confirm.with.replace("${0}", "&")
        ))
    }

    pub(super) fn answer(&mut self, text: &str, key: &str) -> Step {
        let Some(mut confirm) = self.confirm.take() else {
            return Step::Nothing;
        };
        let at = floor(text, confirm.at.start)..floor(text, confirm.at.end);
        let new = |from: usize| {
            let captures = confirm.regex.captures_at(text, from)?;
            let found = captures.get(0)?.range();
            let mut new = String::new();
            captures.expand(&confirm.with, &mut new);
            Some((found, new))
        };
        match key {
            "y" | "l" | "a" => {
                let mut edits = Vec::new();
                let mut next = Some(at.start);
                while let Some(from) = next {
                    let Some((found, new)) = new(from).filter(|(f, _)| f.start <= confirm.end)
                    else {
                        break;
                    };
                    next = if key == "a" {
                        after_match(text, &found, confirm.every)
                    } else {
                        None
                    };
                    edits.push((found, new));
                }
                confirm.count += edits.len();
                let Some((last, written)) = edits.last().map(|(r, n)| (r.clone(), n.len())) else {
                    return self.confirmed(confirm.count, moved(normal_caret(text, at.start)));
                };
                let grew: isize = edits
                    .iter()
                    .map(|(r, n)| n.len() as isize - r.len() as isize)
                    .sum();
                let mut result = text.to_owned();
                for (range, new) in edits.iter().rev() {
                    result.replace_range(range.clone(), new);
                }
                let after_last = (last.start as isize + grew
                    - (written as isize - last.len() as isize))
                    as usize
                    + written;
                confirm.end = (confirm.end as isize + grew).max(0) as usize;
                let following = if key == "y" {
                    let from = if confirm.every {
                        Some(if last.is_empty() {
                            super::text::after(&result, after_last)
                        } else {
                            after_last
                        })
                    } else {
                        super::text::next_line(&result, after_last.min(result.len()))
                    };
                    from.filter(|&from| from <= result.len())
                        .and_then(|from| confirm.regex.find_at(&result, from))
                        .map(|found| found.range())
                        .filter(|found| found.start <= confirm.end)
                } else {
                    None
                };
                let caret = following
                    .as_ref()
                    .map_or(after_last.saturating_sub(written), |f| f.start);
                let step = Step::Change {
                    caret: normal_caret(&result, caret),
                    edits,
                    group: None,
                };
                match following {
                    Some(found) => {
                        confirm.at = found;
                        self.confirm = Some(confirm);
                        step
                    }
                    None => self.confirmed(confirm.count, step),
                }
            }
            "n" => {
                let following = after_match(text, &at, confirm.every)
                    .and_then(|from| confirm.regex.find_at(text, from))
                    .map(|found| found.range())
                    .filter(|found| found.start <= confirm.end);
                match following {
                    Some(found) => {
                        let step = moved(normal_caret(text, found.start));
                        confirm.at = found;
                        self.confirm = Some(confirm);
                        step
                    }
                    None => self.confirmed(confirm.count, Step::Nothing),
                }
            }
            "q" | "escape" | "ctrl+[" => self.confirmed(confirm.count, Step::Nothing),
            _ => {
                self.confirm = Some(confirm);
                Step::Nothing
            }
        }
    }

    fn confirmed(&mut self, count: usize, step: Step) -> Step {
        self.message = Some(format!("Replaced {count}"));
        step
    }
}

/// Where to look for the match after `found`: further along its line when every match is
/// wanted, else on the next line.
fn after_match(text: &str, found: &Range<usize>, every: bool) -> Option<usize> {
    if !every {
        return super::text::next_line(text, found.start);
    }
    let from = if found.is_empty() {
        super::text::after(text, found.end)
    } else {
        found.end
    };
    (from > found.start).then_some(from)
}
