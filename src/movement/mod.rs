//! Movement components and dispatch piece → [`kind::Kind`] → rule.
//!
//! The components produce the **pseudo-legal** targets (before the self-check
//! filter, which belongs to `legality`). They are *purely geometric*: they know
//! neither `Qi` nor pieces, only squares and an [`Occupancy`] view *relative to
//! the side that is moving*. The caller translates the concrete position into
//! this view.

pub mod attack;
pub mod cannon;
pub mod foot_soldier;
pub mod generate;
pub mod kind;
pub mod lame;
pub mod leaper;
pub mod slider;
pub mod stepper;

use crate::domain::side::Side;

/// A square's occupancy, viewed **relative to the side that is moving**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupancy {
    /// Empty square.
    Empty,
    /// Square occupied by a **friendly** piece: it blocks, with no capture possible.
    Friendly,
    /// Square occupied by an **enemy** piece: capturable.
    Enemy,
}

impl Occupancy {
    /// Classifies a square from its occupant (`None` = empty), from side
    /// `mover`'s point of view.
    #[inline]
    #[must_use]
    pub fn of(occupant: Option<Side>, mover: Side) -> Self {
        match occupant {
            None => Self::Empty,
            Some(side) if side == mover => Self::Friendly,
            Some(_) => Self::Enemy,
        }
    }

    /// True if the square is occupied (friendly or enemy) — hence blocking for a
    /// slider, and opaque for attack detection.
    #[inline]
    #[must_use]
    pub const fn is_occupied(self) -> bool {
        matches!(self, Self::Friendly | Self::Enemy)
    }
}

/// The "forward" rank delta for side `side`: `first` goes up (`+1`), `second`
/// goes down (`-1`). Shared by the foot-soldier and the directional ōgi pieces.
#[inline]
#[must_use]
pub const fn forward(side: Side) -> i8 {
    match side {
        Side::First => 1,
        Side::Second => -1,
    }
}

/// The Gold General's six directions: the four orthogonals and the two
/// **forward** diagonals (never the backward diagonals). "Forward" depends on
/// the side. Single source shared by move generation and attack detection —
/// one step for the Gold General and the pieces promoted to its movement, a
/// slide for the Free Gold.
#[inline]
#[must_use]
pub const fn gold_directions(side: Side) -> [(i8, i8); 6] {
    let fwd = forward(side);
    [(1, 0), (-1, 0), (0, 1), (0, -1), (-1, fwd), (1, fwd)]
}

/// The Silver General's five directions: straight forward and the four
/// diagonals.
#[inline]
#[must_use]
pub const fn silver_directions(side: Side) -> [(i8, i8); 5] {
    match side {
        Side::First => [(0, 1), (-1, 1), (1, 1), (-1, -1), (1, -1)],
        Side::Second => [(0, -1), (-1, -1), (1, -1), (-1, 1), (1, 1)],
    }
}

/// The ōgi Knight's two leaps: two squares forward and one aside.
#[inline]
#[must_use]
pub const fn ogi_knight_offsets(side: Side) -> [(i8, i8); 2] {
    match side {
        Side::First => [(-1, 2), (1, 2)],
        Side::Second => [(-1, -2), (1, -2)],
    }
}

/// The Lance's single direction: straight forward.
#[inline]
#[must_use]
pub const fn lance_direction(side: Side) -> [(i8, i8); 1] {
    [(0, forward(side))]
}
