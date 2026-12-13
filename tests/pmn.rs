//! Canonical PMN — the correspondence with the Ply content, checked against the
//! rules document (*SEI Rules Document — Sanki*) — for ōgi, as its revision
//! note announces for `sashite.sanki.kernel/2`: the actor suffix names the
//! `+`-marked target, and every demoted piece has its capture suffix — and,
//! for the pairing ōgi–xiongqi, as *Kernel — Sanki* §I.6 has it: the hand
//! token of a turned and of a returned capture is written (`/F'`, `/c`), and
//! a drop names the hand token as held (`F'*e7` for a Prisoner, `c*d4` for
//! the Cannon a xiongqi player takes back).
//!
//! Two sources of moves:
//!
//! - the **legality corpus** (`tests/conformance/legality.json`): every admitted
//!   vector, with the canonical PMN pinned for the vectors the rules document
//!   cites;
//! - **random games** on the nine pairings, played through the engine.
//!
//! For every legal move, the test derives the PMN with [`pmn::to_pmn`], then
//! **asserts each rule of the document independently of the derivation**, from
//! the positions before and after alone — the operator from what moved and what
//! vanished, the actor suffix from the mover's identity, the capture suffix from
//! what entered the capturer's hand — reads the content back with
//! [`pmn::from_pmn`], accepts the string with [`pmn::parse_canonical`], and
//! checks that the other spellings of the same content are refused.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::piece::Piece;
use sashite_sanki_engine::domain::side::Side;
use sashite_sanki_engine::domain::square::Square;
use sashite_sanki_engine::domain::variant::Variant;
use sashite_sanki_engine::pmn::{self, PmnError};
use sashite_sanki_engine::position::Position;
use sashite_sanki_engine::{engine, rules};
use std::collections::BTreeMap;

// ---- independent reading of the rules -------------------------------------

/// The token's letter in its side's case.
fn cased(piece: Piece) -> char {
    let letter = piece.epin().letter().as_char();
    match piece.side() {
        Side::First => letter.to_ascii_uppercase(),
        Side::Second => letter.to_ascii_lowercase(),
    }
}

/// Piece Identity without the transient state markers: in chess every state
/// is transient, and in xiongqi every state is a marker of position (its
/// King's `-` and `+`, its Soldier's `+`); in ōgi the state `+` is the
/// promotion, which is the piece.
fn identity(piece: Piece, variant: Variant) -> (char, bool, bool, bool) {
    (
        cased(piece),
        piece.is_royal(),
        piece.epin().is_derived(),
        variant == Variant::Ogi && piece.is_enhanced(),
    )
}

/// The foot-soldier that promotes on the last rank to a piece the mover
/// names, and that captures en passant: the chess Pawn, the xiongqi Soldier.
fn is_pawn_like(piece: Piece, variant: Variant) -> bool {
    matches!(
        (variant, piece.kind_letter()),
        (Variant::Chess, 'P') | (Variant::Xiongqi, 'S')
    )
}

/// The one foot-soldier that double-steps, and so the one en passant victim:
/// the chess Pawn.
fn double_steps(piece: Piece, variant: Variant) -> bool {
    matches!((variant, piece.kind_letter()), (Variant::Chess, 'P'))
}

/// Ranks to the mover's last rank: 0 on it.
fn ranks_to_go(side: Side, square: Square) -> u8 {
    match side {
        Side::First => 7 - square.rank(),
        Side::Second => square.rank(),
    }
}

/// `rules-of-ogi.md` § Promotion: the three farthest ranks.
fn in_ogi_zone(side: Side, square: Square) -> bool {
    ranks_to_go(side, square) < 3
}

/// The **Prisoner**: a token under the derivation marker, between two
/// different variants — a piece of the other player's style in its own
/// side's camp (`interactions-ogi-xiongqi.md` § The derivation marker and
/// the Prisoner). Between two players of one style the marker selects
/// nothing.
fn is_prisoner(piece: Piece, position: &Position) -> bool {
    piece.epin().is_derived()
        && position.variant_of(Side::First) != position.variant_of(Side::Second)
}

/// An unpromoted ōgi piece that would never move again from `square`.
fn ogi_stuck(piece: Piece, square: Square) -> bool {
    let to_go = ranks_to_go(piece.side(), square);
    !piece.is_enhanced()
        && match piece.kind_letter() {
            'F' | 'L' => to_go == 0,
            'N' => to_go <= 1,
            _ => false,
        }
}

fn hand(position: &Position, side: Side) -> BTreeMap<String, usize> {
    position
        .hand(side)
        .map(|(piece, n)| (piece.to_string(), n))
        .collect()
}

/// What the rules document says the PMN of `mv` is, read from the two positions
/// alone (no use of the legality layer), together with the effect's name.
fn expected_pmn(before: &Position, mv: &Move, after: &Position) -> (String, &'static str) {
    let mover_side = before.active_side();
    let other_side = mover_side.flip();
    let mover_variant = before.variant_of(mover_side);
    let victim_variant = before.variant_of(other_side);
    let my_gain: Vec<(String, usize)> = {
        let (h0, h1) = (hand(before, mover_side), hand(after, mover_side));
        h1.iter()
            .filter_map(|(t, n)| {
                let gained = n.saturating_sub(h0.get(t).copied().unwrap_or(0));
                (gained > 0).then(|| (t.clone(), gained))
            })
            .collect()
    };
    assert_eq!(
        hand(before, other_side),
        hand(after, other_side),
        "the other hand never changes"
    );

    match mv {
        Move::Drop { piece: name, to } => {
            let dropped = after
                .piece_at(*to)
                .expect("the dropped piece stands on `to`");
            assert!(dropped.is_normal() && !dropped.is_royal(), "a drop is bare");
            assert_eq!(dropped.side(), mover_side);
            // An ōgi player drops its own pieces under their names, and its
            // Prisoner; a xiongqi player the Cannon it has taken back, and
            // against ōgi alone; chess nothing.
            let letter = cased(dropped).to_ascii_uppercase();
            let expected_name = if is_prisoner(dropped, before) {
                assert_eq!(
                    (mover_variant, victim_variant),
                    (Variant::Ogi, Variant::Xiongqi)
                );
                assert_eq!(letter, 'F');
                *PRISONER_DROPS.lock().unwrap() += 1;
                "prisoner"
            } else {
                match (mover_variant, letter) {
                    (Variant::Ogi, 'F') => "fu",
                    (Variant::Ogi, 'L') => "lance",
                    (Variant::Ogi, 'N') => "knight",
                    (Variant::Ogi, 'S') => "silver",
                    (Variant::Ogi, 'G') => "gold",
                    (Variant::Ogi, 'B') => "bishop",
                    (Variant::Ogi, 'R') => "rook",
                    (Variant::Xiongqi, 'C') => {
                        assert_eq!(victim_variant, Variant::Ogi, "a Cannon comes back from ōgi");
                        *CANNON_DROPS.lock().unwrap() += 1;
                        "cannon"
                    }
                    other => panic!("{other:?} is never dropped"),
                }
            };
            assert_eq!(name.as_str(), expected_name);
            assert!(my_gain.is_empty());
            // The hand token as held: the Prisoner under its marker.
            (format!("{dropped}*{to}"), "E5 drop")
        }
        Move::Board { from, to, actor } => {
            let mover = before.piece_at(*from).expect("a piece on `from`");
            let arrived = after.piece_at(*to).expect("a piece on `to`");
            assert_eq!(mover.side(), mover_side);
            let vanished: Vec<(Square, Piece)> = Square::all()
                .filter(|sq| sq != from)
                .filter_map(|sq| match (before.piece_at(sq), after.piece_at(sq)) {
                    (Some(piece), None) => Some((sq, piece)),
                    _ => None,
                })
                .collect();
            let own_moved: Vec<_> = vanished
                .iter()
                .filter(|(_, p)| p.side() == mover_side)
                .collect();
            let enemy_off_dst: Vec<_> = vanished
                .iter()
                .filter(|(sq, p)| p.side() == other_side && sq != to)
                .collect();
            let mut captured = before.piece_at(*to);
            let (operator, mut effect) = if !own_moved.is_empty() {
                assert!(own_moved.len() == 1 && captured.is_none() && enemy_off_dst.is_empty());
                assert!(mover.is_royal(), "only the royal castles");
                ('~', "E2 castling")
            } else if !enemy_off_dst.is_empty() {
                assert!(enemy_off_dst.len() == 1 && captured.is_none());
                captured = Some(enemy_off_dst[0].1);
                assert!(
                    is_pawn_like(mover, mover_variant)
                        && double_steps(captured.unwrap(), victim_variant)
                );
                // A Pawn takes diagonally, a Soldier sideways; the victim
                // stands one rank behind the square landed on.
                match mover_variant {
                    Variant::Xiongqi => assert!(from.rank() == to.rank()),
                    _ => assert!(from.rank() != to.rank() && from.file() != to.file()),
                }
                assert!(enemy_off_dst[0].0.file() == to.file());
                ('~', "E3 en passant")
            } else if captured.is_some() {
                ('+', "E1 capture")
            } else {
                ('-', "E1 quiet")
            };
            let mut out = format!("{from}{operator}{to}");
            // Actor suffix: iff the move promotes — the piece that arrived is
            // another piece than the one that left.
            let promotes = identity(mover, mover_variant) != identity(arrived, mover_variant);
            if is_prisoner(mover, before) {
                // The Prisoner is no ōgi piece: it never promotes, in the
                // zone or out of it, and stands unpromoted on its last rank.
                assert!(!promotes && actor.is_none());
                assert_eq!(arrived, mover);
            } else if promotes {
                assert!(!arrived.is_royal() && !mover.is_royal());
                let name = actor.as_ref().expect("a promotion is named");
                out.push('=');
                match mover_variant {
                    Variant::Chess | Variant::Xiongqi => {
                        // On the last rank, to a target the mover chose — by
                        // the move that reaches it, or, for the Soldier, by a
                        // later one along it.
                        assert!(is_pawn_like(mover, mover_variant));
                        assert!(ranks_to_go(mover_side, *to) == 0);
                        assert!(mover_variant == Variant::Xiongqi || from.rank() != to.rank());
                        assert!(arrived.is_normal());
                        assert!(
                            !matches!(cased(arrived).to_ascii_uppercase(), 'C' | 'K' | 'S' | 'P'),
                            "never a Cannon, a King or a foot-soldier"
                        );
                        assert_eq!(
                            name.letter_for(mover_variant),
                            Some(cased(arrived).to_ascii_uppercase())
                        );
                        out.push(cased(arrived));
                    }
                    Variant::Ogi => {
                        // In the zone, to the promoted form of the same letter.
                        assert!(mover.is_normal() && arrived.is_enhanced());
                        assert_eq!(cased(mover), cased(arrived));
                        assert!(in_ogi_zone(mover_side, *from) || in_ogi_zone(mover_side, *to));
                        assert_eq!(
                            name.promoted_letter_for(Variant::Ogi),
                            Some(cased(arrived).to_ascii_uppercase())
                        );
                        out.push('+');
                        out.push(cased(arrived));
                    }
                }
                effect = if operator == '+' {
                    "E4 promotion (capture)"
                } else {
                    "E4 promotion"
                };
            } else {
                assert!(actor.is_none());
                // Where a promotion is mandatory, the move promoted.
                match mover_variant {
                    Variant::Chess => assert!(
                        !(is_pawn_like(mover, mover_variant) && ranks_to_go(mover_side, *to) == 0)
                    ),
                    // The Soldier's is an option: it may stand unpromoted on
                    // its last rank.
                    Variant::Xiongqi => {
                        if is_pawn_like(mover, mover_variant) && ranks_to_go(mover_side, *to) == 0 {
                            *SOLDIER_DECLINED.lock().unwrap() += 1;
                        }
                    }
                    Variant::Ogi => {
                        assert!(!ogi_stuck(arrived, *to), "a forced promotion was declined");
                        if in_ogi_zone(mover_side, *from) || in_ogi_zone(mover_side, *to) {
                            *DECLINED.lock().unwrap() += u64::from(
                                !mover.is_enhanced() && !mover.is_royal() && operator != '~',
                            );
                        }
                    }
                }
            }
            // Capture suffix: iff the token entering the hand is another piece
            // than the victim — its letter, its case, or (ōgi) its promotion.
            match captured {
                Some(victim) => {
                    assert_eq!(my_gain.len(), 1, "one token enters the capturer's hand");
                    let (token, n) = &my_gain[0];
                    assert_eq!(*n, 1);
                    let prisoner = is_prisoner(victim, before);
                    let expected_token = expected_hand_token(
                        victim,
                        prisoner,
                        mover_variant,
                        victim_variant,
                        mover_side,
                    );
                    assert_eq!(*token, expected_token);
                    let demoted =
                        victim_variant == Variant::Ogi && victim.is_enhanced() && !prisoner;
                    if *token != cased(victim).to_string() || demoted {
                        assert!(
                            mover_variant == Variant::Ogi || demoted || prisoner,
                            "an ōgi capturer always mutates; others only demote, or take back"
                        );
                        out.push('/');
                        out.push_str(token);
                    } else {
                        assert!(mover_variant != Variant::Ogi);
                    }
                }
                None => assert!(my_gain.is_empty()),
            }
            (out, effect)
        }
    }
}

/// The capture parameters of the three variants, as the rules document states
/// them (Kernel — Sanki §I.6, as the module applies them; the tables of
/// "All capture cases" of the three interaction documents). `prisoner`: the
/// victim is a Prisoner, a piece of the capturer's own style.
fn expected_hand_token(
    victim: Piece,
    prisoner: bool,
    capturer: Variant,
    victim_variant: Variant,
    capturer_side: Side,
) -> String {
    let in_capturer_case = |letter: char| match capturer_side {
        Side::First => letter.to_ascii_uppercase(),
        Side::Second => letter.to_ascii_lowercase(),
    };
    // The state is stripped — which, for an ōgi piece, is its demotion.
    let base = cased(victim);
    if prisoner {
        // Only an ōgi player holds one, and only a xiongqi player takes it:
        // its own Cannon again, in its own case.
        assert_eq!((capturer, victim_variant), (Variant::Xiongqi, Variant::Ogi));
        assert_eq!(base.to_ascii_uppercase(), 'F');
        *RETURNED.lock().unwrap() += 1;
        return in_capturer_case('C').to_string();
    }
    match capturer {
        Variant::Chess | Variant::Xiongqi => base.to_string(),
        Variant::Ogi => match victim_variant {
            Variant::Ogi => in_capturer_case(base).to_string(),
            // The Cannon changes camp and keeps its style: a Prisoner.
            Variant::Xiongqi if base.eq_ignore_ascii_case(&'C') => {
                *TURNED.lock().unwrap() += 1;
                format!("{}'", in_capturer_case('F'))
            }
            // Every other piece of another variant: a Fu.
            Variant::Chess | Variant::Xiongqi => in_capturer_case('F').to_string(),
        },
    }
}

/// Cannons turned into Prisoners, Prisoners returned as Cannons, and drops of
/// each: the pairing ōgi–xiongqi must have exercised the four.
static TURNED: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
static RETURNED: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
static PRISONER_DROPS: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
static CANNON_DROPS: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Ōgi moves that could have promoted and did not (the choice is exercised).
static DECLINED: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
/// Xiongqi Soldier moves ending on the last rank that did not promote.
static SOLDIER_DECLINED: std::sync::Mutex<u64> = std::sync::Mutex::new(0);

/// Every check on one legal move; returns the effect's name for the tally.
fn check(before: &Position, mv: &Move) -> &'static str {
    let after = engine::apply(before, mv).expect("a legal move applies");
    let derived = pmn::to_pmn(before, mv).expect("a legal move has a canonical PMN");
    let (expected, effect) = expected_pmn(before, mv, &after);
    assert_eq!(derived, expected, "{mv:?} in {}", before.to_feen());
    assert_eq!(
        pmn::from_pmn(before, &derived).as_ref(),
        Ok(mv),
        "{derived}"
    );
    assert_eq!(
        pmn::parse_canonical(before, &derived).as_ref(),
        Ok(mv),
        "{derived}"
    );
    for other in other_spellings(&derived) {
        // One content, one string. A spelling that reads as this very content
        // is refused, and told what the canonical string is. The only other
        // content a spelling can reach is the same displacement with an
        // optional promotion declined (its `=` suffix dropped) — ōgi's in the
        // zone, the xiongqi Soldier's on the last rank —, another move, with
        // a canonical string of its own.
        let read = pmn::from_pmn(before, &other);
        let same = read.as_ref() == Ok(mv);
        let declined = before.active_variant() != Variant::Chess
            && matches!(
                (mv, &read),
                (
                    Move::Board { from, to, actor: Some(_) },
                    Ok(Move::Board { from: f, to: t, actor: None }),
                ) if from == f && to == t
            );
        match pmn::parse_canonical(before, &other) {
            Ok(_) => assert!(declined, "{other} accepted beside {derived}"),
            Err(PmnError::NotCanonical { canonical }) => {
                if same {
                    assert_eq!(canonical, derived, "{other}");
                } else {
                    assert!(declined, "{other} reads as another content than {derived}");
                    assert_ne!(canonical, derived);
                }
            }
            Err(_) => {}
        }
    }
    effect
}

/// Other well-formed spellings of the same content: the other operators, the
/// suffixes dropped or added.
fn other_spellings(canonical: &str) -> Vec<String> {
    let mut out = Vec::new();
    if canonical.contains('*') {
        return out;
    }
    for op in ['-', '+', '~'] {
        let spelled: String = canonical
            .chars()
            .map(|c| if matches!(c, '-' | '+' | '~') { op } else { c })
            .collect();
        if spelled != canonical {
            out.push(spelled);
        }
    }
    if let Some(i) = canonical.find(['=', '/']) {
        out.push(canonical[..i].to_owned());
    }
    if !canonical.contains('/') {
        out.push(format!("{canonical}/F"));
    }
    out
}

// ---- the legality corpus -----------------------------------------------------

#[test]
fn corpus_vectors_derive_and_round_trip() {
    let text = std::fs::read_to_string("tests/conformance/legality.json").expect("corpus");
    let json: serde_json::Value = serde_json::from_str(&text).expect("json");
    let pinned: BTreeMap<&str, &str> = [
        ("legality.quiet-move-rook-a1-a4", "a1-a4"),
        ("legality.kingside-castling-e1-g1", "e1~g1"),
        ("legality.xiongqi-soldier-promotes-to-horse", "d7-d8=H"),
        ("legality.xiongqi-soldier-declines-its-promotion", "d7-d8"),
        (
            "legality.xiongqi-soldier-promotes-later-along-the-last-rank",
            "d8-e8=E",
        ),
        (
            "legality.xiongqi-soldier-promotes-on-a-sideways-capture-along-the-last-rank",
            "d8+e8=R",
        ),
        (
            "legality.xiongqi-second-player-promotes-on-rank-1",
            "d2-d1=h",
        ),
        ("legality.xiongqi-cannon-captures-over-one-screen", "b2+b7"),
        ("legality.xiongqi-lateral-en-passant-capture", "g6~f6"),
        (
            "legality.ep-canonicality-marked-sideways-step-is-the-capture",
            "d3~e3",
        ),
        (
            "legality.ep-canonicality-unmarked-sideways-step-is-quiet",
            "d3-e3",
        ),
        (
            "legality.chess-xiongqi-captured-rook-loses-its-castling-marker",
            "a5+a1",
        ),
        (
            "legality.face-on-the-f-file-leaves-queenside-castling",
            "e1~c1",
        ),
        (
            "legality.en-passant-executed-the-taken-pawn-leaves-b4",
            "a4~b3",
        ),
        (
            "legality.promotion-pawn-a7-a8-to-queen-gives-check",
            "a7-a8=Q",
        ),
        ("legality.fu-drop-gi-enters-bare", "F*e4"),
        ("legality.ogi-rook-drop", "R*d3"),
        (
            "legality.insufficiency-ogi-capture-fills-the-hand",
            "e1+d1/F",
        ),
        ("legality.ogi-promotion-entering-the-zone", "d5-d6=+S"),
        ("legality.ogi-promotion-declined", "d5-d6"),
        (
            "legality.ogi-second-player-promotes-on-ranks-3-to-1",
            "d4-d3=+s",
        ),
        ("legality.ogi-capture-demotes-the-promoted-piece", "d1+d4/R"),
        ("legality.ogi-capture-by-promotion", "d1+d8=+R/L"),
        (
            "legality.chess-ogi-ogi-captures-a-chess-piece-as-a-fu",
            "d1+d4/F",
        ),
        ("legality.chess-ogi-chess-captures-a-free-gold", "d1+d4/g"),
        // Ōgi against xiongqi: what each capture puts in the hand…
        (
            "legality.ogi-xiongqi-ogi-captures-a-soldier-across-its-river-as-a-fu",
            "a1+a4/F",
        ),
        (
            "legality.ogi-xiongqi-ogi-captures-a-cannon-as-a-prisoner",
            "a1+a4/F'",
        ),
        (
            "legality.ogi-xiongqi-second-seat-ogi-captures-a-cannon-as-a-lowercase-prisoner",
            "a8+a4/f'",
        ),
        (
            "legality.ogi-xiongqi-xiongqi-captures-a-fu-kept-as-it-is",
            "a8+a4",
        ),
        (
            "legality.ogi-xiongqi-xiongqi-captures-a-dragon-demoted-and-inert",
            "a8+a4/R",
        ),
        (
            "legality.ogi-xiongqi-xiongqi-takes-back-a-prisoner-its-cannon-again",
            "a8+a4/c",
        ),
        (
            "legality.ogi-xiongqi-second-seat-xiongqi-takes-back-a-prisoner",
            "a1+a4/C",
        ),
        ("legality.ogi-xiongqi-the-king-takes-a-prisoner", "e8+e7/c"),
        // … and the drops of both players: the hand token as held.
        (
            "legality.ogi-xiongqi-prisoner-dropped-on-an-empty-square",
            "F'*d4",
        ),
        (
            "legality.ogi-xiongqi-prisoner-dropped-on-its-last-rank",
            "F'*d8",
        ),
        (
            "legality.ogi-xiongqi-fu-dropped-on-a-file-with-a-prisoner",
            "F*d5",
        ),
        (
            "legality.ogi-xiongqi-second-seat-prisoner-dropped-on-rank-1",
            "f'*d1",
        ),
        (
            "legality.ogi-xiongqi-cannon-dropped-on-an-empty-square",
            "c*d4",
        ),
        ("legality.ogi-xiongqi-second-seat-cannon-dropped", "C*d4"),
        // The Prisoner's own moves: no suffix, in the zone and on the last
        // rank as elsewhere.
        (
            "legality.ogi-xiongqi-prisoner-enters-the-zone-unpromoted",
            "d5-d6",
        ),
        (
            "legality.ogi-xiongqi-prisoner-reaches-its-last-rank-unpromoted",
            "d7-d8",
        ),
        (
            "legality.ogi-xiongqi-prisoner-captures-as-it-steps",
            "d4+e5/F",
        ),
    ]
    .into_iter()
    .collect();
    let mut seen = 0;
    for vector in json["vectors"].as_array().expect("vectors") {
        if vector["legal"] != true {
            continue;
        }
        let before = Position::parse(vector["position"].as_str().unwrap()).unwrap();
        let mv = Move::parse(&vector["move"].to_string()).unwrap();
        check(&before, &mv);
        if let Some(expected) = pinned.get(vector["id"].as_str().unwrap()) {
            assert_eq!(pmn::to_pmn(&before, &mv).as_deref(), Ok(*expected));
            seen += 1;
        }
    }
    assert_eq!(seen, pinned.len(), "every pinned vector was found");
}

// ---- random games on the nine pairings --------------------------------------

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn random_games_on_every_pairing() {
    let variants = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
    let games_per_pairing: usize = std::env::var("SANKI_PMN_GAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let mut rng = Lcg(7);
    let mut tally: BTreeMap<&'static str, usize> = BTreeMap::new();
    for first in variants {
        for second in variants {
            for _ in 0..games_per_pairing {
                let mut position = rules::initial_position(first, second).expect("initial");
                for _ in 0..300 {
                    let moves = engine::legal_moves(&position);
                    if moves.is_empty() {
                        break;
                    }
                    // One move is played; on one position in eight, every legal
                    // move is checked, otherwise the played one.
                    let played = rng.below(moves.len());
                    if rng.below(8) == 0 {
                        for mv in &moves {
                            *tally.entry(check(&position, mv)).or_default() += 1;
                        }
                    } else {
                        *tally.entry(check(&position, &moves[played])).or_default() += 1;
                    }
                    position = engine::apply(&position, &moves[played]).expect("legal");
                    if !matches!(
                        engine::status(&position),
                        sashite_sanki_engine::domain::outcome::Verdict::Ongoing
                    ) {
                        break;
                    }
                }
            }
        }
    }
    let declined = *DECLINED.lock().unwrap();
    let soldier_declined = *SOLDIER_DECLINED.lock().unwrap();
    eprintln!(
        "moves checked by effect: {tally:?}; ōgi promotions declined: {declined}; \
         xiongqi promotions declined: {soldier_declined}"
    );
    assert!(declined > 0, "no ōgi promotion was ever declined");
    assert!(
        soldier_declined > 0,
        "no xiongqi promotion was ever declined"
    );
    // The Cannon's cycle between ōgi and xiongqi: turned, dropped as a
    // Prisoner, returned, dropped as a Cannon.
    let cycle = [
        ("cannons turned", *TURNED.lock().unwrap()),
        ("prisoners returned", *RETURNED.lock().unwrap()),
        ("prisoner drops", *PRISONER_DROPS.lock().unwrap()),
        ("cannon drops", *CANNON_DROPS.lock().unwrap()),
    ];
    eprintln!("the Cannon's cycle: {cycle:?}");
    for (what, count) in cycle {
        assert!(count > 0, "{what} never exercised");
    }
    // En passant is rare in random play; the corpus covers it (the chess
    // ones, and the xiongqi Soldier's sideways capture of a Pawn).
    for effect in [
        "E1 quiet",
        "E1 capture",
        "E2 castling",
        "E4 promotion",
        "E5 drop",
    ] {
        assert!(
            tally.get(effect).copied().unwrap_or(0) > 0,
            "{effect} never exercised: {tally:?}"
        );
    }
}
