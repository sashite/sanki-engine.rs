//! The xiongqi **Cannon** (`C`): pure geometry of a piece that moves one way
//! and captures another.
//!
//! - It **moves** as the Chariot, onto empty squares only: any distance along
//!   a file or a rank, never leaping.
//! - It **captures** along the same lines the first piece standing beyond
//!   exactly one piece — the *screen*, of either side —, which must be an
//!   enemy's. It never captures an adjacent piece, nor one beyond two.
//!
//! So its attack is not its move: [`attacks`] is the capture over a screen
//! alone (*Kernel — Sanki* §I.3, A1 — the slide, whose destination is `empty`,
//! is no attack).

use crate::domain::square::Square;
use crate::movement::slider::ORTHOGONAL;
use crate::movement::Occupancy;

/// Squares reachable as a move by a Cannon from `from`: on each orthogonal
/// ray, the empty squares up to the first occupied one — the screen —, then
/// the first occupied square beyond it if it holds an enemy.
#[must_use]
pub fn destinations(from: Square, occupancy: impl Fn(Square) -> Occupancy) -> Vec<Square> {
    let mut out = Vec::new();
    for &(df, dr) in &ORTHOGONAL {
        let mut sq = from;
        // The slide: empty squares, up to the screen.
        let mut screened = false;
        while let Some(next) = sq.offset(df, dr) {
            sq = next;
            if occupancy(next).is_occupied() {
                screened = true;
                break;
            }
            out.push(next);
        }
        if !screened {
            continue;
        }
        // The capture: the first piece beyond the screen, if an enemy's.
        while let Some(next) = sq.offset(df, dr) {
            sq = next;
            match occupancy(next) {
                Occupancy::Empty => {}
                Occupancy::Enemy => {
                    out.push(next);
                    break;
                }
                Occupancy::Friendly => break,
            }
        }
    }
    out
}

/// True if a Cannon on `from` **attacks** `target`: both stand on one file or
/// rank and exactly one of the squares strictly between them is occupied.
/// (The occupant of `target` itself is not tested.)
#[must_use]
pub fn attacks(from: Square, target: Square, occupancy: impl Fn(Square) -> Occupancy) -> bool {
    for &(df, dr) in &ORTHOGONAL {
        let mut sq = from;
        let mut screens: u8 = 0;
        while let Some(next) = sq.offset(df, dr) {
            if next == target {
                return screens == 1;
            }
            if occupancy(next).is_occupied() {
                screens = screens.saturating_add(1);
                if screens > 1 {
                    break;
                }
            }
            sq = next;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{attacks, destinations};
    use crate::domain::square::Square;
    use crate::movement::{slider, Occupancy};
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
    fn on_an_empty_board_it_moves_as_a_chariot_and_attacks_nothing() {
        for from in Square::all() {
            assert_eq!(
                got(destinations(from, occ(&[]))),
                got(slider::destinations(from, &slider::ORTHOGONAL, occ(&[]))),
                "{from}"
            );
            for target in Square::all() {
                assert!(!attacks(from, target, occ(&[])), "{from} {target}");
            }
        }
    }

    #[test]
    fn it_never_captures_the_first_piece_it_meets() {
        // An adjacent enemy, and a distant one with nothing between: neither
        // is taken, and both stop the slide.
        let board = [("e5", Occupancy::Enemy), ("b4", Occupancy::Enemy)];
        let d = got(destinations(sq("e4"), occ(&board)));
        assert!(!d.contains(&sq("e5")));
        assert!(!d.contains(&sq("b4")));
        assert!(d.contains(&sq("c4")) && d.contains(&sq("d4")));
        assert!(!d.contains(&sq("a4")), "it does not leap to move");
        assert!(!attacks(sq("e4"), sq("e5"), occ(&board)));
        assert!(!attacks(sq("e4"), sq("b4"), occ(&board)));
    }

    #[test]
    fn it_captures_the_first_piece_beyond_one_screen() {
        for screen in [Occupancy::Friendly, Occupancy::Enemy] {
            let board = [("e6", screen), ("e8", Occupancy::Enemy)];
            let d = got(destinations(sq("e4"), occ(&board)));
            assert!(d.contains(&sq("e5")), "slides up to the screen");
            assert!(!d.contains(&sq("e6")), "never onto the screen");
            assert!(!d.contains(&sq("e7")), "never onto an empty square beyond");
            assert!(d.contains(&sq("e8")), "takes over the screen");
            assert!(attacks(sq("e4"), sq("e8"), occ(&board)));
            assert!(attacks(sq("e4"), sq("e7"), occ(&board)));
            assert!(!attacks(sq("e4"), sq("e6"), occ(&board)));
            assert!(!attacks(sq("e4"), sq("e5"), occ(&board)));
        }
    }

    #[test]
    fn the_screen_may_be_adjacent_and_the_target_adjacent_to_it() {
        let board = [("f4", Occupancy::Friendly), ("g4", Occupancy::Enemy)];
        let d = got(destinations(sq("e4"), occ(&board)));
        assert!(d.contains(&sq("g4")));
        assert!(!d.contains(&sq("f4")));
        assert!(!d.contains(&sq("h4")));
    }

    #[test]
    fn a_friend_beyond_the_screen_is_not_taken_and_ends_the_line() {
        let board = [
            ("e5", Occupancy::Enemy),
            ("e6", Occupancy::Friendly),
            ("e7", Occupancy::Enemy),
        ];
        let d = got(destinations(sq("e4"), occ(&board)));
        assert_eq!(
            d,
            set(&["a4", "b4", "c4", "d4", "f4", "g4", "h4", "e3", "e2", "e1"])
        );
    }

    #[test]
    fn two_screens_are_one_too_many() {
        let board = [
            ("e5", Occupancy::Enemy),
            ("e6", Occupancy::Enemy),
            ("e8", Occupancy::Enemy),
        ];
        let d = got(destinations(sq("e4"), occ(&board)));
        assert!(d.contains(&sq("e6")), "the first piece beyond the screen");
        assert!(!d.contains(&sq("e8")));
        assert!(attacks(sq("e4"), sq("e6"), occ(&board)));
        assert!(!attacks(sq("e4"), sq("e7"), occ(&board)));
        assert!(!attacks(sq("e4"), sq("e8"), occ(&board)));
    }

    #[test]
    fn it_attacks_along_files_and_ranks_only() {
        let board = [("f5", Occupancy::Enemy)];
        assert!(!attacks(sq("e4"), sq("g6"), occ(&board)));
        let board = [("c4", Occupancy::Friendly)];
        assert!(attacks(sq("e4"), sq("a4"), occ(&board)));
        assert!(attacks(sq("e4"), sq("b4"), occ(&board)));
        assert!(!attacks(sq("e4"), sq("d4"), occ(&board)));
    }

    #[test]
    fn the_occupant_of_the_target_is_not_tested() {
        // A Cannon defends its own piece beyond a screen.
        let board = [("e6", Occupancy::Enemy), ("e8", Occupancy::Friendly)];
        assert!(attacks(sq("e4"), sq("e8"), occ(&board)));
        assert!(!got(destinations(sq("e4"), occ(&board))).contains(&sq("e8")));
    }
}
