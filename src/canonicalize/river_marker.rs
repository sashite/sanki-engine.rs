//! River marker (`+S`) recomposition.
//!
//! In the variant whose foot-soldier crosses a river — xiongqi (Soldier `S`)
//! — the foot-soldier bears the enhanced prefix `+` **exactly while it stands
//! past its river**: board ranks 5 to 8 for the first seat, 4 to 1 for the
//! second, its last rank included ([`Variant::past_river`]; *Kernel — Sanki*
//! §I.7, A3′). The marker is set on the ply that crosses the river, and it is
//! removed from a Soldier that stands before it — a state no ply reaches, a
//! Soldier never moving backward, and that a stale input may show.
//!
//! The marker is **not a promotion**: the Soldier becomes no other piece (its
//! promotion is the last rank's, [`crate::legality::promotion`]), it is a
//! foot-soldier still ([`is_foot_soldier`]), and its `+` is stripped in hand
//! like any state marker ([`crate::capture`]). What it carries is the
//! Soldier's **sideways step**: the variant's table lists that possibility
//! under `+S` alone ([`crate::movement::foot_soldier`], [`crate::ggn`]), so
//! that the river is in the marker, not in the table.
//!
//! This is why the recomposition comes **first**: the squares a Soldier
//! attacks are those of its token, and the royal markers
//! ([`crate::canonicalize::check_marker`]), the en passant window
//! ([`crate::canonicalize::en_passant_flag`]) and the castling rights
//! ([`crate::canonicalize::castling_rights`]) all read attacks. It is a
//! **pure function of the board** — the Soldier's side and rank — and reads
//! no other marker.
//!
//! The foot-soldier of a variant that has no river is never touched: the `+`
//! of a chess Pawn is its double step
//! ([`crate::canonicalize::double_step`]), and `+F` is the ōgi Tokin, which
//! is no foot-soldier.
//!
//! [`Variant::past_river`]: crate::domain::variant::Variant::past_river

use crate::canonicalize::CanonicalizeError;
use crate::domain::square::Square;
use crate::domain::variant::VariantAssignment;
use crate::movement::kind::is_foot_soldier;
use crate::position::{board, Position};
use sashite_epin::Identifier as Epin;

/// Whether the recomposition concerns a pairing: one of its two variants has a
/// river. In every other pairing [`recompose`] returns the position as it is.
#[inline]
#[must_use]
pub fn concerns(variants: VariantAssignment) -> bool {
    variants.first.crosses_river() || variants.second.crosses_river()
}

/// Returns `position` with the river marker of every foot-soldier re-derived:
/// enhanced (`+`) when it stands past its river, normal otherwise — in the
/// variants whose foot-soldier crosses one.
///
/// # Errors
/// - [`CanonicalizeError::Qi`] if applying the token rewrites fails;
/// - [`CanonicalizeError::Position`] if the rewritten position is not Sanki.
///
/// Both are unreachable on a well-formed Sanki position.
pub fn recompose(position: &Position) -> Result<Position, CanonicalizeError> {
    let variants = position.variants();
    // No river in this pairing: nothing to walk.
    if !concerns(variants) {
        return Ok(position.clone());
    }
    let mut changes: Vec<(usize, Option<Epin>)> = Vec::new();

    for square in Square::all() {
        let Some(piece) = position.piece_at(square) else {
            continue;
        };
        let variant = variants.variant_of_piece(piece);
        if !variant.crosses_river() {
            continue;
        }
        // A token whose `+` already says what its rank says has nothing to
        // rewrite, whatever it is: only the others are asked what they are.
        let past = variant.past_river(piece.side(), square);
        if piece.is_enhanced() == past {
            continue;
        }
        // Only the foot-soldier — by what the table says the token is, never
        // by its letter: `S` is a Silver in an ōgi camp, and a Chariot past
        // the river gains nothing.
        if !is_foot_soldier(piece, variants) {
            continue;
        }
        let epin = piece.epin();
        let pin = epin.pin();
        changes.push((
            board::to_index(square),
            Some(epin.with_pin(if past {
                pin.enhanced()
            } else {
                pin.normalized()
            })),
        ));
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

    /// A xiongqi position: the Kings on d1 and f8 (no common line), and
    /// `token` on `square`.
    fn with_soldier(token: &str, square: &str) -> String {
        let target = sq(square);
        let mut ranks = Vec::new();
        for rank in (0..8u8).rev() {
            let mut row = String::new();
            let mut gap = 0u8;
            for file in 0..8u8 {
                let cell = if (file, rank) == (target.file(), target.rank()) {
                    Some(token)
                } else if (file, rank) == (3, 0) {
                    Some("K^")
                } else if (file, rank) == (5, 7) {
                    Some("k^")
                } else {
                    None
                };
                match cell {
                    Some(t) => {
                        if gap > 0 {
                            row.push_str(&gap.to_string());
                            gap = 0;
                        }
                        row.push_str(t);
                    }
                    None => gap = gap.saturating_add(1),
                }
            }
            if gap > 0 {
                row.push_str(&gap.to_string());
            }
            ranks.push(row);
        }
        format!("{} / C/c", ranks.join("/"))
    }

    #[test]
    fn marks_each_soldier_past_its_river_and_no_other() {
        // Ranks 5 to 8 for the first seat, 4 to 1 for the second — the last
        // rank included —, whatever marker the Soldier came with.
        for rank in 1..=8u8 {
            for (file, token, past) in [("a", "S", rank >= 5), ("h", "s", rank <= 4)] {
                let square = format!("{file}{rank}");
                let expected = if past {
                    format!("+{token}")
                } else {
                    token.to_owned()
                };
                for given in [token.to_owned(), format!("+{token}")] {
                    let feen = with_soldier(&given, &square);
                    let after = recompose(&pos(&feen)).expect("recomposition");
                    assert_eq!(token_at(&after, &square), Some(expected.clone()), "{feen}");
                    // Nothing else moved.
                    assert_eq!(after.to_feen(), with_soldier(&expected, &square));
                }
            }
        }
    }

    #[test]
    fn removes_a_stale_marker_before_the_river() {
        let after = recompose(&pos("4k^3/8/2+s5/8/4+S3/8/8/3K^4 / C/c")).expect("recomposition");
        assert_eq!(token_at(&after, "e4"), Some("S".to_owned()));
        assert_eq!(token_at(&after, "c6"), Some("s".to_owned()));
    }

    #[test]
    fn a_canonical_position_comes_back_unchanged() {
        for feen in [
            "rhbek^bhr/1c4c1/s1ssss1s/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/c",
            "4k^3/3+S4/2s5/4+S3/3+s4/2S5/8/3K^4 / C/c",
        ] {
            let after = recompose(&pos(feen)).expect("recomposition");
            assert_eq!(after.to_feen(), feen, "FEEN unchanged");
        }
    }

    #[test]
    fn the_marker_is_the_xiongqi_soldiers_alone() {
        // A chess Pawn and an ōgi Fu have no river: past the middle of the
        // board they gain nothing, and what they bear is left as it is — the
        // Pawn's stale `+` is `double_step`'s to strip, the Tokin is another
        // piece.
        for feen in [
            "4k^3/8/8/4P3/8/8/8/4K^3 / W/w",
            "4k^3/8/8/4+P3/8/8/8/4K^3 / W/w",
            "4k^3/8/8/4F3/8/8/8/4K^3 / J/j",
            "4k^3/8/8/4+F3/8/8/8/4K^3 / J/j",
        ] {
            let after = recompose(&pos(feen)).expect("recomposition");
            assert_eq!(after.to_feen(), feen, "FEEN unchanged");
        }
        // `S` and `+S` in an ōgi camp are the Silver and the Promoted Silver;
        // in the xiongqi camp opposite, the Soldier.
        let after = recompose(&pos("4k^3/8/8/3S4/4s3/8/8/4K^3 / J/c")).expect("recomposition");
        assert_eq!(token_at(&after, "d5"), Some("S".to_owned()), "a Silver");
        assert_eq!(token_at(&after, "e4"), Some("+s".to_owned()), "a Soldier");
        let after = recompose(&pos("4k^3/8/3+S4/8/8/4s3/8/4K^3 / J/c")).expect("recomposition");
        assert_eq!(token_at(&after, "d6"), Some("+S".to_owned()));
        assert_eq!(token_at(&after, "e3"), Some("+s".to_owned()));
        // Against chess, each foot-soldier by its own variant.
        let after = recompose(&pos("4k^3/8/8/3P4/4s3/8/8/4K^3 / W/c")).expect("recomposition");
        assert_eq!(token_at(&after, "d5"), Some("P".to_owned()));
        assert_eq!(token_at(&after, "e4"), Some("+s".to_owned()));
    }

    #[test]
    fn the_recomposition_concerns_the_pairings_that_have_a_river() {
        use super::concerns;
        use crate::domain::variant::{Variant, VariantAssignment};

        let all = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
        for first in all {
            for second in all {
                assert_eq!(
                    concerns(VariantAssignment::new(first, second)),
                    first == Variant::Xiongqi || second == Variant::Xiongqi,
                    "{first:?} {second:?}"
                );
            }
        }
        // Elsewhere nothing is rewritten, whatever the tokens spell.
        for feen in [
            "4k^3/8/8/4+P3/8/8/8/4K^3 / W/w",
            "4k^3/8/8/4+S3/4S3/8/8/4K^3 / J/j",
            "4k^3/8/8/4S3/4+s3/8/8/4K^3 / W/j",
        ] {
            let after = recompose(&pos(feen)).expect("recomposition");
            assert_eq!(after.to_feen(), feen);
        }
    }

    #[test]
    fn a_token_the_table_does_not_list_is_left_alone() {
        // `-S` is no Soldier — a Soldier never double-steps —: nothing to
        // mark.
        let feen = "4k^3/8/8/4-S3/8/8/8/3K^4 / C/c";
        let after = recompose(&pos(feen)).expect("recomposition");
        assert_eq!(after.to_feen(), feen);
    }
}
