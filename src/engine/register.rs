//! What `d`, `c`, `y` take and `p` puts back. `"a` to `"z` name a register, `"+` and `"*`
//! are the system clipboard and `"_` keeps nothing.

use super::*;

#[derive(Clone, Default)]
pub(super) struct Register {
    pub(super) text: String,
    /// Whole lines, each with its line break.
    pub(super) lines: bool,
    /// The lines of a visual block.
    pub(super) block: bool,
}

/// A `p` waiting for the clipboard's text.
#[derive(Clone, Copy)]
pub(super) struct Paste {
    before: bool,
    times: usize,
}

fn clipboard(name: Option<char>) -> bool {
    matches!(name, Some('+' | '*'))
}

impl Vim {
    /// Reads a leading `"x` into the register the command uses.
    pub(super) fn named(
        &mut self,
        key: &mut char,
        keys: &mut impl Iterator<Item = char>,
    ) -> Option<()> {
        self.chosen = None;
        if *key == '"' {
            self.chosen = Some(keys.next()?);
            *key = keys.next()?;
        } else if self.options.clipboard {
            self.chosen = Some('+');
        }
        Some(())
    }

    pub(super) fn store_block(&mut self, text: String) {
        self.keep(Register {
            text,
            lines: false,
            block: true,
        });
    }

    pub(super) fn store(&mut self, text: String, lines: bool) {
        self.keep(Register {
            text,
            lines,
            block: false,
        });
    }

    fn keep(&mut self, register: Register) {
        match self.chosen {
            Some('_') => return,
            Some(_) if clipboard(self.chosen) => {
                self.copy = Some(register.text.replace("\r\n", "\n"));
            }
            Some(name) => {
                self.registers.insert(name, register.clone());
            }
            None => {}
        }
        self.unnamed = register;
    }

    /// `p` and `P`: over the visual selection, or beside the caret.
    pub(super) fn put(&mut self, text: &str, caret: usize, before: bool, times: usize) -> Step {
        if clipboard(self.chosen) {
            self.paste_wanted = Some(Paste { before, times });
            return Step::ReadClipboard;
        }
        let register = match self.chosen {
            Some('_') => return Step::Nothing,
            Some(name) => self.registers.get(&name).cloned().unwrap_or_default(),
            None => self.unnamed.clone(),
        };
        self.put_register(text, caret, register, before, times)
    }

    /// The clipboard's text, asked for by [`Step::ReadClipboard`].
    pub fn pasted(&mut self, text: &str, caret: usize, clipboard: &str) -> Step {
        let Some(paste) = self.paste_wanted.take() else {
            return Step::Nothing;
        };
        self.chosen = None;
        let register = Register {
            lines: clipboard.ends_with('\n'),
            text: clipboard.replace('\n', newline(text)),
            block: false,
        };
        self.put_register(
            text,
            floor(text, caret),
            register,
            paste.before,
            paste.times,
        )
    }

    fn put_register(
        &mut self,
        text: &str,
        caret: usize,
        register: Register,
        before: bool,
        times: usize,
    ) -> Step {
        if register.text.is_empty() {
            return Step::Nothing;
        }
        if self.visual() {
            return self.put_over(text, register, times);
        }
        self.paste(text, caret, register, before, times)
    }
}
