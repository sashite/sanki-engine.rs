//! Shared conformance vectors — legality (category A of the Sanki corpus).
//!
//! Drives `tests/conformance/legality.json` (the vendored copy of the shared corpus at
//! `web-specs.md/nostr/conformance`) through the **full rule system** — the same
//! `kernel::step` path the session kernel uses, so "legal" here means *legal per the
//! rules* (including ōgi uchifuzume). A `StepResult::Illegal` rejection must match
//! `legal == false`; every legal vector's `result` (canonical FEEN), `status` and
//! `irreversible` bit (*Kernel — Sanki* §III.1) must match what the engine computes.
//! Every other consumer of the corpus runs the same JSON, so the implementations
//! cannot drift.
//!
//! The corpus is **computed** from curated cases — `tests/conformance/legality.cases.json`,
//! an input and an intent each — by `tests/support/corpus.rs`, with which
//! `examples/gen_vectors.rs` writes the file;
//! [`the_vendored_corpus_is_what_its_cases_give`] holds the vendored file to them, byte
//! for byte, whether or not the generator has been run. [`legality_conformance`] reads
//! the file as any other consumer does, with none of that code.
//!
//! The `selection.json` / `time.json` / `scenarios.json` vectors need the session
//! layer and are exercised in the `sashite-sanki-session` crate, not here. Mirrors the
//! `step` replay of `differential.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::path::PathBuf;

use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::outcome::Verdict;
use sashite_sanki_engine::domain::time::{Duration, Timestamp};
use sashite_sanki_engine::domain::time_control::{Period, TimeControl};
use sashite_sanki_engine::kernel::state::SessionState;
use sashite_sanki_engine::kernel::step::{step, StepResult};
use sashite_sanki_engine::position::Position;

#[path = "support/corpus.rs"]
mod corpus;

/// The version of the file's format this test reads: 4, since the vectors
/// carry the irreversible bit.
const VERSION: u32 = 4;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Corpus {
    version: u32,
    category: String,
    vectors: Vec<LegalityVector>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LegalityVector {
    id: String,
    note: String,
    position: String,
    #[serde(rename = "move")]
    half_move: serde_json::Value,
    legal: bool,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    irreversible: Option<bool>,
}

/// The vendored legality corpus.
fn corpus_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/legality.json")
}

/// The curated cases of the legality corpus.
fn cases_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance/legality.cases.json")
}

/// A time control generous enough never to flag, so the verdict reflects only the
/// rule system (each case is replayed with zero elapsed time).
fn neutral_time_control() -> TimeControl {
    let period = Period::new(Duration::from_secs(3_600), None, None).expect("valid period");
    TimeControl::new(period, Vec::new())
}

/// The corpus status string for a verdict: `ongoing`, or the terminal status.
fn verdict_status(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Ongoing => "ongoing".to_owned(),
        Verdict::Terminated { status, .. } => status.to_string(),
    }
}

#[test]
fn legality_conformance() {
    let path = corpus_path();
    let Ok(contents) = std::fs::read_to_string(&path) else {
        eprintln!(
            "conformance corpus absent ({}) — test skipped.",
            path.display()
        );
        return;
    };
    let corpus: Corpus =
        serde_json::from_str(&contents).expect("conformance/legality.json: invalid JSON");
    assert_eq!(corpus.version, VERSION);
    assert_eq!(corpus.category, "legality");

    let mut failures: Vec<String> = Vec::new();

    for vector in &corpus.vectors {
        assert!(!vector.note.is_empty(), "{}: no note", vector.id);
        // An admitted ply carries the three computed members, a rejected one
        // none of them.
        let computed = [
            vector.result.is_some(),
            vector.status.is_some(),
            vector.irreversible.is_some(),
        ];
        if computed != [vector.legal; 3] {
            failures.push(format!(
                "{}: result, status and irreversible are those of an admitted ply, and of no other",
                vector.id
            ));
            continue;
        }
        let position = match Position::parse(&vector.position) {
            Ok(position) => position,
            Err(error) => {
                failures.push(format!("{}: invalid FEEN ({error:?})", vector.id));
                continue;
            }
        };

        // The native JSON move is re-serialized to the `[src, dst, actor]` content.
        let content = serde_json::to_string(&vector.half_move).expect("serializing the move");
        let half_move = match Move::parse(&content) {
            Ok(half_move) => half_move,
            Err(error) => {
                // A non-parsing move is not legal; only an illegal vector may carry one.
                if vector.legal {
                    failures.push(format!(
                        "{}: move did not parse ({error:?}): {content}",
                        vector.id
                    ));
                }
                continue;
            }
        };

        // Full-rule replay via the kernel — an illegal ply is a rejection.
        let irreversible = sashite_sanki_engine::engine::apply_ply(&position, &half_move)
            .ok()
            .map(|applied| applied.irreversible);
        let state = SessionState::start(position, neutral_time_control(), Timestamp::from_unix(0));
        let outcome = match step(state, &half_move, Timestamp::from_unix(0)) {
            StepResult::Illegal { reason, .. } => {
                if vector.legal {
                    failures.push(format!(
                        "{}: rejected ({reason}), expected legal = true",
                        vector.id
                    ));
                }
                continue;
            }
            StepResult::Advanced { outcome, .. } => outcome,
        };
        let actual_status = verdict_status(&outcome.verdict);
        if !vector.legal {
            failures.push(format!(
                "{}: applied (status \"{actual_status}\"), expected legal = false",
                vector.id
            ));
            continue;
        }

        // A legal move's canonical resulting FEEN and status must match the vector.
        if let Some(expected) = &vector.result {
            if outcome.position != *expected {
                failures.push(format!(
                    "{}: result FEEN diverges\n  expected {expected}\n  actual   {}",
                    vector.id, outcome.position
                ));
            }
        }
        if let Some(expected) = &vector.status {
            if &actual_status != expected {
                failures.push(format!(
                    "{}: expected status \"{expected}\", got \"{actual_status}\"",
                    vector.id
                ));
            }
        }
        // The irreversible bit: whether the ply resets the move-limit counter.
        if irreversible != vector.irreversible {
            failures.push(format!(
                "{}: expected irreversible {:?}, got {irreversible:?}",
                vector.id, vector.irreversible
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "{} conformance divergence(s):\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(
        !corpus.vectors.is_empty(),
        "no conformance vectors found at {}",
        path.display()
    );
}

/// The vendored corpus is, **byte for byte**, the one its curated cases give
/// (`tests/support/corpus.rs`, which `examples/gen_vectors.rs` writes the
/// file with): the same vectors in the same order, each with its case's
/// input and with what the engine computes; every intent a case states — the
/// status of the resulting position, the reason of the rejection — is what
/// the engine answers; and every position, given or resulting, is one the
/// corpus may show. A vector without a case, a case without a vector, an
/// intent the rules no longer meet or a position that is not canonical fails
/// here, whether or not the generator has been run.
#[test]
fn the_vendored_corpus_is_what_its_cases_give() {
    let cases = corpus::load_cases(&cases_path()).expect("the curated cases");
    let generated = corpus::generate(&cases)
        .unwrap_or_else(|failures| panic!("cases refused:\n  {}", failures.join("\n  ")));
    let vendored = std::fs::read_to_string(corpus_path()).expect("the vendored corpus");
    assert!(
        generated.text == vendored,
        "tests/conformance/legality.json is not what its cases give: run \
         `cargo run --release --example gen_vectors`"
    );
    assert_eq!(generated.vectors, cases.len());
    // The intents are stated: a reason on every rejection ([`corpus::generate`]
    // refuses a rejection without one), a status where it is the point of
    // the vector.
    let statuses = cases.iter().filter(|c| c.status.is_some()).count();
    assert!(statuses > 30, "statuses stated: {statuses}");
    // The positions no ply produces that the corpus shows on purpose.
    let lifted: Vec<&str> = cases
        .iter()
        .filter(|c| c.illegal_state || c.stale_window)
        .map(|c| c.id.as_str())
        .collect();
    assert_eq!(
        lifted,
        [
            "legality.xiongqi-lateral-ep-exposing-own-royal-is-illegal",
            "legality.royal-markers-side-to-move-bears-the-plus",
            "legality.royal-markers-side-not-to-move-bears-the-minus",
            "legality.royal-markers-two-xiongqi-kings-the-side-to-move-bears-the-plus",
            "legality.royal-markers-a-plus-king-is-in-check-all-the-same",
        ]
    );
}

/// The gate the cases pass ([`corpus::admissible`], [`corpus::generate`]) does
/// refuse what the corpus may not show: each refusal on a position written
/// for it, and each of the two flags that lift one, both ways.
#[test]
fn the_gate_refuses_what_the_corpus_may_not_show() {
    use corpus::{admissible, Lifted};
    let plain = Lifted::default();
    let refused = |feen: &str, lifted: Lifted, why: &str| match admissible(feen, lifted) {
        Ok(_) => panic!("{feen}: admitted, expected a refusal ({why})"),
        Err(message) => assert!(message.contains(why), "{feen}: {message} (expected {why})"),
    };
    // A sound position, to begin with.
    assert!(admissible("4k^3/8/8/8/8/8/8/+R3K^2+R / W/w", plain).is_ok());
    // Not written canonically — a hand out of order: the reader of positions
    // refuses it before the gate compares the writing.
    refused("4k^3/8/8/8/8/8/8/4K^3 RF/ J/j", plain, "invalid FEEN");

    // The tokens: those the armies of the pairing list, their markers read
    // with them; nothing under a marker in hand; one royal a side.
    refused("4k^3/8/8/8/8/8/8/-N3K^3 / W/w", plain, "-N is no piece"); // a state no rule writes
    refused("4k^3/8/8/8/8/8/8/+Q3K^3 / W/w", plain, "+Q is no piece");
    refused("7k^/8/8/8/3-S4/8/8/K^7 / C/c", plain, "-S is no piece"); // no window but on a Pawn
    refused("4k3/8/8/8/8/8/8/4K^3 / W/w", plain, "k is no piece"); // a royal without its `^`
    refused("7k^/8/8/8/8/R7/8/3T3K^ / J/j", plain, "T is no piece"); // the Tokin of `kernel/1`
    refused("7k^/8/8/8/8/8/8/R3I2K^ / J/j", plain, "I is no piece"); // its Princess
    refused("7k^/8/8/8/3F'4/8/8/K^7 / J/w", plain, "F' is no piece"); // a Prisoner against chess
    refused(
        "7k^/8/8/8/8/8/8/K^7 F'/ J/j",
        plain,
        "F' in hand is no piece",
    );
    refused("7k^/8/8/8/3S'4/8/8/K^7 /2c J/c", plain, "S' is no piece");
    refused("7k^/8/8/8/8/8/8/K^7 F/ W/w", plain, "F in hand is no piece");
    refused(
        "7k^/8/8/8/8/8/8/K^7 K^/ J/j",
        plain,
        "K^ in hand is no piece",
    ); // no royal is taken
    refused("7k^/8/8/8/8/8/8/K^7 +F/ J/j", plain, "bears a state marker"); // A2′
    refused("7k^/8/8/8/8/8/8/8 / J/j", plain, "0 and 1 royals");
    refused("7k^/8/8/8/3K^4/8/8/K^7 / J/j", plain, "2 and 1 royals");
    // What a position shows that no ply produces is not the gate's to
    // refuse where the writing is canonical: an inert token in an ōgi hand.
    assert!(admissible("7k^/8/8/8/8/8/8/K^7 f/ J/j", plain).is_ok());

    // The markers the position alone decides.
    refused("4k^3/8/8/8/8/8/8/3rK^3 / W/w", plain, "markers"); // a check unwritten
    refused("4-k^3/8/8/8/8/8/8/4K^3 / W/w", plain, "markers"); // a check written
    refused("7k^/8/8/3S4/8/8/8/K^7 / C/c", plain, "markers"); // past the river, bare
    refused("7k^/8/8/8/3+S4/8/8/K^7 / C/c", plain, "markers"); // before it, marked
    refused("4k^3/8/8/8/8/4+P3/8/4K^3 / W/w", plain, "markers"); // `+` off the home rank

    // The castling rights: `+` where performable, `-` where not.
    refused("4k^3/8/8/8/8/8/8/4K^2-R / W/w", plain, "castling rights");
    refused("4k^3/8/8/8/8/8/8/4K^N1+R / W/w", plain, "castling rights");
    refused("5r2/k^7/8/8/8/8/8/4K^2+R / W/w", plain, "castling rights");
    // The en passant window: on a Pawn that may have just double-stepped,
    // and only where a capture of it is legal.
    let window = "4k^3/8/8/3-pP3/8/8/8/4K^3 / W/w";
    assert!(admissible(window, plain).is_ok());
    refused("4k^3/8/8/3-p4/8/8/8/4K^3 / W/w", plain, "shown open"); // no capturer
    refused("4k^3/8/8/3P-p3/8/8/8/4K^3 / w/W", plain, "no double step"); // its own side to move
    refused("4k^3/3n4/8/3-pP3/8/8/8/4K^3 / W/w", plain, "no double step"); // it came from an occupied square
    let stale = Lifted {
        stale_window: true,
        ..plain
    };
    assert!(admissible("4k^3/8/8/3-p4/8/8/8/4K^3 / W/w", stale).is_ok());
    refused(window, stale, "stale window"); // lifted for nothing

    // … over an occupied square: no double step at all, stale or not.
    refused("4k^3/8/3n4/3-pP3/8/8/8/4K^3 / W/w", stale, "no double step");
    // An illegal state: the side that has just moved is in check.
    let facing = "4-k^3/8/8/8/8/8/8/r3+K^3 / C/w";
    let illegal = Lifted {
        illegal_state: true,
        ..plain
    };
    refused(facing, plain, "illegal state");
    assert!(admissible(facing, illegal).is_ok());
    refused("4k^3/8/8/8/8/8/8/4K^3 / W/w", illegal, "illegal state"); // lifted for nothing

    // Between ōgi and xiongqi: two Cannons or Prisoners, each in its camp.
    assert!(admissible("7k^/8/8/8/8/8/8/K^7 F'/c J/c", plain).is_ok());
    refused("7k^/8/8/8/8/8/8/K^7 F'/ J/c", plain, "conservation");
    refused("7k^/8/8/8/8/8/8/K^7 2F'/c J/c", plain, "conservation");
    refused(
        "7k^/8/8/8/8/8/8/K^7 /2F' J/c",
        plain,
        "Prisoner in the xiongqi hand",
    );
    refused(
        "7k^/8/8/8/8/8/8/K^7 c/c J/c",
        plain,
        "Cannon in the ōgi hand",
    );

    // And an intent the engine does not meet is no vector.
    let written = |id: &str, note: &str, fields: &str| -> corpus::Case {
        serde_json::from_str(&format!(
            r#"{{"id":"{id}","note":"{note}","position":"4k^3/8/8/8/8/8/8/R3K^3 / W/w",{fields}}}"#
        ))
        .expect("a case")
    };
    let case = |fields: &str| written("legality.x", "n", fields);
    let failure = |fields: &str| -> String {
        match corpus::generate(&[case(fields)]) {
            Ok(_) => panic!("{fields}: generated"),
            Err(failures) => failures.join("; "),
        }
    };
    assert!(corpus::generate(&[case(
        r#""move":["a1","a4",null],"legal":true,"status":"ongoing""#
    )])
    .is_ok());
    assert!(failure(r#""move":["a1","b2",null],"legal":true"#).contains("engine rejects"));
    assert!(
        failure(r#""move":["a1","a4",null],"legal":false,"reason":"IllegalDestination""#)
            .contains("engine admits")
    );
    assert!(
        failure(r#""move":["a1","a4",null],"legal":true,"status":"checkmate""#)
            .contains("intent status")
    );
    assert!(
        failure(r#""move":["a1","b2",null],"legal":false,"reason":"IllegalDrop""#)
            .contains("intent reason")
    );
    assert!(failure(r#""move":["a1","b2",null],"legal":false"#).contains("states its reason"));
    assert!(
        failure(r#""move":["a1","a4",null],"legal":true,"reason":"IllegalDestination""#)
            .contains("states no reason")
    );
    assert!(failure(
        r#""move":["a1","b2",null],"legal":false,"reason":"IllegalDestination","status":"ongoing""#
    )
    .contains("states no status"));
    let quiet = r#""move":["a1","a4",null],"legal":true"#;
    assert!(corpus::generate(&[written("legality.x", "", quiet)])
        .is_err_and(|f| f.join("; ").contains("no note")));
    assert!(corpus::generate(&[written("scenario.x", "n", quiet)])
        .is_err_and(|f| f.join("; ").contains("not unique under")));
    let twice = [
        case(r#""move":["a1","a4",null],"legal":true"#),
        case(r#""move":["a1","a5",null],"legal":true"#),
    ];
    assert!(corpus::generate(&twice).is_err_and(|f| f.join("; ").contains("not unique")));
}

/// Every position of the corpus between ōgi and xiongqi — the one a vector
/// starts from, the one it results in — holds the pairing's conservation
/// (`interactions-ogi-xiongqi.md` § Implementation notes; *Kernel — Sanki*
/// §I.6): the xiongqi player's Cannons, on the board and in hand, and the
/// Prisoners, on the board and in the ōgi hand, number two — and neither
/// stands or is held in the other camp. A reader of positions may reject any
/// other count: no vector asks it to accept one.
#[test]
fn corpus_positions_between_ogi_and_xiongqi_hold_two_cannons() {
    use sashite_sanki_engine::domain::side::Side;
    use sashite_sanki_engine::domain::square::Square;
    use sashite_sanki_engine::domain::variant::Variant;

    let Ok(contents) = std::fs::read_to_string(corpus_path()) else {
        return;
    };
    let corpus: Corpus =
        serde_json::from_str(&contents).expect("conformance/legality.json: invalid JSON");
    let mut read = 0usize;
    let mut cycle = [0usize; 4];
    for vector in &corpus.vectors {
        for feen in std::iter::once(&vector.position).chain(vector.result.as_ref()) {
            let Ok(position) = Position::parse(feen) else {
                continue; // reported by `legality_conformance`
            };
            let ogi = match (
                position.variant_of(Side::First),
                position.variant_of(Side::Second),
            ) {
                (Variant::Ogi, Variant::Xiongqi) => Side::First,
                (Variant::Xiongqi, Variant::Ogi) => Side::Second,
                _ => continue,
            };
            let xiongqi = ogi.flip();
            read += 1;
            // The token of the one piece, by the camp it serves in: a bare
            // `C` in the xiongqi player's case, a derived `F` in the ōgi
            // player's.
            let is_cannon =
                |token: &str, side: Side| side == xiongqi && token.eq_ignore_ascii_case("c");
            let is_prisoner =
                |token: &str, side: Side| side == ogi && token.eq_ignore_ascii_case("f'");
            let on_board: Vec<(String, Side)> = Square::all()
                .filter_map(|sq| position.piece_at(sq))
                .map(|piece| (piece.to_string(), piece.side()))
                .collect();
            let mut counts = [0usize; 4];
            for (token, side) in &on_board {
                counts[0] += usize::from(is_cannon(token, *side));
                counts[1] += usize::from(is_prisoner(token, *side));
                assert!(
                    !token.ends_with('\'') || is_prisoner(token, *side),
                    "{}: a derived token that is no Prisoner in {feen}",
                    vector.id
                );
            }
            for holder in [ogi, xiongqi] {
                for (piece, n) in position.hand(holder) {
                    let token = piece.to_string();
                    // In hand: the Cannon in the xiongqi hand alone, the
                    // Prisoner in the ōgi hand alone.
                    if token.eq_ignore_ascii_case("c") && piece.side() == xiongqi {
                        assert_eq!(holder, xiongqi, "{}: {feen}", vector.id);
                        counts[2] += n;
                    }
                    if token.ends_with('\'') {
                        assert!(
                            holder == ogi && is_prisoner(&token, piece.side()),
                            "{}: a derived token out of the ōgi hand in {feen}",
                            vector.id
                        );
                        counts[3] += n;
                    }
                }
            }
            assert_eq!(
                counts.iter().sum::<usize>(),
                2,
                "{}: Cannons and Prisoners in {feen}",
                vector.id
            );
            for (seen, count) in cycle.iter_mut().zip(counts) {
                *seen += count;
            }
        }
    }
    // The four places of the cycle are all exercised: a Cannon on the board
    // and in the xiongqi hand, a Prisoner on the board and in the ōgi hand.
    assert!(
        read > 100,
        "too few positions between ōgi and xiongqi: {read}"
    );
    assert!(cycle.iter().all(|&seen| seen > 0), "{cycle:?}");
}

/// Every position of the corpus — the one a vector starts from, the one it
/// results in — shows the two markers a position alone decides (*Kernel —
/// Sanki* §I.7): the river marker (A3′) and the royal markers (A2), the side
/// to move deciding where a royal is at once in check and giving the check
/// of the face. Recomposing them changes nothing.
///
/// The step replay above only checks the markers of a *result*; this is what
/// makes a vector's *starting* position say something too — the positions no
/// legal ply reaches among them (`royal-markers-…`).
#[test]
fn corpus_positions_show_the_markers_a_position_decides() {
    use sashite_sanki_engine::canonicalize::{check_marker, river_marker};

    let Ok(contents) = std::fs::read_to_string(corpus_path()) else {
        return;
    };
    let corpus: Corpus =
        serde_json::from_str(&contents).expect("conformance/legality.json: invalid JSON");
    let mut failures: Vec<String> = Vec::new();
    let mut read = 0usize;
    for vector in &corpus.vectors {
        for feen in std::iter::once(&vector.position).chain(vector.result.as_ref()) {
            let Ok(position) = Position::parse(feen) else {
                continue; // reported by `legality_conformance`
            };
            let recomposed = river_marker::recompose(&position)
                .and_then(|p| check_marker::recompose(&p))
                .expect("recomposition")
                .to_feen();
            read += 1;
            if recomposed != *feen {
                failures.push(format!(
                    "{}: markers\n  given      {feen}\n  recomposed {recomposed}",
                    vector.id
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} position(s) with stale markers:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(read > corpus.vectors.len(), "results read too");
}
