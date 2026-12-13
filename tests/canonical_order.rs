//! The order of the five recompositions (*Kernel — Sanki* §I.7), measured.
//!
//! The kernel fixes one order — A3′, A2, A3, A4, A5 — and says which parts of
//! it carry weight: the river marker is recomposed **before the royal
//! markers**, which read the squares a Soldier attacks, and so its token;
//! and the royal markers **before the castling rights**, which read the
//! royal's token — castling is listed under the bare royal alone. Nothing
//! else in the order matters: the double-step marker and the en passant
//! window may be recomposed anywhere.
//!
//! This test replays plies of random games of the nine seatings and
//! recomposes each resulting position under **all 120 orders** of the five
//! recompositions, built from the public functions of
//! [`sashite_sanki_engine::canonicalize`]:
//!
//! - every order that keeps those two precedences gives the canonical
//!   position, on every ply — twenty orders;
//! - each of the two precedences is necessary: on a position written here
//!   for it, the orders that break it — sixty of them — are exactly those
//!   that give another position; and in random play itself, on the larger
//!   sample of the `#[ignore]`d run, every order that breaks one gives
//!   another position on some ply;
//! - the double-step marker and the en passant window commute where a window
//!   opens as where none does: on such plies the 120 orders agree.
//!
//! "Reads" is said of the position a ply has just produced from a canonical
//! one: there only the token of the piece that moved can be stale. (The en
//! passant window and the castling rights read a Soldier's token too, and a
//! Soldier past its river that is not written `+S` would mislead them — but
//! no ply leaves another Soldier than the one it moved without its marker,
//! and the Soldier that has just crossed stands where neither reads it.)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stderr
)]

use sashite_sanki_engine::apply::{apply, Effect};
use sashite_sanki_engine::canonicalize::{
    canonicalize, castling_rights, check_marker, double_step, en_passant_flag, river_marker,
};
use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::variant::Variant;
use sashite_sanki_engine::engine;
use sashite_sanki_engine::legality::resolve::resolve;
use sashite_sanki_engine::position::Position;

/// The five recompositions, in the kernel's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recomposition {
    /// A3′ — the river marker.
    River,
    /// A2 — the royal markers.
    Royal,
    /// A3 — the double-step marker.
    DoubleStep,
    /// A4 — the en passant window.
    EnPassant,
    /// A5 — the castling rights.
    Castling,
}

const KERNEL_ORDER: [Recomposition; 5] = [
    Recomposition::River,
    Recomposition::Royal,
    Recomposition::DoubleStep,
    Recomposition::EnPassant,
    Recomposition::Castling,
];

/// The two precedences that carry weight: `(before, after)`.
const PRECEDENCES: [(Recomposition, Recomposition); 2] = [
    (Recomposition::River, Recomposition::Royal),
    (Recomposition::Royal, Recomposition::Castling),
];

fn recompose_step(step: Recomposition, position: &Position, effect: &Effect) -> Position {
    match step {
        Recomposition::River => river_marker::recompose(position),
        Recomposition::Royal => check_marker::recompose(position),
        Recomposition::DoubleStep => double_step::recompose(position),
        Recomposition::EnPassant => en_passant_flag::recompose(position, effect),
        Recomposition::Castling => castling_rights::recompose(position, effect),
    }
    .expect("a recomposition never fails on a position of play")
}

/// Calls `visit` with each of the 120 orders and the position it gives from
/// `position`, the orders that begin alike sharing their first steps.
fn each_order(
    done: &mut Vec<Recomposition>,
    position: &Position,
    effect: &Effect,
    visit: &mut dyn FnMut(&[Recomposition], &Position),
) {
    if done.len() == KERNEL_ORDER.len() {
        visit(done, position);
        return;
    }
    for step in KERNEL_ORDER {
        if !done.contains(&step) {
            let next = recompose_step(step, position, effect);
            done.push(step);
            each_order(done, &next, effect, visit);
            done.pop();
        }
    }
}

/// The 120 orders.
fn orders() -> Vec<[Recomposition; 5]> {
    fn extend(prefix: &mut Vec<Recomposition>, out: &mut Vec<[Recomposition; 5]>) {
        if prefix.len() == 5 {
            out.push([prefix[0], prefix[1], prefix[2], prefix[3], prefix[4]]);
            return;
        }
        for step in KERNEL_ORDER {
            if !prefix.contains(&step) {
                prefix.push(step);
                extend(prefix, out);
                prefix.pop();
            }
        }
    }
    let mut out = Vec::new();
    extend(&mut Vec::new(), &mut out);
    out
}

fn precedes(order: &[Recomposition; 5], before: Recomposition, after: Recomposition) -> bool {
    let at = |step: Recomposition| order.iter().position(|s| *s == step).unwrap();
    at(before) < at(after)
}

/// The precedences of [`PRECEDENCES`] that `order` breaks.
fn broken(order: &[Recomposition; 5]) -> Vec<usize> {
    PRECEDENCES
        .iter()
        .enumerate()
        .filter(|(_, (before, after))| !precedes(order, *before, *after))
        .map(|(i, _)| i)
        .collect()
}

/// A tiny deterministic generator (no dev-dependency needed).
struct Lcg(u64);
impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % n
    }
}

/// What the orders gave on the plies seen: per order, the plies on which it
/// gave another position than the canonical one.
struct Tally {
    orders: Vec<[Recomposition; 5]>,
    differing: Vec<u64>,
    plies: u64,
}

impl Tally {
    fn new() -> Self {
        let orders = orders();
        let differing = vec![0; orders.len()];
        Self {
            orders,
            differing,
            plies: 0,
        }
    }

    /// Recomposes the position `mv` gives from `position` under every order.
    fn ply(&mut self, position: &Position, mv: &Move) {
        let effect = resolve(position, mv).expect("a legal move resolves");
        let applied = apply(position, effect).expect("a legal move applies");
        let canonical = canonicalize(&applied, &effect)
            .expect("canonicalization")
            .to_feen();
        self.plies += 1;
        let orders = &self.orders;
        let differing = &mut self.differing;
        let mut seen = 0;
        each_order(&mut Vec::new(), &applied, &effect, &mut |order, result| {
            let index = orders
                .iter()
                .position(|o| o.as_slice() == order)
                .expect("one of the 120 orders");
            seen += 1;
            if result.to_feen() != canonical {
                assert!(
                    !broken(&orders[index]).is_empty(),
                    "{order:?} keeps both precedences and differs after {mv:?} from {}",
                    position.to_feen()
                );
                differing[index] += 1;
            }
        });
        assert_eq!(seen, orders.len());
    }

    /// Asserts that, on the plies seen, the orders that gave another
    /// position than the canonical one are exactly those `breaks` tells.
    fn assert_differed_exactly(&self, breaks: impl Fn(&[Recomposition; 5]) -> bool) {
        for (order, differing) in self.orders.iter().zip(&self.differing) {
            assert_eq!(*differing > 0, breaks(order), "{order:?}");
        }
    }

    /// The most plies on which an order that breaks precedence `i`
    /// **alone** differed.
    fn witnesses(&self, i: usize) -> u64 {
        self.orders
            .iter()
            .zip(&self.differing)
            .filter(|(order, _)| broken(order) == [i])
            .map(|(_, n)| *n)
            .max()
            .unwrap_or(0)
    }
}

#[test]
fn twenty_orders_keep_the_two_precedences() {
    let kept = orders().iter().filter(|o| broken(o).is_empty()).count();
    assert_eq!(orders().len(), 120);
    assert_eq!(kept, 20);
}

#[test]
fn the_two_precedences_are_necessary_on_positions_written_for_them() {
    let mut tally = Tally::new();
    // A3′ before A2: the Soldier that crosses onto d5 attacks c5 sideways —
    // as `+S`, the token that capture is listed under. Recomposed after the
    // royal markers, its check is not written.
    let position = Position::parse("8/8/8/2k^5/3S4/8/8/4K^3 / C/c").unwrap();
    let crossing = engine::legal_moves(&position)
        .into_iter()
        .find(|mv| {
            engine::apply(&position, mv)
                .unwrap()
                .to_feen()
                .contains("-k^+S")
        })
        .expect("the Soldier crosses and gives check");
    tally.ply(&position, &crossing);
    // The sixty orders that recompose the royal markers first, and no other.
    tally.assert_differed_exactly(|order| {
        !precedes(order, Recomposition::River, Recomposition::Royal)
    });

    // A2 before A5: the Knight parries the check of the e-file by stepping
    // onto e4. After apply the King still bears the `-` of the position
    // before, until A2 removes it; and castling is listed under `K^` alone.
    // Recomposed before the royal markers, the right is written blocked
    // (`-R`) where the King may castle (`+R`).
    let mut tally = Tally::new();
    let position = Position::parse("4r3/7k^/8/8/8/8/3N4/4-K^2-R / W/w").unwrap();
    let parry = engine::legal_moves(&position)
        .into_iter()
        .find(|mv| {
            engine::apply(&position, mv)
                .unwrap()
                .to_feen()
                .ends_with("/4K^2+R / w/W")
        })
        .expect("a ply parries the check and leaves castling performable");
    tally.ply(&position, &parry);
    // The sixty orders that recompose the castling rights first, and no
    // other.
    tally.assert_differed_exactly(|order| {
        !precedes(order, Recomposition::Royal, Recomposition::Castling)
    });
}

#[test]
fn the_double_step_marker_and_the_en_passant_window_commute() {
    // A double step that opens the window — the Pawn on d4 may take —, and
    // one that opens none: `+P` becomes `-P` in the one, `P` in the other,
    // whichever of the two recompositions comes first. (No river, no check
    // and no castling right on these boards: the 120 orders agree.)
    for (feen, result) in [
        (
            "4k^3/8/8/8/3p4/8/4+P3/4K^3 / W/w",
            "4k^3/8/8/8/3p-P3/8/8/4K^3 / w/W",
        ),
        (
            "4k^3/8/8/8/8/3p4/4+P3/4K^3 / W/w",
            "4k^3/8/8/8/4P3/3p4/8/4K^3 / w/W",
        ),
    ] {
        let mut tally = Tally::new();
        let position = Position::parse(feen).unwrap();
        let double_step = engine::legal_moves(&position)
            .into_iter()
            .find(|mv| engine::apply(&position, mv).unwrap().to_feen() == result)
            .expect("the Pawn double-steps");
        tally.ply(&position, &double_step);
        tally.assert_differed_exactly(|_| false);
    }
}

/// Replays `games` random games of `plies` plies at most in each of the nine
/// seatings, recomposing under every order the position of each ply played
/// and, at one position in sixteen, of every legal reply. [`Tally::ply`]
/// asserts, ply by ply, that an order that keeps both precedences gives the
/// canonical position.
fn random_play(games: usize, plies: usize, seed: u64) -> Tally {
    let variants = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
    let mut tally = Tally::new();
    let mut rng = Lcg(seed);
    for first in variants {
        for second in variants {
            for _game in 0..games {
                let mut position =
                    sashite_sanki_engine::rules::initial_position(first, second).unwrap();
                for _ply in 0..plies {
                    let moves = engine::legal_moves(&position);
                    if moves.is_empty() {
                        break;
                    }
                    if rng.below(16) == 0 {
                        for mv in &moves {
                            tally.ply(&position, mv);
                        }
                    }
                    let mv = &moves[rng.below(moves.len())];
                    tally.ply(&position, mv);
                    position = engine::apply(&position, mv).unwrap();
                }
            }
        }
    }
    let kept = tally.differing.iter().filter(|n| **n == 0).count();
    eprintln!(
        "plies={} orders that never differed={kept} plies that show a precedence necessary: \
         A3′ before A2 {}, A2 before A5 {}",
        tally.plies,
        tally.witnesses(0),
        tally.witnesses(1)
    );
    tally
}

#[test]
fn every_order_that_keeps_the_two_precedences_is_canonical_in_random_play() {
    let tally = random_play(2, 120, 0x5a6e_4b15_0d17_2026);
    assert!(tally.plies > 5_000, "too few plies: {}", tally.plies);
}

/// The same on a sample large enough for random play itself to show each
/// precedence necessary: the orders that never differ are then exactly the
/// twenty that keep both.
#[test]
#[ignore = "about half a minute in a release build, ten in a debug one — on demand"]
fn the_orders_that_never_differ_are_exactly_those_that_keep_the_two_precedences() {
    let tally = random_play(24, 160, 0x5a6e_4b15_0d17_2026);
    assert!(tally.plies > 100_000, "too few plies: {}", tally.plies);
    assert!(tally.witnesses(0) > 0, "A3′ before A2 never exercised");
    assert!(tally.witnesses(1) > 0, "A2 before A5 never exercised");
    tally.assert_differed_exactly(|order| !broken(order).is_empty());
}
