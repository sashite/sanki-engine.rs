//! Scenario-vector generator (ADR-0010) — emits **category D** candidates
//! for `web-specs.md/nostr/conformance/scenarios.json`: the terminations a
//! chain of plies reaches by the rule system alone (repetition, the dead
//! positions, the move limit and what does not reset it, the move cap).
//!
//! Provenance rule (conformance README): expected values are never
//! hand-written — every vector is **computed and verified by the engine
//! itself** before being emitted. Inputs (positions, move sequences) are
//! curated here; each carries the designer's *intent* (the length of the
//! chain, its termination), and the generator FAILS if the engine disagrees,
//! so a drift between intent and rules can never silently reach the corpus.
//!
//! Output (deterministic byte-for-byte across runs — fixed tables, no
//! clocks): `scenarios-additions.json` — category D vectors carrying the
//! ADR-0010 `expectedTermination` field (tab style, as `scenarios.json`).
//!
//! Usage: `cargo run --release --example gen_scenarios [-- <output-dir>]`
//! (default `corpus-additions/`). The tool only produces verified
//! candidates: category D is the session layer's, which replays them with
//! its selection rule before they enter the corpus.
//!
//! The legality corpus (category A) has its own generator,
//! `examples/gen_vectors.rs`, which computes `tests/conformance/legality.json`
//! from the curated cases of `tests/conformance/legality.cases.json`.
//!
//! Replay verification uses zero elapsed time (like `tests/conformance.rs`), so
//! verdicts reflect the rule system alone; the emitted `timedAt` metadata only
//! feeds the selection layer of the downstream harnesses.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use sashite_sanki_engine::domain::half_move::Move;
use sashite_sanki_engine::domain::outcome::Verdict;
use sashite_sanki_engine::domain::status::Status;
use sashite_sanki_engine::domain::time::{Duration, Timestamp};
use sashite_sanki_engine::domain::time_control::{Period, TimeControl};
use sashite_sanki_engine::engine;
use sashite_sanki_engine::kernel::state::SessionState;
use sashite_sanki_engine::kernel::step::{step, StepResult};
use sashite_sanki_engine::movement::kind::is_foot_soldier;
use sashite_sanki_engine::position::Position;

// ---------------------------------------------------------------------------
// Moves
// ---------------------------------------------------------------------------

/// A `[src, dst, actor]` half-move (src `None` = drop; actor a piece name).
#[derive(Clone)]
struct MoveSpec {
    src: Option<String>,
    dst: String,
    actor: Option<String>,
}

fn mv(src: &str, dst: &str) -> MoveSpec {
    MoveSpec {
        src: Some(src.to_owned()),
        dst: dst.to_owned(),
        actor: None,
    }
}

fn drop_mv(dst: &str, actor: &str) -> MoveSpec {
    MoveSpec {
        src: None,
        dst: dst.to_owned(),
        actor: Some(actor.to_owned()),
    }
}

/// The Ply `content` JSON of a move.
fn content_of(half_move: &MoveSpec) -> String {
    let src = match &half_move.src {
        Some(s) => format!("\"{s}\""),
        None => "null".to_owned(),
    };
    let actor = match &half_move.actor {
        Some(a) => format!("\"{a}\""),
        None => "null".to_owned(),
    };
    format!("[{src},\"{}\",{actor}]", half_move.dst)
}

// ---------------------------------------------------------------------------
// Engine driving (mirrors tests/conformance.rs)
// ---------------------------------------------------------------------------

/// A time control generous enough never to flag at zero elapsed time.
fn neutral_time_control() -> TimeControl {
    let period = Period::new(Duration::from_secs(3_600), None, None).expect("valid period");
    TimeControl::new(period, Vec::new())
}

/// The corpus status string of a verdict: `ongoing`, or the terminal status.
fn verdict_status(verdict: &Verdict) -> String {
    match verdict {
        Verdict::Ongoing => "ongoing".to_owned(),
        Verdict::Terminated { status, .. } => status.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Category D — terminality scenarios
// ---------------------------------------------------------------------------

struct ScenarioPly {
    id: String,
    seat: &'static str,
    step: u32,
    half_move: MoveSpec,
    timed_at: i64,
}

struct ScenarioCase {
    id: &'static str,
    note: &'static str,
    position: &'static str,
    t0: i64,
    cutoff: i64,
    plies: Vec<ScenarioPly>,
    /// Number of plies expected in the canonical chain (the rest are void).
    expect_chain_len: usize,
    /// The natural termination at the chain's tip (`None` = still ongoing).
    expect_termination: Option<&'static str>,
}

/// Interleave a scenario's move list into timed plies (seat alternates from
/// `first`; step is each seat's own ordinal; timings ascend by 10).
fn plies_from_moves(moves: Vec<MoveSpec>) -> Vec<ScenarioPly> {
    moves
        .into_iter()
        .enumerate()
        .map(|(index, half_move)| {
            let ordinal = index + 1;
            ScenarioPly {
                id: format!("m{ordinal}"),
                seat: if ordinal % 2 == 1 { "first" } else { "second" },
                step: u32::try_from(ordinal.div_ceil(2)).expect("small ordinal"),
                half_move,
                timed_at: i64::try_from(ordinal).expect("small ordinal") * 10,
            }
        })
        .collect()
}

/// The rook/king shuttle over the ROOK_KING position: every fourth half-move
/// returns to the initial position; the 8th reaches its third occurrence.
fn shuttle_moves() -> Vec<MoveSpec> {
    vec![
        mv("a1", "a2"),
        mv("e8", "d8"),
        mv("a2", "a1"),
        mv("d8", "e8"),
        mv("a1", "a2"),
        mv("e8", "d8"),
        mv("a2", "a1"),
        mv("d8", "e8"),
        mv("a1", "a2"), // void — the game ended on the 8th half-move
    ]
}

/// A boustrophedon rook walk over files a–f, ranks 3–6 (24 squares), starting
/// at `start` and cycling back to it: one square per move, paths always clear.
fn rook_cycle(start: &str) -> Vec<(String, String)> {
    let files = ["a", "b", "c", "d", "e", "f"];
    let mut squares: Vec<String> = Vec::new();
    for (row, rank) in ["3", "4", "5", "6"].iter().enumerate() {
        let ltr: Vec<&&str> = files.iter().collect();
        let ordered: Vec<&&str> = if row % 2 == 0 {
            ltr
        } else {
            files.iter().rev().collect()
        };
        for file in ordered {
            squares.push(format!("{file}{rank}"));
        }
    }
    let offset = squares
        .iter()
        .position(|square| square == start)
        .expect("start on the tour");
    squares.rotate_left(offset);
    let mut moves = Vec::new();
    for pair in squares.windows(2) {
        moves.push((pair[0].clone(), pair[1].clone()));
    }
    moves.push((squares[squares.len() - 1].clone(), squares[0].clone()));
    moves
}

/// 100 quiet half-moves reaching the move limit: `first` alternates a rook-tour
/// step (odd own-moves) with a king toggle (even own-moves), `second` shuttles
/// its king. `first_prefix` optionally replaces first's opening move (a drop, a
/// Tokin step, …) — the point of the ōgi variants: it must NOT reset the clock,
/// or the 100th half-move stops short of the limit and the vector fails.
fn movelimit_moves(first_prefix: Option<MoveSpec>) -> Vec<MoveSpec> {
    let mut tour = rook_cycle("a3").into_iter().cycle();
    let mut first_own = 0_u32;
    let mut king_at_h1 = true;
    let mut black_at_h8 = true;
    let mut moves = Vec::new();
    for half_move in 1..=100_u32 {
        if half_move % 2 == 1 {
            first_own += 1;
            if first_own == 1 {
                if let Some(prefix) = first_prefix.clone() {
                    moves.push(prefix);
                    continue;
                }
            }
            // With a prefix, the rook starts on first's SECOND own move; the
            // odd/even alternation below stays keyed to the rook's own count.
            let rook_ordinal = if first_prefix.is_some() {
                first_own - 1
            } else {
                first_own
            };
            if rook_ordinal >= 1 && rook_ordinal % 2 == 1 {
                let (from, to) = tour.next().expect("tour long enough");
                moves.push(mv(&from, &to));
            } else {
                let (from, to) = if king_at_h1 {
                    ("h1", "h2")
                } else {
                    ("h2", "h1")
                };
                king_at_h1 = !king_at_h1;
                moves.push(mv(from, to));
            }
        } else {
            let (from, to) = if black_at_h8 {
                ("h8", "g8")
            } else {
                ("g8", "h8")
            };
            black_at_h8 = !black_at_h8;
            moves.push(mv(from, to));
        }
    }
    // The void 101st half-move belongs to `first`: a legal-looking quiet king
    // move the harnesses never apply — that exclusion is the assertion.
    moves.push(mv("h8", "g8")); // placeholder shape; replaced just below
    let void_index = moves.len() - 1;
    moves[void_index] = if king_at_h1 {
        mv("h1", "h2")
    } else {
        mv("h2", "h1")
    };
    moves
}

/// 100 half-moves whose LAST is a mating rook lift — the checkmate must outrank
/// the simultaneously reached move limit. `second` walks its rook down a 23-step
/// snake (f6 → … → f3) on its even own-moves 1–23, toggles its king otherwise,
/// and mates with Rf3–f1 on its 50th; `first` only toggles its walled king.
fn mate_on_hundredth_moves() -> Vec<MoveSpec> {
    let files = ["f", "e", "d", "c", "b", "a"];
    let mut snake: Vec<String> = Vec::new();
    for (row, rank) in ["6", "5", "4", "3"].iter().enumerate() {
        let ordered: Vec<&&str> = if row % 2 == 0 {
            files.iter().collect()
        } else {
            files.iter().rev().collect()
        };
        for file in ordered {
            snake.push(format!("{file}{rank}"));
        }
    }
    // snake = f6,e6,…,a6,a5,…,f5,f4,…,a4,a3,…,f3 — 24 squares, 23 steps.
    let mut steps = Vec::new();
    for pair in snake.windows(2) {
        steps.push((pair[0].clone(), pair[1].clone()));
    }
    let mut tour = steps.into_iter();
    let mut white_at_h1 = true;
    let mut black_at_h8 = true;
    let mut second_own = 0_u32;
    let mut moves = Vec::new();
    for half_move in 1..=100_u32 {
        if half_move % 2 == 1 {
            let (from, to) = if white_at_h1 {
                ("h1", "g1")
            } else {
                ("g1", "h1")
            };
            white_at_h1 = !white_at_h1;
            moves.push(mv(from, to));
        } else {
            second_own += 1;
            if second_own == 50 {
                moves.push(mv("f3", "f1")); // the mating lift, on the 100th half-move
            } else if second_own % 2 == 0 && second_own <= 46 {
                let (from, to) = tour.next().expect("snake long enough");
                moves.push(mv(&from, &to));
            } else {
                let (from, to) = if black_at_h8 {
                    ("h8", "g8")
                } else {
                    ("g8", "h8")
                };
                black_at_h8 = !black_at_h8;
                moves.push(mv(from, to));
            }
        }
    }
    moves.push(mv("h1", "g1")); // void — the game ended on the mating 100th
    moves
}

// ---------------------------------------------------------------------------
// Category D — the absolute move cap (movecap)
// ---------------------------------------------------------------------------

/// The start position of the movecap scenario: two Kings, a Rook each, and three
/// foot soldiers a side on otherwise empty files (white on b/d/f, black on
/// a/c/e, so they never collide) — room for a long non-repeating shuffle and
/// many 50-move-clock resets. Canonical FEEN (asserted below).
const MOVECAP_START: &str = "k^6r/p1p1p3/8/8/8/8/1P1P1P2/K^6R / W/w";

/// True if `m` captures on `pos` (its destination is occupied).
fn captures(pos: &Position, m: &Move) -> bool {
    let to = match m {
        Move::Board { to, .. } | Move::Drop { to, .. } => *to,
    };
    pos.piece_at(to).is_some()
}

/// True if `m` is a board move of a foot soldier (it resets the 50-move clock).
fn is_foot_push(pos: &Position, m: &Move) -> bool {
    match m {
        Move::Board { from, .. } => pos
            .piece_at(*from)
            .is_some_and(|p| is_foot_soldier(p, pos.variants())),
        Move::Drop { .. } => false,
    }
}

/// The `[src, dst, actor]` spec of a chosen engine `Move`. The generator only
/// ever plays a non-transforming board move, so the other shapes are unreachable.
fn spec_of(m: &Move) -> MoveSpec {
    match m {
        Move::Board {
            from,
            to,
            actor: None,
        } => MoveSpec {
            src: Some(from.to_string()),
            dst: to.to_string(),
            actor: None,
        },
        _ => unreachable!("the movecap generator plays only non-transforming board moves"),
    }
}

/// Builds a **600-half-move** game that reaches the absolute move cap, then a
/// void 601st ply. Engine-driven and capture-free: at each ply the rule engine's
/// legal moves are filtered to non-capturing, non-transforming board moves (so
/// material is preserved — no `insufficient` — and no drop or promotion arises);
/// a foot-soldier push is preferred once the 50-move clock nears its limit and
/// deprioritized otherwise (to keep pawn range for later resets); and the first
/// candidate the engine keeps **Ongoing** is played — which by construction skips
/// any move it would rule checkmate / stalemate / nomove / repetition /
/// movelimit. On the 600th half-move the same quiet move yields the `movecap`
/// draw. The generator panics if it ever stalls (no such move) or if the cap does
/// not fall exactly on the 600th half-move, so a silent wrong vector can never be
/// emitted.
fn movecap_moves() -> Vec<MoveSpec> {
    let position = Position::parse(MOVECAP_START).expect("valid movecap start FEEN");
    assert_eq!(
        position.to_feen(),
        MOVECAP_START,
        "MOVECAP_START must be canonical"
    );
    let mut state = SessionState::start(position, neutral_time_control(), Timestamp::from_unix(0));
    let ts0 = Timestamp::from_unix(0);
    let mut moves: Vec<MoveSpec> = Vec::new();
    let mut reached_cap = false;

    for half_move in 1..=600u32 {
        let pos = state.position().clone();
        let reset_due = state.halfmove_clock() >= 80;
        let legal = engine::legal_moves(&pos);
        let mut candidates: Vec<&Move> = legal
            .iter()
            .filter(|m| matches!(m, Move::Board { actor: None, .. }) && !captures(&pos, m))
            .collect();
        // A foot-soldier push resets the clock: prefer it when a reset is due,
        // avoid it otherwise so the pawns keep range for later resets.
        candidates.sort_by_key(|m| {
            let foot = is_foot_push(&pos, m);
            if reset_due {
                u8::from(!foot)
            } else {
                u8::from(foot)
            }
        });

        let mut played = false;
        for m in candidates {
            let StepResult::Advanced { outcome, next } = step(state.clone(), m, ts0) else {
                continue;
            };
            match outcome.verdict {
                Verdict::Ongoing => {
                    moves.push(spec_of(m));
                    state = next.expect("an ongoing ply keeps a successor state");
                    played = true;
                    break;
                }
                Verdict::Terminated {
                    status: Status::MoveCap,
                    ..
                } => {
                    moves.push(spec_of(m));
                    reached_cap = true;
                    played = true;
                    break;
                }
                Verdict::Terminated { .. } => {} // an unwanted termination: try the next candidate
            }
        }
        assert!(
            played,
            "movecap generator stalled at half-move {half_move} (50-move clock {})",
            state.halfmove_clock()
        );
        if reached_cap {
            assert_eq!(
                half_move, 600,
                "the cap must fall exactly on the 600th half-move"
            );
            break;
        }
    }
    assert!(reached_cap, "movecap generator never reached the cap");

    // The void 601st half-move: the harness parses it but never applies it.
    moves.push(mv("a1", "b1"));
    moves
}

fn scenario_cases() -> Vec<ScenarioCase> {
    // ROOK_KING: white Rook a1, white King e1, black King e8; white to move.
    const ROOK_KING: &str = "4k^3/8/8/8/8/8/8/R3K^3 / W/w";
    let mut cases = Vec::new();

    // 1 — repetition truncates the chain; the initial position counts as its
    //     first occurrence (two returns suffice).
    cases.push(ScenarioCase {
        id: "scenario.repetition-truncates-the-chain",
        note: "rook/king shuttle: every fourth half-move returns to the initial position (which counts as occurrence one), so the 8th reaches the third occurrence and the game ends there; the 9th ply is legal and canonically timed — and void",
        position: ROOK_KING,
        t0: 0,
        cutoff: 1_000,
        plies: plies_from_moves(shuttle_moves()),
        expect_chain_len: 8,
        expect_termination: Some("repetition"),
    });

    // 2 — a NON-initial position repeated three times.
    let mut non_initial = vec![mv("a1", "a2")]; // reach Q once…
    for _ in 0..2 {
        // …then two four-cycles around Q.
        non_initial.push(mv("e8", "d8"));
        non_initial.push(mv("a2", "a3"));
        non_initial.push(mv("d8", "e8"));
        non_initial.push(mv("a3", "a2"));
    }
    non_initial.push(mv("e8", "d8")); // void
    cases.push(ScenarioCase {
        id: "scenario.repetition-of-a-non-initial-position",
        note: "the repeated position is created on the 1st half-move and revisited by two four-cycles: third occurrence on the 9th half-move; the 10th ply is void",
        position: ROOK_KING,
        t0: 0,
        cutoff: 1_000,
        plies: plies_from_moves(non_initial),
        expect_chain_len: 9,
        expect_termination: Some("repetition"),
    });

    // 3 — the terminating ply is a PREMOVE (anterior to its slot's boundary).
    let mut premove = plies_from_moves(shuttle_moves());
    premove[7].timed_at = 65; // m7 @70 is the boundary; m8 @65 is anterior
    cases.push(ScenarioCase {
        id: "scenario.repetition-lands-on-a-premove",
        note: "same shuttle, but the terminating 8th half-move is timed BEFORE its slot's boundary (the 7th's timing): selected from the anterior window as a premove, it still closes the chain on the third occurrence",
        position: ROOK_KING,
        t0: 0,
        cutoff: 1_000,
        plies: premove,
        expect_chain_len: 8,
        expect_termination: Some("repetition"),
    });

    // 4 — the capture that leaves the two lone royals closes the chain.
    cases.push(ScenarioCase {
        id: "scenario.insufficiency-closes-the-chain",
        note: "the checking rook is captured by the king, leaving the two lone royals: an immediate insufficiency draw ON that ply — the second player's legal reply is void",
        position: "4k^3/8/8/8/8/8/8/3r-K^3 / W/w",
        t0: 0,
        cutoff: 1_000,
        plies: plies_from_moves(vec![mv("e1", "d1"), mv("e8", "d8")]),
        expect_chain_len: 1,
        expect_termination: Some("insufficient"),
    });

    // 4b — the chess-only material set: the capture that leaves K+B vs K closes
    //      the chain just like the lone-royals case.
    cases.push(ScenarioCase {
        id: "scenario.deadposition-chess-kb-closes-the-chain",
        note: "the checking rook is captured by the king, leaving King + Bishop versus King: an immediate dead-position draw ON that ply (rules-of-chess §Dead-Position Detection) — the second player's legal reply is void",
        position: "4k^3/8/8/8/8/8/8/3r-K^2B / W/w",
        t0: 0,
        cutoff: 1_000,
        plies: plies_from_moves(vec![mv("e1", "d1"), mv("e8", "d8")]),
        expect_chain_len: 1,
        expect_termination: Some("insufficient"),
    });

    // 5 — the 100-half-move limit, reached by a capture-free, foot-soldier-free
    //     rook tour that never repeats a position three times.
    cases.push(ScenarioCase {
        id: "scenario.movelimit-on-the-hundredth-half-move",
        note: "100 quiet half-moves (rook tour + king shuttles, no capture, no foot-soldier move, no third occurrence): the move-limit draw lands exactly on the 100th; the 101st ply is void",
        position: "7k^/8/8/8/8/R7/8/7K^ / W/w",
        t0: 0,
        cutoff: 10_000,
        plies: plies_from_moves(movelimit_moves(None)),
        expect_chain_len: 100,
        expect_termination: Some("movelimit"),
    });

    // 6 — a mate delivered ON the 100th half-move outranks the move limit.
    cases.push(ScenarioCase {
        id: "scenario.mate-on-the-hundredth-outranks-movelimit",
        note: "the 100th half-move both reaches the move-limit counter and mates the walled king: checkmate is decisive and outranks the background draw (terminal::classify)",
        position: "7k^/8/5r2/8/8/8/6+P+P/7K^ / W/w",
        t0: 0,
        cutoff: 10_000,
        plies: plies_from_moves(mate_on_hundredth_moves()),
        expect_chain_len: 100,
        expect_termination: Some("checkmate"),
    });

    // 7 — an ōgi DROP does not reset the 100-half-move counter.
    cases.push(ScenarioCase {
        id: "scenario.ogi-drop-does-not-reset-the-counter",
        note: "first opens with a Fu drop (which increments, never resets, the counter) and the limit still lands exactly on the 100th half-move — a reset-on-drop bug would leave the counter at 99 and this vector unterminated",
        position: "7k^/8/8/8/8/R7/8/7K^ F/ J/j",
        t0: 0,
        cutoff: 10_000,
        plies: plies_from_moves(movelimit_moves(Some(drop_mv("b1", "fu")))),
        expect_chain_len: 100,
        expect_termination: Some("movelimit"),
    });

    // 8 — a Tokin move does not reset the counter (it is no foot soldier).
    cases.push(ScenarioCase {
        id: "scenario.ogi-tokin-move-does-not-reset-the-counter",
        note: "first opens by stepping its Tokin (the promoted Fu, +F — NOT a foot soldier, so no reset) and the limit still lands exactly on the 100th half-move",
        position: "7k^/8/8/8/8/R7/8/3+F3K^ / J/j",
        t0: 0,
        cutoff: 10_000,
        plies: plies_from_moves(movelimit_moves(Some(mv("d1", "c1")))),
        expect_chain_len: 100,
        expect_termination: Some("movelimit"),
    });

    // 9 — the absolute move cap: a capture-free, mate-free 600-half-move game
    //     that triggers neither the 50-move rule nor a threefold repetition
    //     draws on the 600th half-move (`movecap`); the 601st ply is void.
    cases.push(ScenarioCase {
        id: "scenario.movecap-on-the-six-hundredth-half-move",
        note: "600 capture-free, mate-free half-moves triggering neither the 50-move rule nor a threefold repetition: the absolute 300-move (600-half-move) cap draws the game exactly on the 600th half-move; the 601st ply is void",
        position: MOVECAP_START,
        t0: 0,
        cutoff: 100_000,
        plies: plies_from_moves(movecap_moves()),
        expect_chain_len: 600,
        expect_termination: Some("movecap"),
    });

    cases
}

/// Replays a scenario sequentially through `kernel::step` (one candidate per
/// slot, so the canonical chain is the sequence up to the first terminal) and
/// checks the designer's intent: ongoing before the terminal ply, the expected
/// terminal status ON it, and at least one void ply after it.
fn verify_scenario(case: &ScenarioCase) -> Result<(), String> {
    let position = Position::parse(case.position)
        .map_err(|error| format!("{}: invalid FEEN: {error:?}", case.id))?;
    let mut state = Some(SessionState::start(
        position,
        neutral_time_control(),
        Timestamp::from_unix(0),
    ));
    for (index, ply) in case.plies.iter().enumerate() {
        let Some(current) = state.take() else {
            return Err(format!(
                "{}: ply {} lies beyond the terminal ply — only the first ply after the end may be emitted as void",
                case.id,
                index + 1
            ));
        };
        let content = content_of(&ply.half_move);
        let parsed = Move::parse(&content)
            .map_err(|error| format!("{}: ply {}: unparseable ({error:?})", case.id, index + 1))?;
        let result = match step(current, &parsed, Timestamp::from_unix(0)) {
            StepResult::Illegal { reason, .. } => {
                return Err(format!(
                    "{}: ply {}: rejected ({reason})",
                    case.id,
                    index + 1
                ));
            }
            StepResult::Advanced { outcome, next } => (outcome, next),
        };
        let (outcome, next) = result;
        let status = verdict_status(&outcome.verdict);
        let ordinal = index + 1;
        if ordinal < case.expect_chain_len {
            if status != "ongoing" {
                return Err(format!(
                    "{}: ply {ordinal} unexpectedly terminal ({status}) before the intended end at {}",
                    case.id, case.expect_chain_len
                ));
            }
            state = next;
        } else if ordinal == case.expect_chain_len {
            match case.expect_termination {
                Some(expected) => {
                    if status != expected {
                        return Err(format!(
                            "{}: terminal ply {ordinal} has status \"{status}\", intent was \"{expected}\"",
                            case.id
                        ));
                    }
                    if next.is_some() {
                        return Err(format!(
                            "{}: ply {ordinal} was meant to terminate but the game continues",
                            case.id
                        ));
                    }
                    state = None;
                }
                None => {
                    state = next;
                }
            }
        }
        if ordinal == case.expect_chain_len && case.expect_termination.is_some() {
            // Everything after the terminal ply is void; it is never applied, but
            // the downstream harnesses still parse it — check it is well-formed.
            if case.plies.len() == case.expect_chain_len {
                return Err(format!(
                    "{}: add a void ply after the terminal one — its exclusion IS the truncation assertion",
                    case.id
                ));
            }
            for void in &case.plies[case.expect_chain_len..] {
                let void_content = content_of(&void.half_move);
                Move::parse(&void_content).map_err(|error| {
                    format!("{}: void ply {}: unparseable ({error:?})", case.id, void.id)
                })?;
            }
            return Ok(());
        }
    }
    if case.expect_termination.is_some() {
        return Err(format!(
            "{}: never reached the intended terminal ply",
            case.id
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Emission (styles mirror the existing corpus files)
// ---------------------------------------------------------------------------

fn json_escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Category D additions — tab indentation, single-line ply objects (as
/// `scenarios.json`), plus the ADR-0010 `expectedTermination` field.
fn emit_scenarios(cases: &[ScenarioCase]) -> String {
    let mut out = String::new();
    out.push_str("{\n\t\"category\": \"scenario\",\n\t\"note\": \"ADR-0010 additions — merge into scenarios.json and bump its version (engine-generated by examples/gen_scenarios.rs)\",\n\t\"vectors\": [\n");
    for (index, case) in cases.iter().enumerate() {
        let _ = write!(
            out,
            "\t\t{{\n\t\t\t\"id\": \"{}\",\n\t\t\t\"note\": \"{}\",\n\t\t\t\"position\": \"{}\",\n\t\t\t\"t0\": {},\n\t\t\t\"cutoff\": {},\n\t\t\t\"plies\": [\n",
            json_escape(case.id),
            json_escape(case.note),
            json_escape(case.position),
            case.t0,
            case.cutoff,
        );
        for (ply_index, ply) in case.plies.iter().enumerate() {
            let src = match &ply.half_move.src {
                Some(s) => format!("\"{s}\""),
                None => "null".to_owned(),
            };
            let actor = match &ply.half_move.actor {
                Some(a) => format!("\"{a}\""),
                None => "null".to_owned(),
            };
            let _ = write!(
                out,
                "\t\t\t\t{{ \"id\": \"{}\", \"seat\": \"{}\", \"step\": {}, \"move\": [{src}, \"{}\", {actor}], \"timedAt\": {} }}",
                json_escape(&ply.id),
                ply.seat,
                ply.step,
                json_escape(&ply.half_move.dst),
                ply.timed_at,
            );
            out.push_str(if ply_index + 1 < case.plies.len() {
                ",\n"
            } else {
                "\n"
            });
        }
        let chain: Vec<String> = case.plies[..case.expect_chain_len]
            .iter()
            .map(|ply| format!("\"{}\"", ply.id))
            .collect();
        let termination = match case.expect_termination {
            Some(status) => format!("{{ \"status\": \"{status}\" }}"),
            None => "null".to_owned(),
        };
        let _ = write!(
            out,
            "\t\t\t],\n\t\t\t\"expectedChain\": [{}],\n\t\t\t\"expectedTermination\": {termination}\n\t\t}}",
            chain.join(", ")
        );
        out.push_str(if index + 1 < cases.len() { ",\n" } else { "\n" });
    }
    out.push_str("\t]\n}\n");
    out
}

// ---------------------------------------------------------------------------

fn run() -> Result<(), String> {
    let out_dir = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("corpus-additions"), PathBuf::from);

    let scenarios = scenario_cases();
    for case in &scenarios {
        verify_scenario(case)?;
    }

    std::fs::create_dir_all(&out_dir)
        .map_err(|error| format!("creating {}: {error}", out_dir.display()))?;
    let scenarios_path = out_dir.join("scenarios-additions.json");
    std::fs::write(&scenarios_path, emit_scenarios(&scenarios))
        .map_err(|error| format!("writing {}: {error}", scenarios_path.display()))?;

    println!(
        "verified and wrote {} scenario(s) to {}",
        scenarios.len(),
        out_dir.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("gen_scenarios: {message}");
            ExitCode::FAILURE
        }
    }
}
