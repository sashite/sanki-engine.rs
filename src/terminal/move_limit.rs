//! The **100-half-move** rule (the FIDE 50-move rule, applied identically to the
//! three variants).
//!
//! If **50 full moves by each player** (100 half-moves) elapse without an
//! **irreversible** half-move, the game is **automatically** a draw
//! (`movelimit`) — no claim is involved. A half-move is irreversible
//! (*Kernel — Sanki* §I.8) when it **captures**, or when it is a board move of
//! an **unpromoted foot-soldier** (Pawn / Fu / Soldier) — **except** a move
//! that leaves the foot-soldier on its rank without capturing or promoting:
//! the xiongqi Soldier's sideways step can be stepped back, and a counter it
//! reset would never run out (`rules-of-xiongqi.md` § End of Game). A
//! promotion counts, the Soldier's along its last rank included.
//!
//! A **drop** does not reset the counter: it is not a *move* of a foot soldier
//! already on the board, and it does not capture. Callers therefore pass `None`
//! as the board move for a drop. The counter itself is maintained over the game
//! by the kernel/arbiter; this module provides the reset rule, the saturating
//! advance and the threshold.

use crate::domain::piece::Piece;
use crate::domain::square::Square;
use crate::domain::variant::VariantAssignment;
use crate::movement::kind::is_foot_soldier;

/// Number of half-moves at which the game is automatically drawn.
pub const HALF_MOVE_LIMIT: u32 = 100;

/// A board move as the move limit reads it: the piece that moved, read on the
/// source position (its identity **before** any promotion), its displacement,
/// and whether the move promoted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardMove {
    /// The piece that moved, as it stood on `from`.
    pub mover: Piece,
    /// Its origin square.
    pub from: Square,
    /// Its destination square.
    pub to: Square,
    /// Whether the move promoted it.
    pub promoted: bool,
}

impl BoardMove {
    /// True if the move left the piece **on its rank without promoting it** —
    /// the one foot-soldier move that is not irreversible unless it captures.
    #[inline]
    #[must_use]
    pub const fn steps_along_its_rank(&self) -> bool {
        self.from.rank() == self.to.rank() && !self.promoted
    }
}

/// True if this half-move resets the counter: a **capture**, or a board move of an
/// **unpromoted foot soldier** other than a step along its rank that does not
/// promote it.
///
/// `board_move` is the move **on the board**, or `None` for a **drop**; its
/// mover is a foot-soldier by what the pairing `variants` says it is — a Pawn,
/// a Fu or a Soldier, never a Tokin (`+F`) nor an ōgi Silver (`S`). `captured`
/// indicates whether the half-move captured a piece.
#[inline]
#[must_use]
pub fn clock_resets(
    variants: VariantAssignment,
    board_move: Option<BoardMove>,
    captured: bool,
) -> bool {
    captured
        || matches!(board_move, Some(mv)
            if is_foot_soldier(mv.mover, variants) && !mv.steps_along_its_rank())
}

/// Half-move counter **after** this half-move: 0 on a reset, otherwise the old
/// value incremented (saturating).
#[inline]
#[must_use]
pub fn advanced_clock(
    variants: VariantAssignment,
    current: u32,
    board_move: Option<BoardMove>,
    captured: bool,
) -> u32 {
    if clock_resets(variants, board_move, captured) {
        0
    } else {
        current.saturating_add(1)
    }
}

/// True if the counter reaches the limit — the `movelimit` draw is available.
#[inline]
#[must_use]
pub const fn limit_reached(half_moves: u32) -> bool {
    half_moves >= HALF_MOVE_LIMIT
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{advanced_clock, clock_resets, limit_reached, BoardMove, HALF_MOVE_LIMIT};
    use crate::domain::piece::Piece;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    const CHESS: VariantAssignment = VariantAssignment::mirror(Variant::Chess);
    const OGI: VariantAssignment = VariantAssignment::mirror(Variant::Ogi);
    const XIONGQI: VariantAssignment = VariantAssignment::mirror(Variant::Xiongqi);

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN"))
    }

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    /// A board move of `token` from `from` to `to`, not promoting.
    fn mv(token: &str, from: &str, to: &str) -> Option<BoardMove> {
        Some(BoardMove {
            mover: piece(token),
            from: sq(from),
            to: sq(to),
            promoted: false,
        })
    }

    /// The same, promoting.
    fn promotion(token: &str, from: &str, to: &str) -> Option<BoardMove> {
        mv(token, from, to).map(|m| BoardMove {
            promoted: true,
            ..m
        })
    }

    #[test]
    fn capture_resets() {
        // Capture by any piece (here a Rook): reset.
        assert!(clock_resets(CHESS, mv("R", "a1", "a8"), true));
        assert_eq!(advanced_clock(CHESS, 42, mv("R", "a1", "a8"), true), 0);
    }

    #[test]
    fn foot_soldier_move_resets() {
        for (variants, token, from, to) in [
            (CHESS, "P", "e4", "e5"),
            (CHESS, "+P", "e2", "e4"),
            (OGI, "f", "e6", "e5"),
            (XIONGQI, "S", "e3", "e4"),
            (XIONGQI, "+s", "e4", "e3"),
        ] {
            assert!(
                clock_resets(variants, mv(token, from, to), false),
                "{token}"
            );
        }
        assert_eq!(advanced_clock(CHESS, 42, mv("P", "e4", "e5"), false), 0);
    }

    #[test]
    fn non_foot_soldier_move_without_capture_increments() {
        assert!(!clock_resets(CHESS, mv("R", "a1", "a8"), false));
        assert_eq!(advanced_clock(CHESS, 42, mv("R", "a1", "a8"), false), 43);
        // The Tokin is no foot soldier: its move does not reset.
        assert!(!clock_resets(OGI, mv("+F", "e6", "e7"), false));
        assert_eq!(advanced_clock(OGI, 7, mv("+f", "e3", "e2"), false), 8);
    }

    #[test]
    fn a_foot_soldier_is_read_by_its_variant_not_by_its_letter() {
        // `S` is the Soldier of xiongqi and the Silver of ōgi.
        assert!(clock_resets(XIONGQI, mv("S", "e3", "e4"), false));
        assert!(!clock_resets(OGI, mv("S", "e3", "e4"), false));
        // Between ōgi and chess each piece is read in its own variant.
        let mixed = VariantAssignment::new(Variant::Ogi, Variant::Chess);
        assert!(clock_resets(mixed, mv("F", "e3", "e4"), false));
        assert!(clock_resets(mixed, mv("p", "e7", "e6"), false));
        assert!(!clock_resets(mixed, mv("+G", "e3", "e4"), false));
    }

    #[test]
    fn a_soldiers_sideways_step_does_not_reset() {
        // It can be stepped back: neither capturing nor promoting, it counts
        // like any other reversible move — past the river and on the last
        // rank alike.
        for (token, from, to) in [
            ("+S", "e5", "d5"),
            ("+S", "e5", "f5"),
            ("+S", "e8", "d8"),
            ("+s", "e4", "f4"),
            ("+s", "a1", "b1"),
        ] {
            assert!(
                !clock_resets(XIONGQI, mv(token, from, to), false),
                "{token} {from}-{to}"
            );
            assert_eq!(advanced_clock(XIONGQI, 42, mv(token, from, to), false), 43);
        }
        // Whoever the opponent is.
        for other in [Variant::Chess, Variant::Ogi] {
            let pairing = VariantAssignment::new(Variant::Xiongqi, other);
            assert!(!clock_resets(pairing, mv("+S", "e5", "d5"), false));
        }
    }

    #[test]
    fn a_soldier_past_its_river_is_a_foot_soldier_still() {
        // `+S` is a marker of position, not a promotion (*Kernel — Sanki*
        // §I.8): the forward move of the Soldier past its river resets the
        // counter as the one before it does.
        assert!(clock_resets(XIONGQI, mv("+S", "e5", "e6"), false));
        assert!(clock_resets(XIONGQI, mv("+s", "e4", "e3"), false));
        assert_eq!(advanced_clock(XIONGQI, 42, mv("+S", "e6", "e7"), false), 0);
        // The ply that crosses: the mover is read on the source position.
        assert!(clock_resets(XIONGQI, mv("S", "e4", "e5"), false));
        // Where the `+` is the promotion it makes another piece: `+S` is the
        // Promoted Silver in an ōgi camp, the Soldier in the xiongqi camp
        // opposite; and `+P` is a Pawn.
        let mixed = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert!(!clock_resets(mixed, mv("+S", "e5", "e6"), false));
        assert!(clock_resets(mixed, mv("+s", "e4", "e3"), false));
        assert!(clock_resets(CHESS, mv("+P", "e2", "e4"), false));
    }

    #[test]
    fn a_sideways_capture_or_promotion_resets() {
        // The capture aside — en passant on a chess Pawn among them.
        assert!(clock_resets(XIONGQI, mv("+S", "e5", "d5"), true));
        // The promotion taken by a step along the last rank.
        assert!(clock_resets(XIONGQI, promotion("+S", "e8", "d8"), false));
        assert!(clock_resets(XIONGQI, promotion("+s", "e1", "f1"), false));
        // The forward move onto the last rank, promoting or declining.
        assert!(clock_resets(XIONGQI, promotion("+S", "e7", "e8"), false));
        assert!(clock_resets(XIONGQI, mv("+S", "e7", "e8"), false));
    }

    #[test]
    fn a_step_along_the_rank_is_a_foot_soldiers_exception_alone() {
        // Another piece moving along its rank was never irreversible; and the
        // exception makes no capture reversible.
        assert!(!clock_resets(XIONGQI, mv("R", "a1", "h1"), false));
        assert!(clock_resets(XIONGQI, mv("R", "a1", "h1"), true));
    }

    #[test]
    fn drop_increments_without_reset() {
        // Drop: `None`, never a capture -> increments.
        assert!(!clock_resets(OGI, None, false));
        assert_eq!(advanced_clock(OGI, 42, None, false), 43);
    }

    #[test]
    fn threshold() {
        assert!(!limit_reached(99));
        assert!(limit_reached(HALF_MOVE_LIMIT));
        assert!(limit_reached(101));
    }

    #[test]
    fn saturating_advance() {
        assert_eq!(
            advanced_clock(CHESS, u32::MAX, mv("R", "a1", "a8"), false),
            u32::MAX
        );
    }
}
