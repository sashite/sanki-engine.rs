//! GGN export — the **Geometry Gameplay Notation** (GGN 1.0.0) movement tables
//! of the three Sanki variants, generated from the same geometry the engine
//! moves by.
//!
//! A GGN document answers, for every piece of a variant (both sides, every
//! state the variant uses), every source (a square, or the hand `*`) and every
//! destination: *under which environmental pre-conditions is this movement
//! mechanically possible?* Each pre-condition set is a **possibility** — an
//! [LCN](https://sashite.dev/specs/lcn/1.0.0/) `must` / `deny` pair over named
//! squares — and a movement is possible iff at least one of its possibilities
//! is **satisfied** by the position.
//!
//! What the document carries is exactly the **pseudo-legal** layer of the rule
//! system (the manifest's `variants.<v>.ggn`, *Rule System — Sanki*): the
//! geometry of each piece, blocking, capture, the double step (keyed on the
//! `+` state), *en passant* (keyed on the victim's `-` state) and castling
//! (keyed on the rook's `+` state and the royal's non-check state) for the
//! variants that have them; for ōgi, whose `+` state is the promotion, the
//! geometry of each promoted form under its `+`-marked key, and the squares
//! each piece in hand may be dropped on; for xiongqi, whose `+` state is a
//! marker of position, the Soldier's sideways possibilities under `+S` alone
//! — the river is in the marker, not in the table: `S` and `+S` are listed
//! from every square, as `+P` is —, the King's eight steps under each of its
//! three states, the Cannon's capture
//! over a screen (the one possibility with a `deny`: the screen's square is
//! not `empty`, every other square of the line is), the Horse's leg and the
//! Bear's eye (`must: empty` squares like any other), the squares its Cannon
//! in hand may be dropped on — every one —, and, under a **derived** key
//! (`c:F` in the first player's camp, `C:f` in the second's), the one piece
//! of its style that another camp holds: the Prisoner, with the Silver
//! General's five steps — forward being its own side's — and its drop on
//! every square. The **face** of the
//! xiongqi King is not in the document: it is no movement (*Kernel — Sanki*
//! §I.3, A1′), and the King's entries are its eight steps. Everything
//! above it — royal safety, uchifuzume, promotion, the effects of a move, the
//! terminations — is the kernel's (*Kernel — Sanki*), and everything the
//! document says is checked against the engine by `tests/ggn_differential.rs`:
//! on positions reached by random play, the moves the engine admits are exactly
//! the satisfied possibilities that survive the kernel's filters, and the
//! engine's attack relation is exactly the GGN-derived one.
//!
//! One rule of the movement generator is deliberately **not** in the document:
//! **nifu** (no second unpromoted Fu of a side on a file). It is a kernel drop
//! restriction (*Kernel — Sanki* §I.5), parameterised by the manifest
//! (`drops.nifu`), like uchifuzume — see the module test
//! `nifu_is_not_in_the_document`.
//!
//! **QPI matching (normative for this export).** A QPI value in `must` / `deny`
//! matches a piece iff the piece's QPI ([`qpi_in`]) — style letter and its
//! case, state marker, letter and terminal marker — equals the value. The
//! derivation marker `'` of EPIN is not part of QPI: between two variants of
//! one style it is ignored, and between two different variants it is what
//! selects the style — the other side's — so that a bare token and a derived
//! one of the same side are then two different QPIs (*Kernel — Sanki* §I.2).
//! `"empty"` is satisfied by an unoccupied square; `"enemy"` by a piece whose
//! side differs from the side of the QPI under which the possibility is listed
//! (GGN §7.2).

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::legality::promotion::must_promote;
use crate::movement::kind::Kind;
use crate::movement::{
    forward, gold_directions, lame, lance_direction, leaper, ogi_knight_offsets, silver_directions,
    slider, stepper,
};
use alloc_btree::{BTreeMap, Possibility};

/// Deterministic, sorted containers for the document (serde emits keys in
/// order, so two generations of the same variant are byte-identical).
mod alloc_btree {
    pub use std::collections::BTreeMap;

    /// One movement possibility: the LCN pre-conditions under which the
    /// movement is mechanically possible (GGN §6.3).
    #[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
    pub struct Possibility {
        /// All of these must hold (conjunction).
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub must: BTreeMap<String, String>,
        /// None of these may hold (disjunction).
        #[serde(skip_serializing_if = "BTreeMap::is_empty")]
        pub deny: BTreeMap<String, String>,
    }

    /// QPI → source (`"*"` or a square) → destination (a square) → possibilities.
    pub type Document = BTreeMap<String, BTreeMap<String, BTreeMap<String, Vec<Possibility>>>>;
}

pub use alloc_btree::{Document as GgnDocument, Possibility as GgnPossibility};

/// The SIN style letter of a variant, uppercase (the first player's form; the
/// second player's is its lowercase).
#[inline]
#[must_use]
pub const fn style_letter(variant: Variant) -> char {
    match variant {
        Variant::Chess => 'W',
        Variant::Ogi => 'J',
        Variant::Xiongqi => 'C',
    }
}

/// The QPI token of a piece of `variant` (`W:+R`, `j:k^`, …), as the document
/// keys it and as `must` / `deny` values name it — the **native** form, whose
/// style letter is cased by the piece's own side. The EPIN derivation marker is
/// not part of QPI and is dropped; what it selects is [`qpi_in`]'s to say.
#[must_use]
pub fn qpi(piece: Piece, variant: Variant) -> String {
    qpi_with(piece, variant, piece.side())
}

/// The QPI token of a piece in a pairing (*Kernel — Sanki* §I.2; QPI §5): the
/// style letter is that of the variant of the piece's **style**, cased by the
/// side of the player who has that style.
///
/// For a bare token this is [`qpi`] under its own side's variant — a *native*
/// QPI, its two parts in one case. For a token bearing the derivation marker,
/// between two different variants, it is a *derived* QPI, its two parts in
/// opposite cases: the style letter of the **other** side's variant, in the
/// other side's case (`c:F`, `C:f`). Between two variants of one style the
/// marker selects nothing and the token reads as its bare form (`k^'` is
/// `j:k^`).
#[must_use]
pub fn qpi_in(piece: Piece, variants: VariantAssignment) -> String {
    qpi_with(
        piece,
        variants.variant_of_piece(piece),
        variants.style_side_of(piece),
    )
}

/// The QPI of `piece` under the style of `variant`, the style letter cased by
/// `style_side`.
fn qpi_with(piece: Piece, variant: Variant, style_side: Side) -> String {
    let side = piece.side();
    let style = cased(style_letter(variant), style_side);
    let state = if piece.is_enhanced() {
        "+"
    } else if piece.is_diminished() {
        "-"
    } else {
        ""
    };
    let letter = cased(piece.kind_letter(), side);
    let terminal = if piece.is_royal() { "^" } else { "" };
    format!("{style}:{state}{letter}{terminal}")
}

#[inline]
fn cased(letter: char, side: Side) -> char {
    match side {
        Side::First => letter.to_ascii_uppercase(),
        Side::Second => letter.to_ascii_lowercase(),
    }
}

// ---------------------------------------------------------------------------
// Generation
// ---------------------------------------------------------------------------

/// A letter of a variant's vocabulary, with the states the variant lets it
/// carry.
struct Listed {
    letter: char,
    royal: bool,
    states: &'static [State],
    droppable: bool,
    /// A piece of the variant's style that stands in the **other** player's
    /// camp: it is listed under a *derived* QPI, its style letter in one
    /// case and its piece letter in the other (*Kernel — Sanki* §I.2).
    foreign: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Enhanced,
    Diminished,
}

const N: &[State] = &[State::Normal];
const NE: &[State] = &[State::Normal, State::Enhanced];
const NED: &[State] = &[State::Normal, State::Enhanced, State::Diminished];
const ND: &[State] = &[State::Normal, State::Diminished];

const fn kind(letter: char, royal: bool, states: &'static [State], droppable: bool) -> Listed {
    Listed {
        letter,
        royal,
        states,
        droppable,
        foreign: false,
    }
}

/// A piece of the variant's style held by the other camp: plain, never
/// royal, and dropped by the camp that holds it.
const fn foreign(letter: char) -> Listed {
    Listed {
        letter,
        royal: false,
        states: N,
        droppable: true,
        foreign: true,
    }
}

/// The piece vocabulary of each variant, with the states a rule gives each
/// letter. Royals carry the check marker (`-`). In chess, the Rook carries
/// the castling right (`+`/`-`) and the Pawn the double-step (`+`) and *en
/// passant* (`-`) markers. In ōgi, which has neither, `+` is the promotion:
/// every piece but the King has a promoted form, and only the unpromoted
/// ones are in hand. In xiongqi two pieces carry a marker of position: the
/// King, in check (`-`) or giving the check of the face (`+`), and the
/// Soldier past its river (`+`); the Cannon is in hand — a xiongqi player
/// drops the one it takes back from an ōgi player's Prisoner —; and the
/// table lists one piece its own camp never holds, the **Prisoner** (`F`
/// under a derived QPI, `c:F` or `C:f`), on the board and in hand.
fn kinds(variant: Variant) -> Vec<Listed> {
    match variant {
        Variant::Chess => vec![
            kind('K', true, ND, false),
            kind('Q', false, N, false),
            kind('R', false, NED, false),
            kind('B', false, N, false),
            kind('N', false, N, false),
            kind('P', false, NED, false),
        ],
        Variant::Ogi => vec![
            kind('K', true, ND, false),
            kind('G', false, NE, true),
            kind('S', false, NE, true),
            kind('N', false, NE, true),
            kind('L', false, NE, true),
            kind('B', false, NE, true),
            kind('R', false, NE, true),
            kind('F', false, NE, true),
        ],
        Variant::Xiongqi => vec![
            kind('K', true, NED, false),
            kind('E', false, N, false),
            kind('R', false, N, false),
            kind('B', false, N, false),
            kind('H', false, N, false),
            kind('C', false, N, true),
            kind('S', false, NE, false),
            foreign('F'),
        ],
    }
}

/// The key of a listed piece of `variant` standing in the camp of `side`:
/// the style letter cased by `side` for a native piece, by the other side —
/// the player who has that style — for a `foreign` one.
fn qpi_of(
    variant: Variant,
    side: Side,
    letter: char,
    royal: bool,
    state: State,
    foreign: bool,
) -> String {
    let style_side = if foreign { side.flip() } else { side };
    let style = cased(style_letter(variant), style_side);
    let marker = match state {
        State::Normal => "",
        State::Enhanced => "+",
        State::Diminished => "-",
    };
    let terminal = if royal { "^" } else { "" };
    format!("{style}:{marker}{}{terminal}", cased(letter, side))
}

/// The complete GGN document of `variant`: every piece of the variant, both
/// sides, every state, every source, every destination.
#[must_use]
pub fn document(variant: Variant) -> GgnDocument {
    let mut doc = GgnDocument::new();
    for side in [Side::First, Side::Second] {
        for k in kinds(variant) {
            for &state in k.states {
                let key = qpi_of(variant, side, k.letter, k.royal, state, k.foreign);
                let mut sources: BTreeMap<String, BTreeMap<String, Vec<Possibility>>> =
                    BTreeMap::new();
                for from in Square::all() {
                    let dests = board_moves(variant, side, k.letter, state, k.foreign, from);
                    if !dests.is_empty() {
                        sources.insert(from.to_string(), dests);
                    }
                }
                if k.droppable && state == State::Normal {
                    let drops = drop_moves(variant, side, k.letter, k.foreign);
                    if !drops.is_empty() {
                        sources.insert("*".to_owned(), drops);
                    }
                }
                if !sources.is_empty() {
                    doc.insert(key, sources);
                }
            }
        }
    }
    doc
}

/// The document as a `serde_json` value (keys sorted, no `$schema` member).
#[must_use]
pub fn to_json(doc: &GgnDocument) -> serde_json::Value {
    serde_json::to_value(doc).unwrap_or(serde_json::Value::Null)
}

type Dests = BTreeMap<String, Vec<Possibility>>;

fn push(dests: &mut Dests, to: Square, possibility: Possibility) {
    dests.entry(to.to_string()).or_default().push(possibility);
}

fn must(pairs: &[(Square, &str)]) -> Possibility {
    let mut p = Possibility::default();
    for (sq, value) in pairs {
        p.must.insert(sq.to_string(), (*value).to_owned());
    }
    p
}

/// The two possibilities of a destination reachable "if empty, or if enemy",
/// each prefixed by the same path conditions.
fn empty_or_enemy(dests: &mut Dests, path: &[Square], to: Square) {
    for value in ["empty", "enemy"] {
        let mut p = Possibility::default();
        for sq in path {
            p.must.insert(sq.to_string(), "empty".to_owned());
        }
        p.must.insert(to.to_string(), value.to_owned());
        push(dests, to, p);
    }
}

/// Walks the ray from `from` along `(df, dr)`, yielding each square with the
/// squares strictly between `from` and it.
fn ray(from: Square, df: i8, dr: i8) -> Vec<(Square, Vec<Square>)> {
    let mut out = Vec::new();
    let mut path = Vec::new();
    let mut cursor = from;
    while let Some(next) = cursor.offset(df, dr) {
        out.push((next, path.clone()));
        path.push(next);
        cursor = next;
    }
    out
}

fn slide(dests: &mut Dests, from: Square, dirs: &[(i8, i8)]) {
    for &(df, dr) in dirs {
        for (to, path) in ray(from, df, dr) {
            empty_or_enemy(dests, &path, to);
        }
    }
}

fn step(dests: &mut Dests, from: Square, dirs: &[(i8, i8)]) {
    for &(df, dr) in dirs {
        if let Some(to) = from.offset(df, dr) {
            empty_or_enemy(dests, &[], to);
        }
    }
}

/// A lame leap: the destination empty or enemy, the square passed through —
/// the Horse's leg, the Bear's eye — empty.
fn lame_leap(dests: &mut Dests, from: Square, paths: &[lame::Path]) {
    for &((vf, vr), (df, dr)) in paths {
        if let (Some(via), Some(to)) = (from.offset(vf, vr), from.offset(df, dr)) {
            empty_or_enemy(dests, &[via], to);
        }
    }
}

/// The Cannon (xiongqi): on each orthogonal ray, the Chariot's slide onto an
/// **empty** square (every square up to it empty), and the capture of an
/// **enemy** beyond exactly one screen — one possibility per square the
/// screen may stand on: that square denied `empty`, every other square
/// between the Cannon and its prey `empty` (*Kernel — Sanki* §I.3, A1).
fn cannon(dests: &mut Dests, from: Square) {
    for &(df, dr) in &slider::ORTHOGONAL {
        for (to, path) in ray(from, df, dr) {
            // The slide.
            let mut quiet = Possibility::default();
            for sq in &path {
                quiet.must.insert(sq.to_string(), "empty".to_owned());
            }
            quiet.must.insert(to.to_string(), "empty".to_owned());
            push(dests, to, quiet);
            // The capture, one possibility per screen square.
            for screen in &path {
                let mut p = Possibility::default();
                for sq in &path {
                    if sq != screen {
                        p.must.insert(sq.to_string(), "empty".to_owned());
                    }
                }
                p.must.insert(to.to_string(), "enemy".to_owned());
                p.deny.insert(screen.to_string(), "empty".to_owned());
                push(dests, to, p);
            }
        }
    }
}

fn board_moves(
    variant: Variant,
    side: Side,
    letter: char,
    state: State,
    foreign: bool,
    from: Square,
) -> Dests {
    let mut dests = Dests::new();
    // What the token is: the engine's own reading of (variant, letter, `+`),
    // native or foreign.
    let Some(kind) = kind_of(variant, letter, state == State::Enhanced, foreign) else {
        return dests;
    };
    match kind {
        Kind::King => step(&mut dests, from, &stepper::KING),
        Kind::Queen => slide(&mut dests, from, &slider::OCTILINEAR),
        Kind::Rook => slide(&mut dests, from, &slider::ORTHOGONAL),
        Kind::Bishop => slide(&mut dests, from, &slider::DIAGONAL),
        Kind::Knight => step(&mut dests, from, &leaper::KNIGHT),
        Kind::Empress => {
            slide(&mut dests, from, &slider::DIAGONAL);
            step(&mut dests, from, &leaper::KNIGHT);
        }
        Kind::Bear => {
            step(&mut dests, from, &slider::DIAGONAL);
            lame_leap(&mut dests, from, &lame::BEAR_FAR);
        }
        Kind::XiongqiHorse => lame_leap(&mut dests, from, &lame::HORSE),
        Kind::Cannon => cannon(&mut dests, from),
        Kind::FootSoldier => foot_soldier(&mut dests, variant, side, state, from),
        Kind::Gold => step(&mut dests, from, &gold_directions(side)),
        Kind::Silver => step(&mut dests, from, &silver_directions(side)),
        Kind::Lance => slide(&mut dests, from, &lance_direction(side)),
        Kind::OgiKnight => step(&mut dests, from, &ogi_knight_offsets(side)),
        Kind::Dragon => {
            slide(&mut dests, from, &slider::ORTHOGONAL);
            step(&mut dests, from, &slider::DIAGONAL);
        }
        Kind::Horse => {
            slide(&mut dests, from, &slider::DIAGONAL);
            step(&mut dests, from, &slider::ORTHOGONAL);
        }
        Kind::FreeGold => slide(&mut dests, from, &gold_directions(side)),
    }
    // Castling, in the variants that castle: only a royal not in check (state
    // Normal), from its origin square, toward a rook-class piece carrying `+`.
    if kind.is_royal() && variant.castles() && state == State::Normal {
        castling(&mut dests, variant, side, from);
    }
    dests
}

fn castling(dests: &mut Dests, variant: Variant, side: Side, from: Square) {
    let rank = match side {
        Side::First => 0,
        Side::Second => Square::RANK_COUNT.saturating_sub(1),
    };
    if from.file() != 4 || from.rank() != rank {
        return;
    }
    let rook = format!(
        "{}:+{}",
        cased(style_letter(variant), side),
        cased('R', side)
    );
    // Kingside: f, g empty; the rook on h. Queenside: b, c, d empty; the rook on a.
    let sides: [(u8, &[u8], u8); 2] = [(6, &[5, 6], 7), (2, &[1, 2, 3], 0)];
    for (to_file, between, rook_file) in sides {
        let (Some(to), Some(rook_sq)) = (Square::new(to_file, rank), Square::new(rook_file, rank))
        else {
            continue;
        };
        let mut p = Possibility::default();
        for &file in between {
            if let Some(sq) = Square::new(file, rank) {
                p.must.insert(sq.to_string(), "empty".to_owned());
            }
        }
        p.must.insert(rook_sq.to_string(), rook.clone());
        push(dests, to, p);
    }
}

/// The `-`-marked foot-soldier an opponent of `side` may field — that of the
/// one variant whose foot-soldier double-steps, the chess Pawn: the only
/// possible *en passant* victim. An ōgi Fu and a xiongqi Soldier are never
/// one.
fn victim(side: Side) -> String {
    let opponent = side.flip();
    format!("{}:-{}", cased('W', opponent), cased('P', opponent))
}

fn foot_soldier(dests: &mut Dests, variant: Variant, side: Side, state: State, from: Square) {
    let fwd = forward(side);
    if let Some(step1) = from.offset(0, fwd) {
        // Forward step: the Pawn only moves there; the Fu and the Soldier
        // also capture.
        push(dests, step1, must(&[(step1, "empty")]));
        if variant != Variant::Chess {
            push(dests, step1, must(&[(step1, "enemy")]));
        }
        // Double step, `+` state only, in the variant that has it: both
        // squares empty.
        if state == State::Enhanced && variant.double_steps() {
            if let Some(step2) = step1.offset(0, fwd) {
                push(dests, step2, must(&[(step1, "empty"), (step2, "empty")]));
            }
        }
    }
    // (On its last rank a foot-soldier has no square ahead: a Pawn and a Fu
    // never stand there, and a Soldier — `+S` there — keeps its sideways
    // steps, below.)
    match variant {
        Variant::Chess => {
            // Diagonal capture, and *en passant* onto the skipped square: the
            // victim stands beside `from`, one rank behind the destination.
            for df in [-1, 1] {
                let Some(to) = from.offset(df, fwd) else {
                    continue;
                };
                push(dests, to, must(&[(to, "enemy")]));
                if let Some(victim_sq) = to.offset(0, forward(side.flip())) {
                    let mut p = must(&[(to, "empty")]);
                    p.must.insert(victim_sq.to_string(), victim(side));
                    push(dests, to, p);
                }
            }
        }
        Variant::Ogi => {}
        Variant::Xiongqi => {
            // Under the river marker `+` — the Soldier past its river, its
            // last rank included: a sideways step (move or capture), and *en
            // passant* sideways onto the square a chess Pawn skipped, the
            // Pawn standing one rank beyond it. The marker says the river:
            // the table reads no rank (*Kernel — Sanki* §I.7, A3′).
            if state == State::Enhanced {
                for df in [-1, 1] {
                    let Some(to) = from.offset(df, 0) else {
                        continue;
                    };
                    empty_or_enemy(dests, &[], to);
                    if let Some(victim_sq) = to.offset(0, forward(side.flip())) {
                        let mut p = must(&[(to, "empty")]);
                        p.must.insert(victim_sq.to_string(), victim(side));
                        push(dests, to, p);
                    }
                }
            }
        }
    }
}

/// The engine's reading of a listed token: [`Kind::of`] for a native piece,
/// [`Kind::of_foreign`] for a foreign one.
fn kind_of(variant: Variant, letter: char, enhanced: bool, foreign: bool) -> Option<Kind> {
    if foreign {
        Kind::of_foreign(variant, letter, enhanced)
    } else {
        Kind::of(variant, letter, enhanced)
    }
}

/// Drops: any empty square the piece has a move from — never its own last
/// rank for a Fu or a Lance, nor either of its last two for a Knight (nifu is
/// the kernel's, see the module documentation). The Prisoner and the Cannon
/// have a move from every square: no rank is left out.
fn drop_moves(variant: Variant, side: Side, letter: char, foreign: bool) -> Dests {
    let kind = kind_of(variant, letter, false, foreign);
    let mut dests = Dests::new();
    for to in Square::all() {
        if must_promote(kind, side, to) {
            continue;
        }
        push(&mut dests, to, must(&[(to, "empty")]));
    }
    dests
}

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

/// Whether `possibility` is satisfied in a position, for a mover of side
/// `mover`. `piece_at` reads the board; `variants` gives each side's variant
/// (to build the QPI of the pieces met); `as_enemy`, when set, makes that
/// square count as **occupied by an enemy** whatever it holds — the projection
/// the attack relation is defined with (*Kernel — Sanki* §I.3, A1).
#[must_use]
pub fn satisfied(
    possibility: &GgnPossibility,
    mover: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
    as_enemy: Option<Square>,
) -> bool {
    let holds = |key: &str, value: &str| -> bool {
        let Ok(sq) = Square::parse(key) else {
            return false;
        };
        if as_enemy == Some(sq) {
            return value == "enemy";
        }
        match (value, piece_at(sq)) {
            ("empty", occupant) => occupant.is_none(),
            ("enemy", Some(piece)) => !piece.belongs_to(mover),
            ("enemy", None) => false,
            (token, Some(piece)) => qpi_in(piece, variants) == token,
            (_, None) => false,
        }
    };
    possibility.must.iter().all(|(k, v)| holds(k, v))
        && !possibility.deny.iter().any(|(k, v)| holds(k, v))
}

/// The destinations of `piece`, standing on `from`, that some possibility of
/// its document makes possible in the position.
///
/// `doc_of` gives each variant's document. The one read is that of the variant
/// of the piece's **style** ([`VariantAssignment::variant_of_piece`]) — the
/// document whose style letter the piece's QPI carries ([`qpi_in`]): its own
/// side's for a bare token, the other side's for a derived one between two
/// different variants.
#[must_use]
pub fn possible_destinations<'d>(
    doc_of: impl Fn(Variant) -> &'d GgnDocument,
    piece: Piece,
    variants: VariantAssignment,
    from: Square,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Vec<Square> {
    let mover = piece.side();
    let doc = doc_of(variants.variant_of_piece(piece));
    let key = qpi_in(piece, variants);
    let mut out = Vec::new();
    if let Some(dests) = doc
        .get(&key)
        .and_then(|sources| sources.get(&from.to_string()))
    {
        for (to, possibilities) in dests {
            let Ok(to) = Square::parse(to) else {
                continue;
            };
            if possibilities
                .iter()
                .any(|p| satisfied(p, mover, variants, &piece_at, None))
            {
                out.push(to);
            }
        }
    }
    out
}

/// The squares the held `piece` may be dropped on, per the document of the
/// variant of its style (`doc_of`, as for [`possible_destinations`]).
#[must_use]
pub fn possible_drops<'d>(
    doc_of: impl Fn(Variant) -> &'d GgnDocument,
    piece: Piece,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Vec<Square> {
    let mover = piece.side();
    let doc = doc_of(variants.variant_of_piece(piece));
    let key = qpi_in(piece, variants);
    let mut out = Vec::new();
    if let Some(dests) = doc.get(&key).and_then(|sources| sources.get("*")) {
        for (to, possibilities) in dests {
            let Ok(to) = Square::parse(to) else {
                continue;
            };
            if possibilities
                .iter()
                .any(|p| satisfied(p, mover, variants, &piece_at, None))
            {
                out.push(to);
            }
        }
    }
    out
}

/// Whether `target` is attacked by side `by` (A1): some piece of `by` has, from
/// its square, a satisfied possibility to `target` whose destination condition
/// is `"enemy"`, `target` being taken as occupied by an enemy.
///
/// Each piece is read in the document of the variant of its **style**
/// (`doc_of`, as for [`possible_destinations`]): one side's pieces may thus be
/// read in two documents — its own, and the other side's for its derived
/// tokens.
#[must_use]
pub fn attacked<'d>(
    doc_of: impl Fn(Variant) -> &'d GgnDocument,
    target: Square,
    by: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    let target_key = target.to_string();
    Square::all().any(|from| {
        let Some(piece) = piece_at(from) else {
            return false;
        };
        if !piece.belongs_to(by) {
            return false;
        }
        let key = qpi_in(piece, variants);
        doc_of(variants.variant_of_piece(piece))
            .get(&key)
            .and_then(|sources| sources.get(&from.to_string()))
            .and_then(|dests| dests.get(&target_key))
            .is_some_and(|possibilities| {
                possibilities.iter().any(|p| {
                    p.must.get(&target_key).is_some_and(|v| v == "enemy")
                        && satisfied(p, by, variants, &piece_at, Some(target))
                })
            })
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

    use super::*;

    fn sq(name: &str) -> Square {
        Square::parse(name).expect("valid square")
    }

    #[test]
    fn documents_are_deterministic_and_non_empty() {
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let a = to_json(&document(variant)).to_string();
            let b = to_json(&document(variant)).to_string();
            assert_eq!(a, b);
            assert!(a.len() > 10_000);
        }
    }

    #[test]
    fn chess_pawn_double_step_needs_the_plus_state() {
        let doc = document(Variant::Chess);
        assert!(doc["W:+P"]["e2"].contains_key("e4"));
        assert!(!doc["W:P"]["e2"].contains_key("e4"));
        assert_eq!(doc["W:+P"]["e2"]["e4"][0].must["e3"], "empty");
    }

    #[test]
    fn castling_is_keyed_on_the_rook_state_and_absent_in_check() {
        let doc = document(Variant::Chess);
        let g1 = &doc["W:K^"]["e1"]["g1"];
        assert_eq!(g1.len(), 1);
        assert_eq!(g1[0].must["h1"], "W:+R");
        assert_eq!(g1[0].must["f1"], "empty");
        assert!(!doc["W:-K^"]["e1"].contains_key("g1"));
        // Chess alone castles: no other document has a possibility that names
        // a piece by its state, and no xiongqi or ōgi King reaches two files.
        for variant in [Variant::Xiongqi, Variant::Ogi] {
            let doc = document(variant);
            let style = style_letter(variant);
            assert!(!doc[&format!("{style}:K^")]["e1"].contains_key("g1"));
            assert!(!doc[&format!("{style}:K^")]["e1"].contains_key("c1"));
        }
    }

    #[test]
    fn en_passant_names_the_one_victim_class() {
        // One foot-soldier advances two squares: the chess Pawn. The ōgi Fu
        // and the xiongqi Soldier do not, and are no victims.
        let doc = document(Variant::Chess);
        let f6 = &doc["W:P"]["e5"]["f6"];
        let victims: Vec<&String> = f6.iter().filter_map(|p| p.must.get("f5")).collect();
        assert_eq!(victims, vec!["w:-p"]);
        // The xiongqi Soldier takes it sideways: onto the skipped square, the
        // Pawn standing one rank beyond it. A second-seat Soldier on d3 steps
        // onto e3 and names the Pawn of e4 — as `+s`, the Soldier past its
        // river: the Soldier written `s` has no sideways possibility.
        let doc = document(Variant::Xiongqi);
        let e3 = &doc["c:+s"]["d3"]["e3"];
        let victims: Vec<&String> = e3.iter().filter_map(|p| p.must.get("e4")).collect();
        assert_eq!(victims, vec!["W:-P"]);
        assert_eq!(e3.len(), 3, "empty, enemy, en passant");
        assert!(!doc["c:s"]["d3"].contains_key("e3"));
        // No document lists a Soldier open to en passant, as a key or as a
        // condition; and none names the Soldier's river marker in a
        // condition — it is a key of the xiongqi document alone.
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let doc = document(variant);
            assert!(!doc.contains_key("C:-S") && !doc.contains_key("c:-s"));
            assert_eq!(
                doc.contains_key("C:+S") && doc.contains_key("c:+s"),
                variant == Variant::Xiongqi
            );
            for sources in doc.values() {
                for dests in sources.values() {
                    for p in dests.values().flatten() {
                        for value in p.must.values().chain(p.deny.values()) {
                            let value = value.to_ascii_lowercase();
                            assert!(!value.ends_with("-s"), "{value}");
                            assert!(!value.starts_with("c:+"), "{value}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn xiongqi_keys_are_its_seven_pieces_their_markers_and_the_prisoner() {
        // Seven pieces a side; the King under its three states, the Soldier
        // under its two; and, under a derived key — the style letter in one
        // case, the piece letter in the other —, the Prisoner each camp
        // facing xiongqi may hold.
        let doc = document(Variant::Xiongqi);
        let keys: Vec<&str> = doc.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            vec![
                "C:+K^", "C:+S", "C:-K^", "C:B", "C:C", "C:E", "C:H", "C:K^", "C:R", "C:S", "C:f",
                "c:+k^", "c:+s", "c:-k^", "c:F", "c:b", "c:c", "c:e", "c:h", "c:k^", "c:r", "c:s",
            ]
        );
        // Two pieces are in hand: the Cannon and the Prisoner.
        let held: Vec<&str> = doc
            .iter()
            .filter(|(_, sources)| sources.contains_key("*"))
            .map(|(key, _)| key.as_str())
            .collect();
        assert_eq!(held, vec!["C:C", "C:f", "c:F", "c:c"]);
        // No other document lists a derived key.
        for variant in [Variant::Chess, Variant::Ogi] {
            let style = style_letter(variant);
            for key in document(variant).keys() {
                let (sin, pin) = key.split_once(':').unwrap();
                let letter = pin.trim_start_matches(['+', '-']).chars().next().unwrap();
                assert!(sin.eq_ignore_ascii_case(&style.to_string()), "{key}");
                assert_eq!(
                    sin.chars().next().unwrap().is_ascii_uppercase(),
                    letter.is_ascii_uppercase(),
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn the_prisoner_steps_as_a_silver_of_the_camp_that_holds_it() {
        let xq = document(Variant::Xiongqi);
        let ogi = document(Variant::Ogi);
        // `c:F`: the Prisoner of the first player — the entries of the first
        // player's Silver General, square for square, the `enemy` of its
        // possibilities being the side opposite to its own (GGN §7.2).
        for from in Square::all() {
            let from = from.to_string();
            assert_eq!(xq["c:F"].get(&from), ogi["J:S"].get(&from), "c:F {from}");
            assert_eq!(xq["C:f"].get(&from), ogi["j:s"].get(&from), "C:f {from}");
        }
        // Five destinations from the middle of the board: straight forward —
        // its own side's forward — and the four diagonals.
        let first: Vec<&str> = xq["c:F"]["d4"].keys().map(String::as_str).collect();
        assert_eq!(first, vec!["c3", "c5", "d5", "e3", "e5"]);
        let second: Vec<&str> = xq["C:f"]["d4"].keys().map(String::as_str).collect();
        assert_eq!(second, vec!["c3", "c5", "d3", "e3", "e5"]);
        // It has a move from every square, its last rank included, and
        // bears no state: no key lists it promoted or in check.
        for key in ["c:F", "C:f"] {
            for from in Square::all() {
                assert!(xq[key].contains_key(&from.to_string()), "{key} {from}");
            }
        }
        for key in ["c:+F", "C:+f", "c:-F", "C:-f", "C:F", "c:f"] {
            assert!(!xq.contains_key(key), "{key}");
        }
    }

    #[test]
    fn the_prisoner_and_the_cannon_are_dropped_on_every_square() {
        let xq = document(Variant::Xiongqi);
        for key in ["c:F", "C:f", "C:C", "c:c"] {
            let drops = &xq[key]["*"];
            assert_eq!(drops.len(), 64, "{key}");
            for to in Square::all() {
                let possibilities = &drops[&to.to_string()];
                assert_eq!(possibilities.len(), 1, "{key} {to}");
                assert_eq!(possibilities[0], must(&[(to, "empty")]), "{key} {to}");
            }
        }
        // The Fu of the ōgi table keeps off its last rank; the Prisoner,
        // which shares its letter, does not.
        let ogi = document(Variant::Ogi);
        assert_eq!(ogi["J:F"]["*"].len(), 56);
        assert!(!ogi["J:F"]["*"].contains_key("e8"));
        assert!(xq["c:F"]["*"].contains_key("e8"));
        // No other xiongqi piece is in hand.
        for (key, sources) in &xq {
            let held = ["c:F", "C:f", "C:C", "c:c"].contains(&key.as_str());
            assert_eq!(sources.contains_key("*"), held, "{key}");
        }
    }

    #[test]
    fn a_prisoner_is_read_under_its_derived_key_in_a_position() {
        use crate::position::Position;
        // Ōgi first: the Prisoner on e7 attacks the xiongqi King on e8 —
        // straight forward, the ōgi player's forward — and d8 and f8.
        let position = Position::parse("4-k^3/4F'3/8/8/8/3S4/8/K^7 / c/J").expect("valid position");
        let variants = position.variants();
        let piece_at = |sq: Square| position.piece_at(sq);
        let xq = document(Variant::Xiongqi);
        let ogi = document(Variant::Ogi);
        let doc_of = |v: Variant| if v == Variant::Xiongqi { &xq } else { &ogi };
        let prisoner = piece_at(sq("e7")).expect("the Prisoner");
        assert_eq!(qpi_in(prisoner, variants), "c:F");
        let mut dests = possible_destinations(doc_of, prisoner, variants, sq("e7"), piece_at);
        dests.sort_by_key(ToString::to_string);
        assert_eq!(
            dests,
            vec![sq("d6"), sq("d8"), sq("e8"), sq("f6"), sq("f8")]
        );
        assert!(attacked(doc_of, sq("e8"), Side::First, variants, piece_at));
        assert!(attacked(doc_of, sq("d8"), Side::First, variants, piece_at));
        assert!(!attacked(doc_of, sq("e6"), Side::First, variants, piece_at));
        // In hand it goes anywhere empty; a Cannon in the xiongqi hand too.
        let position = Position::parse("4k^3/8/8/8/8/8/8/K^7 F'/c J/c").expect("valid position");
        let variants = position.variants();
        let piece_at = |sq: Square| position.piece_at(sq);
        for (side, token) in [(Side::First, "F'"), (Side::Second, "c")] {
            let (held, _) = position.hand(side).next().expect("a held piece");
            assert_eq!(held.to_string(), token);
            assert_eq!(
                possible_drops(doc_of, held, variants, piece_at).len(),
                62,
                "{token}"
            );
        }
    }

    #[test]
    fn the_face_is_not_in_the_document() {
        // The xiongqi King's entries are the chess King's steps, square for
        // square, castling apart: the face is no movement.
        let xq = document(Variant::Xiongqi);
        let chess = document(Variant::Chess);
        for (xq_key, chess_key) in [("C:K^", "W:-K^"), ("c:-k^", "w:-k^"), ("c:k^", "w:-k^")] {
            assert_eq!(xq[xq_key], chess[chess_key], "{xq_key}");
        }
        assert!(!xq["C:K^"]["e1"].contains_key("e8"));
    }

    #[test]
    fn only_the_cannons_capture_denies() {
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            for (key, sources) in &document(variant) {
                let is_cannon = key.eq_ignore_ascii_case("c:c");
                for dests in sources.values() {
                    for (to, possibilities) in dests {
                        for p in possibilities {
                            if p.deny.is_empty() {
                                continue;
                            }
                            assert!(is_cannon, "{key} denies");
                            // One screen, not empty; the prey an enemy.
                            assert_eq!(p.deny.len(), 1, "{key}");
                            assert!(p.deny.values().all(|v| v == "empty"));
                            assert_eq!(p.must[to], "enemy");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn cannon_slides_onto_empty_squares_and_captures_over_one_screen() {
        let doc = document(Variant::Xiongqi);
        // b2 → b8, as at the start against chess: one slide, and one capture
        // per square the screen may stand on (b3 … b7).
        let b8 = &doc["C:C"]["b2"]["b8"];
        assert_eq!(b8.len(), 6);
        let slide = &b8[0];
        assert!(slide.deny.is_empty());
        assert_eq!(slide.must.len(), 6);
        assert!(slide.must.values().all(|v| v == "empty"));
        for (capture, screen) in b8[1..].iter().zip(["b3", "b4", "b5", "b6", "b7"]) {
            assert_eq!(capture.deny.len(), 1);
            assert_eq!(capture.deny[screen], "empty");
            assert_eq!(capture.must["b8"], "enemy");
            assert_eq!(capture.must.len(), 5, "four empty squares and the prey");
            assert!(!capture.must.contains_key(screen));
        }
        // An adjacent square is never a capture: no screen fits between.
        let b3 = &doc["C:C"]["b2"]["b3"];
        assert_eq!(b3.len(), 1);
        assert_eq!(b3[0].must["b3"], "empty");
    }

    #[test]
    fn horse_and_bear_name_their_leg_and_their_eye() {
        let doc = document(Variant::Xiongqi);
        // The Horse b1 → c3 passes b2; → d2 passes c1.
        for (to, leg) in [("c3", "b2"), ("a3", "b2"), ("d2", "c1")] {
            let possibilities = &doc["C:H"]["b1"][to];
            assert_eq!(possibilities.len(), 2, "empty or enemy");
            for p in possibilities {
                assert_eq!(p.must[leg], "empty", "b1-{to}");
                assert_eq!(p.must.len(), 2);
                assert!(p.deny.is_empty());
            }
        }
        // The Bear c1 → e3 passes d2; → d2 passes nothing; never f4.
        let bear = &doc["C:B"]["c1"];
        assert!(bear["e3"].iter().all(|p| p.must["d2"] == "empty"));
        assert!(bear["d2"].iter().all(|p| p.must.len() == 1));
        assert!(!bear.contains_key("f4"));
        assert_eq!(bear.len(), 4, "b2, a3, d2, e3");
    }

    #[test]
    fn empress_has_the_bishops_lines_and_the_knights_leaps() {
        let xq = document(Variant::Xiongqi);
        let chess = document(Variant::Chess);
        for from in ["d1", "d4", "a8"] {
            let mut expected = chess["W:B"][from].clone();
            for (to, possibilities) in &chess["W:N"][from] {
                expected.insert(to.clone(), possibilities.clone());
            }
            assert_eq!(xq["C:E"][from], expected, "{from}");
        }
    }

    #[test]
    fn soldier_moves_sideways_under_the_river_marker_alone() {
        let doc = document(Variant::Xiongqi);
        let dests =
            |key: &str, from: &str| -> Vec<String> { doc[key][from].keys().cloned().collect() };
        // `S`, the Soldier before its river: one square forward, to move or
        // to capture; never two, never aside.
        assert_eq!(dests("C:S", "e3"), ["e4"]);
        assert_eq!(dests("C:S", "e4"), ["e5"]);
        assert_eq!(doc["C:S"]["e3"]["e4"].len(), 2);
        // `+S`, the Soldier past it: forward and aside.
        assert_eq!(dests("C:+S", "e5"), ["d5", "e6", "f5"]);
        assert_eq!(dests("c:+s", "e4"), ["d4", "e3", "f4"]);
        assert_eq!(doc["C:+S"]["e5"]["e6"], doc["C:S"]["e5"]["e6"]);
        // On the last rank: aside only — the Soldier may stand there.
        assert_eq!(dests("C:+S", "e8"), ["d8", "f8"]);
        assert_eq!(dests("c:+s", "a1"), ["b1"]);
        // The river is in the marker, not in the table: each key is listed
        // from every square it has a possibility from, whatever the rank —
        // as `+P` is. Rank and marker agree in every canonical position.
        assert_eq!(dests("C:S", "e5"), ["e6"]);
        assert_eq!(dests("c:s", "e4"), ["e3"]);
        assert_eq!(dests("C:+S", "e3"), ["d3", "e4", "f3"]);
        assert!(!doc["C:S"].contains_key("e8"));
        assert!(!doc["c:s"].contains_key("a1"));
        assert_eq!(doc["C:S"].len(), 56);
        assert_eq!(doc["C:+S"].len(), 64);
        // The en passant capture is a sideways possibility: `+S` alone names
        // a chess Pawn open to it.
        let names_a_pawn = |key: &str| {
            doc[key]
                .values()
                .flat_map(|dests| dests.values().flatten())
                .any(|p| p.must.values().any(|v| v == "w:-p" || v == "W:-P"))
        };
        assert!(names_a_pawn("C:+S") && names_a_pawn("c:+s"));
        assert!(!names_a_pawn("C:S") && !names_a_pawn("c:s"));
        // A chess Pawn and an ōgi Fu have no entry from their last rank.
        assert!(!document(Variant::Chess)["W:P"].contains_key("e8"));
        assert!(!document(Variant::Ogi)["J:F"].contains_key("e8"));
    }

    #[test]
    fn the_xiongqi_king_has_its_eight_steps_under_each_of_its_states() {
        // `K^`, `-K^` in check, `+K^` giving the check of the face: one
        // piece, one movement. The face itself has no entry.
        let doc = document(Variant::Xiongqi);
        for (plain, marked) in [("C:K^", ["C:-K^", "C:+K^"]), ("c:k^", ["c:-k^", "c:+k^"])] {
            assert_eq!(doc[plain].len(), 64);
            assert_eq!(doc[plain]["e4"].len(), 8);
            for key in marked {
                assert_eq!(doc[key], doc[plain], "{key}");
            }
        }
        // No other variant lists its King under `+`.
        assert!(!document(Variant::Chess).contains_key("W:+K^"));
        assert!(!document(Variant::Ogi).contains_key("J:+K^"));
    }

    fn piece(token: &str) -> Piece {
        Piece::new(sashite_epin::Identifier::parse(token).expect("valid EPIN token"))
    }

    #[test]
    fn a_bare_token_has_a_native_qpi_in_every_pairing() {
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        for (token, expected) in [("F", "J:F"), ("+R", "J:+R"), ("-k^", "c:-k^"), ("s", "c:s")] {
            let p = piece(token);
            assert_eq!(qpi_in(p, pairing), expected);
            assert_eq!(
                qpi_in(p, pairing),
                qpi(p, pairing.variant_of(p.side())),
                "the native form"
            );
        }
    }

    #[test]
    fn a_derived_token_has_a_derived_qpi_between_two_styles() {
        // QPI §5: derived iff the style letter and the piece letter differ in
        // case. The ōgi player's Prisoner is `c:F` in the first seat, `C:f` in
        // the second; the Fu beside it stays `J:F` / `j:f`.
        let ogi_first = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert_eq!(qpi_in(piece("F'"), ogi_first), "c:F");
        assert_eq!(qpi_in(piece("F"), ogi_first), "J:F");
        let ogi_second = VariantAssignment::new(Variant::Xiongqi, Variant::Ogi);
        assert_eq!(qpi_in(piece("f'"), ogi_second), "C:f");
        assert_eq!(qpi_in(piece("f"), ogi_second), "j:f");
    }

    #[test]
    fn the_marker_is_ignored_between_two_variants_of_one_style() {
        // The Jade King of an ōgi composition reads as the King it is.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        assert_eq!(qpi_in(piece("k^'"), ogi), "j:k^");
        assert_eq!(qpi_in(piece("-k^'"), ogi), "j:-k^");
        assert_eq!(qpi_in(piece("k^'"), ogi), qpi_in(piece("k^"), ogi));
    }

    #[test]
    fn a_qpi_condition_tells_a_derived_token_from_a_bare_one() {
        let ogi_first = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        let fu_on_e4 = GgnPossibility {
            must: BTreeMap::from([("e4".to_owned(), "J:F".to_owned())]),
            deny: BTreeMap::new(),
        };
        let at = |token: &'static str| {
            move |sq: Square| {
                (sq == Square::parse("e4").expect("valid square")).then(|| piece(token))
            }
        };
        assert!(satisfied(&fu_on_e4, Side::First, ogi_first, at("F"), None));
        assert!(!satisfied(
            &fu_on_e4,
            Side::First,
            ogi_first,
            at("F'"),
            None
        ));

        // Between two ōgi players the marker is silent: the same condition
        // holds for the bare and for the marked token.
        let ogi = VariantAssignment::mirror(Variant::Ogi);
        let king_on_e4 = GgnPossibility {
            must: BTreeMap::from([("e4".to_owned(), "j:k^".to_owned())]),
            deny: BTreeMap::new(),
        };
        assert!(satisfied(&king_on_e4, Side::First, ogi, at("k^"), None));
        assert!(satisfied(&king_on_e4, Side::First, ogi, at("k^'"), None));
    }

    #[test]
    fn a_derived_token_is_read_in_the_document_of_its_style() {
        // Ōgi (first) against xiongqi (second). A piece of the Chinese style in
        // the ōgi camp is keyed `c:F`, and that key lives in xiongqi's
        // document: the ōgi side is read in two documents.
        let e4 = Square::parse("e4").expect("valid square");
        let e5 = Square::parse("e5").expect("valid square");
        let step = |condition: &str| GgnPossibility {
            must: BTreeMap::from([("e5".to_owned(), condition.to_owned())]),
            deny: BTreeMap::new(),
        };
        let mut xiongqi = GgnDocument::new();
        xiongqi
            .entry("c:F".to_owned())
            .or_default()
            .entry("e4".to_owned())
            .or_default()
            .insert("e5".to_owned(), vec![step("empty"), step("enemy")]);
        xiongqi
            .entry("c:F".to_owned())
            .or_default()
            .entry("*".to_owned())
            .or_default()
            .insert("e5".to_owned(), vec![step("empty")]);
        let ogi = GgnDocument::new();
        let doc_of = |variant: Variant| match variant {
            Variant::Xiongqi => &xiongqi,
            Variant::Ogi | Variant::Chess => &ogi,
        };
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        let on_e4 = |token: &'static str| move |sq: Square| (sq == e4).then(|| piece(token));
        let nothing = |_: Square| None;

        // The derived token: found, in the other side's document.
        assert_eq!(
            possible_destinations(doc_of, piece("F'"), pairing, e4, on_e4("F'")),
            vec![e5]
        );
        assert_eq!(
            possible_drops(doc_of, piece("F'"), pairing, nothing),
            vec![e5]
        );
        assert!(attacked(doc_of, e5, Side::First, pairing, on_e4("F'")));
        assert!(!attacked(doc_of, e5, Side::Second, pairing, on_e4("F'")));

        // The bare token of the same side and letter is another piece: keyed
        // `J:F`, read in ōgi's document, where this test wrote nothing.
        assert!(possible_destinations(doc_of, piece("F"), pairing, e4, on_e4("F")).is_empty());
        assert!(possible_drops(doc_of, piece("F"), pairing, nothing).is_empty());
        assert!(!attacked(doc_of, e5, Side::First, pairing, on_e4("F")));
    }

    #[test]
    fn an_ogi_piece_is_dropped_exactly_where_it_has_a_move() {
        // The drop squares of a piece are the squares its own entries start
        // from: every square for most, all but the last rank for the Fu and
        // the Lance, all but the last two for the Knight.
        let doc = document(Variant::Ogi);
        let mut droppable = 0;
        for (key, sources) in &doc {
            let Some(drops) = sources.get("*") else {
                continue;
            };
            droppable += 1;
            let drop_squares: Vec<&String> = drops.keys().collect();
            let move_squares: Vec<&String> = sources.keys().filter(|s| *s != "*").collect();
            assert_eq!(drop_squares, move_squares, "{key}");
            // A drop asks for an empty square, and nothing else.
            for (to, possibilities) in drops {
                assert_eq!(
                    possibilities,
                    &vec![must(&[(sq(to), "empty")])],
                    "{key} {to}"
                );
            }
        }
        assert_eq!(droppable, 2 * 7);
        let count = |key: &str| doc[key]["*"].len();
        assert_eq!(count("J:F"), 56);
        assert_eq!(count("J:L"), 56);
        assert_eq!(count("J:N"), 48);
        assert_eq!(count("j:n"), 48);
        assert_eq!(count("J:G"), 64);
        assert!(!doc["J:N"]["*"].contains_key("a7") && doc["J:N"]["*"].contains_key("a6"));
        assert!(!doc["j:n"]["*"].contains_key("a2") && doc["j:n"]["*"].contains_key("a3"));
    }

    #[test]
    fn ogi_promoted_forms_are_keyed_under_the_plus_state() {
        let doc = document(Variant::Ogi);
        // The four small promoted pieces move as the Gold General.
        for key in ["J:+F", "J:+S", "J:+N", "J:+L"] {
            let board: Vec<_> = doc["J:G"].iter().filter(|(s, _)| *s != "*").collect();
            assert_eq!(doc[key].iter().collect::<Vec<_>>(), board, "{key}");
        }
        assert_ne!(doc["J:+G"], doc["J:G"]);
        // The Free Gold slides where the Gold General steps; the Dragon and
        // the Horse add one step to their slide.
        assert!(doc["J:+G"]["d4"].contains_key("h8") && !doc["J:G"]["d4"].contains_key("f6"));
        assert!(!doc["J:+G"]["d4"].contains_key("c3"));
        assert!(doc["J:+R"]["d4"].contains_key("c3") && !doc["J:+R"]["d4"].contains_key("b2"));
        assert!(doc["J:+B"]["d4"].contains_key("d5") && !doc["J:+B"]["d4"].contains_key("d6"));
        // The Fu has one step, wherever it stands; the second player's goes
        // down the board.
        for rank in 1..=7 {
            let from = format!("e{rank}");
            let to = format!("e{}", rank + 1);
            assert_eq!(
                doc["J:F"][&from].keys().collect::<Vec<_>>(),
                vec![&to],
                "{from}"
            );
        }
        assert_eq!(doc["j:f"]["e6"].keys().collect::<Vec<_>>(), vec!["e5"]);
        assert!(!doc["J:F"].contains_key("e8"), "no move from the last rank");
    }

    #[test]
    fn ogi_conditions_name_no_piece() {
        // Neither castling nor en passant: every condition of the ōgi
        // document is `empty` or `enemy`, and the King reaches no square two
        // files away.
        let doc = document(Variant::Ogi);
        for (key, sources) in &doc {
            for (from, dests) in sources {
                for (to, possibilities) in dests {
                    for p in possibilities {
                        assert!(p.deny.is_empty(), "{key} {from} {to}");
                        assert!(
                            p.must.values().all(|v| v == "empty" || v == "enemy"),
                            "{key} {from} {to}"
                        );
                    }
                }
            }
        }
        assert!(!doc["J:K^"]["e1"].contains_key("g1"));
        assert!(!doc["J:K^"]["e1"].contains_key("c1"));
    }

    #[test]
    fn nifu_is_not_in_the_document() {
        let doc = document(Variant::Ogi);
        let drops = &doc["J:F"]["*"];
        assert!(!drops.contains_key("e8"), "no Fu drop on the last rank");
        assert!(drops["e4"].iter().all(|p| p.deny.is_empty()));
    }
}
