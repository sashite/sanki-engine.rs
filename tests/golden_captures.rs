//! Golden vectors: the "All capture cases" tables from the three interaction docs.
//!
//! This file's single responsibility: to validate the **capture transformation**
//! end-to-end — not the pure EPIN function (already covered by `crate::capture`'s
//! unit tests), but its observable effect during a real capture played by the
//! kernel. Each case plays a capturing move via [`step`] and checks the
//! **resulting FEEN**, in particular the "hands" field: the captured piece must
//! enter it in its transformed canonical form.
//!
//! The cases mirror, one by one, the rows of the "All capture cases" tables of
//! `interactions-chess-ogi.md`, `interactions-ogi-xiongqi.md` and
//! `interactions-chess-xiongqi.md`, rounded out by the three pure-variant
//! captures. The rule in brief:
//!
//! - a **chess** or **xiongqi** capturer preserves the identity (type and side)
//!   of the taken piece — only the `+`/`-` markers drop, which demotes an ōgi
//!   promoted piece (the Tokin to a Fu, the Free Gold to a Gold General); the
//!   resulting hand is *inert* (wrong case);
//! - an **ōgi** capturer converts a non-ōgi piece into a **Fu of its own side**
//!   (droppable), and flips the side of an ōgi piece, demoted if promoted;
//! - between ōgi and xiongqi the **Cannon changes camp** at each capture: an
//!   ōgi capturer holds it as a **Prisoner** (`F'`, droppable), and a xiongqi
//!   capturer who takes the Prisoner back holds its **Cannon** again, in its
//!   own case (droppable).
//!
//! Common setup: the capturer's Rook/Chariot (first player) is on `a1`, the
//! captured piece (second player) on `a5`; the move is always the capture
//! `a1 x a5`. The opposing king is placed on `h8` — off the `e`-file and off
//! the first rank — so that no **xiongqi King** faces the other royal: the
//! face is a check, and would make another position of it. No piece on `a5`
//! attacks `e1` either. This file is **self-contained**.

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

/// The capturing move shared by every case: the rook/chariot on `a1` takes the
/// piece on `a5`.
const CAPTURE: &str = "[\"a1\",\"a5\",null]";

/// A time control generous enough never to flag.
fn neutral_time_control() -> TimeControl {
    let period = Period::new(Duration::from_secs(3_600), None, None).expect("valid period");
    TimeControl::new(period, Vec::new())
}

/// The canonical FEEN reached by playing the capture in `feen`.
fn canonical_after(feen: &str) -> String {
    let position = Position::parse(feen).expect("valid starting FEEN");
    let state = SessionState::start(position, neutral_time_control(), Timestamp::from_unix(0));
    let half_move = Move::parse(CAPTURE).expect("valid capture move");
    match step(state, &half_move, Timestamp::from_unix(0)) {
        StepResult::Advanced { outcome, .. } => outcome.position,
        StepResult::Illegal { reason, .. } => panic!("golden move rejected: {reason}"),
    }
}

#[test]
fn captures_transform_the_piece_in_hand() {
    // (label / table reference, starting feen, expected canonical FEEN)
    //
    // The "hands" field of the expected FEEN (right after the placement) carries
    // the transformed captured piece: `r/`, `q/`, `f/` (identity, inert) for a
    // chess/xiongqi capturer; `F/` (droppable Fu) for an ōgi capturer; `R/` (side
    // flipped) for pure ōgi.
    let cases = [
        // --- Chess vs Ōgi (interactions-chess-ogi.md, "All Capture Cases") ---
        // Chess takes an unpromoted ōgi piece -> identity, inert.
        (
            "chess <- ogi",
            "7k^/8/8/r7/8/8/8/R3K^3 / W/j",
            "7k^/8/8/R7/8/8/8/4K^3 r/ j/W",
        ),
        // Chess takes an ōgi promoted piece -> demoted, inert.
        (
            "chess <- ōgi tokin",
            "7k^/8/8/+f7/8/8/8/R3K^3 / W/j",
            "7k^/8/8/R7/8/8/8/4K^3 f/ j/W",
        ),
        (
            "chess <- ōgi free gold",
            "7k^/8/8/+g7/8/8/8/R3K^3 / W/j",
            "7k^/8/8/R7/8/8/8/4K^3 g/ j/W",
        ),
        (
            "chess <- ōgi dragon",
            "7k^/8/8/+r7/8/8/8/R3K^3 / W/j",
            "7k^/8/8/R7/8/8/8/4K^3 r/ j/W",
        ),
        // Case 3: ōgi takes a chess piece -> ōgi Fu of the ōgi side, droppable.
        (
            "ōgi <- chess (case 3)",
            "7k^/8/8/r7/8/8/8/R3K^3 / J/w",
            "7k^/8/8/R7/8/8/8/4K^3 F/ w/J",
        ),
        // --- Ōgi vs Xiongqi (interactions-ogi-xiongqi.md, "All capture
        // cases": five rows) ---
        // Case 1: xiongqi takes an ōgi Tokin -> demoted Fu, inert.
        (
            "xiongqi <- ōgi tokin (case 1)",
            "7k^/8/8/+f7/8/8/8/R3K^3 / C/j",
            "7k^/8/8/R7/8/8/8/4K^3 f/ j/C",
        ),
        // Case 2: xiongqi takes an unpromoted ōgi piece -> identity, inert.
        (
            "xiongqi <- ōgi rook (case 2)",
            "7k^/8/8/r7/8/8/8/R3K^3 / C/j",
            "7k^/8/8/R7/8/8/8/4K^3 r/ j/C",
        ),
        // Case 3: xiongqi takes a Prisoner -> its own Cannon again, in its
        // own case, droppable.
        (
            "xiongqi <- prisoner (case 3)",
            "7k^/8/8/f'7/8/8/8/R3K^3 / C/j",
            "7k^/8/8/R7/8/8/8/4K^3 C/ j/C",
        ),
        // Case 4: ōgi takes a xiongqi piece that is not the Cannon -> ōgi
        // Fu, droppable.
        (
            "ōgi <- xiongqi horse (case 4)",
            "7k^/8/8/h7/8/8/8/R3K^3 / J/c",
            "7k^/8/8/R7/8/8/8/4K^3 F/ c/J",
        ),
        // Case 5: ōgi takes the Cannon -> a Prisoner, the style kept, in the
        // ōgi player's case, droppable.
        (
            "ōgi <- xiongqi cannon (case 5)",
            "7k^/8/8/c7/8/8/8/R3K^3 / J/c",
            "7k^/8/8/R7/8/8/8/4K^3 F'/ c/J",
        ),
        // --- Chess vs Xiongqi (interactions-chess-xiongqi.md) ---
        // Case 1: chess takes a xiongqi piece -> identity, inert.
        (
            "chess <- xiongqi (case 1)",
            "7k^/8/8/c7/8/8/8/R3K^3 / W/c",
            "7k^/8/8/R7/8/8/8/4K^3 c/ c/W",
        ),
        // Case 2: xiongqi takes a chess piece -> identity, inert.
        (
            "xiongqi <- chess (case 2)",
            "7k^/8/8/n7/8/8/8/R3K^3 / C/w",
            "7k^/8/8/R7/8/8/8/4K^3 n/ w/C",
        ),
        // --- Pure variants ---
        // Pure chess: identity, opponent's case kept, inert.
        (
            "pure chess",
            "7k^/8/8/r7/8/8/8/R3K^3 / W/w",
            "7k^/8/8/R7/8/8/8/4K^3 r/ w/W",
        ),
        // Pure ōgi: the case flips to the capturer's side -> droppable.
        (
            "pure ōgi",
            "7k^/8/8/r7/8/8/8/R3K^3 / J/j",
            "7k^/8/8/R7/8/8/8/4K^3 R/ j/J",
        ),
        // Pure ōgi, a promoted piece: demoted, and the case flips.
        (
            "pure ōgi, promoted",
            "7k^/8/8/+s7/8/8/8/R3K^3 / J/j",
            "7k^/8/8/R7/8/8/8/4K^3 S/ j/J",
        ),
        // Pure xiongqi: identity, opponent's case kept, inert.
        (
            "pure xiongqi",
            "7k^/8/8/r7/8/8/8/R3K^3 / C/c",
            "7k^/8/8/R7/8/8/8/4K^3 r/ c/C",
        ),
    ];

    for (label, feen, expected) in cases {
        assert_eq!(canonical_after(feen), expected, "case \"{label}\"");
    }
}
