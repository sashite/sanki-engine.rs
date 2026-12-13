//! `ActorName` — the **piece-name** carried by a move's "actor" field — and the
//! `(Variant, ActorName) → base letter` table.
//!
//! In the `[source, destination, actor]` encoding (see `move-encoding-sanki.md`),
//! the third element is non-`null` in exactly two cases:
//! - **drop** (source `null`): it names the piece being placed;
//! - **choice transformation**: it names the chosen promotion target — or, for
//!   an ōgi zone promotion, the promoted form the mover chose to take.
//!
//! The piece-name format is `^[a-z]{1,16}$`. The recognized vocabulary is
//! variant-specific:
//! - **chess** — promotion targets: queen, rook, bishop, knight;
//! - **ōgi** — drop pieces (`sei-sanki.md`, revision note of 14 October 2026):
//!   fu, lance, knight, silver, gold, bishop, rook; and promoted forms
//!   (`frontend-logic.md` § Promotion): tokin, promotedlance, promotedknight,
//!   promotedsilver, freegold, horse, dragon;
//! - **xiongqi** — promotion targets: chariot, horse, bear, empress (the
//!   Soldier never becomes a Cannon); and drop pieces, against ōgi
//!   (`interactions-ogi-xiongqi.md`): cannon — the Cannon a xiongqi player
//!   takes back and drops —, and prisoner — the piece of the xiongqi style
//!   an ōgi player holds and drops, written `F'`.
//!
//! The tables return the **base letter** (uppercase); case, which encodes the
//! side, is applied by the caller (`legality`/`apply`) according to the player
//! to move. A name outside the variant's vocabulary yields `None`, which makes
//! the move illegal in its context.
//!
//! Three tables, one per thing an actor names. [`ActorName::letter_for`]
//! names a **promotion target** by its letter (chess, xiongqi);
//! [`ActorName::promoted_letter_for`] names the **promoted form** of a letter,
//! which ōgi writes as the same letter under the state `+`; and
//! [`ActorName::held_letter_for`] names a piece **in hand** — read in the
//! vocabulary of the variant of the token's *style* (*Kernel — Sanki* §I.4,
//! condition 1), native or derived, so that `fu` and `prisoner` tell an ōgi
//! player's `F` from its `F'`, and so that `cannon`, which a xiongqi player
//! drops, is no target of the Soldier's promotion. (For ōgi, which has no
//! promotion target of another letter, `letter_for` and `for_letter` answer
//! as the table of the pieces in hand does: they are the same seven names.)

use crate::domain::variant::Variant;

/// The piece-name carried by a move's "actor" field (`^[a-z]{1,16}$`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActorName(String);

/// Error returned when validating a piece-name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorNameError {
    /// Length outside the 1–16 range.
    Length,
    /// A character outside `[a-z]`.
    Character,
}

impl ActorName {
    /// Validates and builds an actor name from its textual form.
    ///
    /// # Errors
    /// - [`ActorNameError::Length`] if the length is not within 1–16;
    /// - [`ActorNameError::Character`] if a character is not in `[a-z]`.
    pub fn parse(s: &str) -> Result<Self, ActorNameError> {
        let bytes = s.as_bytes();
        if !(1..=16).contains(&bytes.len()) {
            return Err(ActorNameError::Length);
        }
        if !bytes.iter().all(u8::is_ascii_lowercase) {
            return Err(ActorNameError::Character);
        }
        Ok(Self(s.to_owned()))
    }

    /// The textual form of the name.
    #[inline]
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name that designates the piece of base letter `letter` (uppercase)
    /// in `variant` — the inverse of [`letter_for`](Self::letter_for) — or
    /// `None` if the letter is not one the variant's actor vocabulary names:
    /// a promotion target in chess and xiongqi; in ōgi, a piece in hand, as
    /// [`for_held`](Self::for_held) names it.
    #[must_use]
    pub fn for_letter(variant: Variant, letter: char) -> Option<Self> {
        let name = match variant {
            Variant::Chess => match letter {
                'Q' => "queen",
                'R' => "rook",
                'B' => "bishop",
                'N' => "knight",
                _ => return None,
            },
            // One table for the ōgi pieces in hand: that of `for_held`.
            Variant::Ogi => return Self::for_held(variant, letter, false),
            Variant::Xiongqi => match letter {
                'R' => "chariot",
                'H' => "horse",
                'B' => "bear",
                'E' => "empress",
                _ => return None,
            },
        };
        Some(Self(name.to_owned()))
    }

    /// The base letter of the piece designated by this name in `variant`, or
    /// `None` if the name is not part of that variant's vocabulary: a
    /// promotion target in chess and xiongqi; in ōgi, a piece in hand, as
    /// [`held_letter_for`](Self::held_letter_for) reads it. (The pieces a
    /// xiongqi hand lists — `cannon`, `prisoner` — are no promotion targets,
    /// and are read by `held_letter_for` alone.)
    ///
    /// Matching is variant-first (exhaustive over the enum: adding a variant
    /// would force this table to be completed), then name.
    #[must_use]
    pub fn letter_for(&self, variant: Variant) -> Option<char> {
        match variant {
            Variant::Chess => match self.0.as_str() {
                "queen" => Some('Q'),
                "rook" => Some('R'),
                "bishop" => Some('B'),
                "knight" => Some('N'),
                _ => None,
            },
            // One table for the ōgi pieces in hand: that of `held_letter_for`.
            Variant::Ogi => self.held_letter_for(variant, false),
            Variant::Xiongqi => match self.0.as_str() {
                "chariot" => Some('R'),
                "horse" => Some('H'),
                "bear" => Some('B'),
                "empress" => Some('E'),
                _ => None,
            },
        }
    }

    /// The name of the piece **in hand** of base letter `letter` (uppercase)
    /// in the vocabulary of `variant` — the variant of the token's style —,
    /// `foreign` telling a derived token, one of that style held by the
    /// other camp, from a native one; or `None` if the variant's table lists
    /// no such token in the hand (the manifest's `variants.<v>.drops.letters`).
    ///
    /// Ōgi drops every piece of its army but the King; xiongqi drops its
    /// Cannon, and its table lists one derived piece, the Prisoner (`F'`),
    /// which the camp that holds it drops. Chess drops nothing.
    #[must_use]
    pub fn for_held(variant: Variant, letter: char, foreign: bool) -> Option<Self> {
        held_name(variant, letter, foreign).map(|name| Self(name.to_owned()))
    }

    /// Whether a table lists **in hand** the piece of base letter `letter`
    /// (uppercase) of `variant`, native or `foreign` — whether
    /// [`for_held`](Self::for_held) names it.
    #[inline]
    #[must_use]
    pub const fn is_held(variant: Variant, letter: char, foreign: bool) -> bool {
        held_name(variant, letter, foreign).is_some()
    }

    /// Whether this name is the one [`for_held`](Self::for_held) gives the
    /// piece in hand of base letter `letter` of `variant`, native or
    /// `foreign`.
    #[inline]
    #[must_use]
    pub fn names_held(&self, variant: Variant, letter: char, foreign: bool) -> bool {
        held_name(variant, letter, foreign) == Some(self.0.as_str())
    }

    /// The base letter of the piece **in hand** this name designates in the
    /// vocabulary of `variant`, native or `foreign` — the inverse of
    /// [`for_held`](Self::for_held) — or `None` if it names none.
    #[must_use]
    pub fn held_letter_for(&self, variant: Variant, foreign: bool) -> Option<char> {
        ('A'..='Z').find(|&letter| self.names_held(variant, letter, foreign))
    }

    /// The name of the **promoted form** of the piece of base letter `letter`
    /// (uppercase) in `variant`, where the variant promotes a piece to the
    /// same letter under the state `+` — ōgi, whose seven promotions are
    /// named in `frontend-logic.md` § Promotion; `None` otherwise (a chess or
    /// xiongqi promotion changes the letter, and [`for_letter`](Self::for_letter)
    /// names its target).
    #[must_use]
    pub fn for_promoted(variant: Variant, letter: char) -> Option<Self> {
        let name = match (variant, letter) {
            (Variant::Ogi, 'F') => "tokin",
            (Variant::Ogi, 'L') => "promotedlance",
            (Variant::Ogi, 'N') => "promotedknight",
            (Variant::Ogi, 'S') => "promotedsilver",
            (Variant::Ogi, 'G') => "freegold",
            (Variant::Ogi, 'B') => "horse",
            (Variant::Ogi, 'R') => "dragon",
            _ => return None,
        };
        Some(Self(name.to_owned()))
    }

    /// The base letter whose **promoted form** this name designates in
    /// `variant` — the inverse of [`for_promoted`](Self::for_promoted) — or
    /// `None` if it names none.
    #[must_use]
    pub fn promoted_letter_for(&self, variant: Variant) -> Option<char> {
        match (variant, self.0.as_str()) {
            (Variant::Ogi, "tokin") => Some('F'),
            (Variant::Ogi, "promotedlance") => Some('L'),
            (Variant::Ogi, "promotedknight") => Some('N'),
            (Variant::Ogi, "promotedsilver") => Some('S'),
            (Variant::Ogi, "freegold") => Some('G'),
            (Variant::Ogi, "horse") => Some('B'),
            (Variant::Ogi, "dragon") => Some('R'),
            _ => None,
        }
    }
}

/// The vocabulary of the pieces in hand: the name of the piece of base letter
/// `letter` (uppercase) of `variant`, native or `foreign` (a piece of that
/// style held by the other camp). The one table of these names: every reader
/// — [`ActorName::for_held`], `is_held`, `names_held`, `held_letter_for`, and,
/// for ōgi, `for_letter` and `letter_for` — goes by it.
const fn held_name(variant: Variant, letter: char, foreign: bool) -> Option<&'static str> {
    match (variant, foreign, letter) {
        (Variant::Ogi, false, 'F') => Some("fu"),
        (Variant::Ogi, false, 'L') => Some("lance"),
        (Variant::Ogi, false, 'N') => Some("knight"),
        (Variant::Ogi, false, 'S') => Some("silver"),
        (Variant::Ogi, false, 'G') => Some("gold"),
        (Variant::Ogi, false, 'B') => Some("bishop"),
        (Variant::Ogi, false, 'R') => Some("rook"),
        (Variant::Xiongqi, false, 'C') => Some("cannon"),
        (Variant::Xiongqi, true, 'F') => Some("prisoner"),
        _ => None,
    }
}

impl core::str::FromStr for ActorName {
    type Err = ActorNameError;
    #[inline]
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl core::fmt::Display for ActorName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

impl core::fmt::Display for ActorNameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let msg = match self {
            Self::Length => "a piece-name must be 1 to 16 characters long",
            Self::Character => "a piece-name may only contain the letters [a-z]",
        };
        f.write_str(msg)
    }
}

impl core::error::Error for ActorNameError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{ActorName, ActorNameError};
    use crate::domain::variant::Variant;

    fn name(s: &str) -> ActorName {
        ActorName::parse(s).expect("valid name")
    }

    #[test]
    fn parse_accepts_valid() {
        assert_eq!(name("queen").as_str(), "queen");
        assert_eq!(name("empress").as_str(), "empress");
        assert!(ActorName::parse("abcdefghijklmnop").is_ok()); // 16 characters
    }

    #[test]
    fn parse_rejects_length() {
        assert_eq!(ActorName::parse(""), Err(ActorNameError::Length));
        assert_eq!(
            ActorName::parse("abcdefghijklmnopq"), // 17 characters
            Err(ActorNameError::Length),
        );
    }

    #[test]
    fn parse_rejects_characters() {
        assert_eq!(ActorName::parse("Queen"), Err(ActorNameError::Character));
        assert_eq!(ActorName::parse("a1"), Err(ActorNameError::Character));
        assert_eq!(ActorName::parse("knight!"), Err(ActorNameError::Character));
    }

    #[test]
    fn table_chess() {
        assert_eq!(name("queen").letter_for(Variant::Chess), Some('Q'));
        assert_eq!(name("rook").letter_for(Variant::Chess), Some('R'));
        assert_eq!(name("bishop").letter_for(Variant::Chess), Some('B'));
        assert_eq!(name("knight").letter_for(Variant::Chess), Some('N'));
        // Outside the chess vocabulary.
        assert_eq!(name("king").letter_for(Variant::Chess), None);
        assert_eq!(name("pawn").letter_for(Variant::Chess), None);
        assert_eq!(name("empress").letter_for(Variant::Chess), None);
        assert_eq!(name("bear").letter_for(Variant::Chess), None);
    }

    #[test]
    fn table_ogi() {
        for (piece, letter) in [
            ("fu", 'F'),
            ("lance", 'L'),
            ("knight", 'N'),
            ("silver", 'S'),
            ("gold", 'G'),
            ("bishop", 'B'),
            ("rook", 'R'),
        ] {
            assert_eq!(name(piece).letter_for(Variant::Ogi), Some(letter));
            assert_eq!(
                ActorName::for_letter(Variant::Ogi, letter),
                Some(name(piece))
            );
        }
        // Outside the ōgi vocabulary.
        assert_eq!(name("queen").letter_for(Variant::Ogi), None);
        assert_eq!(name("chariot").letter_for(Variant::Ogi), None);
        assert_eq!(name("king").letter_for(Variant::Ogi), None);
        // A promoted form is never in hand: it names no piece to place.
        assert_eq!(name("tokin").letter_for(Variant::Ogi), None);
        assert_eq!(name("dragon").letter_for(Variant::Ogi), None);
    }

    #[test]
    fn table_ogi_promoted_forms() {
        for (form, letter) in [
            ("tokin", 'F'),
            ("promotedlance", 'L'),
            ("promotedknight", 'N'),
            ("promotedsilver", 'S'),
            ("freegold", 'G'),
            ("horse", 'B'),
            ("dragon", 'R'),
        ] {
            assert_eq!(name(form).promoted_letter_for(Variant::Ogi), Some(letter));
            assert_eq!(
                ActorName::for_promoted(Variant::Ogi, letter),
                Some(name(form))
            );
            // Ōgi's alone: chess and xiongqi promote to another letter.
            assert_eq!(name(form).promoted_letter_for(Variant::Chess), None);
            assert_eq!(name(form).promoted_letter_for(Variant::Xiongqi), None);
        }
        // The King does not promote; a piece's own name is not its promoted form's.
        assert_eq!(ActorName::for_promoted(Variant::Ogi, 'K'), None);
        assert_eq!(name("fu").promoted_letter_for(Variant::Ogi), None);
        assert_eq!(name("gold").promoted_letter_for(Variant::Ogi), None);
        assert_eq!(ActorName::for_promoted(Variant::Chess, 'P'), None);
    }

    #[test]
    fn table_xiongqi() {
        for (piece, letter) in [
            ("chariot", 'R'),
            ("horse", 'H'),
            ("bear", 'B'),
            ("empress", 'E'),
        ] {
            assert_eq!(name(piece).letter_for(Variant::Xiongqi), Some(letter));
            assert_eq!(
                ActorName::for_letter(Variant::Xiongqi, letter),
                Some(name(piece))
            );
        }
        // Outside the xiongqi actor vocabulary: the Soldier never becomes a
        // Cannon, a King or a Soldier, and the Knight is chess's.
        for outside in ["cannon", "king", "soldier", "general", "knight", "queen"] {
            assert_eq!(
                name(outside).letter_for(Variant::Xiongqi),
                None,
                "{outside}"
            );
        }
        for letter in ['C', 'K', 'S', 'N', 'G'] {
            assert_eq!(ActorName::for_letter(Variant::Xiongqi, letter), None);
        }
        // Xiongqi calls its Rook a "chariot".
        assert_eq!(name("rook").letter_for(Variant::Xiongqi), None);
        // `horse` names two things by variant: the xiongqi Horse `H`, a
        // promotion target, and the promoted form of the ōgi Bishop.
        assert_eq!(name("horse").letter_for(Variant::Ogi), None);
        assert_eq!(name("horse").promoted_letter_for(Variant::Ogi), Some('B'));
        assert_eq!(name("horse").promoted_letter_for(Variant::Xiongqi), None);
    }

    #[test]
    fn table_of_the_pieces_in_hand() {
        // Ōgi: the seven pieces it drops, which `for_letter` names from the
        // same table — letter for letter, the King and every other letter
        // left out.
        for letter in 'A'..='Z' {
            let held = ActorName::for_held(Variant::Ogi, letter, false);
            assert_eq!(
                held,
                ActorName::for_letter(Variant::Ogi, letter),
                "{letter}"
            );
            assert_eq!(
                held.is_some(),
                ['F', 'L', 'N', 'S', 'G', 'B', 'R'].contains(&letter),
                "{letter}"
            );
            assert_eq!(ActorName::for_held(Variant::Ogi, letter, true), None);
        }
        // The three readings of the table agree, on every variant, letter
        // and side of the derivation.
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            for foreign in [false, true] {
                for letter in 'A'..='Z' {
                    let held = ActorName::for_held(variant, letter, foreign);
                    assert_eq!(ActorName::is_held(variant, letter, foreign), held.is_some());
                    if let Some(held) = held {
                        assert!(held.names_held(variant, letter, foreign));
                        assert!(!held.names_held(variant, letter, !foreign));
                        assert_eq!(held.held_letter_for(variant, foreign), Some(letter));
                    }
                    assert!(!name("unicorn").names_held(variant, letter, foreign));
                }
            }
        }
        // Xiongqi: its Cannon, native; the Prisoner, derived.
        assert_eq!(
            ActorName::for_held(Variant::Xiongqi, 'C', false),
            Some(name("cannon"))
        );
        assert_eq!(
            ActorName::for_held(Variant::Xiongqi, 'F', true),
            Some(name("prisoner"))
        );
        assert_eq!(
            name("cannon").held_letter_for(Variant::Xiongqi, false),
            Some('C')
        );
        assert_eq!(
            name("prisoner").held_letter_for(Variant::Xiongqi, true),
            Some('F')
        );
        // Each on its own side of the derivation: no native `F`, no derived
        // `C`; and no other xiongqi piece is ever dropped.
        assert_eq!(ActorName::for_held(Variant::Xiongqi, 'F', false), None);
        assert_eq!(ActorName::for_held(Variant::Xiongqi, 'C', true), None);
        assert_eq!(
            name("prisoner").held_letter_for(Variant::Xiongqi, false),
            None
        );
        assert_eq!(name("cannon").held_letter_for(Variant::Xiongqi, true), None);
        for letter in ['K', 'E', 'R', 'B', 'H', 'S'] {
            for foreign in [false, true] {
                assert_eq!(ActorName::for_held(Variant::Xiongqi, letter, foreign), None);
            }
        }
        // The two tables of xiongqi do not meet: a promotion target is no
        // piece in hand, and a piece in hand no promotion target.
        for target in ["chariot", "horse", "bear", "empress"] {
            for foreign in [false, true] {
                assert_eq!(
                    name(target).held_letter_for(Variant::Xiongqi, foreign),
                    None
                );
            }
        }
        assert_eq!(name("cannon").letter_for(Variant::Xiongqi), None);
        assert_eq!(name("prisoner").letter_for(Variant::Xiongqi), None);
        // The Prisoner is no ōgi piece: `fu` names the Fu, `prisoner` nothing
        // of the ōgi vocabulary — and no derived ōgi piece exists.
        assert_eq!(name("prisoner").held_letter_for(Variant::Ogi, false), None);
        assert_eq!(name("fu").held_letter_for(Variant::Ogi, true), None);
        assert_eq!(name("fu").held_letter_for(Variant::Xiongqi, true), None);
        // Chess drops nothing.
        for letter in 'A'..='Z' {
            for foreign in [false, true] {
                assert_eq!(ActorName::for_held(Variant::Chess, letter, foreign), None);
            }
        }
        assert_eq!(name("queen").held_letter_for(Variant::Chess, false), None);
    }

    #[test]
    fn unknown_name_everywhere() {
        let u = name("unicorn");
        assert_eq!(u.letter_for(Variant::Chess), None);
        assert_eq!(u.letter_for(Variant::Ogi), None);
        assert_eq!(u.letter_for(Variant::Xiongqi), None);
    }
}
