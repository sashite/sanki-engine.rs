//! **Structural** drop legality.
//!
//! Chess drops nothing. An **ōgi** player drops the pieces it holds in its own
//! case — against another ōgi player every piece of the army but the King,
//! against chess and xiongqi the Fu its captures become, and, against xiongqi,
//! the **Prisoner** (`F'`), the Cannon it has taken. A **xiongqi** player
//! drops one piece, and against ōgi alone: the **Cannon** it takes back from a
//! Prisoner (`interactions-ogi-xiongqi.md`; *Kernel — Sanki* §I.5, §I.6).
//!
//! Every drop requires an **empty destination square** (a drop does not
//! capture), and no piece is dropped where it would have **no move left**: a
//! **Fu** or a **Lance** on its own last rank, a **Knight** on either of its
//! last two. Two more restrictions target the **Fu** alone:
//!
//! 1. **Nifu (二歩)** — no second **unpromoted** Fu on a file where the player
//!    already has an unpromoted Fu (a Tokin `+F` does not count, and neither
//!    does a Prisoner).
//! 2. **Uchifuzume (打ち歩詰め)** — dropping a Fu to deliver mate is forbidden.
//!
//! This module covers the empty square, the no-future-move rule and **nifu**.
//! **Uchifuzume** requires checkmate detection (hence enumerating the
//! opponent's legal moves after the drop); it is composed separately by the
//! kernel ([`crate::terminal::uchifuzume`]). A drop's self-check is covered by
//! [`crate::legality::self_check`]. The Silver, the Gold General, the Bishop
//! and the Rook have no restriction beyond the empty square: they always have
//! a move. Neither have the Prisoner and the Cannon, which are of the xiongqi
//! style: the rules written for the Fu do not concern them, and either may
//! give check or checkmate as it lands.
//!
//! **Hand availability** (the piece is indeed in the player's hand) is the
//! kernel's concern, which reads `Position`'s hand; this module judges the
//! held token ([`is_droppable`]), names it ([`drop_name`]) and judges its
//! placement on the board, via a `piece_at` closure.

use crate::domain::actor::ActorName;
use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::legality::promotion::must_promote;
use crate::movement::kind::Kind;
use core::fmt;

/// Whether the held token `piece` is one the table of the variant of its
/// style lists **in the hand** — one that has entries from the source `*`:
///
/// - in its plain form — a hand holds plain tokens only: no state, no
///   terminal marker;
/// - of a piece its variant drops — the pieces the drop vocabulary names
///   ([`ActorName::for_held`]; the manifest's `variants.<v>.drops.letters`):
///   every ōgi piece but the King; the xiongqi Cannon; and the Prisoner, the
///   piece of the xiongqi style another camp holds. A letter outside the
///   vocabulary of the token's style is none of them, nor a derived token
///   no table lists.
///
/// Whose hand holds it is the caller's concern: a token is droppable by a
/// side if and only if, listed here, it is in that side's case (*Kernel —
/// Sanki* §I.6).
#[inline]
#[must_use]
pub fn is_droppable(piece: Piece, variants: VariantAssignment) -> bool {
    is_plain(piece)
        && ActorName::is_held(
            variants.variant_of_piece(piece),
            piece.kind_letter(),
            variants.is_foreign(piece),
        )
}

/// A token as a hand holds it: plain — no state, no terminal marker.
#[inline]
fn is_plain(piece: Piece) -> bool {
    !piece.is_enhanced() && !piece.is_diminished() && !piece.is_royal()
}

/// The name a drop gives the held token `piece` — read in the piece
/// vocabulary of the variant of its style (*Kernel — Sanki* §I.4, condition
/// 1): `fu` for an ōgi player's `F`, `prisoner` for its `F'`, `cannon` for a
/// xiongqi player's `C` — or `None` when the token is not one the hand lists
/// ([`is_droppable`]).
#[must_use]
pub fn drop_name(piece: Piece, variants: VariantAssignment) -> Option<ActorName> {
    if !is_plain(piece) {
        return None;
    }
    ActorName::for_held(
        variants.variant_of_piece(piece),
        piece.kind_letter(),
        variants.is_foreign(piece),
    )
}

/// Whether `name` is the name a drop gives the held token `piece` — whether
/// [`drop_name`] answers it.
#[inline]
#[must_use]
pub fn is_named(piece: Piece, name: &ActorName, variants: VariantAssignment) -> bool {
    is_plain(piece)
        && name.names_held(
            variants.variant_of_piece(piece),
            piece.kind_letter(),
            variants.is_foreign(piece),
        )
}

/// Checks the structural legality of dropping `piece` on `to`: an empty
/// square, a square the piece can move from, and — for a Fu — nifu. The
/// pieces are read by what the pairing `variants` says they are: a Prisoner
/// is no Fu, as the piece dropped or as a piece already on the file.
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

    // Nifu: the Fu alone — the one foot-soldier a hand lists; a Prisoner,
    // which shares its letter, is no foot-soldier.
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

    use super::{drop_is_legal, drop_name, is_droppable, is_named, DropError};
    use crate::domain::actor::ActorName;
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

    const JC: VariantAssignment = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
    const CJ: VariantAssignment = VariantAssignment::new(Variant::Xiongqi, Variant::Ogi);

    #[test]
    fn the_prisoner_is_no_fu_for_nifu_nor_for_the_last_rank() {
        // `interactions-ogi-xiongqi.md` § The Prisoner. As the piece
        // dropped: on a file where its side has a Fu, and on its last rank.
        let b = board(&[("e3", "F")]);
        assert_eq!(drop_is_legal(piece("F'"), sq("e5"), JC, &b), Ok(()));
        assert_eq!(
            drop_is_legal(piece("F"), sq("e5"), JC, &b),
            Err(DropError::Nifu)
        );
        assert_eq!(drop_is_legal(piece("F'"), sq("e8"), JC, empty), Ok(()));
        assert_eq!(
            drop_is_legal(piece("F"), sq("e8"), JC, empty),
            Err(DropError::NoFutureMove)
        );
        assert_eq!(drop_is_legal(piece("f'"), sq("e1"), CJ, empty), Ok(()));
        assert_eq!(
            drop_is_legal(piece("f"), sq("e1"), CJ, empty),
            Err(DropError::NoFutureMove)
        );
        // As a piece already on the file: a Fu drops beside it, and a
        // second Prisoner.
        let b = board(&[("e3", "F'")]);
        assert_eq!(drop_is_legal(piece("F"), sq("e5"), JC, &b), Ok(()));
        assert_eq!(drop_is_legal(piece("F'"), sq("e5"), JC, &b), Ok(()));
        // It does not capture as it lands.
        let b = board(&[("e5", "s")]);
        assert_eq!(
            drop_is_legal(piece("F'"), sq("e5"), JC, &b),
            Err(DropError::OccupiedDestination)
        );
    }

    #[test]
    fn the_three_readings_of_a_held_token_agree() {
        // `is_droppable`, `drop_name` and `is_named`, on every token a camp
        // can spell, in the nine pairings: a token is droppable exactly when
        // a drop names it, and it is named by that name alone.
        let variants = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
        let names: Vec<ActorName> = [
            "fu", "lance", "knight", "silver", "gold", "bishop", "rook", "cannon", "prisoner",
            "tokin", "chariot", "soldier", "queen", "king",
        ]
        .iter()
        .map(|s| ActorName::parse(s).expect("a name"))
        .collect();
        let mut droppable = 0;
        for first in variants {
            for second in variants {
                let pairing = VariantAssignment::new(first, second);
                for letter in ('A'..='Z').chain('a'..='z') {
                    for state in ["", "+", "-"] {
                        for suffix in ["", "^", "'", "^'"] {
                            let p = piece(&format!("{state}{letter}{suffix}"));
                            let named = drop_name(p, pairing);
                            assert_eq!(is_droppable(p, pairing), named.is_some(), "{p}");
                            for name in &names {
                                assert_eq!(
                                    is_named(p, name, pairing),
                                    named.as_ref() == Some(name),
                                    "{p} {name} {first:?}/{second:?}"
                                );
                            }
                            droppable += usize::from(named.is_some());
                        }
                    }
                }
            }
        }
        // Between two ōgi players, its seven pieces in each case, with or
        // without the marker that selects nothing there (28); an ōgi camp
        // against another variant, seven (4 × 7); the Cannon of each xiongqi
        // camp (1 a camp in a mixed pairing, 4 between two xiongqi players,
        // marker or not); the Prisoner of each camp that faces xiongqi (4).
        assert_eq!(droppable, 28 + 28 + (4 + 4) + 4);
    }

    #[test]
    fn the_cannon_is_dropped_on_any_empty_square() {
        for square in ["a1", "e8", "h1", "d5", "a8"] {
            assert_eq!(
                drop_is_legal(piece("c"), sq(square), JC, empty),
                Ok(()),
                "{square}"
            );
            assert_eq!(
                drop_is_legal(piece("C"), sq(square), CJ, empty),
                Ok(()),
                "{square}"
            );
        }
        let b = board(&[("e5", "F")]);
        assert_eq!(
            drop_is_legal(piece("c"), sq("e5"), JC, &b),
            Err(DropError::OccupiedDestination)
        );
    }

    #[test]
    fn a_drop_is_named_in_the_vocabulary_of_the_tokens_style() {
        let name = |s: &str| Some(ActorName::parse(s).expect("a name"));
        // Ōgi first, xiongqi second.
        assert_eq!(drop_name(piece("F"), JC), name("fu"));
        assert_eq!(drop_name(piece("F'"), JC), name("prisoner"));
        assert_eq!(drop_name(piece("c"), JC), name("cannon"));
        assert_eq!(drop_name(piece("R"), JC), name("rook"));
        // The cases swap with the seats.
        assert_eq!(drop_name(piece("f"), CJ), name("fu"));
        assert_eq!(drop_name(piece("f'"), CJ), name("prisoner"));
        assert_eq!(drop_name(piece("C"), CJ), name("cannon"));
        // No other xiongqi piece is in hand; no Prisoner in the xiongqi
        // camp; no Cannon of the ōgi camp; no token under a state.
        for token in [
            "s", "r", "h", "b", "e", "k^", "f'", "c'", "C", "C'", "+F'", "-F'", "+c",
        ] {
            assert_eq!(drop_name(piece(token), JC), None, "{token}");
            assert!(!is_droppable(piece(token), JC), "{token}");
        }
        for token in ["F", "F'", "c", "R", "S", "L", "N", "G", "B"] {
            assert!(is_droppable(piece(token), JC), "{token}");
        }
        // Chess names no piece in hand, whoever faces it; and the Cannon is
        // listed in the hand of its own table against any opponent — it is
        // the capture rules that never put one there in its holder's case.
        let cw = VariantAssignment::new(Variant::Xiongqi, Variant::Chess);
        assert_eq!(drop_name(piece("C"), cw), name("cannon"));
        for token in ["q", "r", "p", "n", "b"] {
            assert_eq!(drop_name(piece(token), cw), None, "{token}");
        }
        // Between two ōgi players the marker selects nothing: `F'` is the
        // Fu it spells.
        assert_eq!(drop_name(piece("F'"), OGI), name("fu"));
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
    fn a_derived_held_token_is_droppable_exactly_where_the_other_document_lists_the_hand() {
        // Between two different variants, a derived token is read in the
        // document of the other side's variant, under its derived QPI.
        let variants = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
        let docs = variants.map(|variant| (variant, crate::ggn::document(variant)));
        let mut listed_in_hand = Vec::new();
        for first in variants {
            for second in variants {
                if first == second {
                    continue;
                }
                let pairing = VariantAssignment::new(first, second);
                for letter in ('A'..='Z').chain('a'..='z') {
                    for state in ["", "+", "-"] {
                        for terminal in ["", "^"] {
                            let token = format!("{state}{letter}{terminal}'");
                            let p = piece(&token);
                            let key = crate::ggn::qpi_in(p, pairing);
                            let style = pairing.variant_of_piece(p);
                            let listed = docs
                                .iter()
                                .find(|(variant, _)| *variant == style)
                                .and_then(|(_, doc)| doc.get(&key))
                                .is_some_and(|sources| sources.contains_key("*"));
                            assert_eq!(
                                is_droppable(p, pairing),
                                listed,
                                "{first:?}/{second:?} {token}"
                            );
                            if listed {
                                listed_in_hand.push((first, second, token.clone()));
                            }
                        }
                    }
                }
            }
        }
        // The Prisoner, in the camp that faces xiongqi, and nothing else.
        assert_eq!(listed_in_hand.len(), 4);
        assert!(listed_in_hand
            .iter()
            .all(|(first, second, token)| token.eq_ignore_ascii_case("f'")
                && (token == "F'") == (*second == Variant::Xiongqi)
                && (token == "f'") == (*first == Variant::Xiongqi)));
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
        // style, and the chess table lists none.
        let mixed = VariantAssignment::new(Variant::Ogi, Variant::Chess);
        assert!(is_droppable(piece("F"), mixed));
        assert!(!is_droppable(piece("F'"), mixed));
        // A chess piece is never dropped, whoever holds it.
        assert!(!is_droppable(piece("r"), mixed));
    }
}
