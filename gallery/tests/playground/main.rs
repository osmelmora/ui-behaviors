//! The gallery's integration tests, one module per file, built as one test binary: every test
//! binary links all of Rune, so one binary links it once. Run one file's tests with
//! `cargo test -p gallery --test playground stories::`.
//!
//! A file here builds only through its `mod` line below.

mod color_picker;
mod fields;
mod image_cropper;
mod password_input;
mod popups;
mod stage_modal_trap;
mod stories;
