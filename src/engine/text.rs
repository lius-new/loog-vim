//! Characters, lines and words of the text.

pub(super) fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

pub(super) fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

pub(super) fn before(text: &str, at: usize) -> usize {
    text[..at]
        .chars()
        .next_back()
        .map_or(0, |c| at - c.len_utf8())
}

pub(super) fn after(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

pub(super) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |found| found + 1)
}

/// The end of the line's text, before its break.
pub(super) fn line_end(text: &str, at: usize) -> usize {
    match text[at..].find('\n') {
        Some(found) => {
            let end = at + found;
            if text[..end].ends_with('\r') {
                end - 1
            } else {
                end
            }
        }
        None => text.len(),
    }
}

/// The start of the next line. A break at the very end opens no line.
pub(super) fn next_line(text: &str, at: usize) -> Option<usize> {
    let next = at + text[at..].find('\n')? + 1;
    (next < text.len()).then_some(next)
}

pub(super) fn previous_line(text: &str, at: usize) -> Option<usize> {
    let start = line_start(text, at);
    (start > 0).then(|| line_start(text, start - 1))
}

pub(super) fn last_of_line(text: &str, at: usize) -> usize {
    let (start, end) = (line_start(text, at), line_end(text, at));
    if end > start {
        before(text, end)
    } else {
        start
    }
}

/// Where the caret may rest: on a character of a line, or on an empty line.
pub fn normal_caret(text: &str, at: usize) -> usize {
    let mut at = floor(text, at);
    if at == text.len() && text.ends_with('\n') {
        at -= 1;
    }
    if at >= line_end(text, at) {
        last_of_line(text, at)
    } else {
        at
    }
}

pub(super) fn first_non_blank(text: &str, at: usize) -> usize {
    let start = line_start(text, at);
    let line = &text[start..line_end(text, at)];
    start + line.len() - line.trim_start_matches([' ', '\t']).len()
}

pub(super) fn at_column(text: &str, line: usize, column: usize) -> usize {
    text[line..line_end(text, line)]
        .char_indices()
        .nth(column)
        .map_or_else(|| last_of_line(text, line), |(found, _)| line + found)
}

/// 0 for blank, 1 for a word character, 2 for anything else; `big` words are anything
/// but blank.
pub(super) fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

pub(super) fn class_at(text: &str, at: usize, big: bool) -> u8 {
    text[at..].chars().next().map_or(0, |c| class(c, big))
}

pub(super) fn blank_at(text: &str, at: usize) -> bool {
    class_at(text, at, false) == 0
}

pub(super) fn empty_line(text: &str, at: usize) -> bool {
    at < text.len() && line_start(text, at) == at && line_end(text, at) == at
}

/// The last character of the run of one class that `at` is in.
pub(super) fn run_end(text: &str, at: usize, big: bool) -> usize {
    let kind = class_at(text, at, big);
    let mut at = at;
    while after(text, at) < text.len() && class_at(text, after(text, at), big) == kind {
        at = after(text, at);
    }
    at
}

pub(super) fn word_forward(text: &str, at: usize, big: bool) -> usize {
    let kind = class_at(text, at, big);
    let mut at = at;
    while kind != 0 && at < text.len() && class_at(text, at, big) == kind {
        at = after(text, at);
    }
    while at < text.len() && blank_at(text, at) {
        at = after(text, at);
        if empty_line(text, at) {
            break;
        }
    }
    at
}

pub(super) fn word_end(text: &str, at: usize, big: bool) -> usize {
    let mut at = after(text, at);
    while at < text.len() && blank_at(text, at) {
        at = after(text, at);
    }
    if at >= text.len() {
        return before(text, text.len());
    }
    run_end(text, at, big)
}

pub(super) fn word_back(text: &str, at: usize, big: bool) -> usize {
    let mut at = before(text, at);
    while at > 0 && blank_at(text, at) && !empty_line(text, at) {
        at = before(text, at);
    }
    let kind = class_at(text, at, big);
    while kind != 0 && at > 0 && class_at(text, before(text, at), big) == kind {
        at = before(text, at);
    }
    at
}
