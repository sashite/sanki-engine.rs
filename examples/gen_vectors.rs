//! Legality-corpus generator — computes **category A** of the Sanki
//! conformance corpus (`web-specs.md/nostr/conformance/legality.json`, of
//! which `tests/conformance/legality.json` is the vendored copy) from its
//! curated cases, `tests/conformance/legality.cases.json`.
//!
//! Provenance rule (conformance README): expected values are never
//! hand-written. A **case** is an input and an intent — a position, a ply,
//! whether the ply is admitted, and, where the designer stated them, the
//! status of the resulting position or the reason of the rejection. A
//! **vector** is the case with what the rule system computes: the next
//! canonical position, its status and the irreversible bit (*Kernel — Sanki*
//! §III.1). The generator FAILS on any disagreement between a case and the
//! engine, so a drift between intent and rules never reaches the corpus.
//!
//! It also refuses a case whose position is not one the corpus may show —
//! not canonical, an illegal state, a broken conservation: see
//! `tests/support/corpus.rs`, which computes the corpus for this tool and
//! for the test suite alike.
//!
//! Usage:
//!
//! ```text
//! cargo run --release --example gen_vectors               # writes legality.json
//! cargo run --release --example gen_vectors -- --check    # compares, writes nothing
//! cargo run --release --example gen_vectors -- [--check] <cases.json> <legality.json>
//! ```
//!
//! Output is deterministic, byte for byte: the vectors in the order of the
//! cases, tab-indented, keys in the order `id`, `note`, `position`, `move`,
//! `legal`, then for an admitted ply `result`, `status`, `irreversible`.
//! `tests/conformance.rs` holds the vendored file to the cases, byte for
//! byte, whether or not this generator has been run.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr
)]

use std::path::PathBuf;
use std::process::ExitCode;

#[path = "../tests/support/corpus.rs"]
mod corpus;

fn run() -> Result<(), String> {
    let mut check = false;
    let mut paths: Vec<PathBuf> = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--check" {
            check = true;
        } else {
            paths.push(PathBuf::from(arg));
        }
    }
    let conformance = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance");
    let (cases_path, out_path) = match paths.as_slice() {
        [] => (
            conformance.join("legality.cases.json"),
            conformance.join("legality.json"),
        ),
        [cases, out] => (cases.clone(), out.clone()),
        _ => return Err("usage: gen_vectors [--check] [<cases.json> <legality.json>]".to_owned()),
    };

    let cases = corpus::load_cases(&cases_path)?;
    let generated = corpus::generate(&cases).map_err(|failures| {
        format!(
            "{} case(s) refused:\n  {}",
            failures.len(),
            failures.join("\n  ")
        )
    })?;
    if check {
        let vendored = std::fs::read_to_string(&out_path)
            .map_err(|error| format!("reading {}: {error}", out_path.display()))?;
        if vendored != generated.text {
            return Err(format!(
                "{} is not what the cases give — run the generator",
                out_path.display()
            ));
        }
        println!(
            "{}: {} vectors ({} admitted), as the cases give them",
            out_path.display(),
            generated.vectors,
            generated.admitted
        );
    } else {
        std::fs::write(&out_path, &generated.text)
            .map_err(|error| format!("writing {}: {error}", out_path.display()))?;
        println!(
            "wrote {} vectors ({} admitted) to {}",
            generated.vectors,
            generated.admitted,
            out_path.display()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("gen_vectors: {message}");
            ExitCode::FAILURE
        }
    }
}
