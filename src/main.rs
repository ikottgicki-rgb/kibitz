//! kibitz as a program of its own, or as a part of a web page: `os` is what differs.

mod analysis;
mod app;
mod board;
mod book;
mod contrast;
mod duel;
mod engine;
mod explain;
mod ideas;
mod import;
mod game;
mod maia;
mod review;
mod plain;
mod tactics;
#[cfg(not(target_arch = "wasm32"))]
#[path = "native/mod.rs"]
mod os;
#[cfg(target_arch = "wasm32")]
#[path = "browser/mod.rs"]
mod os;

fn main() {
    os::main();
}
