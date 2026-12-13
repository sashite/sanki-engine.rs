//! Generation of **pseudo-legal moves** — the "movement" counterpart of
//! [`crate::movement::attack`].
//!
//! [`piece_destinations`] returns the destination squares geometrically
//! reachable by a piece of a position — what the piece is being read from the
//! pairing ([`Kind::of_piece`]) — accounting for blocking and captures, **but without**
//! the higher-order legality constraints: self-check, mandatory promotion, en
//! passant and drops are left to `legality`.
//!
//! The module is **decoupled from `Position`** and only needs the **occupancy**
//! of the other squares (the occupant's side, not its type): it takes an
//! `occupant_side` closure and thus stays pure and directly executable.
//!
//! Most pieces move as they attack; two notable deviations justify this module
//! being distinct from `attack`:
//!
//! - the **Cannon** (xiongqi) is *asymmetric*: it slides onto **empty**
//!   squares as the Chariot, but captures the first piece beyond **exactly
//!   one screen**;
//! - the **foot-soldier** advances and captures differently (the chess Pawn,
//!   which also has the double step).
//!
//! The **face** of the xiongqi King is no movement and is not here: it is a
//! threat the attack module reads ([`crate::movement::attack::is_faced`]).

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::movement::kind::Kind;
use crate::movement::{
    cannon, foot_soldier, gold_directions, lame, lance_direction, leaper, ogi_knight_offsets,
    silver_directions, slider, stepper, Occupancy,
};

/// Pseudo-legal destination squares of `piece`, placed on `from`, in a pairing.
///
/// What the piece is — the variant of its style, native or foreign — is read
/// from `variants` ([`Kind::of_piece`]); it moves **for its own side** (the
/// token's case decides its forward direction and who its enemies are),
/// whichever style it has. A token its variant's table does not list has no
/// destination. `occupant_side(s)` returns the side of the piece occupying
/// `s`, or `None` if the square is empty.
#[must_use]
pub fn piece_destinations(
    piece: Piece,
    variants: VariantAssignment,
    from: Square,
    occupant_side: impl Fn(Square) -> Option<Side>,
) -> Vec<Square> {
    match Kind::of_piece(piece, variants) {
        Some(kind) => destinations_of(
            kind,
            variants.variant_of_piece(piece),
            piece.side(),
            piece.is_enhanced(),
            from,
            occupant_side,
        ),
        None => Vec::new(),
    }
}

/// Pseudo-legal destination squares of the **native** piece of `variant`
/// written `kind_letter` (canonical uppercase letter), plain or under the
/// state `+` (`enhanced`), of side `side`, placed on `from` — the geometry of
/// one entry of the variant's table ([`Kind::of`]). To move a piece of a
/// position, use [`piece_destinations`].
///
/// A token the variant's table does not list has no destination. `enhanced`
/// is the state `+`: a foot-soldier's eligibility for the double step in
/// chess, the promotion in ōgi, the Soldier's river crossed (and the King's
/// face given, which moves nothing) in xiongqi. `occupant_side(s)` returns
/// the side of
/// the piece occupying `s`, or `None` if the square is empty.
#[must_use]
pub fn pseudo_legal_destinations(
    variant: Variant,
    side: Side,
    kind_letter: char,
    enhanced: bool,
    from: Square,
    occupant_side: impl Fn(Square) -> Option<Side>,
) -> Vec<Square> {
    match Kind::of(variant, kind_letter, enhanced) {
        Some(kind) => destinations_of(kind, variant, side, enhanced, from, occupant_side),
        // Not listed by the variant's table: no move.
        None => Vec::new(),
    }
}

/// The destinations of a piece of kind `kind`, `variant` being the variant of
/// its style (which settles a foot-soldier's movement) and `side` its own.
fn destinations_of(
    kind: Kind,
    variant: Variant,
    side: Side,
    enhanced: bool,
    from: Square,
    occupant_side: impl Fn(Square) -> Option<Side>,
) -> Vec<Square> {
    let occ = |s: Square| Occupancy::of(occupant_side(s), side);
    match kind {
        // King (chess/ōgi/xiongqi): one step in the eight directions,
        // captures included.
        Kind::King => stepper::destinations(from, &stepper::KING, occ),
        // Queen (chess).
        Kind::Queen => slider::destinations(from, &slider::OCTILINEAR, occ),
        // Rook (chess/ōgi) / Chariot (xiongqi).
        Kind::Rook => slider::destinations(from, &slider::ORTHOGONAL, occ),
        // Bishop (chess/ōgi).
        Kind::Bishop => slider::destinations(from, &slider::DIAGONAL, occ),
        // Knight (chess).
        Kind::Knight => leaper::destinations(from, &leaper::KNIGHT, occ),
        // Empress (xiongqi): Bishop + chess Knight (disjoint patterns).
        Kind::Empress => {
            let mut out = slider::destinations(from, &slider::DIAGONAL, occ);
            out.extend(leaper::destinations(from, &leaper::KNIGHT, occ));
            out
        }
        // Bear (xiongqi): one square diagonally, or two over an empty eye.
        Kind::Bear => {
            let mut out = stepper::destinations(from, &slider::DIAGONAL, occ);
            out.extend(lame::destinations(from, &lame::BEAR_FAR, occ));
            out
        }
        // Horse (xiongqi): the knight's squares, each through an empty leg.
        Kind::XiongqiHorse => lame::destinations(from, &lame::HORSE, occ),
        // Cannon (xiongqi): the Chariot's slide onto empty squares, and the
        // capture over exactly one screen.
        Kind::Cannon => cannon::destinations(from, occ),
        // Foot-soldiers: Pawn, Fu, Soldier. The double step is the chess
        // Pawn's alone.
        Kind::FootSoldier => foot_soldier::destinations(variant, side, from, enhanced, occ),
        // Gold General (ōgi) and the pieces promoted to its movement: one
        // step in its six directions, captures included.
        Kind::Gold => stepper::destinations(from, &gold_directions(side), occ),
        // Silver General (ōgi): one step in its five directions.
        Kind::Silver => stepper::destinations(from, &silver_directions(side), occ),
        // Lance (ōgi): slides straight forward.
        Kind::Lance => slider::destinations(from, &lance_direction(side), occ),
        // The ōgi Knight: its two forward leaps.
        Kind::OgiKnight => leaper::destinations(from, &ogi_knight_offsets(side), occ),
        // Dragon (ōgi): the Rook's slide, and one step diagonally (disjoint
        // patterns).
        Kind::Dragon => {
            let mut out = slider::destinations(from, &slider::ORTHOGONAL, occ);
            out.extend(stepper::destinations(from, &slider::DIAGONAL, occ));
            out
        }
        // Horse (ōgi): the Bishop's slide, and one step orthogonally.
        Kind::Horse => {
            let mut out = slider::destinations(from, &slider::DIAGONAL, occ);
            out.extend(stepper::destinations(from, &slider::ORTHOGONAL, occ));
            out
        }
        // Free Gold (ōgi): slides in the Gold General's six directions.
        Kind::FreeGold => slider::destinations(from, &gold_directions(side), occ),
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

    use super::{piece_destinations, pseudo_legal_destinations as gen};
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    /// Board: a `(square, occupant_side)` list.
    fn board<'a>(squares: &'a [(&'a str, Side)]) -> impl Fn(Square) -> Option<Side> + 'a {
        move |s| {
            squares
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map(|(_, side)| *side)
        }
    }

    fn empty(_: Square) -> Option<Side> {
        None
    }

    fn set(squares: &[&str]) -> std::collections::BTreeSet<Square> {
        squares.iter().map(|s| sq(s)).collect()
    }

    fn got(v: Vec<Square>) -> std::collections::BTreeSet<Square> {
        v.into_iter().collect()
    }

    #[test]
    fn rook_slides_until_blocked() {
        // First's Rook on a1; friendly on a4, enemy on e1.
        let b = board(&[("a4", Side::First), ("e1", Side::Second)]);
        let d = got(gen(Variant::Chess, Side::First, 'R', false, sq("a1"), &b));
        // File a: a2, a3 (a4 = friendly, blocks without capture).
        assert!(d.contains(&sq("a2")) && d.contains(&sq("a3")));
        assert!(!d.contains(&sq("a4")) && !d.contains(&sq("a5")));
        // Rank 1: b1..d1 then capturing e1, nothing beyond.
        assert!(d.contains(&sq("d1")) && d.contains(&sq("e1")));
        assert!(!d.contains(&sq("f1")));
    }

    #[test]
    fn king_one_step_all_directions_with_capture() {
        // First's King on e4; friendly on d4 (blocks), enemy on e5 (captured).
        let b = board(&[("d4", Side::First), ("e5", Side::Second)]);
        let d = got(gen(Variant::Chess, Side::First, 'K', false, sq("e4"), &b));
        assert_eq!(
            d,
            set(&["f4", "e5", "e3", "f5", "f3", "d5", "d3"]),
            "eight adjacent squares minus the friendly-occupied d4, capturing e5"
        );
    }

    #[test]
    fn queen_slides_all_eight_directions() {
        // First's Queen on d4; friendly on d6 (blocks), enemy on f4 (captured).
        let b = board(&[("d6", Side::First), ("f4", Side::Second)]);
        let d = got(gen(Variant::Chess, Side::First, 'Q', false, sq("d4"), &b));
        // Orthogonal: blocked north (d5 only); captures east (through e4 to f4).
        assert!(d.contains(&sq("d5")) && !d.contains(&sq("d6")) && !d.contains(&sq("d7")));
        assert!(d.contains(&sq("e4")) && d.contains(&sq("f4")) && !d.contains(&sq("g4")));
        // Diagonal reach both ways (a Rook alone would not have this).
        assert!(d.contains(&sq("a1")), "diagonal reach");
        assert!(d.contains(&sq("a7")), "other diagonal reach");
    }

    #[test]
    fn bishop_slides_diagonally_only() {
        let d = got(gen(
            Variant::Chess,
            Side::First,
            'B',
            false,
            sq("d4"),
            empty,
        ));
        assert_eq!(d.len(), 13);
        assert!(d.contains(&sq("a1")));
        assert!(d.contains(&sq("h8")));
        assert!(d.contains(&sq("a7")));
        assert!(d.contains(&sq("g1")));
        assert!(!d.contains(&sq("d8")), "not orthogonal");
    }

    #[test]
    fn knight_leaps_l_shape() {
        // First's Knight on d4; friendly on e6 (blocks), enemy on f5 (captured).
        let b = board(&[("e6", Side::First), ("f5", Side::Second)]);
        let d = got(gen(Variant::Chess, Side::First, 'N', false, sq("d4"), &b));
        assert_eq!(
            d,
            set(&["f5", "f3", "e2", "c2", "b3", "b5", "c6"]),
            "eight L-leaps minus the friendly-occupied e6, capturing f5"
        );
    }

    // --- Xiongqi (`rules-of-xiongqi.md` § Pieces) ---------------------------

    fn xiongqi(side: Side, letter: char, from: &str) -> Vec<Square> {
        gen(Variant::Xiongqi, side, letter, false, sq(from), empty)
    }

    #[test]
    fn xiongqi_king_steps_as_the_chess_king() {
        // One square in the eight directions, to move or to capture — no
        // capture at range any more, and no castling reach.
        let b = board(&[
            ("e7", Side::Second),
            ("d4", Side::First),
            ("f5", Side::Second),
        ]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'K', false, sq("e4"), &b));
        assert_eq!(d, set(&["e5", "e3", "f4", "d5", "d3", "f5", "f3"]));
        assert!(!d.contains(&sq("e7")), "the face captures nothing");
        for from in ["e1", "a1", "d4", "h8"] {
            assert_eq!(
                got(xiongqi(Side::First, 'K', from)),
                got(gen(
                    Variant::Chess,
                    Side::First,
                    'K',
                    false,
                    sq(from),
                    empty
                )),
                "{from}"
            );
        }
        assert!(!xiongqi(Side::First, 'K', "e1").contains(&sq("g1")));
        // Under `+` — the King that gives the check of the face — it is the
        // same King: the same steps.
        assert_eq!(
            got(gen(Variant::Xiongqi, Side::First, 'K', true, sq("e4"), &b)),
            d
        );
        // The Flying General's letter is no xiongqi piece.
        assert!(xiongqi(Side::First, 'G', "e4").is_empty());
    }

    #[test]
    fn empress_bishop_plus_chess_knight() {
        let d = got(xiongqi(Side::First, 'E', "d4"));
        assert!(d.contains(&sq("h8")), "bishop");
        assert!(d.contains(&sq("a1")), "bishop");
        assert!(d.contains(&sq("g1")), "bishop");
        assert!(d.contains(&sq("e6")), "knight");
        assert!(d.contains(&sq("f5")), "knight");
        assert!(!d.contains(&sq("d8")), "no orthogonal move");
        assert!(!d.contains(&sq("h4")), "no orthogonal move");
        assert!(!d.contains(&sq("d5")), "not even one step");
        assert_eq!(d.len(), 21, "13 diagonal squares and 8 leaps");
        // The leap is the chess Knight's: nothing blocks it, where the same
        // pieces around a Horse would. The slide is blocked as a Bishop's.
        let b = board(&[
            ("d5", Side::First),
            ("e4", Side::Second),
            ("d3", Side::First),
            ("c4", Side::Second),
            ("e5", Side::First),
        ]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'E', false, sq("d4"), &b));
        for leap in ["e6", "c6", "f5", "f3", "e2", "c2", "b3", "b5"] {
            assert!(d.contains(&sq(leap)), "{leap}");
        }
        assert!(!d.contains(&sq("e5")) && !d.contains(&sq("f6")), "blocked");
    }

    #[test]
    fn bear_one_square_or_two_over_an_empty_eye() {
        assert_eq!(
            got(xiongqi(Side::First, 'B', "d4")),
            set(&["e5", "f6", "e3", "f2", "c5", "b6", "c3", "b2"])
        );
        // Never a third square.
        assert!(!xiongqi(Side::First, 'B', "d4").contains(&sq("g7")));
        // An enemy on the eye is taken and closes the far square; a friend
        // there closes both. An enemy on the far square is taken.
        let b = board(&[
            ("e5", Side::Second),
            ("c5", Side::First),
            ("f2", Side::Second),
            ("b2", Side::First),
        ]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'B', false, sq("d4"), &b));
        assert_eq!(d, set(&["e5", "e3", "f2", "c3"]));
        // It moves the same for both sides.
        assert_eq!(
            got(xiongqi(Side::Second, 'B', "d4")),
            got(xiongqi(Side::First, 'B', "d4"))
        );
    }

    #[test]
    fn horse_is_blocked_on_its_leg() {
        assert_eq!(
            got(xiongqi(Side::First, 'H', "e4")),
            set(&["f6", "d6", "g5", "g3", "f2", "d2", "c3", "c5"])
        );
        // A piece of either side on e5 closes d6 and f6.
        for blocker in [Side::First, Side::Second] {
            let squares = [("e5", blocker)];
            let b = board(&squares);
            let d = got(gen(Variant::Xiongqi, Side::First, 'H', false, sq("e4"), &b));
            assert_eq!(d, set(&["g5", "g3", "f2", "d2", "c3", "c5"]));
        }
        // From b1 the Horse reaches a3 and c3 through b2, and d2 through c1.
        // At the start its own Cannon stands on b2 and its own Bear on c1: it
        // has no move at all until one of them has left.
        let b = board(&[("c1", Side::First)]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'H', false, sq("b1"), &b));
        assert_eq!(d, set(&["a3", "c3"]));
        let b = board(&[("b2", Side::First)]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'H', false, sq("b1"), &b));
        assert_eq!(d, set(&["d2"]));
        let b = board(&[("b2", Side::First), ("c1", Side::First)]);
        assert!(gen(Variant::Xiongqi, Side::First, 'H', false, sq("b1"), &b).is_empty());
    }

    #[test]
    fn cannon_slides_to_move_and_leaps_one_screen_to_capture() {
        // First's Cannon on b2, as at the start against chess: its own Soldier
        // is not before it, the Pawn of the file is the screen, the Knight
        // behind it the prey.
        let b = board(&[("b7", Side::Second), ("b8", Side::Second)]);
        let d = got(gen(Variant::Xiongqi, Side::First, 'C', false, sq("b2"), &b));
        assert!(d.contains(&sq("b6")), "slides up to the screen");
        assert!(!d.contains(&sq("b7")), "does not take the first piece");
        assert!(d.contains(&sq("b8")), "takes over the screen");
        assert!(d.contains(&sq("a2")) && d.contains(&sq("h2")) && d.contains(&sq("b1")));
        // The letter `C` is xiongqi's alone.
        assert!(gen(Variant::Chess, Side::First, 'C', false, sq("b2"), empty).is_empty());
        assert!(gen(Variant::Ogi, Side::First, 'C', false, sq("b2"), empty).is_empty());
    }

    #[test]
    fn chariot_slides_as_the_rook() {
        let b = board(&[("a4", Side::First), ("e1", Side::Second)]);
        assert_eq!(
            got(gen(Variant::Xiongqi, Side::First, 'R', false, sq("a1"), &b)),
            got(gen(Variant::Chess, Side::First, 'R', false, sq("a1"), &b))
        );
        // It bears no state.
        assert!(gen(Variant::Xiongqi, Side::First, 'R', true, sq("a1"), empty).is_empty());
    }

    #[test]
    fn xiongqi_soldier_delegates_without_a_double_step() {
        // `S`, before the river: one square ahead.
        assert_eq!(got(xiongqi(Side::First, 'S', "e3")), set(&["e4"]));
        // `+S`, past it: ahead and aside; aside alone on the last rank.
        let marked = |from: &str| {
            got(gen(
                Variant::Xiongqi,
                Side::First,
                'S',
                true,
                sq(from),
                empty,
            ))
        };
        assert_eq!(marked("e5"), set(&["e6", "d5", "f5"]));
        assert_eq!(marked("e8"), set(&["d8", "f8"]));
        // The token says the river, not the square: never a second square
        // ahead under `+`, and no step aside without it.
        assert_eq!(marked("e3"), set(&["e4", "d3", "f3"]));
        assert_eq!(got(xiongqi(Side::First, 'S', "e5")), set(&["e6"]));
        assert!(xiongqi(Side::First, 'S', "e8").is_empty());
    }

    #[test]
    fn letters_xiongqi_does_not_field_have_no_move() {
        // The General `G` and the Knight `N` of the earlier revisions are
        // gone; chess's Queen and Pawn were never xiongqi's.
        for letter in ['G', 'N', 'Q', 'P', 'F', 'L'] {
            assert!(xiongqi(Side::First, letter, "e4").is_empty(), "{letter}");
        }
    }

    // --- Ōgi (`rules-of-ogi.md` § Pieces) -----------------------------------

    fn ogi(side: Side, letter: char, promoted: bool, from: &str) -> Vec<Square> {
        gen(Variant::Ogi, side, letter, promoted, sq(from), empty)
    }

    #[test]
    fn gold_general_six_directions_no_backward_diagonal() {
        // 4 orthogonals + 2 forward diagonals; "forward" is the side's own.
        assert_eq!(
            got(ogi(Side::First, 'G', false, "e4")),
            set(&["e5", "e3", "d4", "f4", "d5", "f5"])
        );
        assert_eq!(
            got(ogi(Side::Second, 'G', false, "e4")),
            set(&["e5", "e3", "d4", "f4", "d3", "f3"])
        );
    }

    #[test]
    fn the_four_small_promoted_pieces_move_as_the_gold_general() {
        for letter in ['F', 'L', 'N', 'S'] {
            for side in [Side::First, Side::Second] {
                assert_eq!(
                    got(ogi(side, letter, true, "e4")),
                    got(ogi(side, 'G', false, "e4")),
                    "+{letter} {side:?}"
                );
            }
        }
    }

    #[test]
    fn silver_general_forward_and_the_four_diagonals() {
        assert_eq!(
            got(ogi(Side::First, 'S', false, "e4")),
            set(&["e5", "d5", "f5", "d3", "f3"])
        );
        assert_eq!(
            got(ogi(Side::Second, 'S', false, "e4")),
            set(&["e3", "d3", "f3", "d5", "f5"])
        );
    }

    #[test]
    fn ogi_knight_leaps_forward_only() {
        assert_eq!(got(ogi(Side::First, 'N', false, "e4")), set(&["d6", "f6"]));
        assert_eq!(got(ogi(Side::Second, 'N', false, "e4")), set(&["d2", "f2"]));
        // It leaps: the squares around it do not matter. A friendly piece on
        // a landing square blocks it, an enemy one is taken.
        let b = board(&[
            ("e5", Side::First),
            ("d5", Side::Second),
            ("f5", Side::Second),
            ("d6", Side::First),
            ("f6", Side::Second),
        ]);
        assert_eq!(
            got(gen(Variant::Ogi, Side::First, 'N', false, sq("e4"), &b)),
            set(&["f6"])
        );
        // Too close to the far edge it has no move at all.
        assert!(ogi(Side::First, 'N', false, "e7").is_empty());
        assert!(ogi(Side::Second, 'N', false, "e2").is_empty());
    }

    #[test]
    fn lance_slides_forward_only() {
        assert_eq!(
            got(ogi(Side::First, 'L', false, "e4")),
            set(&["e5", "e6", "e7", "e8"])
        );
        assert_eq!(
            got(ogi(Side::Second, 'L', false, "e4")),
            set(&["e3", "e2", "e1"])
        );
        // Stopped by a friendly piece, capturing an enemy one, never beyond.
        let friendly = board(&[("e6", Side::First)]);
        assert_eq!(
            got(gen(
                Variant::Ogi,
                Side::First,
                'L',
                false,
                sq("e4"),
                &friendly
            )),
            set(&["e5"])
        );
        let enemy = board(&[("e6", Side::Second)]);
        assert_eq!(
            got(gen(Variant::Ogi, Side::First, 'L', false, sq("e4"), &enemy)),
            set(&["e5", "e6"])
        );
    }

    #[test]
    fn fu_steps_and_captures_straight_ahead() {
        assert_eq!(got(ogi(Side::First, 'F', false, "e4")), set(&["e5"]));
        assert_eq!(got(ogi(Side::Second, 'F', false, "e4")), set(&["e3"]));
        // It takes what stands in front of it, and nothing diagonally; it has
        // no double step, from its starting rank or anywhere.
        let b = board(&[
            ("e4", Side::Second),
            ("d4", Side::Second),
            ("f4", Side::Second),
        ]);
        assert_eq!(
            got(gen(Variant::Ogi, Side::First, 'F', false, sq("e3"), &b)),
            set(&["e4"])
        );
        assert_eq!(got(ogi(Side::First, 'F', false, "e3")), set(&["e4"]));
        assert_eq!(got(ogi(Side::Second, 'F', false, "e6")), set(&["e5"]));
    }

    #[test]
    fn ogi_rook_and_bishop_slide_as_their_chess_namesakes() {
        let b = board(&[
            ("d6", Side::First),
            ("f4", Side::Second),
            ("f6", Side::Second),
        ]);
        for letter in ['R', 'B'] {
            assert_eq!(
                got(gen(Variant::Ogi, Side::First, letter, false, sq("d4"), &b)),
                got(gen(
                    Variant::Chess,
                    Side::First,
                    letter,
                    false,
                    sq("d4"),
                    &b
                )),
                "{letter}"
            );
        }
    }

    #[test]
    fn dragon_is_a_rook_with_a_diagonal_step() {
        let d = got(ogi(Side::First, 'R', true, "d4"));
        let rook = got(ogi(Side::First, 'R', false, "d4"));
        let steps = set(&["c3", "c5", "e3", "e5"]);
        assert_eq!(d, rook.union(&steps).copied().collect());
        assert_eq!(d.len(), 18);
        assert!(!d.contains(&sq("f6")), "one diagonal step, no slide");
        // Sliding is blocked as a Rook's is; the step is not a slide.
        let b = board(&[("d5", Side::First), ("e5", Side::Second)]);
        let blocked = got(gen(Variant::Ogi, Side::First, 'R', true, sq("d4"), &b));
        assert!(!blocked.contains(&sq("d5")) && !blocked.contains(&sq("d6")));
        assert!(blocked.contains(&sq("e5")) && !blocked.contains(&sq("f6")));
    }

    #[test]
    fn horse_is_a_bishop_with_an_orthogonal_step() {
        let d = got(ogi(Side::Second, 'B', true, "d4"));
        let bishop = got(ogi(Side::Second, 'B', false, "d4"));
        let steps = set(&["d5", "d3", "c4", "e4"]);
        assert_eq!(d, bishop.union(&steps).copied().collect());
        assert_eq!(d.len(), 17);
        assert!(!d.contains(&sq("d6")), "one orthogonal step, no slide");
    }

    #[test]
    fn free_gold_slides_where_the_gold_general_steps() {
        // First's Free Gold on d4: the four orthogonals and the two forward
        // diagonals, to the edge; never a backward diagonal.
        let d = got(ogi(Side::First, 'G', true, "d4"));
        assert_eq!(
            d,
            set(&[
                "d5", "d6", "d7", "d8", "d3", "d2", "d1", "c4", "b4", "a4", "e4", "f4", "g4", "h4",
                "e5", "f6", "g7", "h8", "c5", "b6", "a7",
            ])
        );
        // Second's: the forward diagonals point down the board.
        let d = got(ogi(Side::Second, 'G', true, "d4"));
        assert_eq!(
            d,
            set(&[
                "d5", "d6", "d7", "d8", "d3", "d2", "d1", "c4", "b4", "a4", "e4", "f4", "g4", "h4",
                "e3", "f2", "g1", "c3", "b2", "a1",
            ])
        );
        // Each line stops at the first piece met: a friendly one blocks, an
        // enemy one is taken.
        let b = board(&[
            ("d6", Side::First),
            ("f6", Side::Second),
            ("b4", Side::Second),
        ]);
        let d = got(gen(Variant::Ogi, Side::First, 'G', true, sq("d4"), &b));
        assert!(d.contains(&sq("d5")) && !d.contains(&sq("d6")) && !d.contains(&sq("d7")));
        assert!(d.contains(&sq("e5")) && d.contains(&sq("f6")) && !d.contains(&sq("g7")));
        assert!(d.contains(&sq("c4")) && d.contains(&sq("b4")) && !d.contains(&sq("a4")));
    }

    #[test]
    fn ogi_king_one_step_all_directions() {
        assert_eq!(ogi(Side::First, 'K', false, "e4").len(), 8);
        assert_eq!(
            got(ogi(Side::First, 'K', false, "e4")),
            got(gen(
                Variant::Chess,
                Side::First,
                'K',
                false,
                sq("e4"),
                empty
            ))
        );
        // No castling reach, and no promoted King.
        assert!(!ogi(Side::First, 'K', false, "e1").contains(&sq("g1")));
        assert!(ogi(Side::First, 'K', true, "e4").is_empty());
    }

    #[test]
    fn letters_ogi_does_not_field_have_no_move() {
        // The Princess `I` and the letter `T` of `sashite.sanki.kernel/1` are
        // gone; chess's Queen and Pawn were never ōgi's.
        for letter in ['I', 'T', 'Q', 'P', 'E'] {
            for promoted in [false, true] {
                assert!(
                    ogi(Side::First, letter, promoted, "e4").is_empty(),
                    "{letter}"
                );
            }
        }
    }

    #[test]
    fn foot_soldier_delegates_with_double_step() {
        // First's Pawn on e2, eligible: e3 + e4.
        let d = got(gen(Variant::Chess, Side::First, 'P', true, sq("e2"), empty));
        assert_eq!(d, set(&["e3", "e4"]));
        // Ineligible: only e3.
        let d2 = got(gen(
            Variant::Chess,
            Side::First,
            'P',
            false,
            sq("e2"),
            empty,
        ));
        assert_eq!(d2, set(&["e3"]));
    }

    #[test]
    fn unknown_letter_no_move() {
        let d = gen(Variant::Chess, Side::First, 'Z', false, sq("e4"), empty);
        assert!(d.is_empty());
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN token"))
    }

    #[test]
    fn a_native_piece_moves_as_the_entry_of_its_own_sides_variant() {
        // Chess (first) against ōgi (second): the same square, the same
        // occupancy, each foot-soldier by its own camp's rule.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        let b = board(&[("d5", Side::Second), ("e5", Side::Second)]);
        for (token, side, variant, letter, enhanced, from) in [
            ("P", Side::First, Variant::Chess, 'P', false, "e4"),
            ("+P", Side::First, Variant::Chess, 'P', true, "e2"),
            ("N", Side::First, Variant::Chess, 'N', false, "e4"),
            ("f", Side::Second, Variant::Ogi, 'F', false, "c6"),
            ("+f", Side::Second, Variant::Ogi, 'F', true, "c6"),
            ("s", Side::Second, Variant::Ogi, 'S', false, "c6"),
            ("n", Side::Second, Variant::Ogi, 'N', false, "c6"),
            ("+g", Side::Second, Variant::Ogi, 'G', true, "c6"),
            ("+r", Side::Second, Variant::Ogi, 'R', true, "c6"),
        ] {
            assert_eq!(
                piece_destinations(piece(token), pairing, sq(from), &b),
                gen(variant, side, letter, enhanced, sq(from), &b),
                "{token}"
            );
        }
        // The Pawn takes on d5 and is blocked on e5; a Fu would take on e5.
        assert_eq!(
            got(piece_destinations(piece("P"), pairing, sq("e4"), &b)),
            set(&["d5"])
        );
    }

    #[test]
    fn a_token_its_variant_does_not_list_has_no_move() {
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        // A letter of the other camp's vocabulary; a foreign token, which no
        // table lists between chess and ōgi.
        for token in ["F", "L", "S", "q", "p", "F'", "R'", "P'", "f'", "r'", "K^'"] {
            assert!(
                piece_destinations(piece(token), pairing, sq("e4"), empty).is_empty(),
                "{token}"
            );
        }
        // A letter of the vocabulary under markers no rule produces on it.
        for token in [
            "+Q", "-N", "B^", "K", "+K^", "R^", "-f", "-g", "+k^", "f^", "-r", "k",
        ] {
            assert!(
                piece_destinations(piece(token), pairing, sq("e4"), empty).is_empty(),
                "{token}"
            );
        }
        // The markers a rule does produce leave the piece what it is.
        for (marked, plain) in [("+R", "R"), ("-R", "R"), ("-K^", "K^"), ("-P", "P")] {
            assert_eq!(
                piece_destinations(piece(marked), pairing, sq("e4"), empty),
                piece_destinations(piece(plain), pairing, sq("e4"), empty),
                "{marked}"
            );
        }
    }

    #[test]
    fn the_marker_is_silent_between_two_variants_of_one_style() {
        // The Jade King of an ōgi composition moves as the King it spells.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(
            piece_destinations(piece("k^'"), ogi, sq("e5"), empty),
            piece_destinations(piece("k^"), ogi, sq("e5"), empty)
        );
        assert_eq!(
            piece_destinations(piece("k^'"), ogi, sq("e5"), empty).len(),
            8
        );
    }
}
