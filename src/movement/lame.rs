//! Lame leapers: pure geometry of pieces that reach a fixed-offset square
//! **through** another square, which must be empty — they leap over nothing.
//!
//! - the xiongqi **Horse** (`H`): one square orthogonally — its *leg* — then
//!   one square diagonally outward. A piece of either side on the leg blocks
//!   the two destinations that pass through it ([`HORSE`]);
//! - the far square of the xiongqi **Bear** (`B`): two squares along a
//!   diagonal, the square between — its *eye* — being empty ([`BEAR_FAR`]).
//!   The Bear's near square is a plain step ([`crate::movement::stepper`]).
//!
//! A path is a pair of offsets from the source: the square that must be empty,
//! then the destination. Unlike a true leaper's, the attack of a lame leaper
//! depends on the occupancy: [`attacks`] reads the leg or the eye.

use crate::domain::square::Square;
use crate::movement::Occupancy;

/// A lame leap: the offset of the square it passes through, then the offset
/// of its destination (deltas `(file, rank)` from the source).
pub type Path = ((i8, i8), (i8, i8));

/// The Horse's eight leaps, each with its leg: the orthogonal neighbour on
/// the side of the leap's long arm.
pub const HORSE: [Path; 8] = [
    ((0, 1), (1, 2)),
    ((0, 1), (-1, 2)),
    ((0, -1), (1, -2)),
    ((0, -1), (-1, -2)),
    ((1, 0), (2, 1)),
    ((1, 0), (2, -1)),
    ((-1, 0), (-2, 1)),
    ((-1, 0), (-2, -1)),
];

/// The Bear's four far squares, each with its eye: the diagonal neighbour
/// between.
pub const BEAR_FAR: [Path; 4] = [
    ((1, 1), (2, 2)),
    ((1, -1), (2, -2)),
    ((-1, 1), (-2, 2)),
    ((-1, -1), (-2, -2)),
];

/// Squares reachable as a move by a lame leaper from `from`, via `paths`: each
/// on-board destination not occupied by a friendly piece (an enemy square is
/// a capture) whose intermediate square is empty.
#[must_use]
pub fn destinations(
    from: Square,
    paths: &[Path],
    occupancy: impl Fn(Square) -> Occupancy,
) -> Vec<Square> {
    let mut out = Vec::new();
    for &((vf, vr), (df, dr)) in paths {
        let (Some(via), Some(target)) = (from.offset(vf, vr), from.offset(df, dr)) else {
            continue;
        };
        if matches!(occupancy(via), Occupancy::Empty)
            && !matches!(occupancy(target), Occupancy::Friendly)
        {
            out.push(target);
        }
    }
    out
}

/// True if a lame leaper from `from`, via `paths`, **attacks** `target`: one
/// of its leaps lands there and the square it passes through is empty. (The
/// occupant of `target` itself is not tested.)
#[must_use]
pub fn attacks(
    from: Square,
    paths: &[Path],
    target: Square,
    occupancy: impl Fn(Square) -> Occupancy,
) -> bool {
    paths.iter().any(|&((vf, vr), (df, dr))| {
        from.offset(df, dr) == Some(target)
            && from
                .offset(vf, vr)
                .is_some_and(|via| matches!(occupancy(via), Occupancy::Empty))
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{attacks, destinations, BEAR_FAR, HORSE};
    use crate::domain::square::Square;
    use crate::movement::{leaper, Occupancy};
    use std::collections::BTreeSet;

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn occ<'a>(pieces: &'a [(&'a str, Occupancy)]) -> impl Fn(Square) -> Occupancy + 'a {
        move |s| {
            pieces
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map_or(Occupancy::Empty, |(_, o)| *o)
        }
    }

    fn set(squares: &[&str]) -> BTreeSet<Square> {
        squares.iter().map(|s| sq(s)).collect()
    }

    fn got(v: Vec<Square>) -> BTreeSet<Square> {
        v.into_iter().collect()
    }

    #[test]
    fn an_unblocked_horse_lands_where_a_knight_does() {
        for from in Square::all() {
            assert_eq!(
                got(destinations(from, &HORSE, occ(&[]))),
                got(leaper::destinations(from, &leaper::KNIGHT, occ(&[]))),
                "{from}"
            );
        }
    }

    #[test]
    fn each_leg_carries_the_two_leaps_of_its_side() {
        // A leg is the orthogonal neighbour, and the leap ends one diagonal
        // step beyond it, away from the source.
        for ((vf, vr), (df, dr)) in HORSE {
            assert_eq!(vf.abs() + vr.abs(), 1, "the leg is orthogonal");
            assert_eq!((df - vf).abs(), 1);
            assert_eq!((dr - vr).abs(), 1);
            assert_eq!(df.abs() + dr.abs(), 3, "the leap is a knight's");
        }
        // A piece of either side on the leg blocks both leaps through it and
        // no other.
        for blocker in [Occupancy::Friendly, Occupancy::Enemy] {
            let board = [("e5", blocker)];
            assert_eq!(
                got(destinations(sq("e4"), &HORSE, occ(&board))),
                set(&["g5", "g3", "f2", "d2", "c3", "c5"]),
                "the north leg blocks d6 and f6"
            );
            let board = [("f4", blocker)];
            assert_eq!(
                got(destinations(sq("e4"), &HORSE, occ(&board))),
                set(&["f6", "d6", "f2", "d2", "c3", "c5"]),
                "the east leg blocks g5 and g3"
            );
        }
    }

    #[test]
    fn a_horse_takes_an_enemy_and_stops_at_a_friend() {
        let board = [("f6", Occupancy::Enemy), ("d6", Occupancy::Friendly)];
        let d = got(destinations(sq("e4"), &HORSE, occ(&board)));
        assert!(d.contains(&sq("f6")));
        assert!(!d.contains(&sq("d6")));
    }

    #[test]
    fn a_piece_beside_the_leap_does_not_block_it() {
        // Only the leg counts: the diagonal neighbour the leap skirts, and the
        // other squares around the Horse, are free to be occupied.
        let board = [
            ("f5", Occupancy::Enemy),
            ("d5", Occupancy::Friendly),
            ("f3", Occupancy::Enemy),
            ("d3", Occupancy::Friendly),
        ];
        assert_eq!(got(destinations(sq("e4"), &HORSE, occ(&board))).len(), 8);
    }

    #[test]
    fn the_horse_attacks_through_an_empty_leg_only() {
        assert!(attacks(sq("e4"), &HORSE, sq("f6"), occ(&[])));
        assert!(attacks(sq("e4"), &HORSE, sq("c3"), occ(&[])));
        assert!(!attacks(sq("e4"), &HORSE, sq("e6"), occ(&[])));
        let board = [("e5", Occupancy::Enemy)];
        assert!(!attacks(sq("e4"), &HORSE, sq("f6"), occ(&board)));
        assert!(!attacks(sq("e4"), &HORSE, sq("d6"), occ(&board)));
        assert!(attacks(sq("e4"), &HORSE, sq("g5"), occ(&board)));
        // The occupant of the target is not tested.
        let board = [("f6", Occupancy::Friendly)];
        assert!(attacks(sq("e4"), &HORSE, sq("f6"), occ(&board)));
    }

    #[test]
    fn the_attack_of_a_horse_is_not_symmetric() {
        // e4 attacks f6 through e5; f6 would attack e4 through f5.
        let board = [("f5", Occupancy::Enemy)];
        assert!(attacks(sq("e4"), &HORSE, sq("f6"), occ(&board)));
        assert!(!attacks(sq("f6"), &HORSE, sq("e4"), occ(&board)));
    }

    #[test]
    fn the_bears_far_square_needs_an_empty_eye() {
        assert_eq!(
            got(destinations(sq("d4"), &BEAR_FAR, occ(&[]))),
            set(&["f6", "f2", "b6", "b2"])
        );
        for blocker in [Occupancy::Friendly, Occupancy::Enemy] {
            let board = [("e5", blocker)];
            assert_eq!(
                got(destinations(sq("d4"), &BEAR_FAR, occ(&board))),
                set(&["f2", "b6", "b2"])
            );
            assert!(!attacks(sq("d4"), &BEAR_FAR, sq("f6"), occ(&board)));
        }
        assert!(attacks(sq("d4"), &BEAR_FAR, sq("f6"), occ(&[])));
        // Never a third square, never the near one (that is a step).
        assert!(!attacks(sq("d4"), &BEAR_FAR, sq("g7"), occ(&[])));
        assert!(!attacks(sq("d4"), &BEAR_FAR, sq("e5"), occ(&[])));
    }

    #[test]
    fn a_far_square_off_the_board_is_no_destination() {
        assert_eq!(
            got(destinations(sq("a1"), &BEAR_FAR, occ(&[]))),
            set(&["c3"])
        );
        assert_eq!(
            got(destinations(sq("a1"), &HORSE, occ(&[]))),
            set(&["b3", "c2"])
        );
    }
}
