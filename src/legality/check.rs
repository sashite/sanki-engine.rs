//! Check detection — the foundation of legality.
//!
//! Two primitives, deliberately isolated because reused by several consumers:
//! the self-check filter ([`crate::legality::self_check`]), checkmate
//! ([`crate::terminal`]), castling legality (squares traversed) and *uchifuzume*
//! (mate by foot-soldier drop).
//!
//! The module is **decoupled from `Position`**: it operates on a `piece_at`
//! closure and the opponent's variant, which makes it pure and testable.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::VariantAssignment;
use crate::movement::attack::is_threatened;

/// Locates the square of side `side`'s royal, if it is present on the board.
///
/// A well-formed position has exactly one royal per side; we return the first
/// occurrence in [`Square::all`] order. `None` signals the absence of a royal for
/// that side — a case the caller interprets according to context (malformed
/// position).
#[inline]
#[must_use]
pub fn royal_square(side: Side, piece_at: impl Fn(Square) -> Option<Piece>) -> Option<Square> {
    Square::all().find(|&square| match piece_at(square) {
        Some(piece) => piece.is_royal() && piece.belongs_to(side),
        None => false,
    })
}

/// True if side `side`'s royal is in check: its square is **threatened** by
/// the other side — attacked by at least one enemy piece, or faced by an
/// enemy royal that has the face (*Kernel — Sanki* §I.3).
///
/// `variants` is the pairing's assignment: each attacker attacks by the variant
/// of its style, and a royal has the face when its variant gives it one (see
/// [`crate::movement::attack`]). Between a xiongqi King and a chess or an ōgi
/// King the face is one-sided; between two xiongqi Kings it is mutual, and
/// both sides are then in check at once. With no
/// royal for `side`, returns `false`: there is no royal to put in check. Callers
/// that must distinguish this case (malformed position) use [`royal_square`]
/// first.
#[inline]
#[must_use]
pub fn in_check(
    side: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    match royal_square(side, &piece_at) {
        Some(royal) => is_threatened(royal, side.flip(), variants, &piece_at),
        None => false,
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

    use super::{in_check, royal_square};
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    /// The same-variant pairings these tests are played in.
    const CHESS: VariantAssignment = VariantAssignment::mirror(Variant::Chess);
    const XIONGQI: VariantAssignment = VariantAssignment::mirror(Variant::Xiongqi);

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN"))
    }

    fn board<'a>(squares: &'a [(&'a str, &'a str)]) -> impl Fn(Square) -> Option<Piece> + 'a {
        move |s| {
            squares
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map(|(_, tok)| piece(tok))
        }
    }

    #[test]
    fn royal_locates_the_right_side() {
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert_eq!(royal_square(Side::First, &b), Some(sq("e1")));
        assert_eq!(royal_square(Side::Second, &b), Some(sq("e8")));
    }

    #[test]
    fn royal_absent() {
        let b = board(&[("e1", "K^")]);
        assert_eq!(royal_square(Side::Second, &b), None);
        // No royal -> not in check.
        assert!(!in_check(Side::Second, CHESS, &b));
    }

    #[test]
    fn check_by_rook_on_open_line() {
        let b = board(&[("e1", "K^"), ("e8", "r")]);
        assert!(in_check(Side::First, CHESS, &b));
        // Interposition: the check disappears.
        let b2 = board(&[("e1", "K^"), ("e8", "r"), ("e4", "P")]);
        assert!(!in_check(Side::First, CHESS, &b2));
    }

    #[test]
    fn check_by_knight() {
        let b = board(&[("e1", "K^"), ("f3", "n")]);
        assert!(in_check(Side::First, CHESS, &b));
    }

    #[test]
    fn check_by_pawn_diagonally() {
        // Enemy pawn (Second) on d2: it attacks c1 and e1 (forward = -rank).
        let b = board(&[("e1", "K^"), ("d2", "p")]);
        assert!(in_check(Side::First, CHESS, &b));
        // An enemy pawn straight ahead (e2) does NOT give check (diagonal capture).
        let b2 = board(&[("e1", "K^"), ("e2", "p")]);
        assert!(!in_check(Side::First, CHESS, &b2));
    }

    #[test]
    fn the_face_is_mutual_between_two_xiongqi_kings() {
        // Two Kings on the open e-file: each is in check from the other.
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert!(in_check(Side::First, XIONGQI, &b));
        assert!(in_check(Side::Second, XIONGQI, &b));
        // And on an open rank, at any distance.
        let b = board(&[("a4", "K^"), ("h4", "k^")]);
        assert!(in_check(Side::First, XIONGQI, &b));
        assert!(in_check(Side::Second, XIONGQI, &b));
        // An interposed piece of either side cuts the line. We pick a Bear: it
        // closes the file without itself threatening it (a Chariot, by
        // contrast, would give check from e5).
        for blocker in ["b", "B"] {
            let squares = [("e1", "K^"), ("e8", "k^"), ("e5", blocker)];
            let b2 = board(&squares);
            assert!(!in_check(Side::First, XIONGQI, &b2));
            assert!(!in_check(Side::Second, XIONGQI, &b2));
        }
        // Not on a diagonal.
        let b = board(&[("a1", "K^"), ("h8", "k^")]);
        assert!(!in_check(Side::First, XIONGQI, &b));
    }

    #[test]
    fn the_face_is_one_sided_against_chess_and_ogi() {
        for other in [Variant::Chess, Variant::Ogi] {
            // Xiongqi first: the other King is in check, the xiongqi King is
            // not.
            let pairing = VariantAssignment::new(Variant::Xiongqi, other);
            let b = board(&[("e1", "K^"), ("e8", "k^")]);
            assert!(in_check(Side::Second, pairing, &b), "{other:?}");
            assert!(!in_check(Side::First, pairing, &b), "{other:?}");
            // Xiongqi second: the same, mirrored.
            let pairing = VariantAssignment::new(other, Variant::Xiongqi);
            assert!(in_check(Side::First, pairing, &b), "{other:?}");
            assert!(!in_check(Side::Second, pairing, &b), "{other:?}");
        }
        // No face between chess and ōgi, nor within either.
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        for pairing in [
            CHESS,
            VariantAssignment::mirror(Variant::Ogi),
            VariantAssignment::new(Variant::Chess, Variant::Ogi),
        ] {
            assert!(!in_check(Side::First, pairing, &b));
            assert!(!in_check(Side::Second, pairing, &b));
        }
    }

    #[test]
    fn check_by_cannon_needs_exactly_one_screen() {
        let b = board(&[("e1", "K^"), ("e8", "c"), ("a8", "k^")]);
        assert!(!in_check(Side::First, XIONGQI, &b), "no screen");
        let b = board(&[("e1", "K^"), ("e8", "c"), ("e4", "S"), ("a8", "k^")]);
        assert!(in_check(Side::First, XIONGQI, &b), "one screen");
        let b = board(&[
            ("e1", "K^"),
            ("e8", "c"),
            ("e4", "S"),
            ("e6", "s"),
            ("a8", "k^"),
        ]);
        assert!(!in_check(Side::First, XIONGQI, &b), "two screens");
    }
}
