//! Golden vectors: FEEN canonicalization and initial positions.
//!
//! This file's single responsibility: to freeze, as known vectors, two properties
//! of the FEEN handling exposed by the crate:
//!
//! 1. **Initial positions** — the canonical starting positions of the three
//!    variants (and of a multi-variant game) are stable under `parse -> to_feen`;
//! 2. **Marker canonicalization** — after a move, the kernel recomposes the
//!    transient markers (check `-`, double-step `+`, en passant `-`, castling
//!    rights `+R`/`-R`/`R`) to produce an expected canonical FEEN.
//!
//! Added to this: marker preservation through the serialization round-trip, and
//! the rejection of syntactically invalid FEENs. This file is **self-contained**:
//! it depends on no corpus and no external reference implementation.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::time::{Duration, Timestamp};
use sashite_sanki_engine::domain::time_control::{Period, TimeControl};
use sashite_sanki_engine::kernel::state::SessionState;
use sashite_sanki_engine::kernel::step::{step, StepResult};
use sashite_sanki_engine::position::Position;

/// Chess: royal Kings `k^`/`K^`, Rooks `-r`/`-R` (castling right retained but
/// blocked at the start by the intervening pieces), Pawns `+` eligible for the
/// double step. First to move.
const CHESS_START: &str = "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/w";

/// Ōgi (8×8 shōgi): three ranks a side — Lances, Knights, Silvers, the Gold
/// and the royal King; the Rook and the Bishop; eight Fu — and no marker: ōgi
/// has neither castling nor double step. Empty hands (Sashité convention).
const OGI_START: &str = "lnsgk^snl/1r4b1/ffffffff/8/8/FFFFFFFF/1B4R1/LNSGK^SNL / J/j";

/// Xiongqi (8×8 xiangqi): sixteen pieces a side on three ranks — Chariots,
/// Horses, Bears, the Empress and the royal King; two Cannons on the open b-
/// and g-files; six Soldiers — and no marker at the start: xiongqi has
/// neither castling nor double step, its Soldiers stand before their river,
/// and no royal is in check or faced (`rules-of-xiongqi.md` § Initial Setup).
const XIONGQI_START: &str = "rhbek^bhr/1c4c1/s1ssss1s/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/c";

/// Chess against xiongqi, and xiongqi against chess: three empty ranks between
/// the armies; the chess tokens carry their markers, the xiongqi tokens none
/// yet (`interactions-chess-xiongqi.md` § Initial Positions).
const CHESS_XIONGQI_START: &str =
    "rhbek^bhr/1c4c1/s1ssss1s/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/c";
const XIONGQI_CHESS_START: &str =
    "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/w";

/// Multi-variant game: the first player plays chess (ranks 1-2), the second ōgi
/// (ranks 7-8), on the same board. Style-turn `W/j` (first chess to move, second
/// ōgi). Chess keeps its markers; the ōgi Gold starts promoted, as the Free
/// Gold `+g` (`rules-of-ogi.md` § Cross-variant play).
const MIXED_START: &str = "lns+gk^snl/1r4b1/ffffffff/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/j";

/// A time control generous enough never to flag: the canonical FEEN produced by a
/// move depends only on the rule system, not on the clock.
fn neutral_time_control() -> TimeControl {
    let period = Period::new(Duration::from_secs(3_600), None, None).expect("valid period");
    TimeControl::new(period, Vec::new())
}

/// The canonical FEEN reached by playing `move_src` in `feen`.
fn canonical_after(feen: &str, move_src: &str) -> String {
    let position = Position::parse(feen).expect("valid starting FEEN");
    let state = SessionState::start(position, neutral_time_control(), Timestamp::from_unix(0));
    let half_move = Move::parse(move_src).expect("valid move content");
    match step(state, &half_move, Timestamp::from_unix(0)) {
        StepResult::Advanced { outcome, .. } => outcome.position,
        StepResult::Illegal { reason, .. } => panic!("golden move rejected: {reason}"),
    }
}

#[test]
fn initial_positions_round_trip() {
    for feen in [
        CHESS_START,
        OGI_START,
        XIONGQI_START,
        MIXED_START,
        CHESS_XIONGQI_START,
        XIONGQI_CHESS_START,
    ] {
        let position = Position::parse(feen).expect("valid initial position");
        assert_eq!(
            position.to_feen(),
            feen,
            "the initial position must be canonical and round-trip stable"
        );
    }
}

#[test]
fn marker_canonicalization_after_a_move() {
    // (label, starting feen, move, expected canonical FEEN)
    let cases = [
        (
            "check marker set",
            "k^7/8/8/8/8/8/8/R6K^ / W/w",
            "[\"a1\",\"a7\",null]",
            "-k^7/R7/8/8/8/8/8/7K^ / w/W",
        ),
        (
            "check marker cleared",
            "-k^7/8/8/8/8/8/8/R6K^ / w/W",
            "[\"a8\",\"b8\",null]",
            "1k^6/8/8/8/8/8/8/R6K^ / W/w",
        ),
        (
            "double-step prefix stripped (single step)",
            "4k^3/8/8/8/8/8/+P7/4K^3 / W/w",
            "[\"a2\",\"a3\",null]",
            "4k^3/8/8/8/8/P7/8/4K^3 / w/W",
        ),
        (
            "en passant marker set",
            "4k^3/8/8/8/p7/8/1+P6/4K^3 / W/w",
            "[\"b2\",\"b4\",null]",
            "4k^3/8/8/8/p-P6/8/8/4K^3 / w/W",
        ),
        (
            "double step with no taker: no en passant marker",
            "4k^3/8/8/8/8/8/+P7/4K^3 / W/w",
            "[\"a2\",\"a4\",null]",
            "4k^3/8/8/8/P7/8/8/4K^3 / w/W",
        ),
        (
            "castling rights removed after a King move",
            "4k^3/8/8/8/8/8/8/+R3K^2+R / W/w",
            "[\"e1\",\"e2\",null]",
            "4k^3/8/8/8/8/8/4K^3/R6R / w/W",
        ),
        (
            "ōgi promotion sets the `+` state",
            "4k^3/8/8/3S4/8/8/8/4K^3 / J/j",
            "[\"d5\",\"d6\",\"promotedsilver\"]",
            "4k^3/8/3+S4/8/8/8/8/4K^3 / j/J",
        ),
        (
            "an ōgi promoted piece keeps its `+` when it moves, out of the zone too",
            "4k^3/8/3+S4/8/8/8/8/4K^3 / J/j",
            "[\"d6\",\"d5\",null]",
            "4k^3/8/8/3+S4/8/8/8/4K^3 / j/J",
        ),
        (
            "an ōgi Dragon beside its King is no castling right to recompose",
            "4k^3/8/8/8/8/8/8/4K^2+R / J/j",
            "[\"e1\",\"e2\",null]",
            "4k^3/8/8/8/8/8/4K^3/7+R / j/J",
        ),
        (
            "an ōgi Fu leaving its starting rank had no marker to lose",
            "4k^3/8/8/8/8/F7/8/4K^3 / J/j",
            "[\"a3\",\"a4\",null]",
            "4k^3/8/8/8/F7/8/8/4K^3 / j/J",
        ),
        (
            "a xiongqi Chariot beside its King has no marker to recompose",
            "1k^6/8/8/8/8/8/8/R3K^2R / C/c",
            "[\"e1\",\"e2\",null]",
            "1k^6/8/8/8/8/8/4K^3/R6R / c/C",
        ),
        (
            "a xiongqi Soldier before its river bears no marker",
            XIONGQI_START,
            "[\"e3\",\"e4\",null]",
            "rhbek^bhr/1c4c1/s1ssss1s/8/4S3/S1SS1S1S/1C4C1/RHBEK^BHR / c/C",
        ),
        (
            "river marker set on the ply that crosses the river",
            "7k^/8/8/8/3S4/8/8/4K^3 / C/c",
            "[\"d4\",\"d5\",null]",
            "7k^/8/8/3+S4/8/8/8/4K^3 / c/C",
        ),
        (
            "river marker set for the second seat on rank 4",
            "4k^3/8/8/3s4/8/8/8/7K^ / c/C",
            "[\"d5\",\"d4\",null]",
            "4k^3/8/8/8/3+s4/8/8/7K^ / C/c",
        ),
        (
            "river marker recomposed before the check it gives",
            "8/8/8/2k^5/3S4/8/8/4K^3 / C/c",
            "[\"d4\",\"d5\",null]",
            "8/8/8/2-k^+S4/8/8/8/4K^3 / c/C",
        ),
        (
            "river marker stripped in hand",
            "7k^/8/8/8/R2+s4/8/8/4K^3 / C/c",
            "[\"a4\",\"d4\",null]",
            "7k^/8/8/8/3R4/8/8/4K^3 s/ c/C",
        ),
        (
            "a Soldier that declines its promotion stands on the last rank as it came, `+S`",
            "8/3+S4/7k^/8/8/8/8/4K^3 / C/c",
            "[\"d7\",\"d8\",null]",
            "3+S4/8/7k^/8/8/8/8/4K^3 / c/C",
        ),
        (
            "both royal markers set by the face of the xiongqi King: `+` giving, `-` receiving",
            "3k^4/8/8/8/8/P7/8/4K^3 / c/W",
            "[\"d8\",\"e8\",null]",
            "4+k^3/8/8/8/8/P7/8/4-K^3 / W/c",
        ),
        (
            "royal markers cleared when the face is parried",
            "4+k^3/8/8/R7/8/8/8/4-K^3 / W/c",
            "[\"a5\",\"e5\",null]",
            "4-k^3/8/8/4R3/8/8/8/4K^3 / c/W",
        ),
        (
            "against ōgi: the xiongqi King that steps onto the open file bears `+`, the ōgi King `-`",
            "3k^4/8/8/8/8/F7/8/4K^3 / c/J",
            "[\"d8\",\"e8\",null]",
            "4+k^3/8/8/8/8/F7/8/4-K^3 / J/c",
        ),
        (
            "against ōgi: a Fu dropped on the line closes the face, and both markers go",
            "4+k^3/8/8/8/8/8/8/4-K^3 F/ J/c",
            "[null,\"e4\",\"fu\"]",
            "4k^3/8/8/8/4F3/8/8/4K^3 / c/J",
        ),
        (
            "against ōgi: a Soldier taken past its river is a Fu in hand, like any other",
            "4k^3/8/8/8/3+s4/3F4/8/K^7 / J/c",
            "[\"d3\",\"d4\",null]",
            "4k^3/8/8/8/3F4/8/8/K^7 F/ c/J",
        ),
        (
            "against ōgi: the Soldier that takes a Promoted Silver `+S` crosses, `+s`, and holds an inert `S`",
            "4k^3/8/8/3s4/3+S4/8/8/K^7 / c/J",
            "[\"d5\",\"d4\",null]",
            "4k^3/8/8/8/3+s4/8/8/K^7 /S J/c",
        ),
        (
            "castling right blocked by the face on the King's landing square",
            "7k^/8/8/8/8/8/7+P/+R3K^2+R / c/W",
            "[\"h8\",\"g8\",null]",
            "6k^1/8/8/8/8/8/7+P/+R3K^2-R / W/c",
        ),
        (
            "en passant marker set for a xiongqi Soldier beside the skipped square",
            "4k^3/8/8/8/8/3+s4/4+P3/K^7 / W/c",
            "[\"e2\",\"e4\",null]",
            "4k^3/8/8/8/4-P3/3+s4/8/K^7 / c/W",
        ),
    ];

    for (label, feen, move_src, expected) in cases {
        assert_eq!(
            canonical_after(feen, move_src),
            expected,
            "case \"{label}\""
        );
    }
}

#[test]
fn markers_preserved_by_the_round_trip() {
    // Each canonical FEEN carrying a marker survives `parse -> to_feen`.
    for feen in [
        "-k^7/R7/8/8/8/8/8/7K^ / w/W",      // check: -k^
        "4k^3/8/8/8/p-P6/8/8/4K^3 / w/W",   // en passant: -P
        "4k^3/8/8/8/8/8/4K^3/R6R / w/W",    // castling rights lost: R
        "4k^3/8/3+S4/8/8/8/8/4K^3 / j/J",   // ōgi promotion: +S
        "4k^3/8/8/8/8/8/4K^3/7+R / j/J",    // ōgi Dragon: +R
        "7k^/8/8/3+S4/8/8/8/4K^3 / c/C",    // xiongqi Soldier past its river: +S
        "4+k^3/8/8/8/8/P7/8/4-K^3 / W/c",   // the face: +k^ giving, -K^ receiving
        "4k^3/8/8/3+S4/3+s4/8/8/K^7 / J/c", // a Promoted Silver and a crossed Soldier
    ] {
        let position = Position::parse(feen).expect("valid FEEN");
        assert_eq!(position.to_feen(), feen);
    }
}

#[test]
fn invalid_feens_rejected() {
    for bad in [
        "4k^3/44/8/8/8/8/8/4K^3 / W/w", // non-minimal empty-square count
        "4k^4/8/8/8/8/8/8/4K^3 / W/w",  // rank of 9 squares
        "4k^3/8/8/8/8/8/8/4K^3 W/w",    // missing "hands" field
        "4k^3/8/8/8/8/8/8/4K^3 /",      // missing style-turn
        "4k^3/8/8/8/8/8/8 / W/w",       // 7×8 board (not Sanki)
    ] {
        assert!(
            Position::parse(bad).is_err(),
            "an invalid FEEN was accepted: {bad}"
        );
    }
}
