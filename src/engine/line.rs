//! The line typed after `:`, `/` or `?`.

use super::*;

impl Vim {
    /// What the status bar shows: the line being typed, or what the last one said.
    pub fn status(&self) -> Option<String> {
        match &self.line {
            Some((opened, typed)) => Some(format!("{opened}{typed}")),
            None => self.message.clone(),
        }
    }

    /// Puts `message` in the status bar until the next key.
    pub fn say(&mut self, message: &str) {
        self.message = Some(message.to_owned());
    }

    pub(super) fn open_line(&mut self, opened: char, typed: &str) {
        self.line = Some((opened, typed.to_owned()));
    }

    pub(super) fn line_key(&mut self, text: &str, caret: usize, key: &str) -> Step {
        let Some((opened, mut typed)) = self.line.take() else {
            return Step::Nothing;
        };
        match key {
            "escape" | "ctrl+[" => return Step::Nothing,
            "backspace" => {
                if typed.pop().is_none() {
                    return Step::Nothing;
                }
            }
            "enter" if opened == ':' => return self.execute(text, caret, &typed),
            "enter" => return self.search(text, caret, &typed, opened == '/'),
            _ if key.chars().count() == 1 => typed.push_str(key),
            _ => {}
        }
        self.line = Some((opened, typed));
        Step::Nothing
    }
}
