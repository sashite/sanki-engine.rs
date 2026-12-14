//! Clean public API for the Sanki rules engine.
//!
//! This module is the rules engine's façade: four ergonomic entry points that
//! compose the internal layers (`movement` -> `legality` -> `apply` ->
//! `canonicalize` -> `terminal`) without exposing their plumbing.
//!
//! - [`legal_moves`] — every legal move for the side to move;
//! - [`validate`] — is a given move legal here? (and why not, if illegal);
//! - [`apply`] — the canonical position resulting from a legal move;
//! - [`status`] — the position's intrinsic terminal status.
//!
//! These are pure functions over a [`Position`]; the per-session concerns
//! (clocks, the move history that repetition and the move-limit depend on) live
//! in [`crate::kernel`], and the session layer in the companion
//! `sashite-sanki-session` crate. In particular,
//! [`status`] reports only the **position-intrinsic** statuses — checkmate,
//! stalemate, `nomove`, dead position (insufficient material), or ongoing.
//! Repetition and the move-limit are history-dependent and therefore always
//! reported here as absent; a caller tracking history should use
//! [`crate::kernel`] for those.
//!
//! Since 0.4.0 the façade applies the **full rule system**, uchifuzume
//! included: [`validate`], [`apply`], and [`legal_moves`] reject/exclude a
//! mating Fu drop ([`IllegalReason::Uchifuzume`]), and [`status`] classifies
//! with the uchifuzume-aware legal set — exactly the legality the kernel (and
//! therefore the session kernel built on it) enforces. The composition happens here because the
//! rule stacks the terminal layer (the opponent's legal-move search) on top of
//! `legality`, a dependency the `legality` module itself cannot take.

use crate::apply::{apply as apply_effect, Effect};
use crate::canonicalize::canonicalize;
use crate::domain::actor::ActorName;
use crate::domain::half_move::Move;
use crate::domain::outcome::{IllegalReason, Verdict};
use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::legality::check::in_check;
use crate::legality::drops::drop_name;
use crate::legality::promotion::in_zone;
use crate::legality::resolve::resolve;
use crate::movement::generate::piece_destinations;
use crate::movement::kind::is_foot_soldier;
use crate::position::Position;
use crate::terminal::dead_position::is_dead_position;
use crate::terminal::legal_set::{has_full_legal_move, has_pseudo_legal_move};
use crate::terminal::move_limit::{clock_resets, BoardMove};
use crate::terminal::uchifuzume::is_uchifuzume_drop;
use crate::terminal::{classify, TerminalConditions};

/// Last rank index of the first player (rank 8); a foot soldier reaching it
/// promotes. (`const` context: the subtraction is evaluated at compile time.)
const LAST_RANK: u8 = Square::RANK_COUNT - 1;

/// Whether an effect resets the move-limit counter — the single rule the
/// kernel's step applies ([`crate::kernel::step`]): a capture, or a board move
/// of an unpromoted foot-soldier read on the source position, other than a
/// step along its rank that does not promote it; neither a drop nor castling
/// resets it.
#[inline]
fn resets_move_limit(position: &Position, effect: &Effect) -> bool {
    match effect {
        Effect::Board {
            from,
            to,
            placed,
            captured,
        } => clock_resets(
            position.variants(),
            position.piece_at(*from).map(|mover| BoardMove {
                mover,
                from: *from,
                to: *to,
                promoted: *placed != mover,
            }),
            captured.is_some(),
        ),
        Effect::Castle(_) | Effect::Drop { .. } => false,
    }
}

/// Resolves a move under the **full rule system**: the `legality` layer's
/// [`resolve`], plus the uchifuzume guard on a resolved drop. The single
/// composition point [`validate`], [`apply`], and [`legal_moves`] share — and
/// the same composition the kernel performs in its step.
fn resolve_full(position: &Position, mv: &Move) -> Result<Effect, IllegalReason> {
    let effect = resolve(position, mv)?;
    if let Effect::Drop { piece, to } = effect {
        if is_uchifuzume_drop(position, piece, to) {
            return Err(IllegalReason::Uchifuzume);
        }
    }
    Ok(effect)
}

/// Validates a move against `position`, under the full rule system
/// (uchifuzume included).
///
/// # Errors
/// Returns the [`IllegalReason`] that rejects the move; `Ok(())` if it is legal.
#[inline]
pub fn validate(position: &Position, mv: &Move) -> Result<(), IllegalReason> {
    resolve_full(position, mv).map(|_effect| ())
}

/// Applies a move to `position` and returns the canonical resulting position.
///
/// # Errors
/// Returns the [`IllegalReason`] if the move is illegal under the full rule
/// system (uchifuzume included). An internal failure of
/// the apply or canonicalize step denotes a broken invariant (unreachable on a
/// well-formed position) and is surfaced as [`IllegalReason::Malformed`],
/// consistent with [`crate::kernel`].
pub fn apply(position: &Position, mv: &Move) -> Result<Position, IllegalReason> {
    let effect: Effect = resolve_full(position, mv)?;
    let applied = apply_effect(position, effect).map_err(|_| IllegalReason::Malformed)?;
    canonicalize(&applied, &effect).map_err(|_| IllegalReason::Malformed)
}

/// A move applied to a position: the canonical resulting position and the
/// **irreversible** bit — whether the move resets the move-limit counter (a
/// capture, or a board move of an unpromoted foot soldier other than the
/// xiongqi Soldier's sideways step that neither captures nor promotes;
/// [`crate::terminal::move_limit::clock_resets`]) — as the kernel's step
/// computes them, exposed for a consumer that applies a move to a position
/// without a session behind it (Kernel ABI — Sanki §`apply`).
#[derive(Debug, Clone)]
pub struct Applied {
    /// The canonical resulting position.
    pub position: Position,
    /// Whether the move is irreversible for the move-limit counter.
    pub irreversible: bool,
}

/// Applies a move to `position` and returns the canonical resulting position
/// together with its irreversible bit — [`apply`] with the one extra fact the
/// session kernel reads from the same resolution.
///
/// # Errors
/// As [`apply`].
pub fn apply_ply(position: &Position, mv: &Move) -> Result<Applied, IllegalReason> {
    let effect: Effect = resolve_full(position, mv)?;
    let irreversible = resets_move_limit(position, &effect);
    let applied = apply_effect(position, effect).map_err(|_| IllegalReason::Malformed)?;
    let canonical = canonicalize(&applied, &effect).map_err(|_| IllegalReason::Malformed)?;
    Ok(Applied {
        position: canonical,
        irreversible,
    })
}

/// The position's intrinsic terminal [`Verdict`] — checkmate, stalemate,
/// `nomove`, dead position (insufficient material), or [`Verdict::Ongoing`].
///
/// Repetition, the move-limit, and the absolute move-cap are history-dependent and are not evaluated
/// here (reported as absent); use [`crate::kernel`] when history is available.
#[must_use]
pub fn status(position: &Position) -> Verdict {
    let side = position.active_side();
    let variants = position.variants();
    let piece_at = |square: Square| position.piece_at(square);

    let first_hand: Vec<Piece> = position
        .hand(Side::First)
        .map(|(piece, _count)| piece)
        .collect();
    let second_hand: Vec<Piece> = position
        .hand(Side::Second)
        .map(|(piece, _count)| piece)
        .collect();
    // `own_hand`/`opponent_hand`, never a union of the two: an inert tray
    // keeps the captured piece's original (opponent's) case (`crate::capture`
    // module doc), so unioning would let it satisfy `belongs_to` for the
    // side it was captured *from* — a phantom droppable reserve for whichever
    // side is to move. `has_full_legal_move` takes the opponent's hand
    // separately, for its uchifuzume sub-check alone (`terminal::legal_set`
    // module doc).
    let (own_hand, opponent_hand): (&[Piece], &[Piece]) = match side {
        Side::First => (&first_hand, &second_hand),
        Side::Second => (&second_hand, &first_hand),
    };

    classify(TerminalConditions {
        side_to_move: side,
        in_check: in_check(side, variants, piece_at),
        has_pseudo_legal_move: has_pseudo_legal_move(side, variants, piece_at, own_hand),
        has_legal_move: has_full_legal_move(side, variants, piece_at, own_hand, opponent_hand),
        insufficient: is_dead_position(variants, piece_at, &first_hand, &second_hand),
        threefold_repetition: false,
        move_limit_reached: false,
        move_cap_reached: false,
    })
}

/// Every legal move available to the side to move in `position`, under the
/// full rule system (uchifuzume included).
///
/// Candidate moves are enumerated — pseudo-legal destinations of each own piece,
/// the king's castling targets, a foot soldier's neighbours (covering en
/// passant, whose landing square is always adjacent), and every drop of a
/// piece held in the mover's own case — an ōgi player's pieces, the Prisoner
/// among them, and the Cannon a xiongqi player has taken back
/// — then filtered through [`validate`], so the result contains only fully legal
/// moves; in particular a mating Fu drop (uchifuzume) is excluded. Promotions
/// are expanded: per target in chess (the actor names the piece); in xiongqi,
/// whose promotion is an option, a Soldier move ending on the last rank is
/// listed five times — without an actor (the Soldier stays a Soldier) and
/// once per target; in ōgi, a qualifying move is listed twice — without an
/// actor (the mover does not promote) and with the promoted form's name — and
/// once where the promotion is forced.
#[must_use]
pub fn legal_moves(position: &Position) -> Vec<Move> {
    let side = position.active_side();
    let variants = position.variants();
    let mut moves = Vec::new();

    for from in Square::all() {
        let Some(piece) = position.piece_at(from) else {
            continue;
        };
        if !piece.belongs_to(side) {
            continue;
        }
        for to in candidate_destinations(position, from, piece) {
            // The contents this displacement can take: without an actor, and
            // with each actor its promotion rule could name. `resolve` is the
            // judge — it refuses the actor a move cannot carry, and the bare
            // content where the promotion is forced.
            let named = promotion_actors(variants, piece, from, to).map(Some);
            for actor in core::iter::once(None).chain(named) {
                let mv = Move::Board { from, to, actor };
                if resolve_full(position, &mv).is_ok() {
                    moves.push(mv);
                }
            }
        }
    }

    // Drops: the tokens the mover holds in its own case that a table lists
    // in the hand — an ōgi player's pieces, the Prisoner among them against
    // xiongqi, and the Cannon a xiongqi player has taken back. A drop is
    // named by its piece, not by the held token: two droppable tokens of one
    // name (`F` and `F'`, between two ōgi players) are one drop, listed once.
    let mut named: Vec<ActorName> = Vec::new();
    for (piece, count) in position.hand(side) {
        if count == 0 || !piece.belongs_to(side) {
            continue;
        }
        let Some(actor) = drop_name(piece, variants) else {
            continue;
        };
        if named.contains(&actor) {
            continue;
        }
        named.push(actor.clone());
        for to in Square::all() {
            if position.piece_at(to).is_some() {
                continue;
            }
            let mv = Move::Drop {
                piece: actor.clone(),
                to,
            };
            if resolve_full(position, &mv).is_ok() {
                moves.push(mv);
            }
        }
    }

    moves
}

/// Candidate destination squares for the piece on `from`: its pseudo-legal
/// targets, plus the king's castling targets and a foot soldier's neighbours.
/// Deduplicated; [`validate`] is the final legality oracle.
fn candidate_destinations(position: &Position, from: Square, piece: Piece) -> Vec<Square> {
    let mut tos: Vec<Square> = Vec::new();

    for square in piece_destinations(piece, position.variants(), from, |square: Square| {
        position.piece_at(square).map(Piece::side)
    }) {
        push_unique(square, &mut tos);
    }

    // Castling candidates (the variants that castle): the royal's c/g targets
    // on its rank. `validate` filters out everything that is not a legal
    // castling.
    let variants = position.variants();
    if piece.is_royal() && variants.variant_of_piece(piece).castles() {
        for file in [2u8, 6u8] {
            if let Some(square) = Square::new(file, from.rank()) {
                push_unique(square, &mut tos);
            }
        }
    }

    // A foot soldier's neighbours: en passant lands on one of them.
    if is_foot_soldier(piece, variants) {
        for df in -1i8..=1 {
            for dr in -1i8..=1 {
                if df == 0 && dr == 0 {
                    continue;
                }
                if let Some(square) = from.offset(df, dr) {
                    push_unique(square, &mut tos);
                }
            }
        }
    }

    tos
}

/// Pushes `square` onto `tos` if not already present (small-set deduplication,
/// avoiding indexing arithmetic on a fixed array).
#[inline]
fn push_unique(square: Square, tos: &mut Vec<Square>) {
    if !tos.contains(&square) {
        tos.push(square);
    }
}

/// The actor names a board move `from -> to` of `piece` could carry, by the
/// promotion rule of the variant of its style — whether the move is legal with
/// one of them is `resolve`'s to say:
///
/// - chess, xiongqi: a foot soldier whose move ends on its last rank names
///   one of its targets — the xiongqi Soldier's sideways step along that rank
///   included;
/// - ōgi: an unpromoted piece — any but the King — moving from or into its
///   zone names its promoted form.
///
/// Most moves carry none: the squares are tested first, and nothing is
/// allocated for them.
fn promotion_actors(
    variants: VariantAssignment,
    piece: Piece,
    from: Square,
    to: Square,
) -> impl Iterator<Item = ActorName> {
    let variant = variants.variant_of_piece(piece);
    let side = piece.side();
    let targets: &'static [char] = match variant {
        Variant::Chess | Variant::Xiongqi => {
            let promotes = on_last_rank(side, to) && is_foot_soldier(piece, variants);
            match (promotes, variant) {
                (true, Variant::Chess) => &['Q', 'R', 'B', 'N'],
                (true, Variant::Xiongqi) => &['R', 'H', 'B', 'E'],
                _ => &[],
            }
        }
        // The promoted form is the piece's own letter, under `+`.
        Variant::Ogi => &[],
    };
    let promoted_form = (variant == Variant::Ogi
        && !piece.is_enhanced()
        && (in_zone(side, from) || in_zone(side, to)))
    .then(|| ActorName::for_promoted(variant, piece.kind_letter()))
    .flatten();
    targets
        .iter()
        .filter_map(move |&letter| ActorName::for_letter(variant, letter))
        .chain(promoted_form)
}

/// Whether `to` is on `side`'s promotion (last) rank.
#[inline]
const fn on_last_rank(side: Side, to: Square) -> bool {
    match side {
        Side::First => to.rank() == LAST_RANK,
        Side::Second => to.rank() == 0,
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::{apply, legal_moves, status, validate};
    use crate::domain::half_move::Move;
    use crate::domain::outcome::{IllegalReason, Verdict};
    use crate::domain::side::Side;
    use crate::domain::status::Status;
    use crate::position::Position;

    const CHESS_START: &str =
        "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/w";

    fn pos(feen: &str) -> Position {
        Position::parse(feen).expect("valid FEEN")
    }

    fn mv(content: &str) -> Move {
        Move::parse(content).expect("valid move")
    }

    #[test]
    fn legal_moves_initial_chess_position() {
        // FIDE reference: 20 legal moves from the starting position.
        assert_eq!(legal_moves(&pos(CHESS_START)).len(), 20);
    }

    #[test]
    fn validate_legal_and_illegal_move() {
        let position = pos("4k^3/8/8/8/8/8/8/R3K^3 / W/w");
        assert_eq!(validate(&position, &mv("[\"a1\",\"a4\",null]")), Ok(()));
        // No piece on h4: illegal.
        assert_eq!(
            validate(&position, &mv("[\"h4\",\"h5\",null]")),
            Err(IllegalReason::NoMoverPieceAtSource)
        );
    }

    #[test]
    fn apply_ply_carries_the_irreversible_bit_of_the_kernel_step() {
        use super::apply_ply;
        use crate::domain::time::{Duration, Timestamp};
        use crate::domain::time_control::{Period, TimeControl};
        use crate::kernel::state::SessionState;
        use crate::kernel::step::{step, StepResult};

        // The bit `apply_ply` reports equals what the kernel's step records in
        // its half-move clock (reset to zero by an irreversible ply, else
        // incremented) — the same `resets_move_limit` behind both.
        let control = TimeControl::new(
            Period::new(Duration::from_secs(3_600), None, None).expect("valid period"),
            Vec::new(),
        );
        let cases = [
            // A rook move: reversible.
            (
                "4k^3/8/8/8/8/8/8/R3K^3 / W/w",
                "[\"a1\",\"a4\",null]",
                false,
            ),
            // A pawn's double step: a foot-soldier move, irreversible.
            (CHESS_START, "[\"e2\",\"e4\",null]", true),
            // A rook capture: irreversible.
            (
                "4k^3/8/8/8/r7/8/8/R3K^3 / W/w",
                "[\"a1\",\"a4\",null]",
                true,
            ),
            // Chess castling: reversible (the king is not pawn-class).
            (
                "4k^3/8/8/8/8/8/8/4K^2+R / W/w",
                "[\"e1\",\"g1\",null]",
                false,
            ),
            // An ōgi drop: reversible (not a board move).
            (
                "4k^3/8/8/8/8/8/8/4K^3 F/ J/j",
                "[null,\"e4\",\"fu\"]",
                false,
            ),
            // A xiongqi Soldier's forward move: a foot-soldier move.
            (
                "8/8/7k^/3+S4/8/8/8/4K^3 / C/c",
                "[\"d5\",\"d6\",null]",
                true,
            ),
            // Its sideways step that neither captures nor promotes can be
            // stepped back: reversible — past the river…
            (
                "8/8/7k^/3+S4/8/8/8/4K^3 / C/c",
                "[\"d5\",\"c5\",null]",
                false,
            ),
            // …and along the last rank, the promotion declined.
            (
                "3+S4/8/7k^/8/8/8/8/4K^3 / C/c",
                "[\"d8\",\"c8\",null]",
                false,
            ),
            // A sideways capture: irreversible.
            (
                "8/8/7k^/2h+S4/8/8/8/4K^3 / C/c",
                "[\"d5\",\"c5\",null]",
                true,
            ),
            // A promotion taken along the last rank: irreversible.
            (
                "3+S4/8/7k^/8/8/8/8/4K^3 / C/c",
                "[\"d8\",\"c8\",\"bear\"]",
                true,
            ),
            // The forward move onto the last rank, declined or not.
            (
                "8/3+S4/7k^/8/8/8/8/4K^3 / C/c",
                "[\"d7\",\"d8\",null]",
                true,
            ),
            (
                "8/3+S4/7k^/8/8/8/8/4K^3 / C/c",
                "[\"d7\",\"d8\",\"horse\"]",
                true,
            ),
            // The Soldier's en passant capture of a chess Pawn, a sideways
            // step onto an empty square: a capture.
            (
                "7k^/8/6+S1/5-p2/8/8/8/K^7 / C/w",
                "[\"g6\",\"f6\",null]",
                true,
            ),
            // An ōgi Silver is written `S` too, and is no foot-soldier.
            (
                "7k^/8/8/3S4/8/8/8/4K^3 / J/c",
                "[\"d5\",\"d6\",null]",
                false,
            ),
            // A Prisoner is written `F` like the Fu, under the derivation
            // marker: a piece of the xiongqi style, and no foot-soldier. Its
            // board move resets nothing — the Fu's, beside it, does —…
            (
                "7k^/8/8/3F'4/8/8/8/4K^3 / J/c",
                "[\"d5\",\"d6\",null]",
                false,
            ),
            ("7k^/8/8/3F4/8/8/8/4K^3 / J/c", "[\"d5\",\"d6\",null]", true),
            // … unless it captures.
            (
                "7k^/8/3s4/3F'4/8/8/8/4K^3 / J/c",
                "[\"d5\",\"d6\",null]",
                true,
            ),
            // No drop is irreversible, whichever player makes it: the ōgi
            // player's Prisoner, the xiongqi player's Cannon.
            (
                "7k^/8/8/8/8/8/8/4K^3 F'/ J/c",
                "[null,\"d4\",\"prisoner\"]",
                false,
            ),
            (
                "7k^/8/8/8/8/8/8/4K^3 /c c/J",
                "[null,\"d4\",\"cannon\"]",
                false,
            ),
        ];
        for (feen, content, expected) in cases {
            let position = pos(feen);
            let applied = apply_ply(&position, &mv(content)).expect("legal move");
            assert_eq!(applied.irreversible, expected, "{feen} {content}");
            assert_eq!(
                applied.position.to_feen(),
                apply(&position, &mv(content))
                    .expect("legal move")
                    .to_feen()
            );
            let state = SessionState::start(position, control.clone(), Timestamp::from_unix(0));
            match step(state, &mv(content), Timestamp::from_unix(1)) {
                StepResult::Advanced {
                    next: Some(next), ..
                } => assert_eq!(next.halfmove_clock() == 0, expected, "{feen} {content}"),
                other => panic!("the ply should advance an ongoing session: {other:?}"),
            }
        }
    }

    #[test]
    fn apply_produces_the_canonical_position() {
        let position = pos("4k^3/8/8/8/8/8/8/R3K^3 / W/w");
        let next = apply(&position, &mv("[\"a1\",\"a4\",null]")).expect("legal move");
        assert_eq!(next.to_feen(), "4k^3/8/8/8/R7/8/8/4K^3 / w/W");
    }

    #[test]
    fn apply_rejects_an_illegal_move() {
        let position = pos("4k^3/8/8/8/8/8/8/4K^3 / W/w");
        assert_eq!(
            apply(&position, &mv("[\"a1\",\"a4\",null]")).unwrap_err(),
            IllegalReason::NoMoverPieceAtSource
        );
    }

    #[test]
    fn status_game_ongoing() {
        assert_eq!(status(&pos(CHESS_START)), Verdict::Ongoing);
    }

    #[test]
    fn status_checkmate() {
        // Back-rank mate: black King walled in on h8, white Rook on a8 along the rank.
        let mated = pos("R6-k^/6pp/8/8/8/8/8/4K^3 / w/W");
        assert_eq!(
            status(&mated),
            Verdict::decisive(Status::Checkmate, Side::Second)
        );
    }

    #[test]
    fn status_checkmate_with_inert_cross_variant_tray() {
        // Regression: chess (first) against ōgi (second). White's hand carries
        // an inert tray of captured ōgi pieces (`crate::capture` module doc: a
        // chess capturer keeps the opponent's case, so the tray is cased as
        // Second even though it sits in First's hand). The second player, to
        // move, has zero legal moves and stands in check on the back rank —
        // checkmate — but `status` once answered `Ongoing`, because unioning
        // both hands let White's inert (Second-cased) tray count as Second's
        // own droppable reserve: a Fu or a Knight to interpose on rank 8.
        let mated = pos("R6-k^/6ff/8/8/8/8/8/4K^3 2fn/ j/W");
        assert!(legal_moves(&mated).is_empty());
        assert_eq!(
            status(&mated),
            Verdict::decisive(Status::Checkmate, Side::Second)
        );
        // Held by the ōgi player himself, the same pieces are an escape.
        let alive = pos("R6-k^/6ff/8/8/8/8/8/4K^3 /2fn j/W");
        assert_eq!(status(&alive), Verdict::Ongoing);
    }

    // The three regressions below close a reliability-review gap: every test
    // above for this bug class fixed one specific direction (chess capturing
    // against a mated ōgi side). Each of these is independently confirmed to
    // reproduce `Ongoing` on the unpatched (pre-0.8.0) union-of-both-hands
    // code, run against the published `sashite-sanki-engine` 0.7.0 before
    // being added here — these are not merely plausible, they are proven
    // regressions for the exact positions below.

    #[test]
    fn status_checkmate_with_inert_tray_reversed_direction() {
        // The mirror of `status_checkmate_with_inert_cross_variant_tray`: here
        // it is ōgi (first) mated and chess (second) holding the inert tray —
        // the original report only ever exercised chess-mates-ōgi.
        let mated = pos("rr6/8/8/8/8/8/8/K^7 /F J/w");
        assert!(legal_moves(&mated).is_empty());
        assert_eq!(
            status(&mated),
            Verdict::decisive(Status::Checkmate, Side::First)
        );
    }

    #[test]
    fn status_checkmate_with_inert_tray_xiongqi_capturer() {
        // Same pattern, xiongqi as the capturing (inert-tray) side rather than
        // chess — the "chess or xiongqi capturer: identity" rule in
        // `crate::capture` names both, but only chess had a regression test.
        let mated = pos("rr6/8/8/8/8/8/8/-K^7 /F J/c");
        assert!(legal_moves(&mated).is_empty());
        assert_eq!(
            status(&mated),
            Verdict::decisive(Status::Checkmate, Side::First)
        );
    }

    #[test]
    fn status_stalemate_with_inert_cross_variant_tray() {
        // `has_move`'s union-of-both-hands bug fed both `has_full_legal_move`
        // (checkmate/stalemate escape search) and `has_pseudo_legal_move`
        // alike — every existing regression here is a checkmate; this is the
        // stalemate-flavoured analog (no check, still zero legal moves).
        let stalemated = pos("8/8/8/8/8/8/1rr5/K^7 /F J/w");
        assert!(legal_moves(&stalemated).is_empty());
        assert_eq!(status(&stalemated), Verdict::drawn(Status::Stalemate));
    }

    #[test]
    fn crafted_castling_right_with_king_off_home_is_stripped() {
        use crate::domain::square::Square;

        // Crafted input: a `+R` on a1 while the King already stands off e1.
        // The first ply's canonicalization strips the right permanently
        // (defense in depth — never merely "transiently blocked").
        let position = pos("4k^3/8/8/8/8/8/4K^3/+R7 / W/w");
        let next = apply(&position, &mv("[\"e2\",\"d2\",null]")).expect("legal");
        let rook = next
            .piece_at(Square::parse("a1").expect("sq"))
            .expect("rook");
        assert!(
            rook.is_normal(),
            "the castling right must be lost: {}",
            next.to_feen()
        );
    }

    #[test]
    fn xiongqi_en_passant_captures_end_to_end() {
        use crate::domain::square::Square;

        // First's Soldier g6 takes Second's just-double-stepped chess Pawn
        // `-p` (f5) by the sideways step onto the skipped square f6. The
        // victim must leave the board and land in First's (inert) tray.
        let position = pos("7k^/8/6+S1/5-p2/8/8/8/K^7 / C/w");
        let next = apply(&position, &mv("[\"g6\",\"f6\",null]")).expect("legal");
        assert_eq!(next.to_feen(), "7k^/8/5+S2/8/8/8/8/K^7 p/ w/C");
        assert!(
            next.piece_at(Square::parse("f5").expect("sq")).is_none(),
            "the en-passant victim must be removed: {}",
            next.to_feen()
        );
        assert_eq!(
            next.hand(Side::First).count(),
            1,
            "the inert xiongqi tray holds the victim: {}",
            next.to_feen()
        );
        // Without the marker the same step is a quiet move: the Pawn stays.
        let quiet = pos("7k^/8/6+S1/5p2/8/8/8/K^7 / C/w");
        let next = apply(&quiet, &mv("[\"g6\",\"f6\",null]")).expect("legal");
        assert_eq!(next.to_feen(), "7k^/8/5+S2/5p2/8/8/8/K^7 / w/C");
    }

    #[test]
    fn a_chess_double_step_beside_a_soldier_opens_the_window() {
        // The whole one-way en passant, through `apply`: the Pawn e2-e4 is
        // marked because the Soldier on d3 may take it, the Soldier takes it
        // by stepping onto e3, and the Pawn sits inert in the xiongqi tray.
        let position = pos("4k^3/8/8/8/8/3+s4/4+P3/K^7 / W/c");
        let stepped = apply(&position, &mv("[\"e2\",\"e4\",null]")).expect("legal");
        assert_eq!(stepped.to_feen(), "4k^3/8/8/8/4-P3/3+s4/8/K^7 / c/W");
        let taken = apply(&stepped, &mv("[\"d3\",\"e3\",null]")).expect("legal");
        assert_eq!(taken.to_feen(), "4k^3/8/8/8/8/4+s3/8/K^7 /P W/c");
        // A Soldier that is not on the skipped square's rank opens nothing.
        let position = pos("4k^3/8/8/8/3+s4/8/4+P3/K^7 / W/c");
        let stepped = apply(&position, &mv("[\"e2\",\"e4\",null]")).expect("legal");
        assert_eq!(stepped.to_feen(), "4k^3/8/8/8/3+sP3/8/8/K^7 / c/W");
    }

    #[test]
    fn chess_in_the_second_seat_has_its_three_markers_recomposed() {
        // The double-step marker, the en passant window and the castling
        // rights are chess's, whichever seat chess holds: a pairing whose
        // second player alone plays chess is concerned by the three
        // recompositions (`canonicalize::*::concerns`).
        // A3 — the Pawn that leaves its home rank loses its `+` (no ōgi
        // piece takes en passant: no window).
        let position = pos("4k^3/4+p3/8/8/8/8/8/4K^3 / w/J");
        let stepped = apply(&position, &mv("[\"e7\",\"e5\",null]")).expect("legal");
        assert_eq!(stepped.to_feen(), "4k^3/8/8/4p3/8/8/8/4K^3 / J/w");
        // A4 — the window opens for the Soldier that stands beside the
        // skipped square, past its river, and closes on the next ply.
        let position = pos("4k^3/4+p3/3+S4/8/8/8/8/3K^4 / w/C");
        let stepped = apply(&position, &mv("[\"e7\",\"e5\",null]")).expect("legal");
        assert_eq!(stepped.to_feen(), "4k^3/8/3+S4/4-p3/8/8/8/3K^4 / C/w");
        let declined = apply(&stepped, &mv("[\"d1\",\"c1\",null]")).expect("legal");
        assert_eq!(declined.to_feen(), "4k^3/8/3+S4/4p3/8/8/8/2K^5 / w/C");
        // A5 — the Bishop that leaves f8 frees the King's transit: the right
        // the Rook retained (`-r`) is performable again (`+r`).
        let position = pos("4k^b1-r/8/8/8/8/8/8/4K^3 / w/J");
        let freed = apply(&position, &mv("[\"f8\",\"e7\",null]")).expect("legal");
        assert_eq!(freed.to_feen(), "4k^2+r/4b3/8/8/8/8/8/4K^3 / J/w");
    }

    // Ōgi uchifuzume fixture (the kernel's): black King walled in on h8, white
    // Gold g6 and Knight f6, a white Fu in hand. Dropping the Fu on h7 would
    // deliver checkmate — illegal (uchifuzume); on h6 it is a quiet, legal drop.
    const UCHIFUZUME: &str = "7k^/8/5NG1/8/8/8/8/4K^3 F/ J/j";

    #[test]
    fn validate_rejects_a_mating_fu_drop() {
        let position = pos(UCHIFUZUME);
        assert_eq!(
            validate(&position, &mv("[null,\"h7\",\"fu\"]")),
            Err(IllegalReason::Uchifuzume)
        );
        // A non-mating drop of the same Fu is legal.
        assert_eq!(validate(&position, &mv("[null,\"h6\",\"fu\"]")), Ok(()));
    }

    #[test]
    fn apply_rejects_a_mating_fu_drop() {
        let position = pos(UCHIFUZUME);
        assert_eq!(
            apply(&position, &mv("[null,\"h7\",\"fu\"]")).unwrap_err(),
            IllegalReason::Uchifuzume
        );
    }

    #[test]
    fn legal_moves_exclude_the_mating_fu_drop() {
        use crate::domain::half_move::Move as HalfMove;

        let position = pos(UCHIFUZUME);
        let moves = legal_moves(&position);
        let drops_to = |target: &str| {
            moves.iter().any(|m| {
                matches!(m, HalfMove::Drop { to, .. }
                    if *to == crate::domain::square::Square::parse(target).expect("square"))
            })
        };
        // The uchifuzume square is excluded; a harmless drop square is present.
        assert!(!drops_to("h7"));
        assert!(drops_to("h6"));
        // Every enumerated move validates under the full rule system.
        for m in &moves {
            assert_eq!(validate(&position, m), Ok(()));
        }
    }

    // Cross-variant / side-flipped uchifuzume regressions (reliability
    // review): every uchifuzume fixture above is pure ōgi-vs-ōgi with a
    // First-side dropper. These confirm the same rule holds when the MATED
    // side plays chess or xiongqi, and when Second is the dropper.

    const UCHIFUZUME_VS_CHESS: &str = "7k^/8/5NG1/8/8/8/8/4K^3 F/ J/w";
    const UCHIFUZUME_VS_XIONGQI: &str = "7k^/8/5NG1/8/8/8/8/4K^3 F/ J/c";
    // Mirror of `UCHIFUZUME`: Second (ōgi) drops, mating First's chess King
    // cornered on a1 (Gold b3 covers b2 and defends the drop square a2,
    // Knight c3 covers b1 -- the mirror of g6/f6 covering g7/h7 and g8).
    const UCHIFUZUME_SECOND_DROPPER: &str = "4k^3/8/8/8/8/1gn5/8/K^7 /f j/W";

    #[test]
    fn validate_rejects_a_mating_fu_drop_against_a_chess_king() {
        let position = pos(UCHIFUZUME_VS_CHESS);
        assert_eq!(
            validate(&position, &mv("[null,\"h7\",\"fu\"]")),
            Err(IllegalReason::Uchifuzume)
        );
        // A non-mating drop of the same Fu is legal.
        assert_eq!(validate(&position, &mv("[null,\"h6\",\"fu\"]")), Ok(()));
    }

    #[test]
    fn validate_rejects_a_mating_fu_drop_against_a_xiongqi_king() {
        let position = pos(UCHIFUZUME_VS_XIONGQI);
        assert_eq!(
            validate(&position, &mv("[null,\"h7\",\"fu\"]")),
            Err(IllegalReason::Uchifuzume)
        );
        // A non-mating drop of the same Fu is legal.
        assert_eq!(validate(&position, &mv("[null,\"h6\",\"fu\"]")), Ok(()));
    }

    #[test]
    fn validate_and_apply_reject_a_mating_fu_drop_by_a_second_side_dropper() {
        let position = pos(UCHIFUZUME_SECOND_DROPPER);
        assert_eq!(
            validate(&position, &mv("[null,\"a2\",\"fu\"]")),
            Err(IllegalReason::Uchifuzume)
        );
        assert_eq!(
            apply(&position, &mv("[null,\"a2\",\"fu\"]")).unwrap_err(),
            IllegalReason::Uchifuzume
        );
        // A non-mating drop of the same Fu elsewhere is legal.
        assert_eq!(validate(&position, &mv("[null,\"d4\",\"fu\"]")), Ok(()));
    }

    #[test]
    fn legal_moves_exclude_the_mating_fu_drop_by_a_second_side_dropper() {
        use crate::domain::half_move::Move as HalfMove;

        let position = pos(UCHIFUZUME_SECOND_DROPPER);
        let moves = legal_moves(&position);
        let drops_to = |target: &str| {
            moves.iter().any(|m| {
                matches!(m, HalfMove::Drop { to, .. }
                    if *to == crate::domain::square::Square::parse(target).expect("square"))
            })
        };
        // The uchifuzume square is excluded; a harmless drop square is present.
        assert!(!drops_to("a2"));
        assert!(drops_to("d4"));
        // Every enumerated move validates under the full rule system.
        for m in &moves {
            assert_eq!(validate(&position, m), Ok(()));
        }
    }

    #[test]
    fn legal_moves_list_an_ogi_promotion_beside_the_move_it_is_chosen_on() {
        let listed = |feen: &str, content: &str| legal_moves(&pos(feen)).contains(&mv(content));
        // Entering the zone: the Silver may promote, or not — two moves.
        let entering = "4k^3/8/8/3S4/8/8/8/4K^3 / J/j";
        assert!(listed(entering, r#"["d5","d6",null]"#));
        assert!(listed(entering, r#"["d5","d6","promotedsilver"]"#));
        // Leaving it too; a step outside it, never.
        let leaving = "4k^3/8/3S4/8/8/8/8/4K^3 / J/j";
        assert!(listed(leaving, r#"["d6","c5",null]"#));
        assert!(listed(leaving, r#"["d6","c5","promotedsilver"]"#));
        let outside = "4k^3/8/8/8/3S4/8/8/4K^3 / J/j";
        assert!(listed(outside, r#"["d4","d5",null]"#));
        assert!(!listed(outside, r#"["d4","d5","promotedsilver"]"#));
        // Forced: the Fu reaching the last rank is listed promoted, and only so.
        let forced = "4k^3/5F2/8/8/8/8/8/4K^3 / J/j";
        assert!(listed(forced, r#"["f7","f8","tokin"]"#));
        assert!(!listed(forced, r#"["f7","f8",null]"#));
        // A promoted piece and the King are listed once, without actor.
        let promoted = "4k^3/8/3+S4/8/8/8/8/4K^3 / J/j";
        let moves = legal_moves(&pos(promoted));
        assert!(moves
            .iter()
            .all(|m| matches!(m, crate::domain::half_move::Move::Board { actor: None, .. })));
        // Every listed move validates, and no move is listed twice.
        for feen in [entering, leaving, outside, forced, promoted] {
            let position = pos(feen);
            let moves = legal_moves(&position);
            for (i, m) in moves.iter().enumerate() {
                assert_eq!(validate(&position, m), Ok(()), "{feen} {m:?}");
                assert!(!moves[..i].contains(m), "{feen} lists {m:?} twice");
            }
        }
    }

    #[test]
    fn ogi_does_not_castle() {
        // The ōgi King has no castling — e1->g1 is no move of his,
        // beside a Rook in the corner or a Dragon (`+R` is ōgi's promoted
        // Rook, not a castling right).
        for feen in [
            "4k^3/8/8/8/8/8/8/4K^2R / J/j",
            "4k^3/8/8/8/8/8/8/4K^2+R / J/j",
        ] {
            let position = pos(feen);
            let castle = mv("[\"e1\",\"g1\",null]");
            assert!(!legal_moves(&position).contains(&castle), "{feen}");
            assert!(validate(&position, &castle).is_err(), "{feen}");
            // Both positions are canonical as written: the marker is the
            // piece, no right to strip.
            assert_eq!(position.to_feen(), feen);
        }
    }

    #[test]
    fn xiongqi_never_castles() {
        // The King steps one square at a time, whatever stands in the corner.
        let position = pos("1k^6/8/8/8/8/8/8/R3K^2R / C/c");
        let moves = legal_moves(&position);
        for to in ["g1", "c1"] {
            let castle = mv(&format!("[\"e1\",\"{to}\",null]"));
            assert!(!moves.contains(&castle), "{to}");
            assert_eq!(
                validate(&position, &castle),
                Err(IllegalReason::IllegalDestination),
                "{to}"
            );
        }
        // Its five steps from e1 are all it has.
        let king_moves = moves
            .iter()
            .filter(|m| matches!(m, Move::Board { from, .. } if from.to_string() == "e1"))
            .count();
        assert_eq!(king_moves, 5);
    }

    #[test]
    fn xiongqi_king_captures_one_step_away_and_nothing_at_range() {
        // An enemy Horse two files away is out of reach — the capture at
        // Chariot range of the earlier General is gone; beside the King it is
        // taken, and sits inert in the tray.
        let position = pos("k^7/8/8/8/8/8/8/4K^1h1 / C/c");
        assert_eq!(
            validate(&position, &mv("[\"e1\",\"g1\",null]")),
            Err(IllegalReason::IllegalDestination)
        );
        let position = pos("k^7/8/8/8/8/8/8/4K^h2 / C/c");
        let next = apply(&position, &mv("[\"e1\",\"f1\",null]")).expect("legal capture");
        assert_eq!(next.to_feen(), "k^7/8/8/8/8/8/8/5K^2 h/ c/C");
    }

    #[test]
    fn a_soldier_move_ending_on_the_last_rank_is_five_moves() {
        // The four promotions and the plain move, in that many contents —
        // for the forward move that reaches the rank…
        let position = pos("k^7/4+S3/8/8/8/8/8/1K^6 / C/c");
        let moves = legal_moves(&position);
        let to_e8: Vec<String> = moves
            .iter()
            .filter(|m| matches!(m, Move::Board { to, .. } if to.to_string() == "e8"))
            .map(|m| format!("{m:?}"))
            .collect();
        assert_eq!(to_e8.len(), 5, "{to_e8:?}");
        // (The Chariot born on e8 checks the King down the rank.)
        for (content, rank) in [
            ("[\"e7\",\"e8\",null]", "k^3+S3"),
            ("[\"e7\",\"e8\",\"chariot\"]", "-k^3R3"),
            ("[\"e7\",\"e8\",\"horse\"]", "k^3H3"),
            ("[\"e7\",\"e8\",\"bear\"]", "k^3B3"),
            ("[\"e7\",\"e8\",\"empress\"]", "k^3E3"),
        ] {
            assert!(moves.contains(&mv(content)), "{content}");
            let next = apply(&position, &mv(content)).expect("legal");
            assert_eq!(
                next.to_feen(),
                format!("{rank}/8/8/8/8/8/8/1K^6 / c/C"),
                "{content}"
            );
        }
        // …never to a Cannon, a King or a Soldier.
        for name in ["cannon", "king", "soldier"] {
            assert_eq!(
                validate(&position, &mv(&format!("[\"e7\",\"e8\",\"{name}\"]"))),
                Err(IllegalReason::IllegalPromotion),
                "{name}"
            );
        }
        // …and for each sideways step of a Soldier that stands unpromoted on
        // the rank: 2 steps × 5 contents.
        let position = pos("k^3+S3/8/8/8/8/8/8/1K^6 / C/c");
        let soldier_moves = legal_moves(&position)
            .into_iter()
            .filter(|m| matches!(m, Move::Board { from, .. } if from.to_string() == "e8"))
            .count();
        assert_eq!(soldier_moves, 10);
        let next = apply(&position, &mv("[\"e8\",\"f8\",\"empress\"]")).expect("legal");
        assert_eq!(next.to_feen(), "k^4E2/8/8/8/8/8/8/1K^6 / c/C");
        // A move that does not end on the last rank names nothing: the
        // Soldier's sideways step on rank 7, a King's step.
        let position = pos("k^7/4+S3/8/8/8/8/8/1K^6 / C/c");
        for content in ["[\"e7\",\"d7\",\"empress\"]", "[\"b1\",\"b2\",\"empress\"]"] {
            assert_eq!(
                validate(&position, &mv(content)),
                Err(IllegalReason::IllegalPromotion),
                "{content}"
            );
        }
    }

    #[test]
    fn the_face_checks_a_chess_king_and_holds_a_piece_on_the_line() {
        // Xiongqi (first) against chess: the King on e1 faces the e-file.
        // The chess King may not step onto it.
        let position = pos("3k^4/8/8/8/8/8/8/4K^3 / w/C");
        assert_eq!(
            validate(&position, &mv("[\"d8\",\"e8\",null]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        assert_eq!(validate(&position, &mv("[\"d8\",\"c8\",null]")), Ok(()));
        // A chess piece alone between the two royals is held on their line:
        // a Knight there has no move at all, a Pawn advances along the file.
        let position = pos("4k^3/8/8/4n3/8/8/8/4K^3 / w/C");
        assert_eq!(
            validate(&position, &mv("[\"e5\",\"c4\",null]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        let position = pos("4k^3/8/8/4p3/8/8/8/4K^3 / w/C");
        assert_eq!(validate(&position, &mv("[\"e5\",\"e4\",null]")), Ok(()));
        // A xiongqi piece there is free: the face is one-sided.
        let position = pos("4k^3/8/8/4C3/8/8/8/4K^3 / C/w");
        assert_eq!(validate(&position, &mv("[\"e5\",\"a5\",null]")), Ok(()));
        // The xiongqi King may itself step onto an open line: the chess King
        // is then in check, `-k^`, and the xiongqi King bears the `+` of the
        // check it gives.
        let position = pos("4k^3/8/8/8/8/8/8/3K^4 / C/w");
        let next = apply(&position, &mv("[\"d1\",\"e1\",null]")).expect("legal");
        assert_eq!(next.to_feen(), "4-k^3/8/8/8/8/8/8/4+K^3 / w/C");
        // A xiongqi piece that leaves the line gives check by discovery: the
        // check is the King's face, and the King bears its `+` — whichever
        // piece moved.
        let position = pos("4k^3/8/8/8/4H3/8/8/4K^3 / C/w");
        let next = apply(&position, &mv("[\"e4\",\"c5\",null]")).expect("legal");
        assert_eq!(next.to_feen(), "4-k^3/8/8/2H5/8/8/8/4+K^3 / w/C");
    }

    #[test]
    fn a_king_does_not_step_beside_a_soldier_past_its_river() {
        // Past its river the Soldier — `+s` on d4 — attacks sideways: the
        // King may not step onto e4, and steps freely elsewhere.
        let position = pos("7k^/8/8/8/3+s4/5K^2/8/8 / C/c");
        assert_eq!(
            validate(&position, &mv("[\"f3\",\"e4\",null]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        assert_eq!(validate(&position, &mv("[\"f3\",\"e3\",null]")), Ok(()));
        // Before its river — `s` on d5 — it attacks ahead alone: the square
        // beside it is free.
        let position = pos("7k^/8/8/3s4/5K^2/8/8/8 / C/c");
        assert_eq!(validate(&position, &mv("[\"f4\",\"e5\",null]")), Ok(()));
        assert_eq!(
            validate(&position, &mv("[\"f4\",\"e4\",null]")),
            Ok(()),
            "d4 is the square it attacks, not e4"
        );
    }

    #[test]
    fn no_move_opens_a_line_between_two_xiongqi_kings() {
        // Xiongqi against xiongqi: the face is mutual, so the mover would be
        // in check too. Neither King steps onto the other's open file…
        let position = pos("3k^4/8/8/8/8/8/8/4K^3 / C/c");
        assert_eq!(
            validate(&position, &mv("[\"e1\",\"d1\",null]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        assert_eq!(validate(&position, &mv("[\"e1\",\"f1\",null]")), Ok(()));
        // …and a piece alone between them, of either side, is held: it may
        // move along the line and not off it. (A Cannon: alone on the line it
        // attacks neither King.)
        for (feen, held, along) in [
            (
                "4k^3/8/8/4C3/8/8/8/4K^3 / C/c",
                "[\"e5\",\"a5\",null]",
                "[\"e5\",\"e6\",null]",
            ),
            (
                "4k^3/8/8/4c3/8/8/8/4K^3 / c/C",
                "[\"e5\",\"a5\",null]",
                "[\"e5\",\"e2\",null]",
            ),
        ] {
            let position = pos(feen);
            assert_eq!(
                validate(&position, &mv(held)),
                Err(IllegalReason::LeavesRoyalInCheck),
                "{feen}"
            );
            assert_eq!(validate(&position, &mv(along)), Ok(()), "{feen}");
        }
        // No legal move ever leaves the two Kings on an open common line.
        let position = pos("4k^3/8/8/2h1C3/8/3S4/8/4K^3 / C/c");
        for m in legal_moves(&position) {
            let next = apply(&position, &m).expect("legal");
            let feen = next.to_feen();
            assert!(
                !feen.contains("-K^"),
                "{m:?} leaves the mover in check: {feen}"
            );
        }
    }

    #[test]
    fn checking_fu_drop_stays_legal() {
        // Without the knight, the h7 drop is check but not mate: allowed.
        let position = pos("7k^/8/8/8/8/8/8/4K^1R1 F/ J/j");
        assert_eq!(validate(&position, &mv("[null,\"h7\",\"fu\"]")), Ok(()));
    }

    #[test]
    fn crafted_ep_marker_classification_agrees_with_resolve() {
        // Defense in depth (deciders' confirmation, 2026-07-19): on a CRAFTED
        // `-p` marker whose capture would be self-check, the legal-set's
        // pseudo-legal loop must judge the xiongqi sideways step as the CAPTURE
        // it resolves to (victim removed), never as a quiet interposition with
        // the victim still blocking — or `status` disagrees with `resolve`.
        //
        // First's K^ g5 is checked by the bishop d8 (through f6). The sideways
        // step S g6->f6 interposes, and with the victim ON f5 the rook a5 stays
        // blocked — the quiet reading calls it a legal escape. But the step IS
        // the en-passant capture of f5, and the vacated rank 5 lets the rook
        // check g5: illegal (`resolve` agrees), so this is checkmate. Every
        // other move is illegal: each of the King's eight steps is covered
        // (f6 and h4 by the bishop, f5 by the rook a5, f4 by the rook f1,
        // g4 by the pawn, the h-file by the rook h1, g6 its own Soldier's),
        // and the Soldier's other steps do not interpose.
        let position = pos("k^2b4/8/6+S1/r4-p-K^1/5n2/8/8/5r1r / C/w");
        assert_eq!(
            validate(&position, &mv("[\"g6\",\"f6\",null]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        assert!(legal_moves(&position).is_empty());
        let verdict = status(&position);
        assert!(
            matches!(
                &verdict,
                Verdict::Terminated { status, .. } if *status == Status::Checkmate
            ),
            "expected checkmate, got {verdict:?}"
        );
    }

    #[test]
    fn legal_moves_list_a_drop_once_and_only_for_a_token_the_hand_lists() {
        // Two lone Kings and an ōgi hand: 5 King moves, and the Fu's 55 drops
        // (64 squares less the two Kings and the last rank's other seven).
        let with_hand = |hand: &str| {
            let moves = legal_moves(&pos(&format!("4k^3/8/8/8/8/8/8/4K^3 {hand}/ J/j")));
            let mut distinct = moves.clone();
            distinct.sort_by_key(|m| format!("{m:?}"));
            distinct.dedup();
            assert_eq!(distinct.len(), moves.len(), "duplicates with {hand}");
            moves.len()
        };
        assert_eq!(with_hand(""), 5);
        assert_eq!(with_hand("F"), 60);
        assert_eq!(with_hand("2F"), 60);
        // The derivation marker is silent between two ōgi players: `F` and
        // `F'` are the same drop, listed once.
        assert_eq!(with_hand("F'"), 60);
        assert_eq!(with_hand("FF'"), 60);
        // A marked token, a promoted piece, a letter of another vocabulary:
        // the hand lists none of them.
        for hand in ["+F", "-F", "F^", "T", "Q"] {
            assert_eq!(with_hand(hand), 5, "{hand}");
        }
        // Beside a plain Fu they add nothing.
        assert_eq!(with_hand("+FF"), 60);
    }
    // ---- The pairing ōgi–xiongqi: the Prisoner and the returned Cannon ----
    // (`interactions-ogi-xiongqi.md`; *Kernel — Sanki* §I.4–I.6.)

    fn moves_from(position: &Position, from: &str) -> Vec<String> {
        let mut out: Vec<String> = legal_moves(position)
            .iter()
            .filter_map(|m| match m {
                Move::Board { from: f, to, actor } if f.to_string() == from => Some(format!(
                    "{to}{}",
                    actor.as_ref().map(|a| format!("={a}")).unwrap_or_default()
                )),
                _ => None,
            })
            .collect();
        out.sort();
        out
    }

    fn drops_of(position: &Position, name: &str) -> usize {
        legal_moves(position)
            .iter()
            .filter(|m| matches!(m, Move::Drop { piece, .. } if piece.as_str() == name))
            .count()
    }

    #[test]
    fn the_cannon_changes_camp_at_each_capture() {
        use super::apply_ply;
        use crate::pmn::to_pmn;
        // The worked example of `interactions-ogi-xiongqi.md`, ōgi first: a
        // Prisoner taken by the xiongqi King is a Cannon in the xiongqi
        // hand; dropped, it is an ordinary Cannon; taken by the Silver, a
        // Prisoner again, in the ōgi hand.
        let plies = [
            (
                "[\"e8\",\"e7\",null]",
                "e8+e7/c",
                true,
                "8/4k^3/8/8/8/3S4/8/K^7 /c J/c",
            ),
            (
                "[\"a1\",\"a2\",null]",
                "a1-a2",
                false,
                "8/4k^3/8/8/8/3S4/K^7/8 /c c/J",
            ),
            (
                "[null,\"d4\",\"cannon\"]",
                "c*d4",
                false,
                "8/4k^3/8/8/3c4/3S4/K^7/8 / J/c",
            ),
            (
                "[\"d3\",\"d4\",null]",
                "d3+d4/F'",
                true,
                "8/4k^3/8/8/3S4/8/K^7/8 F'/ c/J",
            ),
        ];
        let mut position = pos("4-k^3/4F'3/8/8/8/3S4/8/K^7 / c/J");
        for (content, written, irreversible, next) in plies {
            let ply = mv(content);
            assert_eq!(to_pmn(&position, &ply).as_deref(), Ok(written));
            let applied = apply_ply(&position, &ply).expect("legal ply");
            assert_eq!(applied.position.to_feen(), next, "{content}");
            assert_eq!(applied.irreversible, irreversible, "{content}");
            position = applied.position;
        }
        // And the cycle goes on: the Prisoner is dropped in its turn, and
        // taken back a Cannon.
        let position = apply(&position, &mv("[\"e7\",\"e6\",null]")).expect("legal");
        let position = apply(&position, &mv("[null,\"f5\",\"prisoner\"]")).expect("legal");
        assert_eq!(position.to_feen(), "8/8/4-k^3/5F'2/3S4/8/K^7/8 / c/J");
        let position = apply(&position, &mv("[\"e6\",\"f5\",null]")).expect("legal");
        assert_eq!(position.to_feen(), "8/8/8/5k^2/3S4/8/K^7/8 /c J/c");
    }

    #[test]
    fn a_prisoner_steps_and_captures_as_a_silver_general() {
        // Five destinations: straight forward — the ōgi player's forward —
        // and the four diagonals; never sideways, never straight back.
        let first = pos("4k^3/8/8/8/3F'4/8/8/K^7 / J/c");
        assert_eq!(moves_from(&first, "d4"), ["c3", "c5", "d5", "e3", "e5"]);
        let second = pos("k^7/8/8/8/3f'4/8/8/4K^3 / j/C");
        assert_eq!(moves_from(&second, "d4"), ["c3", "c5", "d3", "e3", "e5"]);
        // It captures on those squares, and the xiongqi piece it takes is a
        // Fu in the ōgi hand — or, for a Cannon, another Prisoner.
        let position = pos("4k^3/8/8/2c1h3/3F'4/8/8/K^7 / J/c");
        let taken = apply(&position, &mv("[\"d4\",\"e5\",null]")).expect("legal");
        assert_eq!(taken.to_feen(), "4k^3/8/8/2c1F'3/8/8/8/K^7 F/ c/J");
        let taken = apply(&position, &mv("[\"d4\",\"c5\",null]")).expect("legal");
        assert_eq!(taken.to_feen(), "4k^3/8/8/2F'1h3/8/8/8/K^7 F'/ c/J");
        // It gives check straight ahead and on a diagonal; beside the King
        // it gives none: it never steps sideways.
        for (feen, content, next) in [
            (
                "4k^3/8/4F'3/8/8/8/8/K^7 / J/c",
                "[\"e6\",\"e7\",null]",
                "4-k^3/4F'3/8/8/8/8/8/K^7 / c/J",
            ),
            (
                "4k^3/8/4F'3/8/8/8/8/K^7 / J/c",
                "[\"e6\",\"d7\",null]",
                "4-k^3/3F'4/8/8/8/8/8/K^7 / c/J",
            ),
            (
                "4k^3/2F'5/8/8/8/8/8/K^7 / J/c",
                "[\"c7\",\"d8\",null]",
                "3F'k^3/8/8/8/8/8/8/K^7 / c/J",
            ),
        ] {
            let after = apply(&pos(feen), &mv(content)).expect("legal");
            assert_eq!(after.to_feen(), next, "{feen} {content}");
        }
    }

    #[test]
    fn a_prisoner_never_promotes() {
        // Into, within and out of the ōgi promotion zone (ranks 6 to 8 for
        // the first seat), and onto its last rank, where a Fu must promote:
        // the Prisoner is offered nothing, and every name is refused.
        for (feen, from, to) in [
            ("4k^3/8/8/3F'4/8/8/8/K^7 / J/c", "d5", "d6"),
            ("4k^3/8/3F'4/8/8/8/8/K^7 / J/c", "d6", "d7"),
            ("7k^/3F'4/8/8/8/8/8/K^7 / J/c", "d7", "d8"),
            ("7k^/3F'4/8/8/8/8/8/K^7 / J/c", "d7", "c6"),
            ("3F'3k^/8/8/8/8/8/8/K^7 / J/c", "d8", "c7"),
        ] {
            let position = pos(feen);
            let plain = format!("[\"{from}\",\"{to}\",null]");
            let next = apply(&position, &mv(&plain)).expect("the Prisoner moves");
            let arrived = next
                .piece_at(crate::domain::square::Square::parse(to).expect("a square"))
                .expect("the Prisoner arrived");
            assert_eq!(arrived.to_string(), "F'", "{feen} {to}");
            for name in ["tokin", "promotedsilver", "silver", "cannon", "prisoner"] {
                let named = format!("[\"{from}\",\"{to}\",\"{name}\"]");
                assert_eq!(
                    validate(&position, &mv(&named)),
                    Err(IllegalReason::IllegalPromotion),
                    "{feen} {to} {name}"
                );
            }
            // Listed once: no promoted twin beside the move.
            assert!(moves_from(&position, from).contains(&to.to_owned()));
            assert!(moves_from(&position, from).iter().all(|m| !m.contains('=')));
        }
        // A Fu on the same squares is offered its promotion, and must take
        // it on the last rank.
        let fu = pos("7k^/3F4/8/8/8/8/8/K^7 / J/c");
        assert_eq!(moves_from(&fu, "d7"), ["d8=tokin"]);
        // On its last rank the Prisoner has its two steps back.
        let last = pos("3F'3k^/8/8/8/8/8/8/K^7 / J/c");
        assert_eq!(moves_from(&last, "d8"), ["c7", "e7"]);
    }

    #[test]
    fn both_players_drop_between_ogi_and_xiongqi() {
        // Two lone Kings (the ōgi King on a1, the xiongqi King on e8) and
        // both hands: 62 empty squares.
        let ogi = pos("4k^3/8/8/8/8/8/8/K^7 FF'/c J/c");
        // The Fu keeps off its last rank; the Prisoner goes anywhere.
        assert_eq!(drops_of(&ogi, "fu"), 55);
        assert_eq!(drops_of(&ogi, "prisoner"), 62);
        assert_eq!(legal_moves(&ogi).len(), 3 + 55 + 62);
        // The Cannon in the other hand is not the ōgi player's to drop, and
        // an ōgi player never holds one.
        assert_eq!(drops_of(&ogi, "cannon"), 0);
        assert_eq!(
            validate(&ogi, &mv("[null,\"d4\",\"cannon\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        // The xiongqi player drops its Cannon anywhere, and nothing else:
        // neither the ōgi hand's pieces, nor the inert ōgi tokens of its own.
        let xiongqi = pos("4k^3/8/8/8/8/8/8/K^7 FF'/cFR c/J");
        assert_eq!(drops_of(&xiongqi, "cannon"), 62);
        assert_eq!(legal_moves(&xiongqi).len(), 5 + 62);
        for name in ["fu", "prisoner", "rook", "chariot", "soldier"] {
            assert_eq!(
                validate(&xiongqi, &mv(&format!("[null,\"d4\",\"{name}\"]"))),
                Err(IllegalReason::IllegalDrop),
                "{name}"
            );
        }
        // Each name names its own token: `fu` the Fu, `prisoner` the
        // Prisoner — a hand that holds one does not drop the other.
        let fu_alone = pos("4k^3/8/8/8/8/8/8/K^7 F/ J/c");
        assert_eq!(
            (drops_of(&fu_alone, "fu"), drops_of(&fu_alone, "prisoner")),
            (55, 0)
        );
        assert_eq!(
            validate(&fu_alone, &mv("[null,\"d4\",\"prisoner\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        let prisoner_alone = pos("4k^3/8/8/8/8/8/8/K^7 F'/ J/c");
        assert_eq!(
            (
                drops_of(&prisoner_alone, "fu"),
                drops_of(&prisoner_alone, "prisoner")
            ),
            (0, 62)
        );
        assert_eq!(
            validate(&prisoner_alone, &mv("[null,\"d4\",\"fu\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        // The token placed is the token held: `F'` for the Prisoner, on the
        // last rank too; `F` for the Fu; `c` for the Cannon.
        let dropped = apply(&ogi, &mv("[null,\"d8\",\"prisoner\"]")).expect("legal");
        assert_eq!(dropped.to_feen(), "3F'k^3/8/8/8/8/8/8/K^7 F/c c/J");
        assert_eq!(
            validate(&ogi, &mv("[null,\"d8\",\"fu\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        let dropped = apply(&xiongqi, &mv("[null,\"d4\",\"cannon\"]")).expect("legal");
        assert_eq!(dropped.to_feen(), "4k^3/8/8/8/3c4/8/8/K^7 FF'/FR J/c");
        // No drop lands on an occupied square.
        assert_eq!(
            validate(&ogi, &mv("[null,\"e8\",\"prisoner\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        assert_eq!(
            validate(&xiongqi, &mv("[null,\"a1\",\"cannon\"]")),
            Err(IllegalReason::IllegalDrop)
        );
    }

    #[test]
    fn nifu_does_not_concern_the_prisoner() {
        // A Fu on the d-file: no second Fu there, and a Prisoner all the same.
        let fu_on_file = pos("4k^3/8/8/8/8/3F4/8/K^7 FF'/ J/c");
        assert_eq!(
            validate(&fu_on_file, &mv("[null,\"d5\",\"fu\"]")),
            Err(IllegalReason::IllegalDrop)
        );
        assert!(validate(&fu_on_file, &mv("[null,\"d5\",\"prisoner\"]")).is_ok());
        assert_eq!(drops_of(&fu_on_file, "fu"), 48);
        assert_eq!(drops_of(&fu_on_file, "prisoner"), 61);
        // A Prisoner on the d-file is no Fu: a Fu drops beside it, on its
        // file; and so does a second Prisoner.
        let prisoner_on_file = pos("4k^3/8/8/8/8/3F'4/8/K^7 FF'/ J/c");
        assert!(validate(&prisoner_on_file, &mv("[null,\"d5\",\"fu\"]")).is_ok());
        assert!(validate(&prisoner_on_file, &mv("[null,\"d5\",\"prisoner\"]")).is_ok());
        assert_eq!(drops_of(&prisoner_on_file, "fu"), 54);
    }

    #[test]
    fn a_prisoner_may_mate_as_it_lands_where_a_fu_may_not() {
        // The xiongqi King on h8, an ōgi Knight on f6 and a Promoted Silver
        // on g6: a piece dropped on h7 gives check, is defended, and leaves
        // no flight — g8 is the Knight's, g7 the Promoted Silver's.
        let with = |hand: &str| pos(&format!("7k^/8/5N+S1/8/8/8/8/4K^3 {hand}/ J/c"));
        // A Fu: uchifuzume.
        assert_eq!(
            validate(&with("F"), &mv("[null,\"h7\",\"fu\"]")),
            Err(IllegalReason::Uchifuzume)
        );
        // A Prisoner: checkmate.
        let mated = apply(&with("F'"), &mv("[null,\"h7\",\"prisoner\"]")).expect("legal");
        assert_eq!(mated.to_feen(), "7-k^/7F'/5N+S1/8/8/8/8/4K^3 / c/J");
        assert!(matches!(
            status(&mated),
            Verdict::Terminated {
                status: Status::Checkmate,
                ..
            }
        ));
        // And from g7, on the diagonal.
        let mated = apply(&with("F'"), &mv("[null,\"g7\",\"prisoner\"]")).expect("legal");
        assert!(matches!(
            status(&mated),
            Verdict::Terminated {
                status: Status::Checkmate,
                ..
            }
        ));
        assert_eq!(drops_of(&with("F'"), "prisoner"), 60);
        assert_eq!(drops_of(&with("F"), "fu"), 52);
    }

    #[test]
    fn a_cannon_may_mate_as_it_lands() {
        // The ōgi King on a1 behind its own Fu on a2, a Chariot on the
        // b-file: a Cannon dropped on the a-file beyond the Fu takes the Fu
        // for its screen.
        let position = pos("1r5k^/8/8/8/8/8/F7/K^7 /c c/J");
        let mated = apply(&position, &mv("[null,\"a5\",\"cannon\"]")).expect("legal");
        assert_eq!(mated.to_feen(), "1r5k^/8/8/c7/8/8/F7/-K^7 / J/c");
        assert!(matches!(
            status(&mated),
            Verdict::Terminated {
                status: Status::Checkmate,
                ..
            }
        ));
        // Dropped next to the Fu it gives check and is taken: no mate.
        let checked = apply(&position, &mv("[null,\"a3\",\"cannon\"]")).expect("legal");
        assert_eq!(checked.to_feen(), "1r5k^/8/8/8/8/c7/F7/-K^7 / J/c");
        assert_eq!(status(&checked), Verdict::Ongoing);
        assert_eq!(moves_from(&checked, "a2"), ["a3"]);
        // Dropped off the file it gives no check.
        let quiet = apply(&position, &mv("[null,\"c5\",\"cannon\"]")).expect("legal");
        assert_eq!(quiet.to_feen(), "1r5k^/8/8/2c5/8/8/F7/K^7 / J/c");
    }

    #[test]
    fn a_xiongqi_player_parries_a_check_by_dropping_its_cannon() {
        // The xiongqi King on h8 in check on the h-file, g8 and g7 held by a
        // second Rook: no King move, no capture — checkmate, unless a Cannon
        // is in hand to be put on the line.
        let with = |hand: &str| pos(&format!("7-k^/8/8/8/8/8/8/K^5RR /{hand} c/J"));
        let checkmate = |position: &Position| {
            matches!(
                status(position),
                Verdict::Terminated {
                    status: Status::Checkmate,
                    ..
                }
            )
        };
        assert!(checkmate(&with("")));
        // An inert ōgi token in the xiongqi hand parries nothing.
        assert!(checkmate(&with("F")));
        assert!(checkmate(&with("2FR")));
        // The Cannon does, on each of the six squares between.
        let parried = with("c");
        assert_eq!(status(&parried), Verdict::Ongoing);
        assert_eq!(legal_moves(&parried).len(), 6);
        assert_eq!(drops_of(&parried, "cannon"), 6);
        let next = apply(&parried, &mv("[null,\"h4\",\"cannon\"]")).expect("legal");
        assert_eq!(next.to_feen(), "7k^/8/8/8/7c/8/8/K^5RR / J/c");
        // Dropped off the line it parries nothing.
        assert_eq!(
            validate(&parried, &mv("[null,\"d4\",\"cannon\"]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
    }

    #[test]
    fn a_drop_closes_the_face_and_opens_a_cannons_line() {
        // The two Kings on the e-file, nothing between: the ōgi King is in
        // check by the face, and a Prisoner dropped between closes it — the
        // xiongqi King loses its `+`.
        let faced = pos("4+k^3/8/8/8/8/8/8/4-K^3 F'/ J/c");
        assert_eq!(drops_of(&faced, "prisoner"), 6);
        let closed = apply(&faced, &mv("[null,\"e4\",\"prisoner\"]")).expect("legal");
        assert_eq!(closed.to_feen(), "4k^3/8/8/8/4F'3/8/8/4K^3 / c/J");
        // A piece dropped between a Cannon and its prey is the screen the
        // Cannon needed: the ōgi player may not make one before its King…
        let aimed = pos("k^7/8/8/4c3/8/8/8/4K^3 F'/ J/c");
        assert_eq!(
            validate(&aimed, &mv("[null,\"e3\",\"prisoner\"]")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
        assert!(validate(&aimed, &mv("[null,\"d3\",\"prisoner\"]")).is_ok());
        // … and a xiongqi player may: a Cannon dropped behind a piece that
        // stands before the ōgi King gives check over it.
        let screen = pos("k^7/8/8/8/8/8/4F3/4K^3 /c c/J");
        let checked = apply(&screen, &mv("[null,\"e6\",\"cannon\"]")).expect("legal");
        assert_eq!(checked.to_feen(), "k^7/8/4c3/8/8/8/4F3/4-K^3 / J/c");
    }

    #[test]
    fn two_lone_kings_are_dead_only_with_no_droppable_piece_in_hand() {
        let insufficient = |hands: &str| {
            matches!(
                status(&pos(&format!("4k^3/8/8/8/8/8/8/K^7 {hands} J/c"))),
                Verdict::Terminated {
                    status: Status::Insufficient,
                    ..
                }
            )
        };
        assert!(insufficient("/"));
        // The inert ōgi tokens of the xiongqi hand do not keep the game
        // alive…
        assert!(insufficient("/F"));
        assert!(insufficient("/2FBR"));
        // … a Fu or a Prisoner in the ōgi hand does, and a Cannon in the
        // xiongqi hand.
        assert!(!insufficient("F/"));
        assert!(!insufficient("F'/"));
        assert!(!insufficient("/c"));
        assert!(!insufficient("/cF"));
    }
}
