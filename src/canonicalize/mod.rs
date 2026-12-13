//! Canonicalization: recomposes the transient board markers on the position
//! produced by a ply, so that the FEEN the kernel returns is canonical.
//!
//! [`canonicalize`] is the layer's entry point. It threads the position through
//! the five marker recompositions in a fixed order (*Kernel — Sanki* §I.7).
//! Three are pure functions of the board ([`river_marker`], [`double_step`])
//! or of the board and the side to move ([`check_marker`]); the other two also
//! need the ply's [`Effect`] ([`en_passant_flag`], [`castling_rights`]).
//!
//! [`river_marker`] comes **first**, because the others read what it writes: a
//! xiongqi Soldier's possibilities, and so the squares it attacks, are those
//! of its token — the sideways step is listed under `+S` alone — and the
//! royal markers, the en passant window and the castling rights all read
//! attacks. On the position a ply has produced it is [`check_marker`] that
//! this decides — the Soldier that crosses its river gives check sideways as
//! `+S` —: the one Soldier a ply leaves without its marker stands where the
//! two others do not read it.
//!
//! One more precedence carries weight: [`check_marker`] runs **before**
//! [`castling_rights`]. Castling is listed under the royal's plain key, so
//! the castling probe refuses a royal written `-K^`
//! ([`crate::legality::castling`]) — and after apply a King whose check the
//! ply has just parried still bears that `-`. The threat itself is read on
//! the relation either way; it is the stale marker that must be gone.
//!
//! Nothing else in the order matters. [`double_step`] and
//! [`en_passant_flag`] read no marker that one of the three others has
//! changed on this ply, and write none that these read. And the two commute:
//! [`double_step`] stands before [`en_passant_flag`] by convention — the `+`
//! of the foot-soldier that has just double-stepped is stripped, then its
//! `-` considered —, and the other way round the `-` is written in place of
//! the `+`, and a `+` left where no window opens is stripped all the same.
//! `tests/canonical_order.rs` measures it:
//! of the 120 orders of the five recompositions, the twenty that keep the two
//! precedences — the river marker before the royal markers, the royal
//! markers before the castling rights — give the canonical position on every
//! ply of random play in the nine seatings, and each of the hundred others
//! gives another on some ply.
//!
//! A recomposition is **skipped** in a pairing it does not concern, where it
//! would return the position as it is: the river marker without a river
//! ([`river_marker::concerns`]), the double-step marker and the en passant
//! window without a foot-soldier that double-steps
//! ([`double_step::concerns`], [`en_passant_flag::concerns`]), the castling
//! rights without a variant that castles ([`castling_rights::concerns`]) —
//! chess alone double-steps and castles, xiongqi alone has a river. The
//! royal markers concern every pairing.

pub mod castling_rights;
pub mod check_marker;
pub mod double_step;
pub mod en_passant_flag;
pub mod river_marker;

use crate::apply::Effect;
use crate::position::{Position, PositionError};
use sashite_qi::Error as QiError;

/// Recomposes every transient marker on `position` — the board resulting from
/// applying `effect` — and returns the canonical next position.
///
/// `effect` is the ply just applied; it is consulted by the en passant and
/// castling recompositions, which depend on what moved.
///
/// # Errors
/// Forwards any [`CanonicalizeError`] raised by an underlying recomposition;
/// none occurs on a well-formed Sanki position.
pub fn canonicalize(position: &Position, effect: &Effect) -> Result<Position, CanonicalizeError> {
    // A recomposition that does not concern the pairing would return the
    // position as it is: it is not walked, nor copied, for nothing.
    let variants = position.variants();
    let crossed;
    let position = if river_marker::concerns(variants) {
        crossed = river_marker::recompose(position)?;
        &crossed
    } else {
        position
    };
    let mut position = check_marker::recompose(position)?;
    if double_step::concerns(variants) {
        position = double_step::recompose(&position)?;
    }
    if en_passant_flag::concerns(variants) {
        position = en_passant_flag::recompose(&position, effect)?;
    }
    if castling_rights::concerns(variants) {
        position = castling_rights::recompose(&position, effect)?;
    }
    Ok(position)
}

/// Failure of a marker recomposition.
///
/// As in [`crate::apply`], these cases denote a broken internal invariant rather
/// than an illegal move: a recomposition only rewrites the `+`/`-` state of
/// tokens already on the board, so on a well-formed input none of them occurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalizeError {
    /// A `Qi` board transformation failed (index, cardinality).
    Qi(QiError),
    /// The resulting position no longer has Sanki styles — unreachable, as
    /// styles are invariant across a game and markers leave them untouched.
    Position(PositionError),
}

impl core::fmt::Display for CanonicalizeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Qi(e) => write!(f, "position transformation refused: {e}"),
            Self::Position(e) => write!(f, "resulting position is not Sanki: {e}"),
        }
    }
}

impl core::error::Error for CanonicalizeError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Qi(e) => Some(e),
            Self::Position(e) => Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::canonicalize;
    use crate::apply::Effect;
    use crate::domain::piece::Piece;
    use crate::domain::square::Square;
    use crate::position::Position;
    use sashite_epin::Identifier as Epin;

    fn pos(feen: &str) -> Position {
        Position::parse(feen).expect("valid Sanki FEEN")
    }

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN token"))
    }

    fn token_at(position: &Position, square: &str) -> Option<String> {
        position.piece_at(sq(square)).map(|p| p.to_string())
    }

    fn board_move(from: &str, to: &str, placed: &str) -> Effect {
        Effect::Board {
            from: sq(from),
            to: sq(to),
            placed: piece(placed),
            captured: None,
        }
    }

    #[test]
    fn a_recomposition_concerns_the_pairings_of_its_variant_whichever_its_seat() {
        use super::{castling_rights, double_step, en_passant_flag, river_marker};
        use crate::domain::variant::{Variant, VariantAssignment};
        let all = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
        for first in all {
            for second in all {
                let variants = VariantAssignment::new(first, second);
                // Chess alone double-steps and castles; xiongqi alone has a
                // river.
                let chess = first == Variant::Chess || second == Variant::Chess;
                let xiongqi = first == Variant::Xiongqi || second == Variant::Xiongqi;
                assert_eq!(double_step::concerns(variants), chess, "{variants:?}");
                assert_eq!(en_passant_flag::concerns(variants), chess, "{variants:?}");
                assert_eq!(castling_rights::concerns(variants), chess, "{variants:?}");
                assert_eq!(river_marker::concerns(variants), xiongqi, "{variants:?}");
            }
        }
    }

    #[test]
    fn capturable_double_step_becomes_minus_p() {
        // Post-apply: the moving pawn still carries `+P` on its destination square.
        // `double_step` strips the `+`, then `en_passant_flag` sets `-` because the
        // e.p. capture (d4→e3) is legal: the canonical result is `-P`.
        let p = pos("4k^3/8/8/8/3p+P3/8/8/4K^3 / w/W");
        let after = canonicalize(&p, &board_move("e2", "e4", "+P")).expect("canonicalization");
        assert_eq!(
            token_at(&after, "e4"),
            Some("-P".to_owned()),
            "double step capturable e.p."
        );
    }

    #[test]
    fn check_and_castling_right_recomposed_together() {
        // A white Rook arrives on a8 and puts the black King in check; the white
        // King keeps a performable castling. `check_marker` sets `-k^`, `castling`
        // confirms `+R` — both in the same pass.
        let p = pos("R3k^3/8/8/8/8/8/8/4K^2+R / w/W");
        let after = canonicalize(&p, &board_move("a1", "a8", "R")).expect("canonicalization");
        assert_eq!(
            token_at(&after, "e8"),
            Some("-k^".to_owned()),
            "black king in check"
        );
        assert_eq!(
            token_at(&after, "h1"),
            Some("+R".to_owned()),
            "white castling performable"
        );
    }

    #[test]
    fn the_river_marker_is_set_on_the_ply_that_crosses() {
        // Post-apply: the Soldier that stepped d4→d5 still reads `S` on its
        // destination square, past its river. The canonical result is `+S`;
        // the Soldier that stepped e3→e4, before the river, stays `S`.
        let p = pos("7k^/8/8/3S4/8/8/8/4K^3 / c/C");
        let after = canonicalize(&p, &board_move("d4", "d5", "S")).expect("canonicalization");
        assert_eq!(after.to_feen(), "7k^/8/8/3+S4/8/8/8/4K^3 / c/C");
        let p = pos("7k^/8/8/8/4S3/8/8/3K^4 / c/C");
        let after = canonicalize(&p, &board_move("e3", "e4", "S")).expect("canonicalization");
        assert_eq!(after.to_feen(), "7k^/8/8/8/4S3/8/8/3K^4 / c/C");
    }

    #[test]
    fn the_river_marker_is_recomposed_before_the_check_it_gives() {
        // The Soldier that crosses onto d5 attacks c5 sideways — as `+S`, the
        // token under which that capture is listed. The river marker comes
        // first, and the royal marker reads it: `-k^` on the same pass.
        let p = pos("8/8/8/2k^S4/8/8/8/4K^3 / c/C");
        let after = canonicalize(&p, &board_move("d4", "d5", "S")).expect("canonicalization");
        assert_eq!(after.to_feen(), "8/8/8/2-k^+S4/8/8/8/4K^3 / c/C");
        // The second seat's Soldier, crossing onto rank 4.
        let p = pos("8/8/8/8/2K^s4/8/8/4k^3 / C/c");
        let after = canonicalize(&p, &board_move("d5", "d4", "s")).expect("canonicalization");
        assert_eq!(after.to_feen(), "8/8/8/8/2-K^+s4/8/8/4k^3 / C/c");
        // Without the crossing there is no check to mark: a Soldier before
        // its river beside the King attacks ahead alone.
        let p = pos("8/8/8/2K^s4/8/8/8/4k^3 / C/c");
        let after = canonicalize(&p, &board_move("d6", "d5", "s")).expect("canonicalization");
        assert_eq!(after.to_feen(), "8/8/8/2K^s4/8/8/8/4k^3 / C/c");
    }

    #[test]
    fn the_river_marker_is_recomposed_against_chess_too() {
        // One variant of the pairing has a river: its Soldier is marked,
        // and nothing of the other camp is touched.
        let p = pos("4k^3/+p7/8/3S4/8/8/8/K^7 / w/C");
        let after = canonicalize(&p, &board_move("d4", "d5", "S")).expect("canonicalization");
        assert_eq!(after.to_feen(), "4k^3/+p7/8/3+S4/8/8/8/K^7 / w/C");
        let p = pos("4k^3/8/8/8/3s4/8/+P7/K^7 / W/c");
        let after = canonicalize(&p, &board_move("d5", "d4", "s")).expect("canonicalization");
        assert_eq!(after.to_feen(), "4k^3/8/8/8/3+s4/8/+P7/K^7 / W/c");
    }

    #[test]
    fn the_royal_marker_is_recomposed_before_the_castling_right() {
        // Post-apply: the Bishop has just interposed on e2 against the Rook
        // e8, and the King still reads `-K^`. The royal marker is cleared
        // first, and the castling right — blocked while the King was in
        // check — is found performable on the same pass: `+R`.
        let p = pos("k^3r3/8/8/8/8/8/4B3/4-K^2-R / w/W");
        let after = canonicalize(&p, &board_move("d3", "e2", "B")).expect("canonicalization");
        assert_eq!(after.to_feen(), "k^3r3/8/8/8/8/8/4B3/4K^2+R / w/W");
    }

    #[test]
    fn both_royal_markers_are_set_by_the_face() {
        // The xiongqi King has just stepped onto the open e-file of the chess
        // King: `+k^` giving the check, `-K^` receiving it.
        let p = pos("4k^3/8/8/8/8/P7/8/4K^3 / W/c");
        let after = canonicalize(&p, &board_move("d8", "e8", "k^")).expect("canonicalization");
        assert_eq!(after.to_feen(), "4+k^3/8/8/8/8/P7/8/4-K^3 / W/c");
    }

    #[test]
    fn canonical_position_unchanged() {
        // Nothing to recompose (no marker, no check): identical FEEN.
        let feen = "4k^3/8/8/8/8/8/8/4K^3 / W/w";
        let after =
            canonicalize(&pos(feen), &board_move("a2", "a3", "P")).expect("canonicalization");
        assert_eq!(after.to_feen(), feen, "FEEN unchanged");
    }
}
