//! Per-variant and cross-variant perft: node counts (regression).
//!
//! This file's single responsibility: a **perft** — counting the leaves of the
//! legal-move tree down to a given depth — built on the **public façade**
//! [`engine`](sashite_sanki_engine::engine) (`legal_moves` + `apply`), checked against
//! reference counts. Resting on the public API makes it a test of that API too.
//!
//! # Why it is conclusive
//!
//! The **chess** perft from the standard initial position must reproduce the
//! universally known **FIDE** numbers (20, 400, 8902, 197281, …): an **external
//! truth**. If the generator diverges by a single move (legality, pins, castling,
//! en passant, promotion), the count changes.
//!
//! For **ōgi** and **xiongqi** (non-standard 8×8 variants), no reference perft is
//! published. The **ōgi** counts (`sashite.sanki.kernel/2`) were reproduced by
//! two programs written apart from this crate: ōgi against ōgi by a generator
//! written from `rules-of-ogi.md` alone, to depth 5; ōgi against chess, in both
//! seatings, by the balancing engine the pairing was tuned with, to depth 5.
//! The **xiongqi** counts are frozen from this implementation and serve as a
//! **regression** guard: confidence comes by transitivity, the generator's
//! core, validated exactly on chess, being shared.
//!
//! `MIXED_START` and `MIXED_START_OGI_FIRST` (the chess/ōgi positions of
//! `interactions-chess-ogi.md`, the first frozen in `golden_feen.rs` too) cover
//! what no pure pairing does: the cross-variant capture-transformation model
//! (`crate::capture`), which only fires when the two sides run different rule
//! systems, and the Free Gold both ōgi armies then start with.
//!
//! The heavy depths (≈ 30 s per starting position in a debug build) are grouped
//! in an `#[ignore]`d test, run on demand.

#![allow(clippy::expect_used, clippy::panic, clippy::arithmetic_side_effects)]

use sashite_sanki_engine::engine::{apply, legal_moves};
use sashite_sanki_engine::position::Position;

const CHESS_START: &str = "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/w";
const OGI_START: &str = "lnsgk^snl/1r4b1/ffffffff/8/8/FFFFFFFF/1B4R1/LNSGK^SNL / J/j";
const XIONGQI_START: &str =
    "-rnbeg^bn-r/+s+s+s+s+s+s+s+s/8/8/8/8/+S+S+S+S+S+S+S+S/-RNBEG^BN-R / C/c";
// Chess (first) vs ōgi (second) on the shared board — same value as
// `golden_feen.rs`'s `MIXED_START`, reused here for consistency.
const MIXED_START: &str = "lns+gk^snl/1r4b1/ffffffff/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/j";
// Ōgi (first) vs chess (second): the other seating of the same pairing.
const MIXED_START_OGI_FIRST: &str =
    "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/FFFFFFFF/1B4R1/LNS+GK^SNL / J/w";

/// The number of legal-move leaves at `depth` plies from `position`.
fn perft(position: &Position, depth: u32) -> u64 {
    if depth == 0 {
        return 1;
    }
    let mut nodes = 0;
    for mv in legal_moves(position) {
        let next = apply(position, &mv).expect("legal move by construction");
        nodes += perft(&next, depth - 1);
    }
    nodes
}

fn start(feen: &str) -> Position {
    Position::parse(feen).expect("valid initial position")
}

#[test]
fn perft_chess_fide_numbers() {
    // FIDE reference from the standard initial position — external truth.
    let chess = start(CHESS_START);
    assert_eq!(perft(&chess, 1), 20);
    assert_eq!(perft(&chess, 2), 400);
    assert_eq!(perft(&chess, 3), 8902);
}

#[test]
fn perft_ogi_regression() {
    let ogi = start(OGI_START);
    assert_eq!(perft(&ogi, 1), 25);
    assert_eq!(perft(&ogi, 2), 625);
    assert_eq!(perft(&ogi, 3), 14_775);
}

#[test]
fn perft_xiongqi_regression() {
    let xiongqi = start(XIONGQI_START);
    assert_eq!(perft(&xiongqi, 1), 22);
    assert_eq!(perft(&xiongqi, 2), 484);
}

#[test]
fn perft_mixed_regression() {
    // The one pairing above that is not a pure variant on both sides, in its
    // two seatings.
    let mixed = start(MIXED_START);
    assert_eq!(perft(&mixed, 1), 20);
    assert_eq!(perft(&mixed, 2), 500);
    assert_eq!(perft(&mixed, 3), 11_127);
    let ogi_first = start(MIXED_START_OGI_FIRST);
    assert_eq!(perft(&ogi_first, 1), 25);
    assert_eq!(perft(&ogi_first, 2), 500);
    assert_eq!(perft(&ogi_first, 3), 12_056);
}

#[test]
#[ignore = "deep perft (≈ 30 s per starting position in a debug build) — on demand"]
fn perft_deep() {
    assert_eq!(perft(&start(CHESS_START), 4), 197_281);
    assert_eq!(perft(&start(OGI_START), 4), 349_198);
    assert_eq!(perft(&start(XIONGQI_START), 3), 11_801);
    assert_eq!(perft(&start(XIONGQI_START), 4), 285_767);
    assert_eq!(perft(&start(MIXED_START), 4), 267_861);
    assert_eq!(perft(&start(MIXED_START_OGI_FIRST), 4), 267_947);
}
