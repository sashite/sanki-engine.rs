//! Foot-soldiers: the *variant- and side-dependent* movement of the Pawn
//! (chess), the Fu (ōgi) and the Soldier (xiongqi).
//!
//! "Forward" depends on the side: `first` advances toward the higher ranks
//! (rank delta `+1`), `second` toward the lower ranks (`-1`).
//!
//! | Variant | Advance | Double step | Capture |
//! |---------|---------|-------------|---------|
//! | Pawn    | 1 straight (empty square) | 2 straight (two empty squares), under the state `+` | **diagonal** forward |
//! | Fu      | 1 straight (empty or capture) | none | straight |
//! | Soldier | 1 straight (empty or capture); **+ 1 sideways** under the state `+` | none | where it moves |
//!
//! The Soldier never moves diagonally nor backward. Past the river — `first`
//! on board ranks 5–8, `second` on 4–1 — it gains one step sideways, to move
//! or to capture; on its last rank, where no square lies ahead, the sideways
//! step is all it has (`rules-of-xiongqi.md` § Soldier). The river is **in
//! the token, not in this module**: the Soldier past its river is written
//! `+S` ([`crate::canonicalize::river_marker`]; *Kernel — Sanki* §I.7, A3′),
//! and the sideways step is the possibility of that token (§I.3, A1) —
//! as the double step is that of `+P`. Rank and marker agree in every
//! canonical position.
//!
//! **En passant** capture is not produced here (it depends on the enemy Pawn's
//! `-P` state and belongs to `legality::en_passant`). Likewise, promotion is
//! handled by `legality`.

use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::Variant;
use crate::movement::{forward, Occupancy};

/// Squares reachable as a move by a foot-soldier (en passant excluded).
///
/// `enhanced` is the state `+` of the token. It is the eligibility for the
/// double step in the variant that has one — chess ([`Variant::double_steps`])
/// —, and the river crossed in the variant that has one — xiongqi
/// ([`Variant::crosses_river`]): the Soldier's sideways step. It is not read
/// for ōgi: a Fu's `+` is its promotion, which makes it another piece.
#[must_use]
pub fn destinations(
    variant: Variant,
    side: Side,
    from: Square,
    enhanced: bool,
    occupancy: impl Fn(Square) -> Occupancy,
) -> Vec<Square> {
    let fwd = forward(side);
    let double = enhanced && variant.double_steps();
    let mut out = Vec::new();
    match variant {
        Variant::Chess => {
            // Advance straight without capture; captures diagonally forward.
            forward_run(from, fwd, double, false, &occupancy, &mut out);
            for df in [-1, 1] {
                if let Some(diag) = from.offset(df, fwd) {
                    if matches!(occupancy(diag), Occupancy::Enemy) {
                        out.push(diag);
                    }
                }
            }
        }
        Variant::Ogi => {
            // Advances and captures straight.
            forward_run(from, fwd, double, true, &occupancy, &mut out);
        }
        Variant::Xiongqi => {
            // Advances and captures straight; sideways step/capture under
            // the river marker — all it has on its last rank, where nothing
            // lies ahead.
            forward_run(from, fwd, double, true, &occupancy, &mut out);
            if enhanced {
                for df in [-1, 1] {
                    if let Some(side_sq) = from.offset(df, 0) {
                        match occupancy(side_sq) {
                            Occupancy::Empty | Occupancy::Enemy => out.push(side_sq),
                            Occupancy::Friendly => {}
                        }
                    }
                }
            }
        }
    }
    out
}

/// Advances straight by one square (and by two if `double` and both squares
/// are empty); captures straight only if `capture_straight`.
fn forward_run(
    from: Square,
    fwd: i8,
    double: bool,
    capture_straight: bool,
    occupancy: &impl Fn(Square) -> Occupancy,
    out: &mut Vec<Square>,
) {
    let Some(step1) = from.offset(0, fwd) else {
        return;
    };
    match occupancy(step1) {
        Occupancy::Empty => {
            out.push(step1);
            if double {
                if let Some(step2) = step1.offset(0, fwd) {
                    if matches!(occupancy(step2), Occupancy::Empty) {
                        out.push(step2);
                    }
                }
            }
        }
        Occupancy::Enemy => {
            if capture_straight {
                out.push(step1);
            }
        }
        Occupancy::Friendly => {}
    }
}

/// True if a foot-soldier of side `side` on `from` **attacks** `target` (capture
/// pattern, independent of occupancy since it is a single step). `enhanced`
/// is the state `+` of the token, read as in [`destinations`]: it gives the
/// xiongqi Soldier its sideways capture, and is no part of the capture
/// pattern of a Pawn or of a Fu.
#[must_use]
pub fn attacks(variant: Variant, side: Side, from: Square, enhanced: bool, target: Square) -> bool {
    let fwd = forward(side);
    match variant {
        // The Pawn attacks diagonally forward (even though it advances straight).
        Variant::Chess => hits(from, target, &[(-1, fwd), (1, fwd)]),
        // The Fu attacks straight (it captures straight).
        Variant::Ogi => hits(from, target, &[(0, fwd)]),
        // The Soldier attacks straight, and sideways under the river marker.
        Variant::Xiongqi => {
            hits(from, target, &[(0, fwd)]) || (enhanced && hits(from, target, &[(-1, 0), (1, 0)]))
        }
    }
}

/// True if one of the offsets, applied to `from`, reaches `target` on the board.
#[inline]
fn hits(from: Square, target: Square, offsets: &[(i8, i8)]) -> bool {
    offsets
        .iter()
        .any(|&(df, dr)| from.offset(df, dr) == Some(target))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{attacks, destinations};
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::Variant;
    use crate::movement::Occupancy;

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn occ<'a>(pieces: &'a [(&'a str, Occupancy)]) -> impl Fn(Square) -> Occupancy + 'a {
        move |s| {
            pieces
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map_or(Occupancy::Empty, |(_, o)| *o)
        }
    }

    fn empty(_: Square) -> Occupancy {
        Occupancy::Empty
    }

    // --- Pawn (chess) ---

    #[test]
    fn white_pawn_initial() {
        // e2, eligible for the double step, empty board.
        let d = destinations(Variant::Chess, Side::First, sq("e2"), true, empty);
        assert_eq!(d.len(), 2);
        assert!(d.contains(&sq("e3")));
        assert!(d.contains(&sq("e4")));
    }

    #[test]
    fn pawn_captures_diagonally_not_straight() {
        // Enemy ahead (e3) and diagonally (d3); friendly on f3.
        let board = occ(&[
            ("e3", Occupancy::Enemy),
            ("d3", Occupancy::Enemy),
            ("f3", Occupancy::Friendly),
        ]);
        let d = destinations(Variant::Chess, Side::First, sq("e2"), true, board);
        assert!(d.contains(&sq("d3")), "diagonal capture");
        assert!(!d.contains(&sq("e3")), "does not capture straight");
        assert!(!d.contains(&sq("e4")), "blocked, no double step");
        assert!(!d.contains(&sq("f3")), "friendly");
        assert_eq!(d.len(), 1);
    }

    #[test]
    fn ineligible_pawn_no_double_step() {
        let d = destinations(Variant::Chess, Side::First, sq("e3"), false, empty);
        assert_eq!(d, vec![sq("e4")]);
    }

    #[test]
    fn black_pawn_advances_downward() {
        let d = destinations(Variant::Chess, Side::Second, sq("e7"), true, empty);
        assert!(d.contains(&sq("e6")));
        assert!(d.contains(&sq("e5")));
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn pawn_capture_no_wraparound_on_file_a() {
        // a2: the left diagonal (df = -1) is off the board; only the right
        // diagonal (b3) exists. Confirms no wraparound to file h.
        let board = occ(&[("b3", Occupancy::Enemy), ("h3", Occupancy::Enemy)]);
        let d = destinations(Variant::Chess, Side::First, sq("a2"), false, board);
        assert!(d.contains(&sq("b3")), "right diagonal capture");
        assert!(!d.contains(&sq("h3")), "no wraparound to file h");
        assert_eq!(d.len(), 2); // a3 (straight) + b3 (diagonal capture)
    }

    #[test]
    fn pawn_capture_no_wraparound_on_file_h() {
        // h2: the right diagonal (df = +1) is off the board; only the left
        // diagonal (g3) exists. Confirms no wraparound to file a.
        let board = occ(&[("g3", Occupancy::Enemy), ("a3", Occupancy::Enemy)]);
        let d = destinations(Variant::Chess, Side::First, sq("h2"), false, board);
        assert!(d.contains(&sq("g3")), "left diagonal capture");
        assert!(!d.contains(&sq("a3")), "no wraparound to file a");
        assert_eq!(d.len(), 2); // h3 (straight) + g3 (diagonal capture)
    }

    // --- Fu (ōgi) ---

    #[test]
    fn fu_advances_and_captures_straight() {
        // One square, never two — whatever the state passed.
        for enhanced in [false, true] {
            let d = destinations(Variant::Ogi, Side::First, sq("f3"), enhanced, empty);
            assert_eq!(d, vec![sq("f4")]);
        }

        // Enemy straight ahead: capture.
        let board = occ(&[("f5", Occupancy::Enemy)]);
        let d2 = destinations(Variant::Ogi, Side::First, sq("f4"), false, board);
        assert_eq!(d2, vec![sq("f5")]);
    }

    // --- Soldier (xiongqi) ---

    #[test]
    fn soldier_without_the_river_marker_one_square_straight() {
        // `S`, the Soldier before its river: one square forward, never two,
        // never sideways.
        for from in ["e3", "e4"] {
            let d = destinations(Variant::Xiongqi, Side::First, sq(from), false, empty);
            assert_eq!(d.len(), 1, "{from}");
            assert_eq!(d.first().map(|s| s.file()), Some(4));
        }
        assert_eq!(
            destinations(Variant::Xiongqi, Side::First, sq("e3"), false, empty),
            vec![sq("e4")]
        );
        // The second player's marches the other way.
        for from in ["e6", "e5"] {
            let d = destinations(Variant::Xiongqi, Side::Second, sq(from), false, empty);
            assert_eq!(d.len(), 1, "{from}");
        }
        assert_eq!(
            destinations(Variant::Xiongqi, Side::Second, sq("e6"), false, empty),
            vec![sq("e5")]
        );
    }

    #[test]
    fn the_river_is_in_the_marker_not_in_the_rank() {
        // The sideways step is the possibility of the token `+S`, wherever
        // the Soldier stands: this module reads no rank. The canonicalizer
        // makes rank and marker agree (`canonicalize::river_marker`).
        for from in ["e3", "e4", "e5", "e6", "e7"] {
            let plain = destinations(Variant::Xiongqi, Side::First, sq(from), false, empty);
            assert_eq!(plain.len(), 1, "S on {from}");
            let marked = destinations(Variant::Xiongqi, Side::First, sq(from), true, empty);
            assert_eq!(marked.len(), 3, "+S on {from}");
            let target = sq(from).offset(-1, 0).expect("the d-file");
            assert!(!attacks(
                Variant::Xiongqi,
                Side::First,
                sq(from),
                false,
                target
            ));
            assert!(attacks(
                Variant::Xiongqi,
                Side::First,
                sq(from),
                true,
                target
            ));
        }
        // And never two squares ahead: the `+` of a Soldier is no double step.
        let d = destinations(Variant::Xiongqi, Side::First, sq("e3"), true, empty);
        assert!(!d.contains(&sq("e5")));
    }

    #[test]
    fn soldier_captures_straight_ahead() {
        let board = occ(&[("e4", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e3"), false, board);
        assert_eq!(d, vec![sq("e4")]);
        let board = occ(&[("e4", Occupancy::Friendly)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e3"), false, board);
        assert!(d.is_empty());
    }

    #[test]
    fn soldier_past_the_river_gains_sideways() {
        // `+S` on e5: river crossed.
        let board = occ(&[("f5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e5"), true, board);
        assert!(d.contains(&sq("e6")), "straight");
        assert!(d.contains(&sq("d5")), "left sideways (empty)");
        assert!(d.contains(&sq("f5")), "right sideways (capture)");
        assert_eq!(d.len(), 3);
        // The second player's, on rank 4.
        let d = destinations(Variant::Xiongqi, Side::Second, sq("e4"), true, empty);
        assert_eq!(d.len(), 3);
        assert!(d.contains(&sq("e3")) && d.contains(&sq("d4")) && d.contains(&sq("f4")));
    }

    #[test]
    fn soldier_never_moves_diagonally_nor_backward() {
        let board = occ(&[
            ("d6", Occupancy::Enemy),
            ("f6", Occupancy::Enemy),
            ("d4", Occupancy::Enemy),
            ("e4", Occupancy::Enemy),
            ("f4", Occupancy::Enemy),
        ]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e5"), true, board);
        assert_eq!(d.len(), 3);
        for forbidden in ["d6", "f6", "d4", "e4", "f4"] {
            assert!(!d.contains(&sq(forbidden)), "{forbidden}");
        }
    }

    #[test]
    fn soldier_on_its_last_rank_moves_sideways_only() {
        let board = occ(&[("d8", Occupancy::Enemy), ("f8", Occupancy::Friendly)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e8"), true, board);
        assert_eq!(d, vec![sq("d8")], "a capture aside, the friend blocks");
        let d = destinations(Variant::Xiongqi, Side::First, sq("e8"), true, empty);
        assert_eq!(d.len(), 2);
        assert!(d.contains(&sq("d8")) && d.contains(&sq("f8")));
        // In a corner it has one move left.
        let d = destinations(Variant::Xiongqi, Side::Second, sq("a1"), true, empty);
        assert_eq!(d, vec![sq("b1")]);
        // It attacks along the rank, and nothing else.
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e8"),
            true,
            sq("d8")
        ));
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e8"),
            true,
            sq("f8")
        ));
        assert!(!attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e8"),
            true,
            sq("e7")
        ));
    }

    #[test]
    fn soldier_sideways_no_wraparound_on_file_a() {
        // `+S` on a5: the left sideways step (df = -1) is off the board; only
        // the right sideways step (b5) exists. Confirms no wraparound to
        // file h.
        let board = occ(&[("b5", Occupancy::Enemy), ("h5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("a5"), true, board);
        assert!(d.contains(&sq("b5")), "right sideways capture");
        assert!(!d.contains(&sq("h5")), "no wraparound to file h");
        assert_eq!(d.len(), 2); // a6 (straight) + b5 (sideways capture)
    }

    #[test]
    fn soldier_sideways_no_wraparound_on_file_h() {
        // `+S` on h5: the right sideways step (df = +1) is off the board;
        // only the left sideways step (g5) exists. Confirms no wraparound to
        // file a.
        let board = occ(&[("g5", Occupancy::Enemy), ("a5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("h5"), true, board);
        assert!(d.contains(&sq("g5")), "left sideways capture");
        assert!(!d.contains(&sq("a5")), "no wraparound to file a");
        assert_eq!(d.len(), 2); // h6 (straight) + g5 (sideways capture)
    }

    // --- Attacks ---

    #[test]
    fn attacks_by_variant() {
        // Pawn: forward diagonals, whatever its state.
        for enhanced in [false, true] {
            assert!(attacks(
                Variant::Chess,
                Side::First,
                sq("e4"),
                enhanced,
                sq("d5")
            ));
            assert!(attacks(
                Variant::Chess,
                Side::First,
                sq("e4"),
                enhanced,
                sq("f5")
            ));
            assert!(!attacks(
                Variant::Chess,
                Side::First,
                sq("e4"),
                enhanced,
                sq("e5")
            ));
            assert!(!attacks(
                Variant::Chess,
                Side::First,
                sq("e4"),
                enhanced,
                sq("d4")
            ));
        }

        // Fu: straight.
        assert!(attacks(
            Variant::Ogi,
            Side::First,
            sq("e4"),
            false,
            sq("e5")
        ));
        assert!(!attacks(
            Variant::Ogi,
            Side::First,
            sq("e4"),
            false,
            sq("d5")
        ));
        assert!(!attacks(
            Variant::Ogi,
            Side::First,
            sq("e4"),
            true,
            sq("d4")
        ));

        // Soldier before the river, `S`: straight only.
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e4"),
            false,
            sq("e5")
        ));
        assert!(!attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e4"),
            false,
            sq("d4")
        ));
        assert!(!attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e4"),
            false,
            sq("d5")
        ));
        // Soldier past the river, `+S`: straight + sideways.
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e5"),
            true,
            sq("e6")
        ));
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e5"),
            true,
            sq("d5")
        ));
        assert!(attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e5"),
            true,
            sq("f5")
        ));
        assert!(!attacks(
            Variant::Xiongqi,
            Side::First,
            sq("e5"),
            true,
            sq("d6")
        ));
    }
}
