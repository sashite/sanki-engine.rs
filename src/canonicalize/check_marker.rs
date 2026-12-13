//! Royal markers (`-K^`, `+K^`) recomposition.
//!
//! A royal bears at most one state marker, and the position alone says which
//! (*Kernel — Sanki* §I.7, A2):
//!
//! - **`-`**, the diminished prefix, when it is **in check** — its square is
//!   *threatened* by the opponent: attacked, or faced by a xiongqi King. The
//!   royal of each of the three variants is a King, and each bears it;
//! - **`+`**, the enhanced prefix, when it **gives the check of the face** —
//!   it is a royal that has the face (the xiongqi King,
//!   [`Variant::face`](crate::domain::variant::Variant::face)) and the enemy
//!   royal stands on its file or on its rank, every square between them
//!   empty ([`gives_face`]).
//!
//! Where **both** hold for one royal — which no position reached by legal
//! plies shows: both royals would be in check at once — the **side to move**
//! decides: the royal bears `+` if its side is to move, `-` if it is not.
//! Between a xiongqi King and a chess or an ōgi King the `+` is the xiongqi
//! King's alone, borne while the other bears `-`; between two xiongqi Kings on
//! an open line both conditions hold for both, and the King of the side to
//! move bears `+`, the other `-`.
//!
//! Both markers are purely transient: per the variant rules they are *cleared
//! and re-evaluated after each move*. This recomposition therefore re-derives
//! them from scratch on the resulting position — a **pure function of the
//! board and of the side to move**, needing neither the move that produced
//! the position nor any look-ahead, and robust to any stale marker left on
//! the input.
//!
//! **No marker decides a check**: check and royal safety are read on the
//! relations themselves ([`in_check`]), so that a royal bearing `+` under the
//! rule of the side to move is in check all the same. (One reader of a royal
//! marker remains, and it reads a table, not a check: castling is listed
//! under the royal's plain key, [`crate::legality::castling`] — which is why
//! this recomposition comes before
//! [`crate::canonicalize::castling_rights`].)
//!
//! One reading comes before this one: the river marker
//! ([`crate::canonicalize::river_marker`]). A xiongqi Soldier attacks
//! sideways as `+S` only, and a check is read on the tokens as they stand.

use crate::canonicalize::CanonicalizeError;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::legality::check::{in_check, royal_square};
use crate::movement::attack::gives_face;
use crate::position::{board, Position};
use sashite_epin::Identifier as Epin;

/// Returns `position` with each royal's state marker re-derived: diminished
/// (`-`) when that royal is in check, enhanced (`+`) when it gives the check
/// of the face, the side to move deciding where both hold, and normal
/// otherwise.
///
/// # Errors
/// - [`CanonicalizeError::Qi`] if applying the token rewrites fails;
/// - [`CanonicalizeError::Position`] if the rewritten position is not Sanki.
///
/// Both are unreachable on a well-formed Sanki position (see the type's docs).
pub fn recompose(position: &Position) -> Result<Position, CanonicalizeError> {
    let piece_at = |square: Square| position.piece_at(square);
    let variants = position.variants();
    let to_move = position.active_side();
    let mut changes: Vec<(usize, Option<Epin>)> = Vec::with_capacity(2);

    for side in [Side::First, Side::Second] {
        // No royal for this side: nothing to mark (a malformed input the caller
        // handles elsewhere).
        let Some(royal_sq) = royal_square(side, piece_at) else {
            continue;
        };
        let Some(royal) = piece_at(royal_sq) else {
            continue;
        };

        let checked = in_check(side, variants, piece_at);
        let facing = gives_face(royal_sq, variants, piece_at);

        // Rewrite only the state prefix, preserving letter, side, the terminal
        // `^` and the native/derived flag.
        let epin = royal.epin();
        let pin = epin.pin();
        let desired = epin.with_pin(match (checked, facing) {
            // One token, one marker: the side to move decides.
            (true, true) if side == to_move => pin.enhanced(),
            (true, _) => pin.diminished(),
            (false, true) => pin.enhanced(),
            (false, false) => pin.normalized(),
        });

        if desired != epin {
            changes.push((board::to_index(royal_sq), Some(desired)));
        }
    }

    if changes.is_empty() {
        return Ok(position.clone());
    }

    let qi = position
        .qi()
        .clone()
        .board_diff(changes)
        .map_err(CanonicalizeError::Qi)?;
    Position::new(qi).map_err(CanonicalizeError::Position)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::recompose;
    use crate::domain::square::Square;
    use crate::position::Position;

    fn pos(feen: &str) -> Position {
        Position::parse(feen).expect("valid Sanki FEEN")
    }

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn token_at(position: &Position, square: &str) -> Option<String> {
        position.piece_at(sq(square)).map(|p| p.to_string())
    }

    #[test]
    fn sets_marker_on_royal_in_check() {
        // White rook a8 checking the black King e8 along the rank; Black to move
        // (the side in check is the side to move).
        let p = pos("R3k^3/8/8/8/8/8/8/4K^3 / w/W");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(
            token_at(&after, "e8"),
            Some("-k^".to_owned()),
            "black king in check"
        );
        // The white King is not attacked: no marker.
        assert_eq!(token_at(&after, "e1"), Some("K^".to_owned()));
    }

    #[test]
    fn removes_stale_marker() {
        // White King marked `-K^` but with no attacker: the marker is removed.
        let p = pos("4k^3/8/8/8/8/8/8/4-K^3 / W/w");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(
            token_at(&after, "e1"),
            Some("K^".to_owned()),
            "stale marker removed"
        );
    }

    #[test]
    fn position_without_check_unchanged() {
        let feen = "4k^3/8/8/8/8/8/8/4K^3 / W/w";
        let after = recompose(&pos(feen)).expect("recomposition");
        assert_eq!(after.to_feen(), feen, "FEEN unchanged");
    }

    #[test]
    fn marks_the_xiongqi_king() {
        // Red King e1 in check from a black Chariot e8 on the open e-file;
        // xiongqi styles (`C`), Red to move.
        let p = pos("k^3r3/8/8/8/8/8/8/4K^3 / C/c");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(
            token_at(&after, "e1"),
            Some("-K^".to_owned()),
            "red king in check"
        );
        // The black King is not threatened.
        assert_eq!(token_at(&after, "a8"), Some("k^".to_owned()));
    }

    #[test]
    fn marks_the_king_a_xiongqi_king_faces_and_the_king_that_faces() {
        // The face is a check: the chess King on the open e-file of the
        // xiongqi King bears `-`; the xiongqi King, which gives that check
        // and which the chess King does not face, bears `+` — whichever
        // side is to move.
        for turn in ["w/C", "C/w"] {
            let p = pos(&format!("4k^3/8/8/8/8/8/8/4K^3 / {turn}"));
            let after = recompose(&p).expect("recomposition");
            assert_eq!(after.to_feen(), format!("4-k^3/8/8/8/8/8/8/4+K^3 / {turn}"));
        }
        // Along a rank, at any distance; and against an ōgi King.
        let p = pos("8/8/8/k^6K^/8/8/8/8 / j/C");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "8/8/8/-k^6+K^/8/8/8/8 / j/C");
        // The xiongqi King in the second seat.
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 / W/c");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "4+k^3/8/8/8/8/8/8/4-K^3 / W/c");
        // One piece between them, of either side: no check and no face, and
        // the stale markers are cleared.
        for blocker in ["+S", "p"] {
            let p = pos(&format!("4-k^3/8/8/4{blocker}3/8/8/8/4+K^3 / w/C"));
            let after = recompose(&p).expect("recomposition");
            assert_eq!(token_at(&after, "e8"), Some("k^".to_owned()), "{blocker}");
            assert_eq!(token_at(&after, "e1"), Some("K^".to_owned()), "{blocker}");
        }
        // Not on a common line: neither marker.
        let feen = "3k^4/8/8/8/8/8/8/4K^3 / w/C";
        assert_eq!(
            recompose(&pos(feen)).expect("recomposition").to_feen(),
            feen
        );
    }

    #[test]
    fn the_face_is_read_on_the_relation_whichever_piece_moved() {
        // The recomposition reads the board alone: the King that stepped
        // onto the line and the King whose own piece has just left it bear
        // the same `+`. Here the Chariot that stood on e4 is on a4.
        let p = pos("4k^3/8/8/8/R7/8/8/4K^3 / w/C");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "4-k^3/8/8/8/R7/8/8/4+K^3 / w/C");
    }

    #[test]
    fn a_king_in_check_that_does_not_face_bears_the_check_alone() {
        // The xiongqi King is attacked by a Rook; the chess King stands off
        // its lines: `-`, and nothing on the chess King.
        let p = pos("3k^4/8/8/8/8/8/8/r3K^3 / C/w");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "3k^4/8/8/8/8/8/8/r3-K^3 / C/w");
        // A stale `+` on it is replaced.
        let p = pos("3k^4/8/8/8/8/8/8/r3+K^3 / C/w");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(token_at(&after, "e1"), Some("-K^".to_owned()));
    }

    #[test]
    fn the_side_to_move_decides_between_the_two_markers() {
        // The xiongqi King faces the chess King and is itself attacked by a
        // Rook — a position no legal ply reaches: both royals are in check.
        // With the turn, the xiongqi King bears `+`; without it, `-`. The
        // chess King, which has no face, bears `-` either way.
        let board = "4k^3/8/8/8/8/8/8/r3K^3";
        let after = recompose(&pos(&format!("{board} / C/w"))).expect("recomposition");
        assert_eq!(after.to_feen(), "4-k^3/8/8/8/8/8/8/r3+K^3 / C/w");
        let after = recompose(&pos(&format!("{board} / w/C"))).expect("recomposition");
        assert_eq!(after.to_feen(), "4-k^3/8/8/8/8/8/8/r3-K^3 / w/C");
        // The marker decides no check: under `+` the King is in check all
        // the same.
        let marked = pos("4-k^3/8/8/8/8/8/8/r3+K^3 / C/w");
        assert!(crate::legality::check::in_check(
            crate::domain::side::Side::First,
            marked.variants(),
            |s| marked.piece_at(s)
        ));
    }

    #[test]
    fn between_two_xiongqi_kings_the_side_to_move_bears_the_plus() {
        // Unreachable — no ply may open such a line — but the recomposition
        // is a pure function of the board and of the side to move: the face
        // is mutual, each King is in check and each gives it, and the King of
        // the side to move bears `+`, the other `-`.
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 / C/c");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "4-k^3/8/8/8/8/8/8/4+K^3 / C/c");
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 / c/C");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "4+k^3/8/8/8/8/8/8/4-K^3 / c/C");
        // Whatever markers they came with.
        let p = pos("4+k^3/8/8/8/8/8/8/4-K^3 / C/c");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(after.to_feen(), "4-k^3/8/8/8/8/8/8/4+K^3 / C/c");
    }

    #[test]
    fn no_chess_or_ogi_royal_ever_bears_the_plus() {
        // Two chess Kings, two ōgi Kings, a chess and an ōgi King on an open
        // file: no face, no marker; and a stale `+` is removed.
        for styles in ["W/w", "J/j", "W/j", "j/W"] {
            let feen = format!("4k^3/8/8/8/8/8/8/4K^3 / {styles}");
            let after = recompose(&pos(&feen)).expect("recomposition");
            assert_eq!(after.to_feen(), feen);
            let stale = format!("4+k^3/8/8/8/8/8/8/4+K^3 / {styles}");
            let after = recompose(&pos(&stale)).expect("recomposition");
            assert_eq!(after.to_feen(), feen, "{styles}");
        }
        // The Jade King of an ōgi composition is in check like the other.
        let p = pos("4k^'3/8/8/8/8/8/8/4R2K^ / j/J");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(token_at(&after, "e8"), Some("-k^'".to_owned()));
    }

    #[test]
    fn a_soldiers_sideways_check_is_read_on_its_token() {
        // The Soldier beside the King gives check as `+S` — the Soldier
        // past its river —, and none as `S`: the river marker is recomposed
        // before this one (`canonicalize`).
        let p = pos("8/8/8/3+Sk^3/8/8/8/K^7 / c/C");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(token_at(&after, "e5"), Some("-k^".to_owned()));
        let p = pos("8/8/8/3Sk^3/8/8/8/K^7 / c/C");
        let after = recompose(&p).expect("recomposition");
        assert_eq!(token_at(&after, "e5"), Some("k^".to_owned()));
    }
}
