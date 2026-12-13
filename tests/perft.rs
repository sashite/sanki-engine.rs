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
//! The **xiongqi** counts (`sashite.sanki.kernel/2`) were reproduced the same
//! way: xiongqi against xiongqi by a generator written from
//! `rules-of-xiongqi.md` alone, to depth 4; xiongqi against chess, in both
//! seatings, by the balancing engine the pairing was tuned with, to depth 5.
//!
//! `MIXED_START` and `MIXED_START_OGI_FIRST` (the chess/ōgi positions of
//! `interactions-chess-ogi.md`, the first frozen in `golden_feen.rs` too) cover
//! what no pure pairing does: the cross-variant capture-transformation model
//! (`crate::capture`), which only fires when the two sides run different rule
//! systems, and the Free Gold both ōgi armies then start with.
//! `CHESS_XIONGQI_START` and `XIONGQI_CHESS_START`
//! (`interactions-chess-xiongqi.md`) cover the one-sided face — on the chess
//! King's moves and on its castling — and the one-way en passant, the
//! Soldier's sideways capture of a double-stepping Pawn.
//! `OGI_XIONGQI_START` and `XIONGQI_OGI_START` (`interactions-ogi-xiongqi.md`)
//! cover the turned capture and the Prisoner's drop: with xiongqi first, a
//! Cannon takes the Rook or the Bishop over the Fu of its file on the first
//! ply and is taken back on the second — a Prisoner in the ōgi hand, dropped
//! from the fourth ply on (the fifth with ōgi first). Their counts were
//! reproduced, in both seatings and to depth 5, by the balancing engine the
//! pairing was tuned with; the returned Cannon, which no tree of that depth
//! reaches, is compared with that engine on random games.
//!
//! The heavy depths (≈ 30 s per starting position in a debug build) are grouped
//! in an `#[ignore]`d test, run on demand.

#![allow(clippy::expect_used, clippy::panic, clippy::arithmetic_side_effects)]

use sashite_sanki_engine::engine::{apply, legal_moves};
use sashite_sanki_engine::position::Position;

const CHESS_START: &str = "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/w";
const OGI_START: &str = "lnsgk^snl/1r4b1/ffffffff/8/8/FFFFFFFF/1B4R1/LNSGK^SNL / J/j";
const XIONGQI_START: &str = "rhbek^bhr/1c4c1/s1ssss1s/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/c";
// Chess (first) vs ōgi (second) on the shared board — same value as
// `golden_feen.rs`'s `MIXED_START`, reused here for consistency.
const MIXED_START: &str = "lns+gk^snl/1r4b1/ffffffff/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/j";
// Ōgi (first) vs chess (second): the other seating of the same pairing.
const MIXED_START_OGI_FIRST: &str =
    "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/FFFFFFFF/1B4R1/LNS+GK^SNL / J/w";

// Chess (first) vs xiongqi (second), and the other seating.
const CHESS_XIONGQI_START: &str =
    "rhbek^bhr/1c4c1/s1ssss1s/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/c";
const XIONGQI_CHESS_START: &str =
    "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/w";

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

// Ōgi (first) vs xiongqi (second), and the other seating.
const OGI_XIONGQI_START: &str = "rhbek^bhr/1c4c1/s1ssss1s/8/8/FFFFFFFF/1B4R1/LNS+GK^SNL / J/c";
const XIONGQI_OGI_START: &str = "lns+gk^snl/1r4b1/ffffffff/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/j";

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
    assert_eq!(perft(&xiongqi, 1), 38);
    assert_eq!(perft(&xiongqi, 2), 1_383);
}

#[test]
fn perft_chess_xiongqi_regression() {
    // Chess against xiongqi, in its two seatings.
    let chess_first = start(CHESS_XIONGQI_START);
    assert_eq!(perft(&chess_first, 1), 20);
    assert_eq!(perft(&chess_first, 2), 750);
    assert_eq!(perft(&chess_first, 3), 16_167);
    let xiongqi_first = start(XIONGQI_CHESS_START);
    assert_eq!(perft(&xiongqi_first, 1), 38);
    assert_eq!(perft(&xiongqi_first, 2), 736);
    assert_eq!(perft(&xiongqi_first, 3), 25_968);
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
fn perft_ogi_xiongqi_regression() {
    // Ōgi against xiongqi, in its two seatings.
    let ogi_first = start(OGI_XIONGQI_START);
    assert_eq!(perft(&ogi_first, 1), 25);
    assert_eq!(perft(&ogi_first, 2), 898);
    assert_eq!(perft(&ogi_first, 3), 21_386);
    let xiongqi_first = start(XIONGQI_OGI_START);
    assert_eq!(perft(&xiongqi_first, 1), 36);
    assert_eq!(perft(&xiongqi_first, 2), 897);
    assert_eq!(perft(&xiongqi_first, 3), 30_263);
}

#[test]
#[ignore = "deep perft (≈ 30 s per starting position in a debug build) — on demand"]
fn perft_deep() {
    assert_eq!(perft(&start(CHESS_START), 4), 197_281);
    assert_eq!(perft(&start(OGI_START), 4), 349_198);
    assert_eq!(perft(&start(XIONGQI_START), 3), 47_208);
    assert_eq!(perft(&start(XIONGQI_START), 4), 1_582_967);
    assert_eq!(perft(&start(CHESS_XIONGQI_START), 4), 560_344);
    assert_eq!(perft(&start(XIONGQI_CHESS_START), 4), 553_861);
    assert_eq!(perft(&start(MIXED_START), 4), 267_861);
    assert_eq!(perft(&start(MIXED_START_OGI_FIRST), 4), 267_947);
    // With xiongqi first, the first Prisoner drops are at this depth.
    assert_eq!(perft(&start(OGI_XIONGQI_START), 4), 717_092);
    assert_eq!(perft(&start(XIONGQI_OGI_START), 4), 723_318);
}
