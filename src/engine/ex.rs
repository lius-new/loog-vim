//! The commands of `:`.

use super::*;

/// What a command asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Window {
    /// Open a file at a line and a byte column of it, both from 0.
    Open {
        path: String,
        line: usize,
        column: usize,
    },
    Save,
    SaveAll,
    Close,
    SaveAndClose,
    Discard,
}

/// Reads a line number at the start of `command`: digits, `.` or `$`.
fn address(command: &mut &str, here: usize, last: usize) -> Option<usize> {
    if let Some(rest) = command.strip_prefix('.') {
        *command = rest;
        return Some(here);
    }
    if let Some(rest) = command.strip_prefix('$') {
        *command = rest;
        return Some(last);
    }
    let digits = command.len()
        - command
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .len();
    let number = command[..digits].parse::<usize>().ok()?;
    *command = &command[digits..];
    Some(number.saturating_sub(1).min(last))
}

/// The parts of `s/pattern/replacement/flags` after the `s`, split at its delimiter.
fn parts(rest: &str) -> Option<[String; 3]> {
    let delimiter = rest.chars().next().filter(|c| c.is_ascii_punctuation())?;
    let mut parts: [String; 3] = Default::default();
    let mut index = 0;
    let mut characters = rest[delimiter.len_utf8()..].chars();
    while let Some(c) = characters.next() {
        if c == delimiter && index < 2 {
            index += 1;
        } else if c == '\\' {
            let next = characters.next();
            if next != Some(delimiter) {
                parts[index].push('\\');
            }
            parts[index].extend(next);
        } else {
            parts[index].push(c);
        }
    }
    Some(parts)
}

/// Vim's replacement text (`&`, `\1`, `\r`) as the `regex` crate writes it.
fn replacement(text: &str, newline: &str) -> String {
    let mut out = String::new();
    let mut characters = text.chars();
    while let Some(c) = characters.next() {
        match c {
            '&' => out.push_str("${0}"),
            '$' => out.push_str("$$"),
            '\\' => match characters.next() {
                Some(group @ '0'..='9') => out.push_str(&format!("${{{group}}}")),
                Some('r' | 'n') => out.push_str(newline),
                Some('t') => out.push('\t'),
                Some('$') => out.push_str("$$"),
                other => out.extend(other),
            },
            _ => out.push(c),
        }
    }
    out
}

impl Vim {
    pub(super) fn execute(&mut self, text: &str, caret: usize, line: &str) -> Step {
        let mut command = line.trim();
        let starts: Vec<usize> =
            std::iter::successors(Some(0), |&at| next_line(text, at)).collect();
        let number = |at: usize| starts.partition_point(|&start| start <= at) - 1;
        let (here, last) = (number(caret), starts.len() - 1);
        let range = if let Some(rest) = command.strip_prefix('%') {
            command = rest;
            Some((0, last))
        } else if let Some(rest) = command.strip_prefix("'<,'>") {
            command = rest;
            self.selected_lines
                .map(|(from, to)| (number(floor(text, from)), number(floor(text, to))))
        } else {
            address(&mut command, here, last).map(|first| {
                let second = command.strip_prefix(',').and_then(|rest| {
                    command = rest;
                    address(&mut command, here, last)
                });
                let second = second.unwrap_or(first);
                (first.min(second), first.max(second))
            })
        };
        let command = command.trim_start();
        if command.is_empty() {
            let Some((_, to)) = range else {
                return Step::Nothing;
            };
            self.push_jump(text, caret);
            self.column = None;
            return moved(first_non_blank(text, starts[to]));
        }
        let name_end = command
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(command.len());
        let (name, rest) = command.split_at(name_end);
        let forced = rest.starts_with('!');
        match name {
            "w" | "write" if rest.trim_start_matches('!').trim().is_empty() => {
                Step::Window(Window::Save)
            }
            "wa" | "wall" => Step::Window(Window::SaveAll),
            "q" | "quit" if forced => Step::Window(Window::Discard),
            "q" | "quit" => Step::Window(Window::Close),
            "wq" | "x" | "xit" | "exit" => Step::Window(Window::SaveAndClose),
            "noh" | "nohlsearch" => {
                self.marked = false;
                Step::Nothing
            }
            "so" | "source" => Step::Source,
            "sp" | "split" => Step::Command("pane.split_down"),
            "vs" | "vsp" | "vsplit" => Step::Command("pane.split_right"),
            "clo" | "close" => Step::Command("pane.close_active_item"),
            "bn" | "bnext" | "tabn" | "tabnext" => Step::Command("pane.activate_next_item"),
            "bp" | "bprevious" | "tabp" | "tabprevious" => Step::Command("pane.activate_prev_item"),
            "e" | "edit" if rest.trim().is_empty() => Step::Command("symbols.toggle"),
            "E" | "Ex" | "Explore" => Step::Command("workspace.open_explorer"),
            "ls" | "buffers" | "b" | "buffer" => Step::Command("workspace.show_open_tabs"),
            "term" | "terminal" => Step::Command("workspace.toggle_terminal"),
            "grep" | "vimgrep" => Step::Command("workspace.open_search"),
            "cope" | "copen" => Step::Command("workspace.toggle_problems"),
            "G" | "Git" => Step::Command("workspace.toggle_source_control"),
            "action" | "act" if !rest.trim().is_empty() => Step::Run(rest.trim().to_owned()),
            "s" | "substitute" => {
                let (from, to) = range.unwrap_or((here, here));
                let span = starts[from]..line_end(text, starts[to]);
                self.substitute(text, span, rest)
            }
            _ => {
                if !self.configure_line(command) {
                    self.message = Some(format!("Not a command here: {command}"));
                }
                Step::Nothing
            }
        }
    }

    fn substitute(&mut self, text: &str, span: Range<usize>, rest: &str) -> Step {
        let Some([pattern, with, flags]) = parts(rest) else {
            self.message = Some("Write it as :s/pattern/replacement/".into());
            return Step::Nothing;
        };
        let pattern = match (pattern.is_empty(), &self.last_search) {
            (true, Some(last)) => last.pattern.clone(),
            _ => pattern,
        };
        let pattern = if flags.contains('i') {
            format!("{pattern}\\c")
        } else {
            pattern
        };
        let Some(regex) = self.regex(&pattern).filter(|_| !pattern.is_empty()) else {
            self.message = Some(format!("Bad pattern: {pattern}"));
            return Step::Nothing;
        };
        let with = replacement(&with, newline(text));
        if flags.contains('c') {
            return self.confirming(text, regex, with, flags.contains('g'), span);
        }
        let each = if flags.contains('g') { 0 } else { 1 };
        let (mut out, mut count, mut last) = (String::new(), 0, 0);
        for line in text[span.clone()].split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            let found = regex.find_iter(body).count();
            if found > 0 {
                count += if each == 0 { found } else { 1 };
                last = out.len();
            }
            out.push_str(&regex.replacen(body, each, with.as_str()));
            out.push_str(&line[body.len()..]);
        }
        // An empty last line has no text of its own for `split_inclusive`.
        if count == 0 {
            self.message = Some(format!("Pattern not found: {pattern}"));
            return Step::Nothing;
        }
        self.message = Some(format!("Replaced {count}"));
        let result = replaced(text, &span, &out);
        let at = first_non_blank(&result, line_start(&result, span.start + last));
        change(span, out, at)
    }
}
