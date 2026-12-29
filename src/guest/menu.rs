//! The status item: the mode, and the menu a press on it opens. It is Loog's dropdown
//! component, which is given its rows as JSON and says which one was chosen by its words.

use super::loog::extension::host;
use super::loog::extension::types::StorageScope;
use super::loog::ui::components::{self, Component};
use super::session::{State, forced, set_line};
use super::{ENABLED, OPTIONS, VIMRC};
use std::fmt::Write as _;

const IGNORECASE: &str = "Ignore case";
const SMARTCASE: &str = "Smart case";
const HLSEARCH: &str = "Highlight matches";
const CLIPBOARD: &str = "System clipboard";
const CLEAR: &str = "Clear highlight";
const SOURCE: &str = "Use as vimrc";
const FORGET: &str = "Forget vimrc";
const OFF: &str = "Turn Vim off";

/// `text` as a JSON string.
fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl State {
    /// The options as they stand: `(row, set name, on)`.
    fn options(&self) -> [(&'static str, &'static str, bool); 4] {
        let [ignorecase, smartcase, hlsearch, clipboard] = self.vim.options();
        [
            (IGNORECASE, "ignorecase", ignorecase),
            (SMARTCASE, "smartcase", smartcase),
            (HLSEARCH, "hlsearch", hlsearch),
            (CLIPBOARD, "clipboard", clipboard),
        ]
    }

    /// Makes `node` the status item that reads `text`.
    pub(super) fn draw_item(&self, node: u64, text: &str) {
        let item = |text: &str, keys: &str| {
            format!(
                r#"{{"kind":"item","text":{},"keys":{}}}"#,
                quoted(text),
                quoted(keys)
            )
        };
        let mut rows: Vec<String> = self
            .options()
            .iter()
            .map(|(row, name, on)| match forced(name) {
                // What Loog's settings decide is not changed from here.
                Some(on) => format!(
                    r#"{{"kind":"disabled","text":{}}}"#,
                    quoted(&format!(
                        "{row}: {} in Settings",
                        if on { "on" } else { "off" }
                    ))
                ),
                None => format!(r#"{{"kind":"item","text":{},"checked":{on}}}"#, quoted(row)),
            })
            .collect();
        rows.push(r#"{"kind":"separator"}"#.into());
        rows.push(item(CLEAR, ":noh"));
        rows.push(item(SOURCE, ":source"));
        rows.push(if self.vimrc.is_empty() {
            format!(r#"{{"kind":"disabled","text":{}}}"#, quoted(FORGET))
        } else {
            item(FORGET, "")
        });
        rows.push(r#"{"kind":"separator"}"#.into());
        rows.push(item(OFF, ""));
        let props = format!(
            r#"{{"text":{},"quiet":true,"items":[{}]}}"#,
            quoted(text),
            rows.join(",")
        );
        let component = Component {
            name: "dropdown".into(),
            props,
        };
        if let Err(error) = components::set(node, Some(&component)) {
            host::log(2, &format!("cannot show the status item: {error}"));
        }
    }

    /// Does what the chosen row says. `value` is its words as a JSON string.
    pub(super) fn chosen(&mut self, value: &str) {
        let row = value.trim_matches('"');
        if let Some((_, name, on)) = self.options().into_iter().find(|(r, ..)| *r == row) {
            self.set_option(name, !on);
        } else {
            match row {
                CLEAR => self.vim.clear_marks(),
                SOURCE => self.source_focused(),
                FORGET => {
                    self.vimrc.clear();
                    self.remember(VIMRC, "");
                    self.set_on(self.on);
                }
                OFF => {
                    self.remember(ENABLED, "false");
                    self.set_on(false);
                }
                _ => return,
            }
        }
        self.publish();
    }

    /// Sets an option from the menu; it is kept above what the vimrc says.
    fn set_option(&mut self, name: &str, on: bool) {
        let line = set_line(name, on);
        let mut lines: Vec<&str> = self
            .chosen_options
            .lines()
            .filter(|kept| {
                let option = kept.trim_start_matches("set ").trim_start_matches("no");
                !option.starts_with(name)
            })
            .collect();
        lines.push(&line);
        self.chosen_options = lines.join("\n");
        self.vim.configure(&line);
        let kept = self.chosen_options.clone();
        self.remember(OPTIONS, &kept);
    }

    pub(super) fn remember(&self, key: &str, value: &str) {
        if let Err(error) = host::storage_set(StorageScope::User, key, value) {
            host::log(1, &format!("cannot remember {key}: {}", error.message));
        }
    }
}
