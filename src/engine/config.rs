//! `set`, the `map` commands and `let mapleader`, typed after `:` or sourced from a vimrc.

use super::*;

#[derive(Clone)]
pub(super) struct Options {
    pub(super) ignorecase: bool,
    pub(super) smartcase: bool,
    pub(super) hlsearch: bool,
    /// `clipboard=unnamed` or `unnamedplus`: `y` and `p` use the system clipboard.
    pub(super) clipboard: bool,
    pub(super) shiftwidth: Option<usize>,
    pub(super) expandtab: Option<bool>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ignorecase: false,
            smartcase: false,
            hlsearch: true,
            clipboard: false,
            shiftwidth: None,
            expandtab: None,
        }
    }
}

#[derive(Clone)]
pub(super) struct Mapping {
    visual: bool,
    from: Vec<String>,
    to: Vec<String>,
}

/// What a key is to the mappings.
#[derive(Debug, PartialEq, Eq)]
pub enum Mapped {
    /// Not part of one: press it.
    Pass,
    /// The start of one: more keys decide.
    Wait,
    /// Press these instead, without mapping them again.
    Keys(Vec<String>),
}

/// The keys written in a mapping: characters, and names such as `<CR>` or `<leader>`.
fn keys(written: &str, leader: &str) -> Option<Vec<String>> {
    // The leader is a backslash until a vimrc says otherwise.
    let leader = if leader.is_empty() { "\\" } else { leader };
    let mut keys = Vec::new();
    let mut rest = written;
    while let Some(first) = rest.chars().next() {
        if first == '<' {
            if let Some((name, tail)) = rest[1..].split_once('>') {
                let name = name.to_ascii_lowercase();
                let key = match name.as_str() {
                    "cr" | "enter" | "return" => "enter".to_owned(),
                    "esc" => "escape".to_owned(),
                    "space" => " ".to_owned(),
                    "bs" => "backspace".to_owned(),
                    "tab" => "tab".to_owned(),
                    "lt" => "<".to_owned(),
                    "bar" => "|".to_owned(),
                    "leader" => leader.to_owned(),
                    // `<cmd>…<cr>` is a `:` line.
                    "cmd" => ":".to_owned(),
                    control
                        if control.len() == 3
                            && control.starts_with("c-")
                            && control.ends_with(|c: char| c.is_ascii_lowercase()) =>
                    {
                        format!("ctrl+{}", &control[2..])
                    }
                    "silent" => {
                        rest = tail.trim_start();
                        continue;
                    }
                    _ => return None,
                };
                keys.push(key);
                rest = tail;
                continue;
            }
        }
        keys.push(first.to_string());
        rest = &rest[first.len_utf8()..];
    }
    (!keys.is_empty()).then_some(keys)
}

impl Vim {
    /// `ignorecase`, `smartcase`, `hlsearch` and whether `y` uses the system clipboard.
    pub fn options(&self) -> [bool; 4] {
        let o = &self.options;
        [o.ignorecase, o.smartcase, o.hlsearch, o.clipboard]
    }

    /// Forgets what `set` changed, to configure again from the start.
    pub fn reset_options(&mut self) {
        self.options = Options::default();
    }

    /// Takes the marks of the last search away, as `:noh` does.
    pub fn clear_marks(&mut self) {
        self.marked = false;
    }

    /// Configures from a vimrc and says how that went.
    pub fn source(&mut self, vimrc: &str) {
        let failed = self.configure(vimrc);
        self.message = Some(match failed {
            0 => "Sourced".into(),
            1 => "Sourced; 1 line is not supported".into(),
            many => format!("Sourced; {many} lines are not supported"),
        });
    }

    /// Runs the lines of a vimrc and returns how many it could not.
    pub fn configure(&mut self, vimrc: &str) -> usize {
        vimrc
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('"'))
            .filter(|line| !self.configure_line(line))
            .count()
    }

    /// Returns whether the line is one that configures, and is understood.
    pub(super) fn configure_line(&mut self, line: &str) -> bool {
        let (name, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        match name {
            "set" | "se" => rest.split_whitespace().all(|option| self.set(option)),
            "let" => {
                let Some(value) = rest.strip_prefix("mapleader").map(str::trim_start) else {
                    return false;
                };
                let value = value
                    .trim_start_matches('=')
                    .trim()
                    .trim_matches(['"', '\'']);
                self.leader = match value {
                    "\\<Space>" | "<Space>" => " ".into(),
                    "" => return false,
                    other => other.into(),
                };
                true
            }
            "imap" | "inoremap" => self.map_insert(rest),
            "map" | "noremap" => self.map(rest, &[false, true]),
            "nmap" | "nnoremap" => self.map(rest, &[false]),
            "vmap" | "vnoremap" | "xmap" | "xnoremap" => self.map(rest, &[true]),
            _ => false,
        }
    }

    fn set(&mut self, option: &str) -> bool {
        let options = &mut self.options;
        match option {
            "ignorecase" | "ic" => options.ignorecase = true,
            "noignorecase" | "noic" => options.ignorecase = false,
            "smartcase" | "scs" => options.smartcase = true,
            "nosmartcase" | "noscs" => options.smartcase = false,
            "hlsearch" | "hls" => options.hlsearch = true,
            "nohlsearch" | "nohls" => options.hlsearch = false,
            "clipboard=unnamed" | "clipboard=unnamedplus" => options.clipboard = true,
            "clipboard=" => options.clipboard = false,
            "expandtab" | "et" => options.expandtab = Some(true),
            "noexpandtab" | "noet" => options.expandtab = Some(false),
            _ => {
                let width = option
                    .strip_prefix("shiftwidth=")
                    .or_else(|| option.strip_prefix("sw="))
                    .and_then(|width| width.parse().ok())
                    .filter(|width| (1..=16).contains(width));
                match width {
                    Some(width) => options.shiftwidth = Some(width),
                    None => return false,
                }
            }
        }
        true
    }

    /// Insert mode is typed into the editor, so only typed characters that leave it can be
    /// mapped.
    fn map_insert(&mut self, rest: &str) -> bool {
        let rest = rest.strip_prefix("<silent>").unwrap_or(rest).trim_start();
        let Some((from, to)) = rest.split_once(char::is_whitespace) else {
            return false;
        };
        let (Some(from), Some(to)) = (keys(from, &self.leader), keys(to.trim(), &self.leader))
        else {
            return false;
        };
        if to != ["escape"] {
            return false;
        }
        if from.iter().any(|key| key.chars().count() != 1) {
            return false;
        }
        self.escapes.push(from.concat());
        true
    }

    fn map(&mut self, rest: &str, modes: &[bool]) -> bool {
        let rest = rest.strip_prefix("<silent>").unwrap_or(rest).trim_start();
        let Some((from, to)) = rest.split_once(char::is_whitespace) else {
            return false;
        };
        let (Some(from), Some(to)) = (keys(from, &self.leader), keys(to.trim(), &self.leader))
        else {
            return false;
        };
        for &visual in modes {
            self.mappings
                .retain(|m| m.visual != visual || m.from != from);
            self.mappings.push(Mapping {
                visual,
                from: from.clone(),
                to: to.clone(),
            });
        }
        true
    }

    /// Looks `key` up in the mappings, with the keys held back before it.
    pub fn mapped(&mut self, key: &str) -> Mapped {
        // Mappings start a command; they are not its arguments, nor typed text.
        let typing = matches!(self.mode, Mode::Insert | Mode::Replace);
        if typing || self.line.is_some() || self.confirm.is_some() || !self.pending.is_empty() {
            return Mapped::Pass;
        }
        let visual = self.visual();
        self.held.push(key.to_owned());
        let mut maybe = self
            .mappings
            .iter()
            .filter(|m| m.visual == visual && m.from.starts_with(&self.held));
        if let Some(first) = maybe.next() {
            let exact = std::iter::once(first)
                .chain(maybe)
                .find(|m| m.from == self.held);
            return match exact.map(|m| m.to.clone()) {
                Some(to) => {
                    self.held.clear();
                    Mapped::Keys(to)
                }
                None => Mapped::Wait,
            };
        }
        let mut held = std::mem::take(&mut self.held);
        if held.len() == 1 {
            return Mapped::Pass;
        }
        held.shrink_to_fit();
        Mapped::Keys(held)
    }
}
