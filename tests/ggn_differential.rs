//! GGN ↔ engine differential test (the inventory's spike 10.6, ADR-0033).
//!
//! On positions reached by random play from the nine variant pairings, checks:
//!
//! 1. **Completeness and soundness of the pseudo-legal layer.** The moves the
//!    engine admits (`engine::legal_moves`) are exactly the GGN-possible moves
//!    that survive the kernel's own filters (`engine::validate`): every legal
//!    move is GGN-possible, and every GGN-possible move the kernel rejects is
//!    rejected for a kernel reason (royal safety, uchifuzume, nifu, hand
//!    availability), never for a geometric one.
//! 2. **The attack relation (A1).** For every square and both sides, the
//!    engine's `is_attacked` equals the GGN-derived relation.
//! 3. **The face (A1′) and the threat.** The face is not in the documents: for
//!    every square and both sides, the engine's `is_faced` equals the relation
//!    read here from its definition, and `is_threatened` is one or the other.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::collections::BTreeSet;

use sashite_sanki_engine::domain::actor::ActorName;
use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::outcome::IllegalReason;
use sashite_sanki_engine::domain::piece::Piece;
use sashite_sanki_engine::domain::side::Side;
use sashite_sanki_engine::domain::square::Square;
use sashite_sanki_engine::domain::variant::Variant;
use sashite_sanki_engine::engine;
use sashite_sanki_engine::ggn::{self, GgnDocument};
use sashite_sanki_engine::movement::attack::{is_attacked, is_faced, is_threatened};
use sashite_sanki_engine::movement::kind::is_foot_soldier;
use sashite_sanki_engine::position::Position;

const GAMES_PER_PAIRING: u64 = 40;
const MAX_PLIES: usize = 200;
/// Games per pairing replayed with disguised tokens (see
/// `ggn_matches_the_engine_on_tokens_no_rule_produces`).
const DISGUISED_GAMES_PER_PAIRING: u64 = 4;

/// The initial position of a pairing (`rules::initial_feen`, pinned byte for
/// byte by the module's own tests).
fn start(first: Variant, second: Variant) -> Position {
    sashite_sanki_engine::rules::initial_position(first, second).expect("valid start position")
}

/// A tiny deterministic generator (no dev-dependency needed).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            None
        } else {
            items.get((self.next() as usize) % items.len())
        }
    }
}

/// A move as a comparable value: the geometry GGN describes, and the actor
/// the kernel reads above it (a promotion's name; `None` otherwise).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Board(Square, Square, Option<String>),
    Drop(String, Square),
}

fn key(mv: &Move) -> Key {
    match mv {
        Move::Board { from, to, actor } => {
            Key::Board(*from, *to, actor.as_ref().map(ToString::to_string))
        }
        Move::Drop { piece, to } => Key::Drop(piece.to_string(), *to),
    }
}

/// The promotion targets of the variants that promote on the last rank.
fn promotion_actors(variant: Variant) -> &'static [&'static str] {
    match variant {
        Variant::Chess => &["queen", "rook", "bishop", "knight"],
        Variant::Xiongqi => &["chariot", "horse", "bear", "empress"],
        Variant::Ogi => &[],
    }
}

/// The squares of the royals of `by` that have the face, read from its
/// definition (*Kernel — Sanki* §I.3, A1′) without the engine: a piece of
/// `by` bearing `^`, of the letter `K`, in a xiongqi camp, whatever its state
/// marker — `K^`, `-K^` in check, `+K^` giving the check of the face. (A
/// derived one between two styles is listed by neither table, and has no
/// face.)
fn face_royals(by: Side, position: &Position) -> Vec<Square> {
    Square::all()
        .filter(|&from| {
            let Some(piece) = position.piece_at(from) else {
                return false;
            };
            let foreign =
                piece.is_derived() && position.variant_of(by) != position.variant_of(by.flip());
            piece.belongs_to(by)
                && piece.is_royal()
                && piece.kind_letter() == 'K'
                && position.variant_of(by) == Variant::Xiongqi
                && !foreign
        })
        .collect()
}

/// Whether `target` is faced from `from`: on its file or its rank, every
/// square strictly between the two empty.
fn open_line(from: Square, target: Square, position: &Position) -> bool {
    let (df, dr) = (
        i16::from(target.file()) - i16::from(from.file()),
        i16::from(target.rank()) - i16::from(from.rank()),
    );
    if from == target || (df != 0 && dr != 0) {
        return false;
    }
    let (sf, sr) = (df.signum() as i8, dr.signum() as i8);
    let mut sq = from;
    loop {
        sq = sq.offset(sf, sr).unwrap();
        if sq == target {
            return true;
        }
        if position.piece_at(sq).is_some() {
            return false;
        }
    }
}

/// The promoted form of each ōgi letter (`frontend-logic.md` § Promotion).
const OGI_PROMOTED: [(char, &str); 7] = [
    ('F', "tokin"),
    ('L', "promotedlance"),
    ('N', "promotedknight"),
    ('S', "promotedsilver"),
    ('G', "freegold"),
    ('B', "horse"),
    ('R', "dragon"),
];

/// The actors to try on an ōgi board move of `piece`: none; the promoted form
/// of its letter; and the promoted form of another letter, which is never its
/// own. Which of them hold — the zone, the forced promotions, a piece already
/// promoted — is the kernel's to say, not this test's.
fn ogi_actors(piece: Piece) -> Vec<Option<ActorName>> {
    let letter = piece.kind_letter();
    let own = OGI_PROMOTED.iter().find(|(l, _)| *l == letter);
    let other = OGI_PROMOTED.iter().find(|(l, _)| *l != letter);
    let mut actors = vec![None];
    for (_, name) in own.into_iter().chain(other) {
        actors.push(Some(ActorName::parse(name).unwrap()));
    }
    actors
}

/// The name a drop gives the held token `piece`, read — without the engine —
/// in the piece vocabulary of the variant of its style (*Kernel — Sanki*
/// §I.4, condition 1): the holder's own for a bare token; the other player's
/// for a derived one between two different variants.
fn drop_name(piece: Piece, position: &Position) -> &'static str {
    let holder = piece.side();
    let mixed = position.variant_of(holder) != position.variant_of(holder.flip());
    let foreign = piece.is_derived() && mixed;
    let style = position.variant_of(if foreign { holder.flip() } else { holder });
    match (style, foreign, piece.kind_letter()) {
        (Variant::Ogi, false, 'F') => "fu",
        (Variant::Ogi, false, 'L') => "lance",
        (Variant::Ogi, false, 'N') => "knight",
        (Variant::Ogi, false, 'S') => "silver",
        (Variant::Ogi, false, 'G') => "gold",
        (Variant::Ogi, false, 'B') => "bishop",
        (Variant::Ogi, false, 'R') => "rook",
        (Variant::Xiongqi, false, 'C') => "cannon",
        (Variant::Xiongqi, true, 'F') => "prisoner",
        _ => "unknown",
    }
}

fn last_rank(side: Side) -> u8 {
    match side {
        Side::First => 7,
        Side::Second => 0,
    }
}

/// Every move the GGN document makes possible for the side to move, as
/// concrete `Move`s (promotions expanded per actor where the variant names one).
fn ggn_candidates(docs: &[(Variant, GgnDocument)], position: &Position) -> Vec<Move> {
    let side = position.active_side();
    let variant = position.active_variant();
    let variants = position.variants();
    let piece_at = |sq: Square| position.piece_at(sq);
    let mut out = Vec::new();
    for from in Square::all() {
        let Some(piece) = piece_at(from) else {
            continue;
        };
        if !piece.belongs_to(side) {
            continue;
        }
        for to in ggn::possible_destinations(|v| doc_for(docs, v), piece, variants, from, piece_at)
        {
            if variant == Variant::Ogi {
                for actor in ogi_actors(piece) {
                    out.push(Move::Board { from, to, actor });
                }
                continue;
            }
            let promotes = is_foot_soldier(piece, variants) && to.rank() == last_rank(side);
            if promotes {
                // The xiongqi promotion is an option: the move is also
                // possible without an actor. The chess one is not — the
                // kernel refuses the bare content, and says why.
                if variant == Variant::Xiongqi {
                    out.push(Move::Board {
                        from,
                        to,
                        actor: None,
                    });
                }
                for name in promotion_actors(variant) {
                    out.push(Move::Board {
                        from,
                        to,
                        actor: Some(ActorName::parse(name).unwrap()),
                    });
                }
            } else {
                out.push(Move::Board {
                    from,
                    to,
                    actor: None,
                });
            }
        }
    }
    for (piece, count) in position.hand(side) {
        if count == 0 || !piece.belongs_to(side) {
            continue;
        }
        for to in ggn::possible_drops(|v| doc_for(docs, v), piece, variants, piece_at) {
            out.push(Move::Drop {
                piece: ActorName::parse(drop_name(piece, position)).unwrap(),
                to,
            });
        }
    }
    out
}

/// The reasons a GGN-possible move may be rejected: the kernel's filters above
/// the pseudo-legal layer. Anything else means the document over-generates.
fn kernel_reason(reason: IllegalReason) -> bool {
    matches!(
        reason,
        IllegalReason::LeavesRoyalInCheck
            | IllegalReason::Uchifuzume
            | IllegalReason::IllegalDrop
            | IllegalReason::IllegalPromotion
    )
}

static STATS: std::sync::Mutex<[u64; 8]> = std::sync::Mutex::new([0; 8]);
/// Faced (square, side) pairs met: the face must have been exercised.
static FACED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Legal drops of a Prisoner and of a Cannon met: the drops of both players
/// of the pairing ōgi–xiongqi must have been exercised.
static PRISONER_DROPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CANNON_DROPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn check_position(docs: &[(Variant, GgnDocument)], position: &Position, feen: &str) {
    let side = position.active_side();
    let variants = position.variants();

    // 1. Pseudo-legal layer.
    let legal_moves = engine::legal_moves(position);
    for m in &legal_moves {
        if let Move::Board { from, to, .. } = m {
            let piece = position.piece_at(*from).unwrap();
            let mut st = STATS.lock().unwrap();
            if piece.is_royal() && (i16::from(to.file()) - i16::from(from.file())).abs() == 2 {
                st[6] += 1;
            }
            if is_foot_soldier(piece, variants)
                && to.file() != from.file()
                && position.piece_at(*to).is_none()
            {
                st[7] += 1;
            }
        }
    }
    for m in &legal_moves {
        if let Move::Drop { piece, .. } = m {
            match piece.as_str() {
                "prisoner" => PRISONER_DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                "cannon" => CANNON_DROPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                _ => 0,
            };
        }
    }
    let legal: BTreeSet<Key> = legal_moves.iter().map(key).collect();
    let mut survivors: BTreeSet<Key> = BTreeSet::new();
    for mv in ggn_candidates(docs, position) {
        match engine::validate(position, &mv) {
            Ok(()) => {
                survivors.insert(key(&mv));
            }
            Err(reason) => {
                let mut st = STATS.lock().unwrap();
                match reason {
                    IllegalReason::LeavesRoyalInCheck => st[1] += 1,
                    IllegalReason::Uchifuzume => st[2] += 1,
                    IllegalReason::IllegalDrop => st[3] += 1,
                    _ => st[4] += 1,
                };
                assert!(
                    kernel_reason(reason),
                    "GGN over-generates: {mv:?} rejected for {reason:?} in {feen}"
                )
            }
        }
        {
            let mut st = STATS.lock().unwrap();
            st[0] += legal.len() as u64;
        }
    }
    assert_eq!(
        survivors, legal,
        "GGN-possible ∩ kernel-admitted ≠ engine legal set in {feen}"
    );

    // 2. Attack relation, both sides, every square.
    let piece_at = |sq: Square| position.piece_at(sq);
    for by in [Side::First, Side::Second] {
        let facing = face_royals(by, position);
        for target in Square::all() {
            let engine_says = is_attacked(target, by, variants, piece_at);
            let ggn_says = ggn::attacked(|v| doc_for(docs, v), target, by, variants, piece_at);
            if engine_says {
                STATS.lock().unwrap()[5] += 1;
            }
            assert_eq!(
                engine_says, ggn_says,
                "attack relation differs at {target} by {by:?} in {feen}"
            );
            // 3. The face, and — where a rule reads it, on a royal's square —
            // the threat it makes with the attack.
            let engine_faced = is_faced(target, by, variants, piece_at);
            assert_eq!(
                engine_faced,
                facing.iter().any(|&from| open_line(from, target, position)),
                "face differs at {target} by {by:?} in {feen}"
            );
            if piece_at(target).is_some_and(Piece::is_royal) {
                assert_eq!(
                    is_threatened(target, by, variants, piece_at),
                    engine_says || engine_faced,
                    "threat differs at {target} by {by:?} in {feen}"
                );
            }
            if engine_faced {
                FACED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    let _ = side;
}

fn doc_for(docs: &[(Variant, GgnDocument)], variant: Variant) -> &GgnDocument {
    &docs.iter().find(|(v, _)| *v == variant).unwrap().1
}

#[test]
fn ggn_matches_the_engine_on_random_play() {
    let docs: Vec<(Variant, GgnDocument)> = [Variant::Chess, Variant::Ogi, Variant::Xiongqi]
        .into_iter()
        .map(|v| (v, ggn::document(v)))
        .collect();
    let all = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
    let mut rng = Lcg(0x5a5a_1234_9876_abcd);
    let mut positions = 0u64;
    for first in all {
        for second in all {
            for _ in 0..GAMES_PER_PAIRING {
                let mut position = start(first, second);
                for _ in 0..MAX_PLIES {
                    let feen = position.to_feen();
                    check_position(&docs, &position, &feen);
                    positions += 1;
                    if engine::status(&position).is_terminated() {
                        break;
                    }
                    let moves = engine::legal_moves(&position);
                    let Some(mv) = rng.pick(&moves) else {
                        break;
                    };
                    position = engine::apply(&position, mv).expect("legal by construction");
                }
            }
        }
    }
    assert!(
        positions > 1_000,
        "too few positions exercised: {positions}"
    );
    let faced = FACED.load(std::sync::atomic::Ordering::Relaxed);
    assert!(faced > 10_000, "too few faced squares exercised: {faced}");
    let prisoners = PRISONER_DROPS.load(std::sync::atomic::Ordering::Relaxed);
    let cannons = CANNON_DROPS.load(std::sync::atomic::Ordering::Relaxed);
    assert!(prisoners > 1_000, "too few Prisoner drops: {prisoners}");
    assert!(cannons > 1_000, "too few Cannon drops: {cannons}");
    eprintln!("prisoner drops={prisoners} cannon drops={cannons}");
    eprintln!("positions={positions} faced={faced} stats(cands,check,uchifuzume,drop,other,attacked,castlings,enpassants)={:?}", *STATS.lock().unwrap());
}

#[test]
fn every_kind_of_every_variant_has_entries() {
    for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
        let doc = ggn::document(variant);
        let expected: &[&str] = match variant {
            Variant::Chess => &[
                "W:K^", "W:-K^", "W:Q", "W:R", "W:+R", "W:-R", "W:B", "W:N", "W:P", "W:+P", "W:-P",
                "w:k^", "w:p",
            ],
            Variant::Ogi => &[
                "J:K^", "J:-K^", "J:G", "J:+G", "J:S", "J:+S", "J:N", "J:+N", "J:L", "J:+L", "J:B",
                "J:+B", "J:R", "J:+R", "J:F", "J:+F", "j:k^", "j:-k^", "j:+g", "j:f", "j:+f",
            ],
            Variant::Xiongqi => &[
                "C:K^", "C:-K^", "C:+K^", "C:E", "C:R", "C:B", "C:H", "C:C", "C:S", "C:+S", "c:k^",
                "c:-k^", "c:+k^", "c:e", "c:r", "c:b", "c:h", "c:c", "c:s", "c:+s", "c:F", "C:f",
            ],
        };
        for key in expected {
            assert!(doc.contains_key(*key), "{variant:?} lacks {key}");
        }
    }
    // Ōgi: the King plain and in check, and seven pieces each plain and
    // promoted, for two sides — and nothing else: no Princess, no letter `T`,
    // no state `-` but the King's.
    let ogi = ggn::document(Variant::Ogi);
    assert_eq!(ogi.len(), 2 * (2 + 2 * 7));
    for gone in ["J:I", "J:T", "J:-F", "J:-R", "J:+K^", "j:i", "j:t", "j:-f"] {
        assert!(!ogi.contains_key(gone), "{gone}");
    }
    // In hand: the seven unpromoted pieces, never a promoted one nor the King.
    for (key, sources) in &ogi {
        let held = !key.contains('+') && !key.contains('^');
        assert_eq!(sources.contains_key("*"), held, "{key}");
    }
    // Xiongqi: the King plain, in check and giving the check of the face,
    // the Soldier before and past its river, and five pieces, for two sides
    // — and, under a derived key, the Prisoner the other camp holds; and
    // nothing else: no General, no Knight, no state on any other piece, no
    // `-` on the Soldier, no Fu of its own and no Prisoner under a state.
    let xiongqi = ggn::document(Variant::Xiongqi);
    assert_eq!(xiongqi.len(), 2 * (3 + 2 + 5 + 1));
    for gone in [
        "C:G^", "C:N", "C:+R", "C:-R", "C:+E", "C:+C", "C:-S", "c:g^", "c:-s", "c:+h", "C:F",
        "c:f", "c:+F", "C:+f", "c:-F",
    ] {
        assert!(!xiongqi.contains_key(gone), "{gone}");
    }
    // In hand: the Cannon, and the Prisoner.
    for (key, sources) in &xiongqi {
        let held = matches!(key.as_str(), "C:C" | "c:c" | "c:F" | "C:f");
        assert_eq!(sources.contains_key("*"), held, "{key}");
    }
}

/// The letters of the three vocabularies that `variant`'s own does not have.
fn alien_letters(variant: Variant) -> &'static [char] {
    match variant {
        Variant::Chess => &['f', 'l', 'g', 'e', 's', 'h', 'c', 'i', 't'],
        Variant::Ogi => &['q', 'p', 'e', 'h', 'c', 'i', 't'],
        Variant::Xiongqi => &['q', 'p', 'f', 'l', 'g', 'n', 'i', 't'],
    }
}

/// A way of turning a token into one no rule produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disguise {
    /// Add the EPIN derivation marker.
    Derive,
    /// Replace a non-royal token by a bare letter its camp's vocabulary does
    /// not have, in the token's case.
    Alien,
    /// Give the token markers no rule produces on that piece: a state on a
    /// piece that has none (in chess, anything but a royal, a Rook or a Pawn;
    /// in xiongqi, anything but a royal or a Soldier, and the state `-` on a
    /// Soldier; in ōgi, the state `-` on anything but the King), the enhanced
    /// state on a chess or an ōgi royal, the terminal marker `^` on a
    /// non-royal, or a royal stripped of it. And, in a xiongqi camp, the
    /// markers no rule produces *there*: the river marker a Soldier's rank
    /// does not give it — set before the river, missing past it —, and the
    /// `+` of a King that faces no one, or none on one that does. Those are
    /// tokens the table lists, on squares where no canonical position shows
    /// them: the documents and the engine read the token, not the square.
    Remark,
}

/// `feen` with the tokens of its board and hands fields rewritten at random,
/// about one in `every`, each by one of `kinds`. The style–turn field is left
/// as it is. Returns the FEEN and the number of rewrites of each kind
/// (`Derive`, `Alien`, `Remark`).
fn disguise(
    feen: &str,
    variants: (Variant, Variant),
    rng: &mut Lcg,
    every: u64,
    kinds: &[Disguise],
) -> (String, [u64; 3]) {
    let mut fields = feen.splitn(3, ' ');
    let (board, hands, styles) = (
        fields.next().unwrap(),
        fields.next().unwrap(),
        fields.next().unwrap(),
    );
    let mut counts = [0u64; 3];
    let board = disguise_field(board, false, variants, rng, every, kinds, &mut counts);
    let hands = disguise_field(hands, true, variants, rng, every, kinds, &mut counts);
    (format!("{board} {hands} {styles}"), counts)
}

/// One field of a FEEN (board, or hands when `hand` is set) with its tokens
/// rewritten — see [`disguise`]. A hand lists plain tokens only: there, any
/// state is one no rule produces.
fn disguise_field(
    field: &str,
    hand: bool,
    variants: (Variant, Variant),
    rng: &mut Lcg,
    every: u64,
    kinds: &[Disguise],
    counts: &mut [u64; 3],
) -> String {
    let chars: Vec<char> = field.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // A token is `[+-]? letter ^?`; digits and slashes pass through.
        let state = match chars[i] {
            c @ ('+' | '-') => {
                i += 1;
                Some(c)
            }
            _ => None,
        };
        let c = chars[i];
        i += 1;
        if !c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        let royal = chars.get(i) == Some(&'^');
        if royal {
            i += 1;
        }
        let kind = (rng.next() % every == 0)
            .then(|| rng.pick(kinds).copied())
            .flatten()
            // A royal keeps its letter: the position keeps its two royals.
            .map(|kind| match kind {
                Disguise::Alien if royal => Disguise::Derive,
                kind => kind,
            });
        let (mut state, mut letter, mut royal, mut derived) = (state, c, royal, false);
        match kind {
            Some(Disguise::Derive) => {
                counts[0] += 1;
                derived = true;
            }
            Some(Disguise::Alien) => {
                counts[1] += 1;
                let camp = if c.is_ascii_uppercase() {
                    variants.0
                } else {
                    variants.1
                };
                let alien = *rng.pick(alien_letters(camp)).unwrap();
                letter = if c.is_ascii_uppercase() {
                    alien.to_ascii_uppercase()
                } else {
                    alien
                };
                state = None;
            }
            Some(Disguise::Remark) => {
                counts[2] += 1;
                // The pieces whose state a rule sets. In chess: a Rook
                // (castling right) and a Pawn (double step, en passant), both
                // states. In ōgi: every piece but the King, the state `+`
                // alone (its promotion). In xiongqi: the Soldier, the state
                // `+` alone (its river crossed). And the royal of every
                // variant, diminished when in check — the xiongqi King
                // enhanced, too, when it gives the check of the face.
                let camp = if c.is_ascii_uppercase() {
                    variants.0
                } else {
                    variants.1
                };
                let ogi = camp == Variant::Ogi;
                let stateful =
                    !hand && camp == Variant::Chess && matches!(c.to_ascii_uppercase(), 'R' | 'P');
                let soldier = !hand && camp == Variant::Xiongqi && c.eq_ignore_ascii_case(&'S');
                // The stale form of a marker of position: `+` where the
                // token has none, none where it has one.
                let toggled = if state == Some('+') { None } else { Some('+') };
                if royal {
                    if rng.next() % 2 == 0 {
                        royal = false;
                    } else if camp == Variant::Xiongqi {
                        state = toggled;
                    } else {
                        state = Some('+');
                    }
                } else if stateful || rng.next() % 3 == 0 {
                    royal = true;
                } else if soldier {
                    state = if rng.next() % 2 == 0 {
                        Some('-')
                    } else {
                        toggled
                    };
                } else if ogi && !hand {
                    state = Some('-');
                } else {
                    state = *rng.pick(&[Some('+'), Some('-')]).unwrap();
                }
            }
            None => {}
        }
        out.extend(state);
        out.push(letter);
        if royal {
            out.push('^');
        }
        if derived {
            out.push('\'');
        }
    }
    out
}

/// The documents and the engine read **every** token alike, the ones no rule
/// produces included:
///
/// - a token bearing the derivation marker — a piece of the other style
///   between two different variants, which no table lists but the xiongqi
///   one, for the one letter `F`: the Prisoner, sown here in a chess camp
///   too, where no rule puts it; the piece it spells between two variants of
///   one style;
/// - a letter outside its camp's vocabulary;
/// - a letter of the vocabulary under markers no rule produces on that piece
///   (`+Q`, `N^`, a royal without its `^`);
/// - in a xiongqi camp, a token the table lists where no canonical position
///   shows it: `+S` before the river, `S` past it, `+K^` facing no one.
///
/// Whatever such a token stands for, the legal set and the attack relation the
/// engine computes are the ones the documents give: it moves, attacks, castles
/// and captures en passant by its entries, or not at all.
#[test]
fn ggn_matches_the_engine_on_tokens_no_rule_produces() {
    const MIXES: [&[Disguise]; 4] = [
        &[Disguise::Derive],
        &[Disguise::Derive, Disguise::Alien],
        &[Disguise::Remark],
        &[Disguise::Derive, Disguise::Alien, Disguise::Remark],
    ];
    let docs: Vec<(Variant, GgnDocument)> = [Variant::Chess, Variant::Ogi, Variant::Xiongqi]
        .into_iter()
        .map(|v| (v, ggn::document(v)))
        .collect();
    let all = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
    let mut rng = Lcg(0x1234_5678_9abc_def1);
    let (mut positions, mut unparsed, mut held) = (0u64, 0u64, 0u64);
    let mut rewrites = [0u64; 3];
    for first in all {
        for second in all {
            for game in 0..DISGUISED_GAMES_PER_PAIRING {
                let mix = MIXES[(game as usize) % MIXES.len()];
                let mut position = start(first, second);
                for _ in 0..MAX_PLIES {
                    let (feen, counts) =
                        disguise(&position.to_feen(), (first, second), &mut rng, 6, mix);
                    // A rewritten hand may no longer be in FEEN's canonical
                    // order: such a string is not a position, and is skipped.
                    if let Ok(disguised) = Position::parse(&feen) {
                        check_position(&docs, &disguised, &feen);
                        positions += 1;
                        for (total, count) in rewrites.iter_mut().zip(counts) {
                            *total += count;
                        }
                        held += disguised
                            .hand(Side::First)
                            .chain(disguised.hand(Side::Second))
                            .filter(|(piece, _)| {
                                piece.is_derived()
                                    || piece.is_enhanced()
                                    || piece.is_diminished()
                                    || piece.is_royal()
                            })
                            .count() as u64;
                    } else {
                        unparsed += 1;
                    }
                    if engine::status(&position).is_terminated() {
                        break;
                    }
                    let moves = engine::legal_moves(&position);
                    let Some(mv) = rng.pick(&moves) else {
                        break;
                    };
                    position = engine::apply(&position, mv).expect("legal by construction");
                }
            }
        }
    }
    assert!(
        positions > 1_000,
        "too few positions exercised: {positions}"
    );
    for (kind, count) in ["derived", "alien", "remarked"].into_iter().zip(rewrites) {
        assert!(count > 1_000, "too few {kind} tokens exercised: {count}");
    }
    assert!(
        held > 100,
        "too few disguised held tokens exercised: {held}"
    );
    eprintln!(
        "disguised positions={positions} (unparsed {unparsed}) derived={} alien={} remarked={} held={held}",
        rewrites[0], rewrites[1], rewrites[2]
    );
}
