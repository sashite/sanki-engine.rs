//! `Variant` and `VariantAssignment`.
//!
//! The three Sanki variants share a single 8×8 board, and each side plays its
//! own variant. A variant is selected by the SIN style letter (`W` → Chess,
//! `C` → Xiongqi, `J` → Ogi); applying that mapping belongs to the style layer,
//! while this module only defines the variant types the rest of the engine
//! consumes.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;

/// One of the three Sanki variants played on the shared 8×8 board.
///
/// The set is closed by definition (*sanki* = "three games"), so it is
/// intentionally not `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Variant {
    /// Western chess (style `W`).
    Chess,
    /// Ōgi — an 8×8 adaptation of shōgi (style `J`).
    Ogi,
    /// Xiongqi — an 8×8 adaptation of xiàngqí (style `C`).
    Xiongqi,
}

impl Variant {
    /// Whether the variant **castles**: its table has a castling possibility,
    /// and its Rook bears the right as a state (`+R` available now, `-R`
    /// retained but blocked). Chess alone does: the ōgi `+R` is the Dragon,
    /// and a xiongqi Chariot bears no marker.
    #[inline]
    #[must_use]
    pub const fn castles(self) -> bool {
        match self {
            Self::Chess => true,
            Self::Ogi | Self::Xiongqi => false,
        }
    }

    /// Whether the variant's foot-soldier **double-steps** from its home rank:
    /// it then bears the eligibility as a state (`+`), and the en-passant
    /// window as another (`-`). Chess alone does: `+F` is the ōgi Tokin, and
    /// the `+` of a xiongqi Soldier is its river crossed
    /// ([`crosses_river`](Self::crosses_river)).
    #[inline]
    #[must_use]
    pub const fn double_steps(self) -> bool {
        match self {
            Self::Chess => true,
            Self::Ogi | Self::Xiongqi => false,
        }
    }

    /// Whether the variant's foot-soldier **crosses a river**: it then bears
    /// the state `+` exactly while it stands past it
    /// ([`past_river`](Self::past_river); *Kernel — Sanki* §I.7, A3′), and
    /// the variant's table lists under that state what the crossing gives —
    /// the xiongqi Soldier's sideways step. Xiongqi alone does.
    #[inline]
    #[must_use]
    pub const fn crosses_river(self) -> bool {
        match self {
            Self::Xiongqi => true,
            Self::Chess | Self::Ogi => false,
        }
    }

    /// Whether `square` lies **past the river** of `side`'s foot-soldier (the
    /// manifest's `variants.<v>.foot_soldier.river`): ranks 5 to 8 for the
    /// first seat, 4 to 1 for the second, the last rank included — and no
    /// square in a variant that has no river.
    #[inline]
    #[must_use]
    pub const fn past_river(self, side: Side, square: Square) -> bool {
        self.crosses_river()
            && match side {
                Side::First => square.rank() >= Square::RANK_COUNT / 2,
                Side::Second => square.rank() < Square::RANK_COUNT / 2,
            }
    }

    /// The letters of the variant's royals that have the **face** (*Kernel —
    /// Sanki* §I.3, A1′; the manifest's `variants.<v>.face`): a royal of one
    /// of these letters threatens every square of its file and of its rank
    /// that an unbroken run of empty squares joins it to, and captures
    /// nothing there. The xiongqi King has it — whatever its state marker —;
    /// no chess or ōgi royal does.
    #[inline]
    #[must_use]
    pub const fn face(self) -> &'static [char] {
        match self {
            Self::Chess | Self::Ogi => &[],
            Self::Xiongqi => &['K'],
        }
    }
}

/// The variant assigned to each side for a given session.
///
/// The style is native to the side: uppercase tokens map to [`Side::First`],
/// lowercase tokens to [`Side::Second`]. One kind of token departs from it —
/// the *derived* token, which bears the EPIN derivation marker `'`: see
/// [`VariantAssignment::variant_of_piece`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariantAssignment {
    /// The first player's variant.
    pub first: Variant,
    /// The second player's variant.
    pub second: Variant,
}

impl VariantAssignment {
    /// Builds a variant assignment from each side's variant.
    #[inline]
    #[must_use]
    pub const fn new(first: Variant, second: Variant) -> Self {
        Self { first, second }
    }

    /// The assignment in which both sides play `variant` — a same-variant
    /// pairing.
    #[inline]
    #[must_use]
    pub const fn mirror(variant: Variant) -> Self {
        Self {
            first: variant,
            second: variant,
        }
    }

    /// Returns the variant played by `side`.
    #[inline]
    #[must_use]
    pub const fn variant_of(self, side: Side) -> Variant {
        match side {
            Side::First => self.first,
            Side::Second => self.second,
        }
    }

    /// Whether `piece` is a piece of the **other** side's style standing in
    /// its own side's camp: a token bearing the derivation marker, in a
    /// pairing of two different variants (*Kernel — Sanki* §I.2). Between two
    /// variants of one style the marker selects nothing and this is `false`.
    #[inline]
    #[must_use]
    pub fn is_foreign(self, piece: Piece) -> bool {
        piece.is_derived() && self.first != self.second
    }

    /// The side whose player has the style of `piece` — the side that cases
    /// the style letter of its QPI (*Kernel — Sanki* §I.2; QPI §5): the
    /// piece's own side, or the other one for a [foreign](Self::is_foreign)
    /// piece.
    #[inline]
    #[must_use]
    pub fn style_side_of(self, piece: Piece) -> Side {
        if self.is_foreign(piece) {
            piece.side().flip()
        } else {
            piece.side()
        }
    }

    /// The variant of the **style** of `piece` — the variant whose movement
    /// table, promotion table, drop rules and piece vocabulary concern it
    /// (*Kernel — Sanki* §I.2). For every token but a
    /// [foreign](Self::is_foreign) one it is the variant of the piece's own
    /// side.
    #[inline]
    #[must_use]
    pub fn variant_of_piece(self, piece: Piece) -> Variant {
        self.variant_of(self.style_side_of(piece))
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

    use super::{Variant, VariantAssignment};
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use sashite_epin::Identifier as Epin;

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN token"))
    }

    #[test]
    fn mirror_gives_both_sides_the_variant() {
        let both = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(both, VariantAssignment::new(Variant::Ogi, Variant::Ogi));
        assert_eq!(both.variant_of(Side::First), Variant::Ogi);
        assert_eq!(both.variant_of(Side::Second), Variant::Ogi);
    }

    #[test]
    fn a_bare_token_has_the_style_of_its_own_side() {
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        for (token, side, variant) in [
            ("F", Side::First, Variant::Ogi),
            ("+R", Side::First, Variant::Ogi),
            ("c", Side::Second, Variant::Xiongqi),
            ("-k^", Side::Second, Variant::Xiongqi),
        ] {
            let p = piece(token);
            assert!(!pairing.is_foreign(p), "{token}");
            assert_eq!(pairing.style_side_of(p), side, "{token}");
            assert_eq!(pairing.variant_of_piece(p), variant, "{token}");
        }
    }

    #[test]
    fn a_derived_token_has_the_other_sides_style_between_two_styles() {
        // The Prisoner of an ōgi player: a piece of the Chinese style in the
        // ōgi camp, whichever seat the ōgi player holds.
        let ogi_first = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        let prisoner = piece("F'");
        assert!(ogi_first.is_foreign(prisoner));
        assert_eq!(prisoner.side(), Side::First);
        assert_eq!(ogi_first.style_side_of(prisoner), Side::Second);
        assert_eq!(ogi_first.variant_of_piece(prisoner), Variant::Xiongqi);

        let ogi_second = VariantAssignment::new(Variant::Xiongqi, Variant::Ogi);
        let prisoner = piece("f'");
        assert!(ogi_second.is_foreign(prisoner));
        assert_eq!(prisoner.side(), Side::Second);
        assert_eq!(ogi_second.style_side_of(prisoner), Side::First);
        assert_eq!(ogi_second.variant_of_piece(prisoner), Variant::Xiongqi);
    }

    #[test]
    fn the_marker_selects_nothing_between_two_variants_of_one_style() {
        // The Jade King of an ōgi composition: silent.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        let jade = piece("k^'");
        assert!(jade.is_derived());
        assert!(!ogi.is_foreign(jade));
        assert_eq!(ogi.style_side_of(jade), Side::Second);
        assert_eq!(ogi.variant_of_piece(jade), Variant::Ogi);
    }
}
