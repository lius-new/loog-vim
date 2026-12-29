//! Vim's Normal and Insert modes as an extension.
//!
//! `engine` is the editor behaviour, plain Rust with its own tests (`cargo test`). `guest`
//! connects it to Loog and exists only in the WebAssembly build.

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod engine;
#[cfg(target_arch = "wasm32")]
mod guest;
