//! **Structural** drop legality — specific to **ōgi** (neither chess nor xiongqi
//! has a droppable hand; in cross-variant play, only the ōgi player drops, and
//! always ōgi pieces).
//!
//! Every drop requires an **empty destination square** (a drop does not
//! capture), and no piece is dropped where it would have **no move left**: a
//! **Fu** or a **Lance** on its own last rank, a **Knight** on either of its
//! last two. Two more restrictions target the **Fu** alone:
//!
//! 1. **Nifu (二歩)** — no second **unpromoted** Fu on a file where the player
//!    already has an unpromoted Fu (a Tokin `+F` does not count).
//! 2. **Uchifuzume (打ち歩詰め)** — dropping a Fu to deliver mate is forbidden.
//!
//! This module covers the empty square, the no-future-move rule and **nifu**.
//! **Uchifuzume** requires checkmate detection (hence enumerating the
//! opponent's legal moves after the drop); it is composed separately by the
//! kernel ([`crate::terminal::uchifuzume`]). A drop's self-check is covered by
//! [`crate::legality::self_check`]. The Silver, the Gold General, the Bishop
//! and the Rook have no restriction beyond the empty square: they always have
//! a move.
//!
//! **Hand availability** (the piece is indeed in the player's hand) is the
//! kernel's concern, which reads `Position`'s hand; this module judges the
//! held token ([`is_droppable`]) and its placement on the board, via a
//! `piece_at` closure.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::legality::promotion::must_promote;
use crate::movement::kind::Kind;
use core::fmt;

/// Whether the held token `piece` is one its variant's table lists **in the
/// hand** — one that has entries from the source `*`:
///
/// - a piece the pairing knows ([`Kind::of_piece`]) — not a letter outside
///   the vocabulary, not a foreign token no table lists;
/// - in its plain form — a hand holds plain tokens only: no state, no
///   terminal marker;
/// - of a variant that drops, and of a piece that variant drops: ōgi alone,
///   with every piece of its army but the King — the pieces its drop
///   vocabulary names
///   ([`ActorName::for_letter`](crate::domain::actor::ActorName::for_letter)).
///
/// Whose hand holds it, and whether that player drops at all, is the caller's
/// concern.
#[inline]
#[must_use]
pub fn is_droppable(piece: Piece, variants: VariantAssignment) -> bool {
    let plain = !piece.is_enhanced() && !piece.is_diminished() && !piece.is_royal();
    plain
        && variants.variant_of_piece(piece) == Variant::Ogi
        && matches!(
            Kind::of_piece(piece, variants),
            Some(
                Kind::FootSoldier
                    | Kind::Lance
                    | Kind::OgiKnight
                    | Kind::Silver
                    | Kind::Gold
                    | Kind::Bishop
                    | Kind::Rook
            )
        )
}

/// Checks the structural legality of dropping `piece` on `to`: an empty
/// square, a square the piece can move from, and — for a Fu — nifu. The
/// pieces are read by what the pairing `variants` says they are.
///
/// **Does not cover uchifuzume** (cf. module header) nor self-check.
///
/// # Errors
/// Returns the [`DropError`] describing the first structural violation found.
pub fn drop_is_legal(
    piece: Piece,
    to: Square,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Result<(), DropError> {
    // A drop does not capture: the square must be empty.
    if piece_at(to).is_some() {
        return Err(DropError::OccupiedDestination);
    }

    let side = piece.side();
    let kind = Kind::of_piece(piece, variants);

    // No future move: the squares the table lists no possibility from.
    if must_promote(kind, side, to) {
        return Err(DropError::NoFutureMove);
    }

    // Nifu: the Fu alone.
    if kind == Some(Kind::FootSoldier) && has_unpromoted_fu(side, to.file(), variants, &piece_at) {
        return Err(DropError::Nifu);
    }

    Ok(())
}

/// True if side `side` already has an **unpromoted** Fu on file `file` — a
/// native ōgi `F`/`f`: a Tokin `+F` is another piece and does not count.
fn has_unpromoted_fu(
    side: Side,
    file: u8,
    variants: VariantAssignment,
    piece_at: &impl Fn(Square) -> Option<Piece>,
) -> bool {
    Square::all()
        .filter(|square| square.file() == file)
        .filter_map(piece_at)
        .any(|piece| {
            piece.belongs_to(side)
                && variants.variant_of_piece(piece) == Variant::Ogi
                && Kind::of_piece(piece, variants) == Some(Kind::FootSoldier)
        })
}

/// The cause of a drop's **structural** illegality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropError {
    /// The destination square is occupied (a drop does not capture).
    OccupiedDestination,
    /// The piece would be dropped where it has no move left: a Fu or a Lance
    /// on its own last rank, a Knight on either of its last two.
    NoFutureMove,
    /// Nifu: an unpromoted Fu of the same side is already on this file.
    Nifu,
}

impl fmt::Display for DropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::OccupiedDestination => "occupied destination square: a drop does not capture",
            Self::NoFutureMove => "piece dropped where it would have no move left",
            Self::Nifu => "nifu: an unpromoted Fu of the side is already on this file",
        };
        f.write_str(message)
    }
}

impl core::error::Error for DropError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{drop_is_legal, is_droppable, DropError};
    use crate::domain::piece::Piece;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    const OGI: VariantAssignment = VariantAssignment::mirror(Variant::Ogi);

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

    fn empty(_: Square) -> Option<Piece> {
        None
    }

    #[test]
    fn drop_on_empty_square_legal() {
        assert_eq!(drop_is_legal(piece("R"), sq("e4"), OGI, empty), Ok(()));
        assert_eq!(drop_is_legal(piece("F"), sq("e4"), OGI, empty), Ok(()));
    }

    #[test]
    fn drop_on_occupied_square_refused() {
        let b = board(&[("e4", "n")]);
        assert_eq!(
            drop_is_legal(piece("F"), sq("e4"), OGI, &b),
            Err(DropError::OccupiedDestination)
        );
    }

    #[test]
    fn fu_on_last_rank_refused() {
        // First player's Fu on rank 8.
        assert_eq!(
            drop_is_legal(piece("F"), sq("e8"), OGI, empty),
            Err(DropError::NoFutureMove)
        );
        // Second player's Fu on rank 1.
        assert_eq!(
            drop_is_legal(piece("f"), sq("e1"), OGI, empty),
            Err(DropError::NoFutureMove)
        );
    }

    #[test]
    fn nifu_refused() {
        // The first player already has an unpromoted Fu on e3: dropping a Fu on e5 is illegal.
        let b = board(&[("e3", "F")]);
        assert_eq!(
            drop_is_legal(piece("F"), sq("e5"), OGI, &b),
            Err(DropError::Nifu)
        );
    }

    #[test]
    fn tokin_does_not_trigger_nifu() {
        // A Tokin (promoted Fu) on the file does not count for nifu.
        let b = board(&[("e3", "+F")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), OGI, &b), Ok(()));
    }

    #[test]
    fn enemy_fu_does_not_trigger_nifu() {
        // Only same-side Fu count.
        let b = board(&[("e3", "f")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), OGI, &b), Ok(()));
    }

    #[test]
    fn nifu_is_per_file_not_global() {
        // One's own Fu on e3 does not prevent a drop on another file.
        let b = board(&[("e3", "F")]);
        assert_eq!(drop_is_legal(piece("F"), sq("d5"), OGI, &b), Ok(()));
    }

    #[test]
    fn a_piece_is_not_dropped_where_it_would_have_no_move_left() {
        // A Lance on its last rank, a Knight on either of its last two.
        for (token, square) in [
            ("L", "e8"),
            ("N", "e8"),
            ("N", "e7"),
            ("l", "e1"),
            ("n", "e1"),
            ("n", "e2"),
        ] {
            assert_eq!(
                drop_is_legal(piece(token), sq(square), OGI, empty),
                Err(DropError::NoFutureMove),
                "{token} {square}"
            );
        }
        // One rank short of that they have a move.
        for (token, square) in [
            ("F", "e7"),
            ("L", "e7"),
            ("N", "e6"),
            ("f", "e2"),
            ("n", "e3"),
        ] {
            assert_eq!(drop_is_legal(piece(token), sq(square), OGI, empty), Ok(()));
        }
        // The Silver, the Gold General, the Bishop and the Rook go anywhere.
        for token in ["S", "G", "B", "R", "s", "g", "b", "r"] {
            for square in ["a1", "e8", "h1", "d5"] {
                assert_eq!(
                    drop_is_legal(piece(token), sq(square), OGI, empty),
                    Ok(()),
                    "{token} {square}"
                );
            }
        }
    }

    #[test]
    fn nifu_concerns_the_fu_alone() {
        // A Lance drops on a file where its side has a Fu, and a Fu on a file
        // where its side has a Lance.
        let b = board(&[("e3", "F")]);
        assert_eq!(drop_is_legal(piece("L"), sq("e5"), OGI, &b), Ok(()));
        let b = board(&[("e3", "L")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), OGI, &b), Ok(()));
    }

    #[test]
    fn nifu_counts_fu_of_the_ogi_style_only() {
        // *Kernel — Sanki* §I.5: a derived token `F'` on the file does not
        // count. Between ōgi and another variant it is a piece of the other
        // style, which is no Fu…
        let mixed = VariantAssignment::new(Variant::Ogi, Variant::Chess);
        let b = board(&[("e3", "F'")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), mixed, &b), Ok(()));
        // …while between two ōgi players the marker selects nothing: the
        // token is the Fu it spells, and counts.
        assert_eq!(
            drop_is_legal(piece("F"), sq("e5"), OGI, &b),
            Err(DropError::Nifu)
        );
        // The other camp's foot-soldier never counts, whatever its style.
        let b = board(&[("e6", "p")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), mixed, &b), Ok(()));
    }

    #[test]
    fn a_held_token_is_droppable_exactly_where_its_document_lists_the_hand() {
        // Every token a camp can spell — 26 letters, three states, with and
        // without the terminal marker — is droppable if and only if the GGN
        // document of its variant has entries from the source `*` under its
        // QPI.
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let doc = crate::ggn::document(variant);
            let pairing = VariantAssignment::mirror(variant);
            for letter in ('A'..='Z').chain('a'..='z') {
                for state in ["", "+", "-"] {
                    for terminal in ["", "^"] {
                        let token = format!("{state}{letter}{terminal}");
                        let p = piece(&token);
                        let listed = doc
                            .get(&crate::ggn::qpi_in(p, pairing))
                            .is_some_and(|sources| sources.contains_key("*"));
                        assert_eq!(is_droppable(p, pairing), listed, "{variant:?} {token}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_droppable_pieces_are_those_the_drop_vocabulary_names() {
        // A plain ōgi token is droppable exactly when a drop can name it.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        for letter in 'A'..='Z' {
            assert_eq!(
                is_droppable(piece(&letter.to_string()), ogi),
                crate::domain::actor::ActorName::for_letter(Variant::Ogi, letter).is_some(),
                "{letter}"
            );
        }
    }

    #[test]
    fn a_token_the_hand_does_not_list_is_not_droppable() {
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        for token in ["F", "l", "N", "s", "G", "b", "R"] {
            assert!(is_droppable(piece(token), ogi), "{token}");
        }
        // A promoted piece, a royal, a marked token, a letter of another
        // vocabulary.
        for token in ["+F", "+G", "+R", "K^", "-f", "F^", "Q", "p", "I", "T"] {
            assert!(!is_droppable(piece(token), ogi), "{token}");
        }
        // Between two variants of one style the derivation marker is silent.
        assert!(is_droppable(piece("F'"), ogi));
        // Between two different variants it makes a piece of the other
        // style, which no table lists yet.
        let mixed = VariantAssignment::new(Variant::Ogi, Variant::Chess);
        assert!(is_droppable(piece("F"), mixed));
        assert!(!is_droppable(piece("F'"), mixed));
        // A chess piece is never dropped, whoever holds it.
        assert!(!is_droppable(piece("r"), mixed));
    }
}
