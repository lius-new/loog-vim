# Vim

Vim's Normal and Insert modes for Loog. **Vim: Toggle** turns it on and off; it stays that
way the next time Loog starts. The status bar shows the mode.

| Kind | Keys |
| --- | --- |
| Move | `h` `j` `k` `l`, `w` `b` `e` `W` `B` `E`, `0` `^` `$`, `+` `-`, `gg` `G`, `f` `F` `t` `T` `;` `,`, `%`, `{` `}` |
| Operators | `d` `c` `y` with a motion or `iw` `aw` `i(` `a{` `i"` and the like; `dd` `cc` `yy` |
| Change | `x` `X` `s` `S` `D` `C` `Y` `r` `~` `J` `p` `P` |
| Insert | `i` `a` `I` `A` `o` `O`, `Escape` or `Ctrl+[` |
| History | `u` `Ctrl+R` |

Counts work before a command and before a motion. One insert, from `i` to `Escape`, is one
undo step.

Not there yet: Visual mode, the system clipboard and named registers, `.`, marks, macros,
`>` `<` indentation, the `:` and `/` command lines, and a block caret.

## Build

Needs Rust with the `wasm32-unknown-unknown` target, and Node. Nothing else.

```sh
node scripts/build.mjs   # dist/loog.vim-<version>-any.loogext
node scripts/test.mjs    # builds, then runs the engine tests
```

Then **Import Extension** in Loog and choose the `.loogext`. Loog 0.3.314 or later is
needed, for `loog:editor/write` and key capture.

`wit/` is a copy of the extension interface the component is built against; copy it again
when Loog changes it. To also run the built component in Loog's real extension host, give
`test.mjs` a checkout in `LOOG_SOURCE`.

## Release

Raise `version` in `extension/manifest.json` and `Cargo.toml`, add an entry to `CHANGELOG.md`, then
push the tag `v<version>`. The release workflow builds the package, publishes it as a
GitHub release and opens a pull request on the registry. It needs the repository secret
`REGISTRY_TOKEN`.

## Layout

| Path | What it is |
| --- | --- |
| `extension/` | what the package holds as written: manifest, icon, key rules |
| `src/engine/` | Vim itself, with no host in it: commands, operators, motions, text objects |
| `src/guest/` | the engine wired to Loog: documents and caret, keys, writes, the mode |
| `wit/` | copy of Loog's extension interface |
| `scripts/` | build, pack, test and registry registration |
| `tools/componentize/` | turns the built module into a component |
| `tests/host/` | the component in Loog's extension host; needs a Loog checkout |

The connections to Loog are key capture (`input.capture`), `loog:input/hooks`,
`loog:editor/selection` and `loog:editor/write`.

License: MIT OR Apache-2.0.
