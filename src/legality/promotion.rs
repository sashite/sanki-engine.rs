//! Promotion — resolving the transformed piece.
//!
//! A variant promotes in one of three ways (*Kernel — Sanki* §I.4, condition
//! 2), read on the variant of the **moved piece's style**:
//!
//! - **last-rank promotion** (chess): a Pawn that **reaches the last rank**
//!   (rank 8 for the first player, rank 1 for the second) promotes, and must;
//!   the actor names the target, another letter.
//! - **optional last-rank promotion** (xiongqi): a Soldier move that **ends on
//!   the last rank** — the forward move that reaches it, or a sideways step
//!   or capture **along** it — *may* promote, the mover choosing: the actor
//!   names the target, another letter, or is absent. A Soldier that declines
//!   stays a Soldier, and may promote by any later move along that rank.
//! - **zone promotion** (ōgi): a board move of an **unpromoted** piece — every
//!   ōgi piece but the King — that **starts or ends in the mover's promotion
//!   zone** (the three ranks farthest from the mover) *may* promote it, the
//!   mover choosing: the actor names the promoted form, or is absent. It
//!   *must* where the unpromoted piece would have no move left: a Fu or a
//!   Lance on the last rank, a Knight on either of the last two. The promoted
//!   form is the same letter under the state `+`.
//!
//! | Variant | What promotes | Targets | Actor |
//! |---------|---------------|---------|-------|
//! | chess   | Pawn `P`, reaching the last rank | `Q` `R` `B` `N` | **required** (names the target) |
//! | xiongqi | Soldier `S`, on a move ending on the last rank | `R` `H` `B` `E` | **optional** (names the target) |
//! | ōgi     | `F` `L` `N` `S` `G` `B` `R`, in the zone | `+F` `+L` `+N` `+S` `+G` `+B` `+R` | **optional** (names the promoted form), required in the forced cases |
//!
//! A move that cannot promote must carry **no** actor. Drops never promote
//! and belong to [`crate::legality::drops`].
//!
//! This module decides the resulting **piece**; cleaning up the transient
//! `+`/`-` markers belongs to [`crate::canonicalize`].

use crate::domain::actor::ActorName;
use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::movement::kind::Kind;
use core::fmt;

/// Rank index of the first player's last rank (rank 8).
const LAST_RANK: u8 = Square::RANK_COUNT - 1;

/// Depth of the ōgi promotion zone: the three ranks farthest from the mover —
/// the opponent's camp, as in shōgi (a parameter of the pairing, `zone`).
pub const ZONE_DEPTH: u8 = 3;

/// Resolves the promotion aspect of a board move.
///
/// Returns:
/// - `Ok(Some(piece))` — promotion: `piece` is the transformed piece to place;
/// - `Ok(None)` — no promotion; the caller keeps the moved piece;
/// - `Err(_)` — missing actor, superfluous actor, or invalid target (illegal move).
///
/// `mover` is the moving piece (side + type), read under the variant of its
/// style in the pairing `variants`; `from -> to` its displacement; `actor` the
/// move's actor field.
pub fn resolve_promotion(
    variants: VariantAssignment,
    mover: Piece,
    from: Square,
    to: Square,
    actor: Option<&ActorName>,
) -> Result<Option<Piece>, PromotionError> {
    let variant = variants.variant_of_piece(mover);
    let kind = Kind::of_piece(mover, variants);
    match variant {
        Variant::Ogi => zone_promotion(kind, mover, from, to, actor),
        Variant::Chess => last_rank_promotion(variant, kind, mover, to, actor, true),
        Variant::Xiongqi => last_rank_promotion(variant, kind, mover, to, actor, false),
    }
}

/// Last-rank promotion (chess, xiongqi): on a foot-soldier move that ends on
/// the mover's last rank, the actor names the target. `mandatory` is the
/// chess rule — the Pawn must promote; without it the promotion is the
/// mover's option — the xiongqi rule, under which the Soldier may also
/// promote by a move **along** the last rank, where it may stand unpromoted.
/// (A Pawn never moves along a rank, so the test on `to` alone serves both.)
fn last_rank_promotion(
    variant: Variant,
    kind: Option<Kind>,
    mover: Piece,
    to: Square,
    actor: Option<&ActorName>,
    mandatory: bool,
) -> Result<Option<Piece>, PromotionError> {
    let promotes = kind == Some(Kind::FootSoldier) && to.rank() == last_rank(mover.side());

    if !promotes {
        // Off the promotion rank (or non-promotable piece): no actor is expected.
        return match actor {
            Some(_) => Err(PromotionError::UnexpectedActor),
            None => Ok(None),
        };
    }

    // Choice promotion: the actor names the target, validated by the table.
    match actor {
        // No target named: the Pawn must promote; the Soldier declines.
        None if mandatory => Err(PromotionError::ActorRequired),
        None => Ok(None),
        Some(name) => {
            let target = name
                .letter_for(variant)
                .ok_or(PromotionError::InvalidTarget)?;
            mover
                .promoted_to(target)
                .map(Some)
                .ok_or(PromotionError::BuildFailed)
        }
    }
}

/// Zone promotion (ōgi): the mover's choice on a qualifying move, forced where
/// the unpromoted piece would have no move left.
fn zone_promotion(
    kind: Option<Kind>,
    mover: Piece,
    from: Square,
    to: Square,
    actor: Option<&ActorName>,
) -> Result<Option<Piece>, PromotionError> {
    let side = mover.side();
    // Every ōgi piece but the King promotes, once: a `+`-marked piece never
    // promotes again.
    let promotable = kind.is_some_and(|kind| !kind.is_royal()) && !mover.is_enhanced();
    let qualifies = promotable && (in_zone(side, from) || in_zone(side, to));

    if !qualifies {
        return match actor {
            Some(_) => Err(PromotionError::UnexpectedActor),
            None => Ok(None),
        };
    }

    match actor {
        // The mover promotes: the actor names the promoted form of this very
        // piece — the same letter under `+`.
        Some(name) => {
            if name.promoted_letter_for(Variant::Ogi) == Some(mover.kind_letter()) {
                Ok(Some(mover.enhanced()))
            } else {
                Err(PromotionError::InvalidTarget)
            }
        }
        // The mover does not — unless the piece would be left without a move.
        None => {
            if must_promote(kind, side, to) {
                Err(PromotionError::ActorRequired)
            } else {
                Ok(None)
            }
        }
    }
}

/// True if a piece of `kind`, left unpromoted on `to`, would have **no move at
/// all** from there: a Fu or a Lance on the last rank, an ōgi Knight on
/// either of the last two — the squares for which the ōgi table lists no
/// possibility of theirs.
#[must_use]
pub fn must_promote(kind: Option<Kind>, side: Side, to: Square) -> bool {
    match kind {
        Some(Kind::FootSoldier | Kind::Lance) => ranks_from_last(side, to) == 0,
        Some(Kind::OgiKnight) => ranks_from_last(side, to) <= 1,
        _ => false,
    }
}

/// True if `square` lies in side `side`'s promotion zone (ōgi): its three
/// farthest ranks.
#[inline]
#[must_use]
pub fn in_zone(side: Side, square: Square) -> bool {
    ranks_from_last(side, square) < ZONE_DEPTH
}

/// How many ranks separate `square` from side `side`'s last rank (0 on it).
#[inline]
const fn ranks_from_last(side: Side, square: Square) -> u8 {
    match side {
        Side::First => LAST_RANK.saturating_sub(square.rank()),
        Side::Second => square.rank(),
    }
}

/// Side `side`'s last rank.
#[inline]
const fn last_rank(side: Side) -> u8 {
    match side {
        Side::First => LAST_RANK,
        Side::Second => 0,
    }
}

/// A promotion-resolution error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromotionError {
    /// The move must promote but no actor names the target: a chess Pawn
    /// reaching the last rank, or an ōgi piece that would be left without a
    /// move (a forced promotion). A xiongqi Soldier never must.
    ActorRequired,
    /// An actor is present where none is expected (a move that cannot promote:
    /// off the last rank or off the zone, a promoted piece, a King).
    UnexpectedActor,
    /// The actor names a target that is not a valid promotion for the variant.
    InvalidTarget,
    /// The promoted piece could not be built (invalid target letter).
    BuildFailed,
}

impl fmt::Display for PromotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::ActorRequired => "promotion required: no target named",
            Self::UnexpectedActor => "superfluous actor: no choice promotion here",
            Self::InvalidTarget => "invalid promotion target for the variant",
            Self::BuildFailed => "cannot build the promoted piece",
        };
        f.write_str(message)
    }
}

impl core::error::Error for PromotionError {}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{in_zone, must_promote, resolve_promotion, PromotionError};
    use crate::domain::actor::ActorName;
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use crate::movement::kind::Kind;
    use sashite_epin::Identifier as Epin;

    const CHESS: VariantAssignment = VariantAssignment::mirror(Variant::Chess);
    const XIONGQI: VariantAssignment = VariantAssignment::mirror(Variant::Xiongqi);
    const OGI: VariantAssignment = VariantAssignment::mirror(Variant::Ogi);

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN"))
    }

    fn actor(name: &str) -> ActorName {
        ActorName::parse(name).expect("valid actor")
    }

    fn token_of(p: Option<Piece>) -> String {
        format!("{}", p.expect("promotion expected"))
    }

    #[test]
    fn chess_choice_promotion() {
        // White pawn reaching e8 -> Queen.
        let got = resolve_promotion(CHESS, piece("P"), sq("e7"), sq("e8"), Some(&actor("queen")))
            .expect("legal");
        assert_eq!(token_of(got), "Q");
        // Black pawn reaching e1 -> Knight (lowercase case).
        let got2 = resolve_promotion(
            CHESS,
            piece("p"),
            sq("e2"),
            sq("e1"),
            Some(&actor("knight")),
        )
        .expect("legal");
        assert_eq!(token_of(got2), "n");
    }

    #[test]
    fn chess_without_actor_refused() {
        assert_eq!(
            resolve_promotion(CHESS, piece("P"), sq("e7"), sq("e8"), None),
            Err(PromotionError::ActorRequired)
        );
    }

    #[test]
    fn chess_invalid_target_refused() {
        // A Pawn cannot promote to King.
        assert_eq!(
            resolve_promotion(CHESS, piece("P"), sq("e7"), sq("e8"), Some(&actor("king"))),
            Err(PromotionError::InvalidTarget)
        );
    }

    // --- Xiongqi: optional last-rank promotion -------------------------------

    /// The four pieces a Soldier may become, with their letters.
    const XIONGQI_TARGETS: [(&str, &str); 4] = [
        ("chariot", "R"),
        ("horse", "H"),
        ("bear", "B"),
        ("empress", "E"),
    ];

    #[test]
    fn xiongqi_soldier_promotes_to_one_of_four_pieces_in_its_own_case() {
        for (name, letter) in XIONGQI_TARGETS {
            let got =
                resolve_promotion(XIONGQI, piece("+S"), sq("d7"), sq("d8"), Some(&actor(name)))
                    .expect("legal");
            assert_eq!(token_of(got), letter, "{name}");
            let got =
                resolve_promotion(XIONGQI, piece("+s"), sq("d2"), sq("d1"), Some(&actor(name)))
                    .expect("legal");
            assert_eq!(token_of(got), letter.to_lowercase(), "{name}");
        }
    }

    #[test]
    fn xiongqi_promotion_may_be_declined() {
        // No actor on the move that reaches the last rank: the Soldier stays
        // a Soldier — where the chess Pawn must name a target.
        assert_eq!(
            resolve_promotion(XIONGQI, piece("+S"), sq("d7"), sq("d8"), None),
            Ok(None)
        );
        assert_eq!(
            resolve_promotion(XIONGQI, piece("+s"), sq("d2"), sq("d1"), None),
            Ok(None)
        );
        assert_eq!(
            resolve_promotion(CHESS, piece("P"), sq("d7"), sq("d8"), None),
            Err(PromotionError::ActorRequired)
        );
    }

    #[test]
    fn xiongqi_soldier_promotes_by_a_later_move_along_the_last_rank() {
        // A Soldier standing unpromoted on its last rank moves sideways, and
        // each such move is again an occasion to promote or to decline.
        for (from, to) in [("d8", "e8"), ("d8", "c8"), ("a8", "b8")] {
            assert_eq!(
                resolve_promotion(XIONGQI, piece("+S"), sq(from), sq(to), None),
                Ok(None),
                "{from}-{to} declined"
            );
            for (name, letter) in XIONGQI_TARGETS {
                let got =
                    resolve_promotion(XIONGQI, piece("+S"), sq(from), sq(to), Some(&actor(name)))
                        .expect("legal");
                assert_eq!(token_of(got), letter, "{from}-{to} {name}");
            }
        }
        // The second player's last rank is rank 1.
        let got = resolve_promotion(
            XIONGQI,
            piece("+s"),
            sq("d1"),
            sq("e1"),
            Some(&actor("horse")),
        )
        .expect("legal");
        assert_eq!(token_of(got), "h");
    }

    #[test]
    fn xiongqi_soldier_never_becomes_a_cannon_a_king_or_a_soldier() {
        for name in [
            "cannon", "king", "soldier", "general", "knight", "queen", "tokin",
        ] {
            for (from, to) in [("d7", "d8"), ("d8", "e8")] {
                assert_eq!(
                    resolve_promotion(XIONGQI, piece("+S"), sq(from), sq(to), Some(&actor(name))),
                    Err(PromotionError::InvalidTarget),
                    "{name} {from}-{to}"
                );
            }
        }
    }

    #[test]
    fn xiongqi_no_promotion_off_the_last_rank() {
        // A forward move short of the last rank, a sideways step past the
        // river: no promotion, and an actor is refused.
        for (token, from, to) in [
            ("+S", "d6", "d7"),
            ("+S", "d7", "e7"),
            ("+S", "d5", "c5"),
            ("S", "d3", "d4"),
            ("S", "d4", "d5"),
        ] {
            assert_eq!(
                resolve_promotion(XIONGQI, piece(token), sq(from), sq(to), None),
                Ok(None)
            );
            assert_eq!(
                resolve_promotion(
                    XIONGQI,
                    piece(token),
                    sq(from),
                    sq(to),
                    Some(&actor("empress"))
                ),
                Err(PromotionError::UnexpectedActor),
                "{from}-{to}"
            );
        }
        // The first player's Soldier on rank 1, the second's on rank 8: their
        // own first rank is no promotion rank (unreachable, a Soldier never
        // moves backward — the rank is read by side all the same).
        assert_eq!(
            resolve_promotion(
                XIONGQI,
                piece("s"),
                sq("d8"),
                sq("e8"),
                Some(&actor("empress"))
            ),
            Err(PromotionError::UnexpectedActor)
        );
    }

    #[test]
    fn the_river_marker_is_not_the_promotion_and_the_target_bears_none() {
        // The Soldier that promotes is the Soldier past its river, `+S`
        // (*Kernel — Sanki* §I.4): the `+` is no promoted form, a `+S` is
        // promoted like any Soldier, and what it becomes is a bare letter.
        // The rule reads the Soldier, whatever its marker.
        for token in ["+S", "S"] {
            for (name, letter) in XIONGQI_TARGETS {
                let got = resolve_promotion(
                    XIONGQI,
                    piece(token),
                    sq("d7"),
                    sq("d8"),
                    Some(&actor(name)),
                )
                .expect("legal")
                .expect("promoted");
                assert_eq!(got.to_string(), letter, "{token} {name}");
                assert!(!got.is_enhanced() && !got.is_diminished());
            }
            // Declined, the Soldier is kept as it is: the caller places the
            // mover.
            assert_eq!(
                resolve_promotion(XIONGQI, piece(token), sq("d7"), sq("d8"), None),
                Ok(None)
            );
        }
        // No `+` is ever the name of a xiongqi promotion: the ōgi actor of
        // the letter's promoted form is no target.
        assert_eq!(
            resolve_promotion(
                XIONGQI,
                piece("+S"),
                sq("d7"),
                sq("d8"),
                Some(&actor("promotedsilver"))
            ),
            Err(PromotionError::InvalidTarget)
        );
    }

    #[test]
    fn only_the_soldier_promotes_in_xiongqi() {
        // Every other xiongqi piece arriving on the last rank keeps its
        // identity, and an actor is refused — a promoted Soldier among them:
        // it is a full Chariot, Horse, Bear or Empress.
        for token in ["K^", "E", "R", "B", "H", "C"] {
            assert_eq!(
                resolve_promotion(XIONGQI, piece(token), sq("d7"), sq("d8"), None),
                Ok(None),
                "{token}"
            );
            assert_eq!(
                resolve_promotion(
                    XIONGQI,
                    piece(token),
                    sq("d7"),
                    sq("d8"),
                    Some(&actor("empress"))
                ),
                Err(PromotionError::UnexpectedActor),
                "{token}"
            );
        }
    }

    #[test]
    fn a_soldier_is_read_by_its_camp() {
        // `S` on the last rank of an ōgi camp is a Silver: the ōgi rule — the
        // zone, its own promoted form — applies, never the xiongqi targets.
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert_eq!(
            resolve_promotion(
                pairing,
                piece("S"),
                sq("d7"),
                sq("d8"),
                Some(&actor("empress"))
            ),
            Err(PromotionError::InvalidTarget)
        );
        // `+S` there is the Promoted Silver, which promotes no more; `+s`
        // opposite, the Soldier past its river, which may.
        assert_eq!(
            resolve_promotion(
                pairing,
                piece("+S"),
                sq("d7"),
                sq("d8"),
                Some(&actor("promotedsilver"))
            ),
            Err(PromotionError::UnexpectedActor)
        );
        let got = resolve_promotion(
            pairing,
            piece("+s"),
            sq("d2"),
            sq("d1"),
            Some(&actor("empress")),
        )
        .expect("legal");
        assert_eq!(token_of(got), "e");
    }

    #[test]
    fn a_prisoner_is_offered_no_promotion() {
        // `F'` in an ōgi camp, against xiongqi, is a piece of the xiongqi
        // style: the ōgi zone does not concern it (*Kernel — Sanki* §I.4,
        // condition 2), and the xiongqi table promotes its Soldier alone.
        // Into the zone, within it, out of it, onto the last rank — where a
        // Fu must promote —: no actor, and none accepted.
        for (pairing, token, squares) in [
            (
                VariantAssignment::new(Variant::Ogi, Variant::Xiongqi),
                "F'",
                [("d5", "d6"), ("d6", "d7"), ("d7", "d8"), ("d6", "c5")],
            ),
            (
                VariantAssignment::new(Variant::Xiongqi, Variant::Ogi),
                "f'",
                [("d4", "d3"), ("d3", "d2"), ("d2", "d1"), ("d3", "c4")],
            ),
        ] {
            for (from, to) in squares {
                assert_eq!(
                    resolve_promotion(pairing, piece(token), sq(from), sq(to), None),
                    Ok(None),
                    "{token} {from} {to}"
                );
                for name in ["tokin", "promotedsilver", "chariot", "empress", "cannon"] {
                    assert_eq!(
                        resolve_promotion(
                            pairing,
                            piece(token),
                            sq(from),
                            sq(to),
                            Some(&actor(name))
                        ),
                        Err(PromotionError::UnexpectedActor),
                        "{token} {from} {to} {name}"
                    );
                }
            }
        }
        // The Fu beside it, on the same squares, is offered the Tokin, and
        // must take it on the last rank.
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert!(resolve_promotion(
            pairing,
            piece("F"),
            sq("d5"),
            sq("d6"),
            Some(&actor("tokin"))
        )
        .is_ok());
        assert_eq!(
            resolve_promotion(pairing, piece("F"), sq("d7"), sq("d8"), None),
            Err(PromotionError::ActorRequired)
        );
    }

    #[test]
    fn outside_zone_no_promotion() {
        // Pawn not reaching the last rank: no promotion, no actor.
        assert_eq!(
            resolve_promotion(CHESS, piece("P"), sq("e4"), sq("e5"), None),
            Ok(None)
        );
    }

    #[test]
    fn outside_zone_with_actor_refused() {
        assert_eq!(
            resolve_promotion(CHESS, piece("P"), sq("e4"), sq("e5"), Some(&actor("queen"))),
            Err(PromotionError::UnexpectedActor)
        );
    }

    #[test]
    fn non_foot_soldier_piece_no_promotion() {
        // A Rook reaching the last rank does not promote.
        assert_eq!(
            resolve_promotion(CHESS, piece("R"), sq("e1"), sq("e8"), None),
            Ok(None)
        );
    }

    // --- Ōgi: zone promotion ------------------------------------------------

    /// Every ōgi piece but the King, with the name of its promoted form.
    const OGI_PROMOTIONS: [(&str, &str); 7] = [
        ("F", "tokin"),
        ("L", "promotedlance"),
        ("N", "promotedknight"),
        ("S", "promotedsilver"),
        ("G", "freegold"),
        ("B", "horse"),
        ("R", "dragon"),
    ];

    #[test]
    fn ogi_zone_is_the_three_farthest_ranks() {
        for (rank, first, second) in [
            ("1", false, true),
            ("2", false, true),
            ("3", false, true),
            ("4", false, false),
            ("5", false, false),
            ("6", true, false),
            ("7", true, false),
            ("8", true, false),
        ] {
            let square = sq(&format!("d{rank}"));
            assert_eq!(in_zone(Side::First, square), first, "first, rank {rank}");
            assert_eq!(in_zone(Side::Second, square), second, "second, rank {rank}");
        }
    }

    #[test]
    fn ogi_promotion_is_the_movers_choice_on_a_qualifying_move() {
        for (token, form) in OGI_PROMOTIONS {
            let name = actor(form);
            // Entering the zone, moving within it, leaving it: each qualifies.
            // (All end on rank 6, from which every piece still has a move:
            // declining is allowed.)
            for (from, to) in [("d5", "d6"), ("e7", "d6"), ("d6", "d5")] {
                let promoted = resolve_promotion(OGI, piece(token), sq(from), sq(to), Some(&name))
                    .expect("a legal promotion");
                assert_eq!(
                    token_of(promoted),
                    format!("+{token}"),
                    "{token} {from}-{to}"
                );
                assert_eq!(
                    resolve_promotion(OGI, piece(token), sq(from), sq(to), None),
                    Ok(None),
                    "{token} {from}-{to} declined"
                );
            }
        }
        // The second player's zone is ranks 3, 2 and 1, and its case is kept.
        let promoted = resolve_promotion(
            OGI,
            piece("s"),
            sq("d4"),
            sq("d3"),
            Some(&actor("promotedsilver")),
        )
        .expect("a legal promotion");
        assert_eq!(token_of(promoted), "+s");
    }

    #[test]
    fn ogi_no_promotion_outside_the_zone() {
        for (token, form) in OGI_PROMOTIONS {
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq("d4"), sq("d5"), None),
                Ok(None)
            );
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq("d4"), sq("d5"), Some(&actor(form))),
                Err(PromotionError::UnexpectedActor),
                "{token}"
            );
        }
        // The first player's own camp is the second's zone, not its own.
        assert_eq!(
            resolve_promotion(OGI, piece("R"), sq("a1"), sq("a3"), Some(&actor("dragon"))),
            Err(PromotionError::UnexpectedActor)
        );
    }

    #[test]
    fn ogi_promotion_is_forced_where_the_piece_would_have_no_move_left() {
        // A Fu or a Lance on the last rank; a Knight on either of the last two.
        for (token, form, from, to) in [
            ("F", "tokin", "d7", "d8"),
            ("L", "promotedlance", "d5", "d8"),
            ("N", "promotedknight", "d6", "e8"),
            ("N", "promotedknight", "d5", "e7"),
            ("f", "tokin", "d2", "d1"),
            ("l", "promotedlance", "d4", "d1"),
            ("n", "promotedknight", "d3", "e1"),
            ("n", "promotedknight", "d4", "e2"),
        ] {
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq(from), sq(to), None),
                Err(PromotionError::ActorRequired),
                "{token} {from}-{to}"
            );
            assert!(
                resolve_promotion(OGI, piece(token), sq(from), sq(to), Some(&actor(form)))
                    .is_ok_and(|placed| placed.is_some()),
                "{token} {from}-{to}"
            );
        }
        // One rank short of that, the choice stands: a Fu or a Lance on the
        // seventh rank, a Knight on the sixth.
        for (token, from, to) in [("F", "d6", "d7"), ("L", "d5", "d7"), ("N", "d4", "e6")] {
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq(from), sq(to), None),
                Ok(None),
                "{token} {from}-{to}"
            );
        }
        // No other piece is ever forced: it always has a move.
        for token in ["S", "G", "B", "R"] {
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq("d7"), sq("d8"), None),
                Ok(None),
                "{token}"
            );
        }
    }

    #[test]
    fn ogi_actor_must_name_the_pieces_own_promoted_form() {
        // Another piece's promoted form, a piece's own name, a chess target.
        for wrong in ["dragon", "fu", "gold", "queen", "promotedsilver"] {
            assert_eq!(
                resolve_promotion(OGI, piece("F"), sq("d6"), sq("d7"), Some(&actor(wrong))),
                Err(PromotionError::InvalidTarget),
                "{wrong}"
            );
        }
    }

    #[test]
    fn ogi_king_and_promoted_pieces_never_promote() {
        for token in ["K^", "+F", "+L", "+N", "+S", "+G", "+B", "+R"] {
            assert_eq!(
                resolve_promotion(OGI, piece(token), sq("d6"), sq("d7"), None),
                Ok(None),
                "{token}"
            );
            for form in ["tokin", "dragon", "freegold", "promotedsilver"] {
                assert_eq!(
                    resolve_promotion(OGI, piece(token), sq("d6"), sq("d7"), Some(&actor(form))),
                    Err(PromotionError::UnexpectedActor),
                    "{token} {form}"
                );
            }
        }
    }

    #[test]
    fn a_gold_general_promotes_in_a_mixed_pairing_too() {
        // Against chess or xiongqi the Gold General starts promoted, and no
        // rule brings an unpromoted one back to the board: taken, it is inert
        // in the other player's hand. Should one stand there all the same (a
        // composed position), it promotes as the table says — the promotion
        // rule is the variant's, not the pairing's.
        for pairing in [
            VariantAssignment::new(Variant::Ogi, Variant::Chess),
            VariantAssignment::new(Variant::Ogi, Variant::Xiongqi),
        ] {
            let promoted = resolve_promotion(
                pairing,
                piece("G"),
                sq("f6"),
                sq("f7"),
                Some(&actor("freegold")),
            )
            .expect("a legal promotion");
            assert_eq!(token_of(promoted), "+G");
            assert_eq!(
                resolve_promotion(pairing, piece("G"), sq("f6"), sq("f7"), None),
                Ok(None)
            );
        }
    }

    #[test]
    fn each_camp_promotes_by_its_own_rule_in_a_mixed_pairing() {
        // Chess (first) against ōgi (second): the same letters, two rules.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        // A chess Rook reaching the eighth rank does not promote...
        assert_eq!(
            resolve_promotion(
                pairing,
                piece("R"),
                sq("a1"),
                sq("a8"),
                Some(&actor("dragon"))
            ),
            Err(PromotionError::UnexpectedActor)
        );
        // ...an ōgi Rook entering its zone (ranks 3 to 1) may.
        let promoted = resolve_promotion(
            pairing,
            piece("r"),
            sq("a8"),
            sq("a2"),
            Some(&actor("dragon")),
        )
        .expect("a legal promotion");
        assert_eq!(token_of(promoted), "+r");
        // A chess Pawn names its target, an ōgi Fu its promoted form.
        assert!(resolve_promotion(
            pairing,
            piece("P"),
            sq("e7"),
            sq("e8"),
            Some(&actor("queen"))
        )
        .is_ok());
        assert_eq!(
            resolve_promotion(
                pairing,
                piece("f"),
                sq("e3"),
                sq("e2"),
                Some(&actor("queen"))
            ),
            Err(PromotionError::InvalidTarget)
        );
    }

    #[test]
    fn must_promote_reads_the_kind() {
        assert!(must_promote(Some(Kind::FootSoldier), Side::First, sq("a8")));
        assert!(!must_promote(
            Some(Kind::FootSoldier),
            Side::First,
            sq("a7")
        ));
        assert!(must_promote(Some(Kind::OgiKnight), Side::Second, sq("a2")));
        assert!(!must_promote(Some(Kind::OgiKnight), Side::Second, sq("a3")));
        assert!(!must_promote(Some(Kind::Gold), Side::First, sq("a8")));
        assert!(!must_promote(None, Side::First, sq("a8")));
    }
}
