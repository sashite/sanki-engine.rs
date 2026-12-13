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
//! style does not make it that piece — a table lists a foreign piece under
//! its own, *derived* key, and one is listed in all: the **Prisoner**, a
//! piece of the xiongqi style that stands in the other player's camp
//! ([`Kind::of_foreign`]). And it holds for a token whose **markers** no table
//! lists: a state or a terminal marker no rule produces on that piece
//! ([`Kind::of_piece`]).

use crate::domain::piece::Piece;
use crate::domain::variant::{Variant, VariantAssignment};

/// The movement class of a piece of a given variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// King (chess, ōgi, xiongqi): one step in the eight directions. The
    /// xiongqi King also has the **face** — which is no movement, and is read
    /// from the variant ([`Variant::face`]), not from the kind.
    King,
    /// Queen (chess): slides in the eight directions.
    Queen,
    /// Rook (chess, ōgi) / Chariot (xiongqi): slides orthogonally.
    Rook,
    /// Bishop (chess, ōgi): slides diagonally.
    Bishop,
    /// Knight (chess): the eight L-leaps, never blocked.
    Knight,
    /// Empress (xiongqi, `E`): the Bishop's slide, and the chess Knight's leap.
    Empress,
    /// Bear (xiongqi, `B`): one square diagonally, or two along the same
    /// diagonal when the square between — its *eye* — is empty.
    Bear,
    /// Horse (xiongqi, `H`): one square orthogonally then one diagonally
    /// outward, blocked by a piece on the first square — its *leg*.
    XiongqiHorse,
    /// Cannon (xiongqi, `C`): moves as the Chariot onto empty squares, and
    /// captures the first piece beyond exactly one piece — its *screen*.
    Cannon,
    /// Foot-soldier — Pawn (chess), Fu (ōgi), Soldier (xiongqi): the movement
    /// is its variant's ([`crate::movement::foot_soldier`]).
    FootSoldier,
    /// Gold General (ōgi, `G`) and the four pieces promoted to its movement —
    /// the Tokin `+F`, the Promoted Silver `+S`, Knight `+N` and Lance `+L`:
    /// one step orthogonally or diagonally forward.
    Gold,
    /// Silver General (ōgi, `S`): one step straight forward or diagonally —
    /// and the **Prisoner** (`F'`), the piece of the xiongqi style an ōgi
    /// player holds against xiongqi, which steps and captures as it does,
    /// forward being its own side's ([`Kind::of_foreign`]).
    Silver,
    /// Lance (ōgi, `L`): slides straight forward.
    Lance,
    /// Knight (ōgi, `N`): two squares forward and one aside — two leaps, where
    /// the Knight of chess has eight.
    OgiKnight,
    /// Dragon (ōgi, `+R`): the Rook's slide, and one step diagonally.
    Dragon,
    /// Horse (ōgi, `+B`): the Bishop's slide, and one step orthogonally.
    Horse,
    /// Free Gold (ōgi, `+G`): slides orthogonally and diagonally forward — the
    /// Gold General's pattern at range.
    FreeGold,
}

impl Kind {
    /// The kind of `piece` in a pairing: [`of`](Self::of) the variant of its
    /// own side for a native piece, [`of_foreign`](Self::of_foreign) the
    /// variant of the other side for a foreign one — or `None` when the
    /// variant of its style does not list it.
    ///
    /// The whole token is read, its markers included: the state `+` is part of
    /// what the piece is (`+R` is a Rook holding its castling right in a chess
    /// camp, a Dragon in an ōgi camp, and `+Q` is nothing; `+S` is a Promoted
    /// Silver in an ōgi camp, a Soldier past its river in a xiongqi one), and
    /// so are the terminal marker and the state `-`
    /// ([`bears_diminished`](Self::bears_diminished)).
    #[inline]
    #[must_use]
    pub fn of_piece(piece: Piece, variants: VariantAssignment) -> Option<Self> {
        let variant = variants.variant_of_piece(piece);
        let kind = if variants.is_foreign(piece) {
            Self::of_foreign(variant, piece.kind_letter(), piece.is_enhanced())
        } else {
            Self::of(variant, piece.kind_letter(), piece.is_enhanced())
        }?;
        // The terminal marker `^` is royalty: it marks the royal, and the
        // royal never goes without it.
        let listed = piece.is_royal() == kind.is_royal()
            && (!piece.is_diminished() || kind.bears_diminished(variant));
        listed.then_some(kind)
    }

    /// Whether the piece of this kind is the royal of its variant.
    #[inline]
    #[must_use]
    pub const fn is_royal(self) -> bool {
        matches!(self, Self::King)
    }

    /// Whether `variant`'s table lists a piece of this kind under the
    /// diminished state `-`. A rule produces each of its uses: the royal in
    /// check, in every variant; and, in the variant that has them — chess —,
    /// a Rook whose castling right is blocked and a foot-soldier open to en
    /// passant.
    #[inline]
    #[must_use]
    pub const fn bears_diminished(self, variant: Variant) -> bool {
        match self {
            Self::King => true,
            Self::Rook => variant.castles(),
            Self::FootSoldier => variant.double_steps(),
            _ => false,
        }
    }

    /// The kind of the **foreign** piece of style `variant` written with
    /// `letter` (canonical uppercase), plain or under the state `+`: a piece
    /// of that style standing in the other player's camp, whose QPI is derived
    /// (*Kernel — Sanki* §I.2).
    ///
    /// One is listed, by the xiongqi table: the **Prisoner** — the Cannon an
    /// ōgi player has captured, which changed camp and kept its style
    /// (*Kernel — Sanki* §I.6, *turned*). It is written `F'` (QPI `c:F`,
    /// `C:f`), steps and captures as a Silver General, and bears no state:
    /// it never promotes. Every other token has no kind.
    #[inline]
    #[must_use]
    pub const fn of_foreign(variant: Variant, letter: char, enhanced: bool) -> Option<Self> {
        match (variant, letter, enhanced) {
            (Variant::Xiongqi, 'F', false) => Some(Self::Silver),
            _ => None,
        }
    }

    /// The kind of the **native** piece of `variant` written with `letter`
    /// (canonical uppercase), plain (`enhanced` false) or under the state `+` —
    /// a piece standing in the camp of the player who has that style — or
    /// `None` when the variant's table lists no such token.
    ///
    /// The state `+` means what the variant makes it mean: in chess a
    /// transient right of the same piece (a Rook's castling, a foot-soldier's
    /// double step); in ōgi the **promotion**, which makes another piece; in
    /// xiongqi a marker of position on the same piece — the Soldier past its
    /// river (`+S`), the King that faces the enemy royal (`+K^`).
    #[inline]
    #[must_use]
    pub const fn of(variant: Variant, letter: char, enhanced: bool) -> Option<Self> {
        match (variant, letter, enhanced) {
            (Variant::Chess, 'K', false) => Some(Self::King),
            (Variant::Chess, 'Q', false) => Some(Self::Queen),
            (Variant::Chess, 'R', _) => Some(Self::Rook),
            (Variant::Chess, 'B', false) => Some(Self::Bishop),
            (Variant::Chess, 'N', false) => Some(Self::Knight),
            (Variant::Chess, 'P', _) => Some(Self::FootSoldier),

            (Variant::Ogi, 'K', false) => Some(Self::King),
            (Variant::Ogi, 'G', false) => Some(Self::Gold),
            (Variant::Ogi, 'S', false) => Some(Self::Silver),
            (Variant::Ogi, 'N', false) => Some(Self::OgiKnight),
            (Variant::Ogi, 'L', false) => Some(Self::Lance),
            (Variant::Ogi, 'B', false) => Some(Self::Bishop),
            (Variant::Ogi, 'R', false) => Some(Self::Rook),
            (Variant::Ogi, 'F', false) => Some(Self::FootSoldier),
            (Variant::Ogi, 'F' | 'S' | 'N' | 'L', true) => Some(Self::Gold),
            (Variant::Ogi, 'G', true) => Some(Self::FreeGold),
            (Variant::Ogi, 'B', true) => Some(Self::Horse),
            (Variant::Ogi, 'R', true) => Some(Self::Dragon),

            (Variant::Xiongqi, 'K', _) => Some(Self::King),
            (Variant::Xiongqi, 'E', false) => Some(Self::Empress),
            (Variant::Xiongqi, 'R', false) => Some(Self::Rook),
            (Variant::Xiongqi, 'B', false) => Some(Self::Bear),
            (Variant::Xiongqi, 'H', false) => Some(Self::XiongqiHorse),
            (Variant::Xiongqi, 'C', false) => Some(Self::Cannon),
            (Variant::Xiongqi, 'S', _) => Some(Self::FootSoldier),

            _ => None,
        }
    }
}

/// Whether `piece` is an **unpromoted foot-soldier** in the pairing — a Pawn,
/// a Fu or a Soldier by what the tables say it is ([`Kind::of_piece`]), never
/// by its letter: an ōgi Silver is written `S` like a xiongqi Soldier, and a
/// Tokin `+F` is no Fu. *Unpromoted* is read in the variant (*Kernel — Sanki*
/// §I.8): the `+` of a chess Pawn and that of a xiongqi Soldier are markers
/// of state, and `+P` and `+S` are foot-soldiers.
#[inline]
#[must_use]
pub fn is_foot_soldier(piece: Piece, variants: VariantAssignment) -> bool {
    Kind::of_piece(piece, variants) == Some(Kind::FootSoldier)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{is_foot_soldier, Kind};
    use crate::domain::piece::Piece;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    const VARIANTS: [Variant; 3] = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];

    /// Each variant's vocabulary, read from the rule-system manifest
    /// (`variants.<v>.pieces`) — the published list, not a copy of it: the
    /// letters of the pieces that stand in the variant's own camp, or, with
    /// `derived`, of those of its style that another camp holds.
    fn vocabulary(variant: Variant, derived: bool) -> String {
        crate::rules::variant_entry(variant, "")
            .get("pieces")
            .and_then(|pieces| pieces.as_object())
            .map(|pieces| {
                pieces
                    .iter()
                    .filter(|(_, piece)| piece.get("derived").is_some() == derived)
                    .map(|(letter, _)| letter.as_str())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_letter_has_a_kind_exactly_within_its_variants_vocabulary() {
        for variant in VARIANTS {
            let native = vocabulary(variant, false);
            assert!(!native.is_empty(), "{variant:?}");
            // The pieces of the variant's style that another camp holds.
            let derived = vocabulary(variant, true);
            for letter in 'A'..='Z' {
                assert_eq!(
                    Kind::of(variant, letter, false).is_some(),
                    native.contains(letter),
                    "{variant:?} {letter}"
                );
                assert_eq!(
                    Kind::of_foreign(variant, letter, false).is_some(),
                    derived.contains(letter),
                    "{variant:?} {letter}, derived"
                );
            }
        }
        // The xiongqi table's Prisoner, and no other.
        assert_eq!(vocabulary(Variant::Xiongqi, true), "F");
        assert_eq!(vocabulary(Variant::Chess, true), "");
        assert_eq!(vocabulary(Variant::Ogi, true), "");
    }

    #[test]
    fn the_royal_letter_is_the_variants_own() {
        assert_eq!(Kind::of(Variant::Chess, 'K', false), Some(Kind::King));
        assert_eq!(Kind::of(Variant::Ogi, 'K', false), Some(Kind::King));
        assert_eq!(Kind::of(Variant::Xiongqi, 'K', false), Some(Kind::King));
        // The Flying General of the earlier xiongqi is no piece any more, and
        // the letter `G` is the ōgi Gold General's alone.
        assert_eq!(Kind::of(Variant::Xiongqi, 'G', false), None);
        assert_eq!(Kind::of(Variant::Chess, 'G', false), None);
        // A royal bears the state `+` in the variant that gives its royal
        // the face — the xiongqi King that gives that check —, in no other;
        // and no other kind is royal.
        for variant in VARIANTS {
            assert_eq!(
                Kind::of(variant, 'K', true),
                (!variant.face().is_empty()).then_some(Kind::King),
                "{variant:?}"
            );
            for letter in 'A'..='Z' {
                for enhanced in [false, true] {
                    let royal = Kind::of(variant, letter, enhanced).is_some_and(Kind::is_royal);
                    assert_eq!(
                        royal,
                        letter == 'K' && (!enhanced || variant == Variant::Xiongqi),
                        "{variant:?} {letter}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_face_is_the_xiongqi_kings_alone() {
        assert_eq!(Variant::Xiongqi.face(), &['K']);
        assert!(Variant::Chess.face().is_empty());
        assert!(Variant::Ogi.face().is_empty());
        // The letters that have it are royals of their variant.
        for variant in VARIANTS {
            for &letter in variant.face() {
                assert_eq!(Kind::of(variant, letter, false), Some(Kind::King));
            }
        }
    }

    #[test]
    fn the_xiongqi_letters_are_its_own_pieces() {
        for (letter, kind) in [
            ('K', Kind::King),
            ('E', Kind::Empress),
            ('R', Kind::Rook),
            ('B', Kind::Bear),
            ('H', Kind::XiongqiHorse),
            ('C', Kind::Cannon),
            ('S', Kind::FootSoldier),
        ] {
            assert_eq!(Kind::of(Variant::Xiongqi, letter, false), Some(kind));
        }
        // `B` is a Bishop in a chess or an ōgi camp, a Bear in a xiongqi one;
        // the chess Knight's letter is no xiongqi piece.
        assert_eq!(Kind::of(Variant::Chess, 'B', false), Some(Kind::Bishop));
        assert_eq!(Kind::of(Variant::Ogi, 'B', false), Some(Kind::Bishop));
        assert_eq!(Kind::of(Variant::Xiongqi, 'N', false), None);
    }

    #[test]
    fn each_variant_has_one_foot_soldier_letter() {
        assert_eq!(
            Kind::of(Variant::Chess, 'P', false),
            Some(Kind::FootSoldier)
        );
        assert_eq!(Kind::of(Variant::Ogi, 'F', false), Some(Kind::FootSoldier));
        assert_eq!(
            Kind::of(Variant::Xiongqi, 'S', false),
            Some(Kind::FootSoldier)
        );
        assert_eq!(Kind::of(Variant::Ogi, 'P', false), None);
        assert_eq!(Kind::of(Variant::Chess, 'F', false), None);
        assert_eq!(Kind::of(Variant::Chess, 'S', false), None);
        // The letter `S` is a Soldier in a xiongqi camp, a Silver in an ōgi one.
        assert_eq!(Kind::of(Variant::Ogi, 'S', false), Some(Kind::Silver));
    }

    #[test]
    fn the_enhanced_state_means_what_the_variant_makes_it_mean() {
        // Chess: a right of the same piece, on the Rook and on the
        // foot-soldier alone.
        assert_eq!(Kind::of(Variant::Chess, 'R', true), Some(Kind::Rook));
        assert_eq!(Kind::of(Variant::Chess, 'P', true), Some(Kind::FootSoldier));
        for letter in ['Q', 'B', 'N'] {
            assert_eq!(Kind::of(Variant::Chess, letter, true), None, "{letter}");
        }
        // Xiongqi: a marker of position, on the Soldier — past its river —
        // and on the King — giving the check of the face —, the same piece
        // either way; on no other piece: the Chariot does not castle, and a
        // promotion changes the letter.
        for letter in 'A'..='Z' {
            let expected = match letter {
                'S' => Some(Kind::FootSoldier),
                'K' => Some(Kind::King),
                _ => None,
            };
            assert_eq!(
                Kind::of(Variant::Xiongqi, letter, true),
                expected,
                "{letter}"
            );
            if expected.is_some() {
                assert_eq!(Kind::of(Variant::Xiongqi, letter, false), expected);
            }
        }
        assert!(Variant::Xiongqi.crosses_river());
        assert!(!Variant::Chess.crosses_river() && !Variant::Ogi.crosses_river());
        // Ōgi: the promotion — another piece.
        for letter in ['F', 'S', 'N', 'L'] {
            assert_eq!(Kind::of(Variant::Ogi, letter, true), Some(Kind::Gold));
        }
        assert_eq!(Kind::of(Variant::Ogi, 'G', true), Some(Kind::FreeGold));
        assert_eq!(Kind::of(Variant::Ogi, 'B', true), Some(Kind::Horse));
        assert_eq!(Kind::of(Variant::Ogi, 'R', true), Some(Kind::Dragon));
    }

    #[test]
    fn lowercase_is_not_a_canonical_letter() {
        assert_eq!(Kind::of(Variant::Chess, 'k', false), None);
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
        assert_eq!(Kind::of_piece(piece("g"), pairing), Some(Kind::Gold));
        assert_eq!(Kind::of_piece(piece("-k^"), pairing), Some(Kind::King));
        // The same token is two pieces by camp: the Knight of each style, the
        // Rook holding its castling right and the Dragon.
        assert_eq!(Kind::of_piece(piece("N"), pairing), Some(Kind::Knight));
        assert_eq!(Kind::of_piece(piece("n"), pairing), Some(Kind::OgiKnight));
        assert_eq!(Kind::of_piece(piece("+R"), pairing), Some(Kind::Rook));
        assert_eq!(Kind::of_piece(piece("+r"), pairing), Some(Kind::Dragon));
        // A letter of the other camp's vocabulary is no piece of this one.
        assert_eq!(Kind::of_piece(piece("G"), pairing), None);
        assert_eq!(Kind::of_piece(piece("q"), pairing), None);
    }

    #[test]
    fn the_prisoner_is_the_one_foreign_piece_listed() {
        // A derived token between two different variants is a piece of the
        // other style: the xiongqi table lists one, the Prisoner `F'`, plain;
        // no other table lists any.
        for variant in VARIANTS {
            for letter in 'A'..='Z' {
                for enhanced in [false, true] {
                    let prisoner = variant == Variant::Xiongqi && letter == 'F' && !enhanced;
                    assert_eq!(
                        Kind::of_foreign(variant, letter, enhanced),
                        prisoner.then_some(Kind::Silver),
                        "{variant:?} {letter}"
                    );
                }
            }
        }
        // Between chess and ōgi no derived token is a piece.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        for token in ["F'", "R'", "P'", "f'", "r'", "p'", "K^'", "k^'"] {
            assert_eq!(Kind::of_piece(piece(token), pairing), None, "{token}");
        }
    }

    #[test]
    fn the_prisoner_stands_in_the_camp_that_faces_xiongqi() {
        // Ōgi first: `F'` is the Prisoner — a piece of the xiongqi style in
        // the ōgi camp —, `F` the Fu beside it.
        let jc = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert_eq!(Kind::of_piece(piece("F'"), jc), Some(Kind::Silver));
        assert_eq!(Kind::of_piece(piece("F"), jc), Some(Kind::FootSoldier));
        assert!(!is_foot_soldier(piece("F'"), jc));
        // It bears no state and is no royal.
        for token in ["+F'", "-F'", "F^'"] {
            assert_eq!(Kind::of_piece(piece(token), jc), None, "{token}");
        }
        // It never stands in the xiongqi camp: `f'` would be a piece of the
        // ōgi style there, and the ōgi table lists no derived piece.
        assert_eq!(Kind::of_piece(piece("f'"), jc), None);
        // No other letter makes a derived piece, in either camp.
        for token in ["S'", "C'", "c'", "G'", "s'", "K^'", "k^'"] {
            assert_eq!(Kind::of_piece(piece(token), jc), None, "{token}");
        }
        // Ōgi second: the cases swap.
        let cj = VariantAssignment::new(Variant::Xiongqi, Variant::Ogi);
        assert_eq!(Kind::of_piece(piece("f'"), cj), Some(Kind::Silver));
        assert_eq!(Kind::of_piece(piece("F'"), cj), None);
        // Between two xiongqi players the marker selects nothing: `F'` is
        // the letter `F`, which xiongqi does not have.
        let cc = VariantAssignment::mirror(Variant::Xiongqi);
        assert_eq!(Kind::of_piece(piece("F'"), cc), None);
        // Between two ōgi players it is the Fu it spells.
        let jj = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(Kind::of_piece(piece("F'"), jj), Some(Kind::FootSoldier));
    }

    #[test]
    fn a_derived_piece_is_listed_exactly_under_the_keys_of_the_other_document() {
        // Between two different variants, every derived token a camp can
        // spell has a kind if and only if the GGN document of the *other*
        // side's variant has an entry under its derived QPI.
        let docs = VARIANTS.map(|variant| (variant, crate::ggn::document(variant)));
        for first in VARIANTS {
            for second in VARIANTS {
                if first == second {
                    continue;
                }
                let pairing = VariantAssignment::new(first, second);
                for letter in ('A'..='Z').chain('a'..='z') {
                    for state in ["", "+", "-"] {
                        for terminal in ["", "^"] {
                            let token = format!("{state}{letter}{terminal}'");
                            let p = piece(&token);
                            let style = pairing.variant_of_piece(p);
                            let listed = docs
                                .iter()
                                .find(|(variant, _)| *variant == style)
                                .is_some_and(|(_, doc)| {
                                    doc.contains_key(&crate::ggn::qpi_in(p, pairing))
                                });
                            assert_eq!(
                                Kind::of_piece(p, pairing).is_some(),
                                listed,
                                "{first:?}/{second:?} {token}"
                            );
                        }
                    }
                }
            }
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
        // Ōgi neither castles nor double-steps: no `-` but the King's, and no
        // promotion of the King.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        for token in ["-R", "-F", "-G", "-S", "+K^", "K", "G^", "+G^", "F^"] {
            assert_eq!(Kind::of_piece(piece(token), ogi), None, "{token}");
        }
        assert_eq!(Kind::of_piece(piece("-K^"), ogi), Some(Kind::King));
        assert_eq!(Kind::of_piece(piece("+F"), ogi), Some(Kind::Gold));
        // Xiongqi: no marker but its King's `-` and `+` (and the `^` it is
        // never without) and its Soldier's `+`.
        let xiongqi = VariantAssignment::mirror(Variant::Xiongqi);
        for token in [
            "+R", "-R", "-S", "-s", "+C", "-H", "+B", "-E", "+E", "K", "+K", "-K", "S^", "+S^",
            "G^", "g^", "C^", "N", "n",
        ] {
            assert_eq!(Kind::of_piece(piece(token), xiongqi), None, "{token}");
        }
        for (token, kind) in [
            ("K^", Kind::King),
            ("-k^", Kind::King),
            ("+K^", Kind::King),
            ("+k^", Kind::King),
            ("R", Kind::Rook),
            ("c", Kind::Cannon),
            ("H", Kind::XiongqiHorse),
            ("b", Kind::Bear),
            ("E", Kind::Empress),
            ("s", Kind::FootSoldier),
            ("+S", Kind::FootSoldier),
            ("+s", Kind::FootSoldier),
        ] {
            assert_eq!(Kind::of_piece(piece(token), xiongqi), Some(kind), "{token}");
        }
    }

    #[test]
    fn a_foot_soldier_is_told_by_its_kind_not_by_its_letter() {
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        // `S`: a Silver in the ōgi camp, a Soldier in the xiongqi camp.
        assert!(!is_foot_soldier(piece("S"), pairing));
        assert!(is_foot_soldier(piece("s"), pairing));
        // `+s` is the Soldier past its river, a foot-soldier still; `+S`, in
        // the ōgi camp, the Promoted Silver. `-s` is no piece.
        assert!(is_foot_soldier(piece("+s"), pairing));
        assert!(!is_foot_soldier(piece("+S"), pairing));
        assert!(!is_foot_soldier(piece("-s"), pairing));
        // `F`: a Fu; `+F`: a Tokin, which is none.
        assert!(is_foot_soldier(piece("F"), pairing));
        assert!(!is_foot_soldier(piece("+F"), pairing));
        let chess = VariantAssignment::mirror(Variant::Chess);
        assert!(is_foot_soldier(piece("+P"), chess));
        assert!(is_foot_soldier(piece("-p"), chess));
        assert!(!is_foot_soldier(piece("F"), chess));
    }
}
