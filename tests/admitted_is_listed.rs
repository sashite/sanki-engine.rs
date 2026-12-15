//! A ply is **admitted** exactly when it is **listed**.
//!
//! The engine answers two questions about a ply — "is it one of the legal
//! moves of this position?" ([`engine::legal_moves`]) and "is this ply
//! admitted?" ([`engine::validate`], the resolution of *Kernel — Sanki* §I.4)
//! — and the kernel gives them one answer: the legal set is the set of the
//! plies the resolution admits. Nothing in the code makes the two agree by
//! construction: the first enumerates, the second resolves one triple. A
//! triple the resolution admits and the enumeration does not write is a
//! second spelling of a move, which the kernel does not have.
//!
//! This test holds the two to each other, on positions of two sources:
//!
//! - every position of the legality cases (`tests/conformance/legality.cases.json`)
//!   that the engine reads — the corners the corpus was written for:
//!   castlings, en passant windows, promotions, drops, the pairing
//!   ōgi–xiongqi;
//! - positions of random games of the nine seatings.
//!
//! and on candidate plies of three kinds:
//!
//! - **every listed move** — admitted;
//! - **every listed move under every other actor** — `null` where it names a
//!   piece, each name of a fixed list where it names none or another: admitted
//!   if and only if that triple is itself listed. This is the kind that finds
//!   a superfluous actor let through (a castling carrying one, before 0.13.1);
//! - **random triples** — a square of the side to move or a drop, any
//!   destination, any actor.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::square::Square;
use sashite_sanki_engine::domain::variant::Variant;
use sashite_sanki_engine::engine::{apply, legal_moves, validate};
use sashite_sanki_engine::position::Position;
use sashite_sanki_engine::rules::initial_position;
use serde_json::Value;

const CASES: &str = include_str!("conformance/legality.cases.json");

/// Actor names of the three vocabularies: a promotion target of each kind, a
/// piece that promotes into nothing, a royal, and the two pieces only the
/// pairing ōgi–xiongqi has.
const NAMES: [&str; 12] = [
    "queen",
    "rook",
    "knight",
    "pawn",
    "king",
    "tokin",
    "promotedsilver",
    "freegold",
    "empress",
    "horse",
    "cannon",
    "prisoner",
];

/// A deterministic 64-bit xorshift: a failure is reproducible from the seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn square_name(square: Square) -> String {
    format!(
        "{}{}",
        char::from(b'a' + square.file()),
        char::from(b'1' + square.rank())
    )
}

/// The triple of a move, with its actor replaced.
fn with_actor(mv: &Move, actor: Option<&str>) -> Option<Move> {
    let actor = actor.map_or_else(|| "null".to_owned(), |name| format!("\"{name}\""));
    let content = match mv {
        Move::Board { from, to, .. } => format!(
            "[\"{}\",\"{}\",{actor}]",
            square_name(*from),
            square_name(*to)
        ),
        // A drop without its piece is no ply at all.
        Move::Drop { to, .. } => format!("[null,\"{}\",{actor}]", square_name(*to)),
    };
    Move::parse(&content).ok()
}

/// Holds `validate` to `legal_moves` on one position; returns the number of
/// candidates examined.
fn check(position: &Position, rng: &mut Rng, random: usize) -> usize {
    let legal = legal_moves(position);
    let feen = position.to_feen();
    let mut examined = 0;
    let mut hold = |candidate: &Move| {
        examined += 1;
        assert_eq!(
            validate(position, candidate).is_ok(),
            legal.contains(candidate),
            "admitted and listed disagree: {feen} {candidate:?}"
        );
    };
    for mv in &legal {
        hold(mv);
        for actor in std::iter::once(None).chain(NAMES.iter().copied().map(Some)) {
            if let Some(candidate) = with_actor(mv, actor) {
                hold(&candidate);
            }
        }
    }
    let side = position.active_side();
    let own: Vec<Square> = Square::all()
        .filter(|square| position.piece_at(*square).is_some_and(|p| p.side() == side))
        .collect();
    for _ in 0..random {
        let to = Square::new(rng.below(8) as u8, rng.below(8) as u8).unwrap();
        let actor = (rng.below(3) == 0).then(|| NAMES[rng.below(NAMES.len())]);
        let content = if rng.below(5) == 0 || own.is_empty() {
            format!(
                "[null,\"{}\",\"{}\"]",
                square_name(to),
                NAMES[rng.below(NAMES.len())]
            )
        } else {
            let from = own[rng.below(own.len())];
            let actor = actor.map_or_else(|| "null".to_owned(), |name| format!("\"{name}\""));
            format!(
                "[\"{}\",\"{}\",{actor}]",
                square_name(from),
                square_name(to)
            )
        };
        if let Ok(candidate) = Move::parse(&content) {
            hold(&candidate);
        }
    }
    examined
}

#[test]
fn on_every_position_of_the_legality_cases() {
    let cases: Value = serde_json::from_str(CASES).unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut positions, mut examined) = (0, 0);
    for case in cases["cases"].as_array().unwrap() {
        let Ok(position) = Position::parse(case["position"].as_str().unwrap()) else {
            continue;
        };
        positions += 1;
        examined += check(&position, &mut rng, 16);
    }
    assert!(positions > 300, "{positions} positions read");
    assert!(examined > 50_000, "{examined} candidates examined");
}

#[test]
fn on_random_play_in_the_nine_seatings() {
    const VARIANTS: [Variant; 3] = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for first in VARIANTS {
        for second in VARIANTS {
            let mut position = initial_position(first, second).unwrap();
            for _ in 0..60 {
                check(&position, &mut rng, 16);
                let legal = legal_moves(&position);
                if legal.is_empty() {
                    break;
                }
                position = apply(&position, &legal[rng.below(legal.len())]).unwrap();
            }
        }
    }
}
