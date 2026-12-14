//! The legality corpus computed from its curated cases — shared by
//! `examples/gen_vectors.rs`, which writes `tests/conformance/legality.json`,
//! and by `tests/conformance.rs`, which holds the vendored file to what this
//! module computes. (A file of a subdirectory of `tests/` is no test crate:
//! both include it by path.)
//!
//! A **case** is an input and an intent — a position, a ply, whether the ply
//! is admitted, and, where the designer stated them, the status of the
//! resulting position or the reason of the rejection. A **vector** is the
//! case with what the rule system computes: the next canonical position, its
//! status and the irreversible bit (*Kernel — Sanki* §III.1). [`generate`]
//! fails on any disagreement between a case and the engine, so a drift
//! between intent and rules never reaches the corpus.
//!
//! It also refuses a case whose position is not one the corpus may show
//! ([`admissible`]):
//!
//! - a FEEN that is not written canonically (hands in order, counts);
//! - a token the armies of the pairing do not list, its markers read with it
//!   (`movement::kind::Kind::of_piece`: a `+Q`, a `-N`, a royal without its
//!   `^`, the Princess of an earlier ōgi are nothing); a token in hand under a
//!   state marker (§I.6, A2′), or a royal in hand; a side without its one
//!   royal;
//! - a position that does not bear its markers as the recompositions write
//!   them (§I.7): the river marker and the royal markers, which the position
//!   alone decides; the double-step marker, borne on the home rank alone;
//!   the castling rights, `+` where the castling is performable and `-`
//!   where it is not; the en passant window, open on the one foot-soldier
//!   that may have just double-stepped, and only where a capture of it is
//!   legal;
//! - an **illegal state** — the royal of the side that has just moved is in
//!   check, which no ply produces;
//! - between ōgi and xiongqi, a position that does not hold the pairing's
//!   conservation — two Cannons or Prisoners, each in the camp it serves.
//!
//! The gate does not judge whether a position can be **reached**: the count
//! of the pieces, two Fu on a file, a foot-soldier on a rank it cannot stand
//! on, an inert token in a hand that only ever turns what it takes are none
//! of its concern — a vector may need such a position (`nomove` in chess is
//! shown on one), and witnesses that are not this engine read the vectors
//! besides.
//!
//! Two of these refusals a case may lift for itself, to show on purpose a
//! position no ply produces: `"illegal_state": true` — four cases, which pin
//! the marker a royal bears where it is at once in check and giving the
//! check of the face (§I.7, A2) — and `"stale_window": true` — a window
//! shown open where no capture is legal, to pin that the capture is refused
//! all the same. A case that lifts a refusal its position does not incur is
//! refused too.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use sashite_sanki_engine::apply::Effect;
use sashite_sanki_engine::canonicalize::{
    castling_rights, check_marker, double_step, en_passant_flag, river_marker,
};
use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::outcome::Verdict;
use sashite_sanki_engine::domain::piece::Piece;
use sashite_sanki_engine::domain::side::Side;
use sashite_sanki_engine::domain::square::Square;
use sashite_sanki_engine::domain::time::{Duration, Timestamp};
use sashite_sanki_engine::domain::time_control::{Period, TimeControl};
use sashite_sanki_engine::domain::variant::Variant;
use sashite_sanki_engine::engine;
use sashite_sanki_engine::kernel::state::SessionState;
use sashite_sanki_engine::kernel::step::{step, StepResult};
use sashite_sanki_engine::legality::check::in_check;
use sashite_sanki_engine::movement::kind::{is_foot_soldier, Kind};
use sashite_sanki_engine::position::Position;

/// The version of the file's format: 4 since the vectors carry the
/// irreversible bit.
pub const VERSION: u32 = 4;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Cases {
    category: String,
    cases: Vec<Case>,
}

/// An input and its intent.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub note: String,
    pub position: String,
    #[serde(rename = "move")]
    pub half_move: serde_json::Value,
    /// Whether the ply is admitted.
    pub legal: bool,
    /// The status of the resulting position, where the designer stated it.
    #[serde(default)]
    pub status: Option<String>,
    /// The reason of the rejection, where the designer stated it (the name
    /// of the `IllegalReason`).
    #[serde(default)]
    pub reason: Option<String>,
    /// The position shows the side that has just moved in check — a state no
    /// ply produces, shown on purpose.
    #[serde(default)]
    pub illegal_state: bool,
    /// The position shows an en passant window where no capture is legal — a
    /// marker no ply writes, shown on purpose.
    #[serde(default)]
    pub stale_window: bool,
}

/// What [`generate`] computed.
pub struct Generated {
    /// The file, byte for byte.
    pub text: String,
    /// The vectors.
    pub vectors: usize,
    /// Those of an admitted ply.
    pub admitted: usize,
}

/// The curated cases of a file.
pub fn load_cases(path: &Path) -> Result<Vec<Case>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("reading {}: {error}", path.display()))?;
    let cases: Cases =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if cases.category != "legality" {
        return Err(format!("category {}, expected legality", cases.category));
    }
    Ok(cases.cases)
}

/// What the rule system computes for an admitted ply.
struct Admitted {
    result: String,
    status: String,
    irreversible: bool,
}

/// A time control generous enough never to flag at zero elapsed time.
fn neutral_time_control() -> TimeControl {
    let period = Period::new(Duration::from_secs(3_600), None, None).expect("valid period");
    TimeControl::new(period, Vec::new())
}

/// The refusals a case lifts for itself.
#[derive(Clone, Copy, Default)]
pub struct Lifted {
    pub illegal_state: bool,
    pub stale_window: bool,
}

/// The position a case may show, or why it may not.
pub fn admissible(feen: &str, lifted: Lifted) -> Result<Position, String> {
    let position = Position::parse(feen).map_err(|error| format!("invalid FEEN: {error:?}"))?;
    if position.to_feen() != feen {
        return Err(format!("not canonical: written {}", position.to_feen()));
    }
    tokens(&position)?;
    // The markers the position alone decides: the river, the royals, the
    // double step.
    let marked = river_marker::recompose(&position)
        .and_then(|p| check_marker::recompose(&p))
        .and_then(|p| double_step::recompose(&p))
        .map_err(|error| format!("markers: {error}"))?;
    if marked.to_feen() != feen {
        return Err(format!("markers: the position is {}", marked.to_feen()));
    }
    // The castling rights, as a ply that touches neither a royal nor a
    // corner leaves them: `+` where performable, `-` where not.
    if let Some(bystander) = Square::all().find_map(|s| position.piece_at(s)) {
        let quiet = Effect::Drop {
            piece: bystander,
            to: Square::parse("d4").expect("a square"),
        };
        let rights = castling_rights::recompose(&position, &quiet)
            .map_err(|error| format!("castling rights: {error}"))?;
        if rights.to_feen() != feen {
            return Err(format!(
                "castling rights: the position is {}",
                rights.to_feen()
            ));
        }
    }
    window(&position, lifted.stale_window)?;
    let mover = position.active_side().flip();
    let mover_in_check = in_check(mover, position.variants(), |s| position.piece_at(s));
    if mover_in_check != lifted.illegal_state {
        return Err(if mover_in_check {
            "illegal state: the side that has just moved is in check".to_owned()
        } else {
            "marked an illegal state, and the side that has just moved is not in check".to_owned()
        });
    }
    conservation(&position)?;
    Ok(position)
}

/// The tokens: each is one the armies of the pairing list — the whole token,
/// its markers with it, as the engine's own table reads it, and a derived
/// token where the pairing has one alone (the Prisoner); a token in hand
/// bears no state marker (*Kernel — Sanki* §I.6, A2′) and is no royal; and
/// each side has its royal, one.
fn tokens(position: &Position) -> Result<(), String> {
    let variants = position.variants();
    // Between two armies of one style the derivation marker selects nothing
    // and the table reads the token without it: no piece of the armies is
    // written with one there.
    let mirror = position.variant_of(Side::First) == position.variant_of(Side::Second);
    let listed =
        |piece: Piece| Kind::of_piece(piece, variants).is_some() && !(mirror && piece.is_derived());
    let mut royals = [0_usize; 2];
    for piece in Square::all().filter_map(|s| position.piece_at(s)) {
        if !listed(piece) {
            return Err(format!("tokens: {piece} is no piece of the pairing"));
        }
        if piece.is_royal() {
            royals[usize::from(piece.side() == Side::Second)] += 1;
        }
    }
    for holder in [Side::First, Side::Second] {
        for (piece, _) in position.hand(holder) {
            if piece.is_enhanced() || piece.is_diminished() {
                return Err(format!("tokens: {piece} in hand bears a state marker"));
            }
            if piece.is_royal() || !listed(piece) {
                return Err(format!(
                    "tokens: {piece} in hand is no piece of the pairing"
                ));
            }
        }
    }
    if royals == [1, 1] {
        Ok(())
    } else {
        Err(format!("tokens: {} and {} royals", royals[0], royals[1]))
    }
}

/// The en passant window: a foot-soldier bears `-` only as the double step
/// that brought it there would have left it (§I.7, A4) — it belongs to the
/// side that has just moved, the two squares behind it are empty, and a
/// capture of it is legal. `stale`: the case shows, on purpose, a window
/// where no capture is legal.
fn window(position: &Position, stale: bool) -> Result<(), String> {
    let variants = position.variants();
    let marked: Vec<Square> = Square::all()
        .filter(|s| {
            position
                .piece_at(*s)
                .is_some_and(|p| p.is_diminished() && is_foot_soldier(p, variants))
        })
        .collect();
    let mut is_stale = false;
    for square in &marked {
        let piece = position.piece_at(*square).expect("a marked foot-soldier");
        let back = match piece.side() {
            Side::First => -1,
            Side::Second => 1,
        };
        let (Some(skipped), Some(from)) = (square.offset(0, back), square.offset(0, 2 * back))
        else {
            return Err(format!("window: {square} is no double step's square"));
        };
        if piece.side() == position.active_side()
            || position.piece_at(skipped).is_some()
            || position.piece_at(from).is_some()
        {
            return Err(format!("window: no double step has just reached {square}"));
        }
        let double_step = Effect::Board {
            from,
            to: *square,
            placed: piece,
            captured: None,
        };
        let recomposed = en_passant_flag::recompose(position, &double_step)
            .map_err(|error| format!("window: {error}"))?;
        is_stale |= recomposed.to_feen() != position.to_feen();
    }
    if is_stale != stale {
        return Err(if is_stale {
            "window: shown open where no capture is legal".to_owned()
        } else {
            "marked a stale window, and the window it shows is the canonical one".to_owned()
        });
    }
    Ok(())
}

/// Between ōgi and xiongqi: the xiongqi player's Cannons, on the board and
/// in hand, and the Prisoners, on the board and in the ōgi hand, number two
/// (*Kernel — Sanki* §I.6). A derived token is a Prisoner here: [`tokens`]
/// has refused every other.
fn conservation(position: &Position) -> Result<(), String> {
    let ogi = match (
        position.variant_of(Side::First),
        position.variant_of(Side::Second),
    ) {
        (Variant::Ogi, Variant::Xiongqi) => Side::First,
        (Variant::Xiongqi, Variant::Ogi) => Side::Second,
        _ => return Ok(()),
    };
    let xiongqi = ogi.flip();
    let is_cannon = |piece: Piece| piece.side() == xiongqi && piece.kind_letter() == 'C';
    let mut count = Square::all()
        .filter_map(|s| position.piece_at(s))
        .filter(|piece| piece.is_derived() || is_cannon(*piece))
        .count();
    for holder in [ogi, xiongqi] {
        for (piece, n) in position.hand(holder) {
            if piece.is_derived() {
                if holder != ogi {
                    return Err("a Prisoner in the xiongqi hand".to_owned());
                }
                count += n;
            } else if is_cannon(piece) {
                if holder != xiongqi {
                    return Err("a Cannon in the ōgi hand".to_owned());
                }
                count += n;
            }
        }
    }
    if count == 2 {
        Ok(())
    } else {
        Err(format!("conservation: {count} Cannons and Prisoners"))
    }
}

/// One ply through the full rule system (`kernel::step`) — the path
/// `tests/conformance.rs` replays: what it computes, or the name of the
/// reason it rejects the ply for.
fn evaluate(position: &Position, case: &Case) -> Result<Admitted, String> {
    let content = serde_json::to_string(&case.half_move).expect("a JSON value serializes");
    let half_move = Move::parse(&content).map_err(|_| "Malformed".to_owned())?;
    let state = SessionState::start(
        position.clone(),
        neutral_time_control(),
        Timestamp::from_unix(0),
    );
    match step(state, &half_move, Timestamp::from_unix(0)) {
        StepResult::Illegal { reason, .. } => Err(format!("{reason:?}")),
        StepResult::Advanced { outcome, .. } => {
            // The irreversible bit is the kernel's (§I.1, §I.8), read on the
            // same resolution.
            let applied = engine::apply_ply(position, &half_move)
                .map_err(|reason| format!("apply_ply after step: {reason:?}"))?;
            assert_eq!(applied.position.to_feen(), outcome.position);
            Ok(Admitted {
                result: outcome.position,
                status: match &outcome.verdict {
                    Verdict::Ongoing => "ongoing".to_owned(),
                    Verdict::Terminated { status, .. } => status.to_string(),
                },
                irreversible: applied.irreversible,
            })
        }
    }
}

/// The vector of a case, or how the case and the engine disagree.
fn vector(case: &Case) -> Result<String, String> {
    let lifted = Lifted {
        illegal_state: case.illegal_state,
        stale_window: case.stale_window,
    };
    let position = admissible(&case.position, lifted)?;
    let evaluated = evaluate(&position, case);
    match (&evaluated, case.legal) {
        (Ok(admitted), true) => {
            if case.reason.is_some() {
                return Err("an admitted ply states no reason".to_owned());
            }
            if let Some(status) = &case.status {
                if *status != admitted.status {
                    return Err(format!(
                        "intent status {status}, engine says {}",
                        admitted.status
                    ));
                }
            }
            // A result is itself a position the corpus shows.
            admissible(&admitted.result, Lifted::default())
                .map_err(|why| format!("result: {why}"))?;
        }
        (Err(reason), false) => {
            if case.status.is_some() {
                return Err("a rejected ply states no status".to_owned());
            }
            if let Some(intent) = &case.reason {
                if intent != reason {
                    return Err(format!("intent reason {intent}, engine says {reason}"));
                }
            }
        }
        (Ok(admitted), false) => {
            return Err(format!(
                "intent rejected, engine admits it (status {})",
                admitted.status
            ));
        }
        (Err(reason), true) => {
            return Err(format!("intent admitted, engine rejects it ({reason})"));
        }
    }
    let quoted = |text: &str| serde_json::to_string(text).expect("a string serializes");
    let half_move: Vec<String> = case
        .half_move
        .as_array()
        .ok_or("the move is not an array")?
        .iter()
        .map(ToString::to_string)
        .collect();
    let mut out = String::new();
    let _ = write!(
        out,
        "\t\t{{\n\t\t\t\"id\": {},\n\t\t\t\"note\": {},\n\t\t\t\"position\": {},\n\t\t\t\"move\": [{}],\n",
        quoted(&case.id),
        quoted(&case.note),
        quoted(&case.position),
        half_move.join(", "),
    );
    match evaluated {
        Ok(admitted) => {
            let _ = write!(
                out,
                "\t\t\t\"legal\": true,\n\t\t\t\"result\": {},\n\t\t\t\"status\": {},\n\t\t\t\"irreversible\": {}\n",
                quoted(&admitted.result),
                quoted(&admitted.status),
                admitted.irreversible,
            );
        }
        Err(_) => out.push_str("\t\t\t\"legal\": false\n"),
    }
    out.push_str("\t\t}");
    Ok(out)
}

/// The corpus file of `cases`, or every refusal.
pub fn generate(cases: &[Case]) -> Result<Generated, Vec<String>> {
    let mut ids = BTreeSet::new();
    let mut vectors = Vec::new();
    let mut failures = Vec::new();
    let mut admitted = 0_usize;
    for case in cases {
        if !case.id.starts_with("legality.") || !ids.insert(case.id.as_str()) {
            failures.push(format!(
                "{}: the id is not unique under `legality.`",
                case.id
            ));
        }
        if case.note.is_empty() {
            failures.push(format!("{}: no note", case.id));
        }
        if !case.legal && case.reason.is_none() {
            failures.push(format!("{}: a rejection states its reason", case.id));
        }
        match vector(case) {
            Ok(text) => {
                admitted += usize::from(case.legal);
                vectors.push(text);
            }
            Err(why) => failures.push(format!("{}: {why}", case.id)),
        }
    }
    if !failures.is_empty() {
        return Err(failures);
    }
    Ok(Generated {
        text: format!(
            "{{\n\t\"version\": {VERSION},\n\t\"category\": \"legality\",\n\t\"vectors\": [\n{}\n\t]\n}}\n",
            vectors.join(",\n")
        ),
        vectors: vectors.len(),
        admitted,
    })
}
