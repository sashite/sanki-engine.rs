//! What a piece **is**, movement-wise: its [`Kind`].
//!
//! A piece's movement is not a property of its letter alone. The three
//! vocabularies share letters — and under `sashite.sanki.kernel/2` they share
//! many, with different movements by camp — so a piece is identified by the
//! triple (**variant of its style**, **letter**, **native or foreign**), under
//! its markers: what its QPI says, the key under which the variant's movement
//! table lists it (*Kernel — Sanki* §I.2). The variant of a piece's style is
//! [`VariantAssignment::variant_of_piece`]; a piece is *foreign* when that
//! style is the other player's ([`VariantAssignment::is_foreign`]). This module
//! resolves a token to its kind, and every reader of a movement goes by it —
//! the generator ([`crate::movement::generate`]), the attack relation
//! ([`crate::movement::attack`]), castling, en passant and the drops
//! ([`crate::legality`]) — so that no two of them can disagree on what a token
//! is.
//!
//! The resolution is **strict**, as the tables are exhaustive (GGN §13.2): a
//! token the variant's table does not list has no kind, hence no movement and
//! no attack. That holds for a letter outside the variant's vocabulary, and it
//! holds for a foreign token: sharing a letter with a piece of the other
//! style does not make it that piece. `sashite.sanki.kernel/1` lists no
//! foreign piece at all ([`Kind::of_foreign`]). And it holds for a token whose
//! **markers** no table lists ([`Kind::lists`]): a state or a terminal marker
//! no rule produces on that piece.

use crate::domain::piece::Piece;
use crate::domain::variant::{Variant, VariantAssignment};

/// The movement class of a piece of a given variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// King (chess, ōgi): one step in the eight directions.
    King,
    /// General (xiongqi): one orthogonal step to an empty square, and a
    /// capture at Chariot range.
    General,
    /// Queen (chess): slides in the eight directions.
    Queen,
    /// Rook (chess, ōgi) / Chariot (xiongqi): slides orthogonally.
    Rook,
    /// Bishop (chess, ōgi) / Bear (xiongqi): slides diagonally.
    Bishop,
    /// Knight (all three): the L-leap, never blocked.
    Knight,
    /// Princess (ōgi): Bishop + Knight.
    Princess,
    /// Empress (xiongqi): Chariot + Knight.
    Empress,
    /// Tokin (ōgi): the gold general's step.
    Tokin,
    /// Foot-soldier — Pawn (chess), Fu (ōgi), Soldier (xiongqi): the movement
    /// is its variant's ([`crate::movement::foot_soldier`]).
    FootSoldier,
}

impl Kind {
    /// The kind of `piece` in a pairing: [`of`](Self::of) the variant of its
    /// own side for a native piece, [`of_foreign`](Self::of_foreign) the
    /// variant of the other side for a foreign one — or `None` when the
    /// variant of its style does not list it.
    ///
    /// The whole token is read, its markers included
    /// ([`lists`](Self::lists)): a letter of the vocabulary bearing a state or
    /// a terminal marker under which no table lists it (`+Q`, `Q^`, a `K`
    /// without its `^`) is not a piece either.
    #[inline]
    #[must_use]
    pub fn of_piece(piece: Piece, variants: VariantAssignment) -> Option<Self> {
        let variant = variants.variant_of_piece(piece);
        let kind = if variants.is_foreign(piece) {
            Self::of_foreign(variant, piece.kind_letter())
        } else {
            Self::of(variant, piece.kind_letter())
        }?;
        kind.lists(piece).then_some(kind)
    }

    /// Whether the tables list a piece of this kind under the **markers** of
    /// `piece` — the keys of a variant's GGN document carry them (QPI: state,
    /// letter, terminal marker), and a rule produces each:
    ///
    /// - the terminal marker `^` is royalty: it marks the royal, and the royal
    ///   never goes without it;
    /// - the enhanced state `+` marks a foot-soldier's double-step eligibility
    ///   and a Rook's castling right, nothing else;
    /// - the diminished state `-` marks a foot-soldier open to en passant, a
    ///   Rook whose right is blocked and a royal in check, nothing else.
    ///
    /// The three variants of `sashite.sanki.kernel/1` agree on this.
    #[inline]
    #[must_use]
    pub fn lists(self, piece: Piece) -> bool {
        let royal = matches!(self, Self::King | Self::General);
        let marked = matches!(self, Self::Rook | Self::FootSoldier);
        if piece.is_royal() != royal {
            return false;
        }
        if piece.is_enhanced() {
            marked
        } else if piece.is_diminished() {
            marked || royal
        } else {
            true
        }
    }

    /// The kind of the **foreign** piece of style `variant` written with
    /// `letter` (canonical uppercase): a piece of that style standing in the
    /// other player's camp, whose QPI is derived (*Kernel — Sanki* §I.2).
    ///
    /// `sashite.sanki.kernel/1` produces no such piece and its tables list
    /// none: the answer is `None` for every letter.
    #[inline]
    #[must_use]
    pub const fn of_foreign(variant: Variant, letter: char) -> Option<Self> {
        // No entry: whatever the style and the letter.
        let _ = (variant, letter);
        None
    }

    /// The kind of the **native** piece of `variant` written with `letter`
    /// (canonical uppercase) — a piece standing in the camp of the player who
    /// has that style — or `None` when the letter is outside the variant's
    /// vocabulary.
    #[inline]
    #[must_use]
    pub const fn of(variant: Variant, letter: char) -> Option<Self> {
        match (variant, letter) {
            (Variant::Chess | Variant::Ogi, 'K') => Some(Self::King),
            (Variant::Xiongqi, 'G') => Some(Self::General),
            (Variant::Chess, 'Q') => Some(Self::Queen),
            (_, 'R') => Some(Self::Rook),
            (_, 'B') => Some(Self::Bishop),
            (_, 'N') => Some(Self::Knight),
            (Variant::Ogi, 'I') => Some(Self::Princess),
            (Variant::Xiongqi, 'E') => Some(Self::Empress),
            (Variant::Ogi, 'T') => Some(Self::Tokin),
            (Variant::Chess, 'P') | (Variant::Ogi, 'F') | (Variant::Xiongqi, 'S') => {
                Some(Self::FootSoldier)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::Kind;
    use crate::domain::piece::Piece;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    const VARIANTS: [Variant; 3] = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];

    /// Each variant's vocabulary, read from the rule-system manifest
    /// (`variants.<v>.pieces`) — the published list, not a copy of it.
    fn vocabulary(variant: Variant) -> String {
        crate::rules::variant_entry(variant, "")
            .get("pieces")
            .and_then(|pieces| pieces.as_object())
            .map(|pieces| pieces.keys().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn a_letter_has_a_kind_exactly_within_its_variants_vocabulary() {
        for variant in VARIANTS {
            let vocabulary = vocabulary(variant);
            assert!(!vocabulary.is_empty(), "{variant:?}");
            for letter in 'A'..='Z' {
                assert_eq!(
                    Kind::of(variant, letter).is_some(),
                    vocabulary.contains(letter),
                    "{variant:?} {letter}"
                );
            }
        }
    }

    #[test]
    fn the_royal_letter_is_the_variants_own() {
        assert_eq!(Kind::of(Variant::Chess, 'K'), Some(Kind::King));
        assert_eq!(Kind::of(Variant::Ogi, 'K'), Some(Kind::King));
        assert_eq!(Kind::of(Variant::Xiongqi, 'G'), Some(Kind::General));
        assert_eq!(Kind::of(Variant::Xiongqi, 'K'), None);
        assert_eq!(Kind::of(Variant::Chess, 'G'), None);
    }

    #[test]
    fn each_variant_has_one_foot_soldier_letter() {
        assert_eq!(Kind::of(Variant::Chess, 'P'), Some(Kind::FootSoldier));
        assert_eq!(Kind::of(Variant::Ogi, 'F'), Some(Kind::FootSoldier));
        assert_eq!(Kind::of(Variant::Xiongqi, 'S'), Some(Kind::FootSoldier));
        assert_eq!(Kind::of(Variant::Ogi, 'P'), None);
        assert_eq!(Kind::of(Variant::Chess, 'F'), None);
        assert_eq!(Kind::of(Variant::Chess, 'S'), None);
    }

    #[test]
    fn lowercase_is_not_a_canonical_letter() {
        assert_eq!(Kind::of(Variant::Chess, 'k'), None);
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN token"))
    }

    #[test]
    fn a_native_piece_has_the_kind_of_its_own_sides_variant() {
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        assert_eq!(Kind::of_piece(piece("B"), pairing), Some(Kind::Bishop));
        assert_eq!(
            Kind::of_piece(piece("+P"), pairing),
            Some(Kind::FootSoldier)
        );
        assert_eq!(Kind::of_piece(piece("i"), pairing), Some(Kind::Princess));
        assert_eq!(Kind::of_piece(piece("-k^"), pairing), Some(Kind::King));
        // A letter of the other camp's vocabulary is no piece of this one.
        assert_eq!(Kind::of_piece(piece("I"), pairing), None);
        assert_eq!(Kind::of_piece(piece("q"), pairing), None);
    }

    #[test]
    fn no_foreign_piece_is_listed() {
        // `sashite.sanki.kernel/1`: a derived token between two different
        // variants is a piece of the other style, and no table lists one.
        for variant in VARIANTS {
            for letter in 'A'..='Z' {
                assert_eq!(
                    Kind::of_foreign(variant, letter),
                    None,
                    "{variant:?} {letter}"
                );
            }
        }
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        for token in ["F'", "R'", "P'", "f'", "r'", "p'", "K^'", "k^'"] {
            assert_eq!(Kind::of_piece(piece(token), pairing), None, "{token}");
        }
    }

    #[test]
    fn the_marker_is_silent_between_two_variants_of_one_style() {
        // The Jade King of an ōgi composition is the King it spells.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(Kind::of_piece(piece("k^'"), ogi), Some(Kind::King));
        assert_eq!(
            Kind::of_piece(piece("k^'"), ogi),
            Kind::of_piece(piece("k^"), ogi)
        );
    }

    #[test]
    fn a_piece_is_listed_exactly_under_the_keys_of_its_variants_document() {
        // Every token a camp can spell — 26 letters, three states, with and
        // without the terminal marker — has a kind if and only if the GGN
        // document of its variant has an entry under its QPI.
        for variant in VARIANTS {
            let doc = crate::ggn::document(variant);
            let pairing = VariantAssignment::mirror(variant);
            for letter in ('A'..='Z').chain('a'..='z') {
                for state in ["", "+", "-"] {
                    for terminal in ["", "^"] {
                        let token = format!("{state}{letter}{terminal}");
                        let p = piece(&token);
                        assert_eq!(
                            Kind::of_piece(p, pairing).is_some(),
                            doc.contains_key(&crate::ggn::qpi_in(p, pairing)),
                            "{variant:?} {token}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn markers_no_rule_produces_make_no_piece() {
        let chess = VariantAssignment::mirror(Variant::Chess);
        for token in ["+Q", "-Q", "+N", "-b", "Q^", "p^", "K", "+K^", "+k^", "r^"] {
            assert_eq!(Kind::of_piece(piece(token), chess), None, "{token}");
        }
        for (token, kind) in [
            ("Q", Kind::Queen),
            ("K^", Kind::King),
            ("-k^", Kind::King),
            ("+R", Kind::Rook),
            ("-r", Kind::Rook),
            ("+P", Kind::FootSoldier),
            ("-p", Kind::FootSoldier),
        ] {
            assert_eq!(Kind::of_piece(piece(token), chess), Some(kind), "{token}");
        }
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(Kind::of_piece(piece("T"), ogi), Some(Kind::Tokin));
        assert_eq!(Kind::of_piece(piece("+T"), ogi), None);
        assert_eq!(Kind::of_piece(piece("+I"), ogi), None);
    }
}
