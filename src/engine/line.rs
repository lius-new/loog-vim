//! The line typed after `:`, `/` or `?`.

use super::*;

/// Lines remembered for each kind.
const HISTORY: usize = 50;

/// `:` lines and searches are remembered apart.
fn kind(opened: char) -> usize {
    usize::from(opened != ':')
}

impl Vim {
    /// What the status bar shows: the line being typed, a question, what the last command
    /// said, or the register being recorded.
    pub fn status(&self) -> Option<String> {
        match &self.line {
            Some((opened, typed)) => Some(format!("{opened}{typed}")),
            None => self
                .question()
                .or_else(|| self.message.clone())
                .or_else(|| self.recording().map(|name| format!("recording @{name}"))),
        }
    }

    /// Puts `message` in the status bar until the next key.
    pub fn say(&mut self, message: &str) {
        self.message = Some(message.to_owned());
    }

    pub(super) fn open_line(&mut self, opened: char, typed: &str) {
        self.line = Some((opened, typed.to_owned()));
        self.history_at = self.history[kind(opened)].len();
    }

    pub(super) fn line_key(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let Some((opened, mut typed)) = self.line.take() else {
            return Step::Nothing;
        };
        match key {
            "escape" | "ctrl+[" => {
                self.line_operator = None;
                return Step::Nothing;
            }
            "backspace" => {
                if typed.pop().is_none() {
                    self.line_operator = None;
                    return Step::Nothing;
                }
            }
            "up" | "ctrl+p" | "down" | "ctrl+n" => {
                let lines = &self.history[kind(opened)];
                self.history_at = if matches!(key, "up" | "ctrl+p") {
                    self.history_at.saturating_sub(1)
                } else {
                    (self.history_at + 1).min(lines.len())
                };
                typed = lines.get(self.history_at).cloned().unwrap_or_default();
            }
            "enter" => {
                let lines = &mut self.history[kind(opened)];
                if !typed.is_empty() {
                    lines.retain(|line| *line != typed);
                    lines.push(typed.clone());
                    if lines.len() > HISTORY {
                        lines.remove(0);
                    }
                }
                return if opened == ':' {
                    self.execute(text, caret, &typed)
                } else {
                    self.search(text, caret, &typed, opened == '/')
                };
            }
            _ if key.chars().count() == 1 => typed.push_str(key),
            _ => {}
        }
        self.line = Some((opened, typed));
        Step::Nothing
    }
}
