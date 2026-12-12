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
//! | Soldier | 1 straight (empty or capture); **+ 1 sideways** past the river | none | where it moves |
//!
//! The Soldier never moves diagonally nor backward. Past the river — `first`
//! when the internal rank ≥ 4 (board ranks 5–8), `second` ≤ 3 (board ranks
//! 1–4) — it gains one step sideways, to move or to capture; on its last
//! rank, where no square lies ahead, the sideways step is all it has
//! (`rules-of-xiongqi.md` § Soldier).
//!
//! **En passant** capture is not produced here (it depends on the enemy Pawn's
//! `-P` state and belongs to `legality::en_passant`). Likewise, promotion is
//! handled by `legality`.

use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::Variant;
use crate::movement::{forward, Occupancy};

/// True if a Soldier of side `side` standing on `from` has crossed the river
/// (and thus gains the sideways step). Also consulted by
/// [`crate::legality::en_passant`] as a defense-in-depth gate on the Soldier's
/// sideways en-passant capture.
#[inline]
pub(crate) const fn crossed_river(side: Side, from: Square) -> bool {
    match side {
        Side::First => from.rank() >= 4,
        Side::Second => from.rank() <= 3,
    }
}

/// Squares reachable as a move by a foot-soldier (en passant excluded).
///
/// `enhanced` is the state `+` of the token. It is the eligibility for the
/// double step in the variant that has one — chess ([`Variant::double_steps`])
/// — and is not read for the others: a Fu's `+` is its promotion, which makes
/// it another piece, and a Soldier bears none.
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
            // Advances and captures straight; sideways step/capture past the
            // river — all it has on its last rank, where nothing lies ahead.
            forward_run(from, fwd, double, true, &occupancy, &mut out);
            if crossed_river(side, from) {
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
/// pattern, independent of occupancy since it is a single step).
#[must_use]
pub fn attacks(variant: Variant, side: Side, from: Square, target: Square) -> bool {
    let fwd = forward(side);
    match variant {
        // The Pawn attacks diagonally forward (even though it advances straight).
        Variant::Chess => hits(from, target, &[(-1, fwd), (1, fwd)]),
        // The Fu attacks straight (it captures straight).
        Variant::Ogi => hits(from, target, &[(0, fwd)]),
        // The Soldier attacks straight, and sideways past the river.
        Variant::Xiongqi => {
            hits(from, target, &[(0, fwd)])
                || (crossed_river(side, from) && hits(from, target, &[(-1, 0), (1, 0)]))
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
    fn soldier_before_the_river_one_square_straight() {
        // e3, its starting rank, and e4: not past the river yet — one square
        // forward, never two (whatever the state passed), never sideways.
        for from in ["e3", "e4"] {
            for enhanced in [false, true] {
                let d = destinations(Variant::Xiongqi, Side::First, sq(from), enhanced, empty);
                assert_eq!(d.len(), 1, "{from}");
                assert_eq!(d.first().map(|s| s.file()), Some(4));
            }
        }
        assert_eq!(
            destinations(Variant::Xiongqi, Side::First, sq("e3"), false, empty),
            vec![sq("e4")]
        );
        // The second player's river is the mirror: ranks 8–5 are before it.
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
        // e5 (internal rank 4): river crossed.
        let board = occ(&[("f5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e5"), false, board);
        assert!(d.contains(&sq("e6")), "straight");
        assert!(d.contains(&sq("d5")), "left sideways (empty)");
        assert!(d.contains(&sq("f5")), "right sideways (capture)");
        assert_eq!(d.len(), 3);
        // The second player's, on rank 4.
        let d = destinations(Variant::Xiongqi, Side::Second, sq("e4"), false, empty);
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
        let d = destinations(Variant::Xiongqi, Side::First, sq("e5"), false, board);
        assert_eq!(d.len(), 3);
        for forbidden in ["d6", "f6", "d4", "e4", "f4"] {
            assert!(!d.contains(&sq(forbidden)), "{forbidden}");
        }
    }

    #[test]
    fn soldier_on_its_last_rank_moves_sideways_only() {
        let board = occ(&[("d8", Occupancy::Enemy), ("f8", Occupancy::Friendly)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("e8"), false, board);
        assert_eq!(d, vec![sq("d8")], "a capture aside, the friend blocks");
        let d = destinations(Variant::Xiongqi, Side::First, sq("e8"), false, empty);
        assert_eq!(d.len(), 2);
        assert!(d.contains(&sq("d8")) && d.contains(&sq("f8")));
        // In a corner it has one move left.
        let d = destinations(Variant::Xiongqi, Side::Second, sq("a1"), false, empty);
        assert_eq!(d, vec![sq("b1")]);
        // It attacks along the rank, and nothing else.
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e8"), sq("d8")));
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e8"), sq("f8")));
        assert!(!attacks(Variant::Xiongqi, Side::First, sq("e8"), sq("e7")));
    }

    #[test]
    fn soldier_sideways_no_wraparound_on_file_a() {
        // a5 (past the river): the left sideways step (df = -1) is off the
        // board; only the right sideways step (b5) exists. Confirms no
        // wraparound to file h.
        let board = occ(&[("b5", Occupancy::Enemy), ("h5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("a5"), false, board);
        assert!(d.contains(&sq("b5")), "right sideways capture");
        assert!(!d.contains(&sq("h5")), "no wraparound to file h");
        assert_eq!(d.len(), 2); // a6 (straight) + b5 (sideways capture)
    }

    #[test]
    fn soldier_sideways_no_wraparound_on_file_h() {
        // h5 (past the river): the right sideways step (df = +1) is off the
        // board; only the left sideways step (g5) exists. Confirms no
        // wraparound to file a.
        let board = occ(&[("g5", Occupancy::Enemy), ("a5", Occupancy::Enemy)]);
        let d = destinations(Variant::Xiongqi, Side::First, sq("h5"), false, board);
        assert!(d.contains(&sq("g5")), "left sideways capture");
        assert!(!d.contains(&sq("a5")), "no wraparound to file a");
        assert_eq!(d.len(), 2); // h6 (straight) + g5 (sideways capture)
    }

    // --- Attacks ---

    #[test]
    fn attacks_by_variant() {
        // Pawn: forward diagonals.
        assert!(attacks(Variant::Chess, Side::First, sq("e4"), sq("d5")));
        assert!(attacks(Variant::Chess, Side::First, sq("e4"), sq("f5")));
        assert!(!attacks(Variant::Chess, Side::First, sq("e4"), sq("e5")));

        // Fu: straight.
        assert!(attacks(Variant::Ogi, Side::First, sq("e4"), sq("e5")));
        assert!(!attacks(Variant::Ogi, Side::First, sq("e4"), sq("d5")));

        // Soldier before the river: straight only.
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e4"), sq("e5")));
        assert!(!attacks(Variant::Xiongqi, Side::First, sq("e4"), sq("d4")));
        assert!(!attacks(Variant::Xiongqi, Side::First, sq("e4"), sq("d5")));
        // Soldier past the river: straight + sideways.
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e5"), sq("e6")));
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e5"), sq("d5")));
        assert!(attacks(Variant::Xiongqi, Side::First, sq("e5"), sq("f5")));
    }
}
