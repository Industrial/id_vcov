//! id_vcov: line coverage of Voltaic (`.vlt`) source from llvm-cov's lcov, with a gate.
//!
//! The source is Voltaic on id_effect:
//! - `src/lcov.vlt`: reading lcov (pure).
//! - `src/sourcemap.vlt`: reading Voltaic's `.rs.map` sidecars (pure).
//! - `src/scan.vlt`: which generated lines are test code (pure).
//! - `src/measure.vlt`: generated line counts onto `.vlt` lines, and the arithmetic (pure).
//! - `src/baseline.vlt`: reading a baseline JSON report, and the covered lines lost against it (pure).
//! - `src/render.vlt`: the table, JSON and lcov (pure).
//! - `src/cli.vlt`: the command line and `coverage.toml` (pure).
//! - `src/ports.vlt`: the capabilities: files, stdout, stderr, the exit status.
//! - `src/app.vlt`: the program over the capabilities, tested on in-memory ones.
//! - `src/live.vlt`: the real capabilities and the entry point.
//!
//! `build.rs` compiles them into `OUT_DIR`, and these `include!`s are the only Rust in the library.

// Lints on the shape of Voltaic's emitted Rust, not on decisions in the source.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::needless_borrow,
    clippy::needless_borrows_for_generic_args,
    clippy::needless_return,
    clippy::no_effect,
    clippy::question_mark,
    clippy::redundant_closure,
    clippy::redundant_pattern_matching,
    clippy::unused_unit,
    clippy::while_let_on_iterator
)]

macro_rules! voltaic {
    ($($name:ident),*) => {$(
        pub mod $name {
            include!(concat!(env!("OUT_DIR"), "/", stringify!($name), ".rs"));
        }
    )*};
}

voltaic!(
    lcov, sourcemap, scan, measure, baseline, render, cli, ports, app, live
);
