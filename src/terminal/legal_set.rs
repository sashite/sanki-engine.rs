//! Legal-move enumeration — the **keystone** of legality.
//!
//! `has_legal_move` answers: "does the side to move have at least one legal
//! move?". It is the basis for checkmate (in check **and** no legal move) and
//! stalemate (not in check **and** no legal move).
//!
//! It **composes** the whole layer already built:
//! - pseudo-legal board moves ([`crate::movement::generate`]), filtered by
//!   self-check ([`crate::legality::self_check`]);
//! - en passant ([`crate::legality::en_passant`]);
//! - castling ([`crate::legality::castling`], for the variants that castle);
//! - the drops of either player ([`crate::legality::drops`]).
//!
//! Two legality readings coexist for drops, hence two predicates:
//!
//! - [`has_legal_move`] counts drops **without uchifuzume**. It is the reading
//!   [`crate::terminal::uchifuzume::is_uchifuzume`] uses for the *opponent's*
//!   escape set inside its mate test — exact there, since an escape from an
//!   adjacent Fu check can never be a drop (no interposition square exists) —
//!   and the base the full reading builds on (keeping it uchifuzume-free is
//!   what guarantees the two functions never recurse).
//! - [`has_full_legal_move`] additionally **excludes uchifuzume drops**: the
//!   exact "does the side to move have a legal move under the full rule
//!   system?" question that checkmate/stalemate classification must ask. The
//!   two predicates differ only in the vanishingly rare configuration where a
//!   player's sole resolve-legal move is a mating Fu drop — possible in
//!   principle when a Fu drop blocking a distant rank/diagonal check would
//!   simultaneously mate the opponent's royal — but exactness is the point.
//!
//! To decide *legality*, the exact type of a promotion has no bearing on the
//! royal's safety (a promoted piece is never royal and blocks a line like any
//! piece); self-check is therefore tested with the moved piece as-is.
//!
//! Decoupled from `Position`: operates on a `piece_at` closure, the variant
//! assignment, and each side's own list of pieces in hand.
//!
//! ## Why droppability is never read from a union of both hands
//!
//! Every `hand` parameter here is **`side`'s own held pieces, and only
//! them** — never a list combining both sides' hands. [`crate::capture`]
//! documents why a union would be unsound: a piece captured by a chess or
//! xiongqi side keeps the **opponent's case** in the capturer's (inert) hand,
//! so it can never satisfy `belongs_to` for the capturer — but that same
//! token *does* satisfy `belongs_to` for the opponent it originally belonged
//! to. Passed correctly (own hand only), such a token never reaches this
//! module's `belongs_to` filter to begin with: it is which hand a piece
//! structurally sits in that governs accessibility, not which side's case its
//! token happens to carry. Unioning both hands erases that distinction and
//! lets one side's own inert tray resurrect as the *opponent's* phantom
//! droppable reserve — observed in practice as a genuine checkmate misread as
//! `Ongoing`, because the mated side's empty hand, unioned with the mating
//! side's inert tray, appeared to hold an escape.
//!
//! [`has_full_legal_move`] is the one function that legitimately needs to see
//! a second hand: its uchifuzume sub-check tests the **opponent's** escape, so
//! it takes `opponent_hand` as an explicit, separate parameter, read only
//! there — never merged into `side`'s own.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::VariantAssignment;
use crate::legality::castling::resolve_castling;
use crate::legality::drops::{drop_is_legal, is_droppable};
use crate::legality::en_passant::en_passant_capture;
use crate::legality::self_check::move_is_safe;
use crate::movement::forward;
use crate::movement::generate::piece_destinations;
use crate::movement::kind::is_foot_soldier;

/// True if side `side` has at least one legal move in the position described by
/// `piece_at`, under the variant assignment `variants` and with `hand` for
/// `side`'s **own** pieces in hand (module doc: never a list mixing both
/// sides').
#[inline]
#[must_use]
pub fn has_legal_move(
    side: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
    hand: &[Piece],
) -> bool {
    has_move(side, variants, piece_at, hand, &[], true, false)
}

/// True if side `side` has at least one legal move **under the full rule
/// system**: like [`has_legal_move`], but an ōgi Fu drop that would deliver
/// checkmate (uchifuzume) is not counted. This is the predicate
/// checkmate/stalemate classification asks; see the module doc for why the two
/// readings coexist and cannot recurse.
///
/// `hand` is `side`'s own pieces in hand, as everywhere in this module.
/// `opponent_hand` is the *other* side's own pieces in hand, read only by the
/// uchifuzume sub-check's escape search on a candidate drop — the one place
/// this predicate legitimately needs to see past `side`'s own hand. The two
/// must never be merged before the call (module doc).
#[inline]
#[must_use]
pub fn has_full_legal_move(
    side: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
    hand: &[Piece],
    opponent_hand: &[Piece],
) -> bool {
    has_move(side, variants, piece_at, hand, opponent_hand, true, true)
}

/// True if side `side` has at least one **pseudo-legal** move — the set of moves
/// available *before* the self-check filter. This is the notion that distinguishes
/// `nomove` (empty pseudo-legal set) from stalemate and checkmate (non-empty
/// pseudo-legal set but empty legal set).
///
/// `hand` is `side`'s own pieces in hand, as everywhere in this module.
#[inline]
#[must_use]
pub fn has_pseudo_legal_move(
    side: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
    hand: &[Piece],
) -> bool {
    has_move(side, variants, piece_at, hand, &[], false, false)
}

/// Common core: existence of at least one half-move for `side`, the self-check
/// filter being applied iff `require_safe`, and uchifuzume drops excluded iff
/// `exclude_uchifuzume` (which presupposes `require_safe`: the full reading is
/// a refinement of the legal one).
///
/// `hand` is `side`'s own pieces in hand — never the opponent's, and never a
/// union of both (module doc). `opponent_hand` feeds only the uchifuzume
/// sub-check below, and only when `exclude_uchifuzume`; every other caller may
/// pass `&[]`.
///
/// Castling is judged by `resolve_castling` (full legality, including the FIDE
/// check conditions) in both modes: it is a subset of the pseudo-legal set, so a
/// castling blocked by a check is not counted on the pseudo side — an acceptable
/// corner, the King's own pseudo-legal moves being counted elsewhere.
fn has_move(
    side: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
    hand: &[Piece],
    opponent_hand: &[Piece],
    require_safe: bool,
    exclude_uchifuzume: bool,
) -> bool {
    let occupant_side = |square: Square| piece_at(square).map(Piece::side);

    // 1. Board moves (and en passant) of each piece of the side.
    for from in Square::all() {
        let Some(piece) = piece_at(from) else {
            continue;
        };
        if !piece.belongs_to(side) {
            continue;
        }

        // Pseudo-legal destinations filtered by self-check. A foot-soldier's
        // pseudo-legal step onto an EMPTY square that resolves as en passant IS
        // that capture (mirror of `legality/resolve.rs`): its safety must be
        // judged with the victim removed, never as a quiet move with the victim
        // still blocking — the xiongqi sideways step is pseudo-legal onto the
        // skipped square, so it reaches this loop both ways. Unreachable on a
        // canonical position (the `-` marker is only set when the capture is
        // self-safe); defense in depth against crafted markers, keeping this
        // enumeration in agreement with `resolve` (deciders' confirmation,
        // 2026-07-19).
        for to in piece_destinations(piece, variants, from, occupant_side) {
            let ep_captured = if is_foot_soldier(piece, variants) && piece_at(to).is_none() {
                en_passant_capture(variants, side, from, to, &piece_at)
            } else {
                None
            };
            if !require_safe
                || move_is_safe(
                    side,
                    variants,
                    Some(from),
                    to,
                    piece,
                    ep_captured,
                    &piece_at,
                )
            {
                return true;
            }
        }

        // En passant: the foot soldier's capture pattern toward an empty skipped
        // square. We try its candidate capture squares; `en_passant_capture`
        // validates the variant-specific geometry.
        if is_foot_soldier(piece, variants) {
            let fwd = forward(side);
            for (df, dr) in [(-1, fwd), (1, fwd), (-1, 0), (1, 0)] {
                let Some(to) = from.offset(df, dr) else {
                    continue;
                };
                if let Some(captured) = en_passant_capture(variants, side, from, to, &piece_at) {
                    if !require_safe
                        || move_is_safe(
                            side,
                            variants,
                            Some(from),
                            to,
                            piece,
                            Some(captured),
                            &piece_at,
                        )
                    {
                        return true;
                    }
                }
            }
        }
    }

    // 2. Castling (`resolve_castling` answers `None` for a variant that does
    // not castle, and otherwise checks all the legality — including the
    // empty-destination rule and the face of a xiongqi King on the royal's
    // path).
    {
        let rank = home_rank(side);
        if let Some(king_from) = Square::new(KING_FILE, rank) {
            for to_file in [KINGSIDE_FILE, QUEENSIDE_FILE] {
                if let Some(king_to) = Square::new(to_file, rank) {
                    if resolve_castling(side, variants, king_from, king_to, &piece_at).is_some() {
                        return true;
                    }
                }
            }
        }
    }

    // 3. Drops — of either player: the tokens of `side`'s own case that a
    // table lists in the hand (`is_droppable`), exactly those `resolve`
    // admits, so that `status` cannot disagree with `legal_moves`. An inert
    // tray — opponent-case pieces, all a chess player ever holds — yields no
    // phantom move; an ōgi player's pieces do, and the Cannon a xiongqi
    // player has taken back: it may parry a check as it lands. `hand` is
    // `side`'s own pieces only (module doc); a drop that parries the check
    // is legal (uchifuzume is excluded only in the full reading).
    for &dropped in hand {
        if !dropped.belongs_to(side) {
            continue; // defense in depth: callers must already pass side's own hand
        }
        if !is_droppable(dropped, variants) {
            continue; // a token the table does not list in the hand: as `resolve`
        }
        for to in Square::all() {
            if piece_at(to).is_some() {
                continue;
            }
            if drop_is_legal(dropped, to, variants, &piece_at).is_ok()
                && (!require_safe
                    || move_is_safe(side, variants, None, to, dropped, None, &piece_at))
                && !(exclude_uchifuzume && {
                    // Dynamic dispatch on purpose: it closes the otherwise
                    // unbounded monomorphization cycle `has_move` →
                    // `is_uchifuzume` → (post-drop closure) → `has_legal_move`
                    // at a single concrete type. The runtime recursion is
                    // already impossible (the inner call never excludes
                    // uchifuzume); this closes the type-level one.
                    let dyn_at: &dyn Fn(Square) -> Option<Piece> = &piece_at;
                    crate::terminal::uchifuzume::is_uchifuzume(
                        dropped,
                        to,
                        variants,
                        dyn_at,
                        opponent_hand,
                    )
                })
            {
                return true;
            }
        }
    }

    false
}

/// King's home file (file `e`).
const KING_FILE: u8 = 4;
/// Kingside castling destination file (file `g`).
const KINGSIDE_FILE: u8 = 6;
/// Queenside castling destination file (file `c`).
const QUEENSIDE_FILE: u8 = 2;

/// King's home rank for side `side`.
#[inline]
const fn home_rank(side: Side) -> u8 {
    match side {
        Side::First => 0,
        Side::Second => Square::RANK_COUNT - 1,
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

    use super::{has_legal_move, has_pseudo_legal_move};
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN"))
    }

    fn board<'a>(cases: &'a [(&'a str, &'a str)]) -> impl Fn(Square) -> Option<Piece> + 'a {
        move |s| {
            cases
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map(|(_, tok)| piece(tok))
        }
    }

    const CHESS: VariantAssignment = VariantAssignment {
        first: Variant::Chess,
        second: Variant::Chess,
    };
    const OGI: VariantAssignment = VariantAssignment {
        first: Variant::Ogi,
        second: Variant::Ogi,
    };

    #[test]
    fn checkmate_no_move() {
        // Back-rank mate: King g1 walled in by its pawns, black Rook on e1.
        let b = board(&[
            ("g1", "K^"),
            ("f2", "P"),
            ("g2", "P"),
            ("h2", "P"),
            ("e1", "r"),
        ]);
        assert!(!has_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn mate_has_a_non_empty_pseudo_legal_set() {
        // Same back-rank mate: no legal move, but the King has pseudo-legal squares
        // (f1, h1, attacked) → it is not a `nomove`.
        let b = board(&[
            ("g1", "K^"),
            ("f2", "P"),
            ("g2", "P"),
            ("h2", "P"),
            ("e1", "r"),
        ]);
        assert!(!has_legal_move(Side::First, CHESS, &b, &[]));
        assert!(has_pseudo_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn normal_position_has_pseudo_legal_moves() {
        let b = board(&[("e1", "K^"), ("e8", "k^"), ("a1", "R")]);
        assert!(has_pseudo_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn no_piece_gives_an_empty_pseudo_legal_set() {
        // Degenerate board with no first-side piece and no reserve: empty
        // pseudo-legal set (the `nomove` branch).
        let b = board(&[("e8", "k^")]);
        assert!(!has_pseudo_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn stalemate_no_move_without_check() {
        // Classic stalemate: black King h8, white King f7, white Queen g6.
        let b = board(&[("h8", "k^"), ("f7", "K^"), ("g6", "Q")]);
        assert!(!has_legal_move(Side::Second, CHESS, &b, &[]));
    }

    #[test]
    fn position_with_legal_moves() {
        // King and Rook free: many moves exist.
        let b = board(&[("e1", "K^"), ("a1", "R"), ("e8", "k^")]);
        assert!(has_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn capturing_the_checker_escapes() {
        // King in check from an adjacent undefended Rook: the King captures it.
        let b = board(&[("e1", "K^"), ("e2", "r"), ("a8", "k^")]);
        assert!(has_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn castling_as_a_legal_move() {
        // An available kingside castling counts as a legal move.
        let b = board(&[("e1", "K^"), ("h1", "+R")]);
        assert!(has_legal_move(Side::First, CHESS, &b, &[]));
    }

    #[test]
    fn full_reading_matches_legal_on_standard_fixtures() {
        use super::has_full_legal_move;

        // Parry board: the blocking Fu drop is not an uchifuzume (no royal in
        // front of the blocking squares), so both readings agree.
        let parry = board(&[("a1", "K^"), ("a8", "r"), ("b8", "r")]);
        assert!(has_full_legal_move(
            Side::First,
            OGI,
            &parry,
            &[piece("F")],
            &[]
        ));
        assert!(!has_full_legal_move(Side::First, OGI, &parry, &[], &[]));

        // Uchifuzume board (k^ h8, R g1, N f6, Fu in hand): the h7 drop is
        // excluded by the full reading, but board moves abound — both true.
        let mate = board(&[("h8", "k^"), ("g1", "R"), ("f6", "N")]);
        assert!(has_full_legal_move(
            Side::First,
            OGI,
            &mate,
            &[piece("F")],
            &[]
        ));
        assert!(has_legal_move(Side::First, OGI, &mate, &[piece("F")]));

        // Ordinary mate/stalemate fixtures: no drops involved, readings equal.
        let mated = board(&[
            ("g1", "K^"),
            ("f2", "P"),
            ("g2", "P"),
            ("h2", "P"),
            ("e1", "r"),
        ]);
        assert!(!has_full_legal_move(Side::First, CHESS, &mated, &[], &[]));
        let stale = board(&[("h8", "k^"), ("f7", "K^"), ("g6", "Q")]);
        assert!(!has_full_legal_move(Side::Second, CHESS, &stale, &[], &[]));
    }

    #[test]
    fn opponent_hand_never_counts_as_the_side_to_moves_own_reserve() {
        use super::has_full_legal_move;

        // Regression: an inert tray keeps the *original owner's* case
        // (`crate::capture`'s module doc) — a piece a chess/xiongqi side
        // captured from an ōgi opponent sits in the capturer's hand bucket
        // but still carries the opponent's (ōgi) case. `opponent_hand` must
        // never be read as though it were `side`'s own droppable reserve,
        // however its tokens are cased.
        //
        // Second (ōgi) King walled in on the a-file by two First (chess)
        // Rooks: checkmate, Second's own hand empty. An ōgi Fu sitting only
        // in `opponent_hand` — cased as Second, as an inert capture would be
        // — must not manufacture a parrying drop for Second.
        let mated = board(&[("a1", "k^"), ("a8", "R"), ("b8", "R")]);
        assert!(!has_legal_move(Side::Second, OGI, &mated, &[]));
        assert!(!has_full_legal_move(
            Side::Second,
            OGI,
            &mated,
            &[],
            &[piece("f")]
        ));
        // Sanity check: the same token, genuinely in Second's own hand,
        // *does* parry — confirming the fixture would catch a regression
        // rather than being vacuously true.
        assert!(has_full_legal_move(
            Side::Second,
            OGI,
            &mated,
            &[piece("f")],
            &[]
        ));
    }

    #[test]
    fn non_ogi_holder_gets_no_phantom_drop() {
        // A crafted own-case piece in a chess hand must not conjure a legal
        // move: the chess table lists no piece in the hand, and this
        // predicate must agree with `resolve`. Stalemate geometry: King h1
        // boxed by the queen g3.
        let b = board(&[("h1", "K^"), ("g3", "q"), ("g8", "k^")]);
        assert!(!has_legal_move(Side::First, CHESS, &b, &[piece("R")]));
        // Same material in an ōgi hand: the drop is a real move.
        assert!(has_legal_move(Side::First, OGI, &b, &[piece("R")]));
        // Nor do the pieces a xiongqi player never drops — a Chariot, a
        // Soldier —, against any opponent.
        let xiongqi = VariantAssignment {
            first: Variant::Xiongqi,
            second: Variant::Ogi,
        };
        let b = board(&[("h1", "K^"), ("g3", "+r"), ("a8", "k^")]);
        assert!(!has_legal_move(
            Side::First,
            xiongqi,
            &b,
            &[piece("R"), piece("S")]
        ));
    }

    #[test]
    fn a_xiongqi_player_drops_the_cannon_it_holds_in_its_own_case() {
        use super::has_full_legal_move;
        let pairing = VariantAssignment {
            first: Variant::Ogi,
            second: Variant::Xiongqi,
        };
        // The xiongqi King h8 in check on the h-file, g8 and g7 held by a
        // second Rook: no board move.
        let b = board(&[("h8", "k^"), ("h1", "R"), ("g1", "R"), ("a1", "K^")]);
        assert!(!has_legal_move(Side::Second, pairing, &b, &[]));
        // The Cannon it took back parries on the line…
        assert!(has_legal_move(Side::Second, pairing, &b, &[piece("c")]));
        assert!(has_full_legal_move(
            Side::Second,
            pairing,
            &b,
            &[piece("c")],
            &[]
        ));
        assert!(has_pseudo_legal_move(
            Side::Second,
            pairing,
            &b,
            &[piece("c")]
        ));
        // … the inert ōgi tokens of its hand do not, a Prisoner it could
        // never hold neither.
        for inert in ["F", "R", "F'", "C"] {
            assert!(
                !has_legal_move(Side::Second, pairing, &b, &[piece(inert)]),
                "{inert}"
            );
        }
        // The ōgi player's own-case Prisoner is a move of its own: stalemate
        // geometry (King a1 boxed by a Chariot on b8 and one on h2), parried
        // by nothing, relieved by a drop.
        let b = board(&[("a1", "K^"), ("b8", "r"), ("h2", "r"), ("h8", "k^")]);
        assert!(!has_legal_move(Side::First, pairing, &b, &[]));
        assert!(has_legal_move(Side::First, pairing, &b, &[piece("F'")]));
        assert!(!has_legal_move(Side::First, pairing, &b, &[piece("c")]));
    }

    #[test]
    fn ogi_drop_parries_check() {
        // King a1 walled in by two enemy Rooks (files a and b): no board move, but
        // a Fu in hand parries the check on the a-file.
        let cases = &[("a1", "K^"), ("a8", "r"), ("b8", "r")];
        let b = board(cases);
        // Without a hand: checkmate.
        assert!(!has_legal_move(Side::First, OGI, &b, &[]));
        // With a Fu in hand: the blocking drop yields a legal move.
        assert!(has_legal_move(Side::First, OGI, &b, &[piece("F")]));
    }

    #[test]
    fn drop_that_does_not_parry_is_not_enough() {
        // Same position: a Fu already present on the a-file (nifu) cannot be
        // re-dropped, and anyway a drop off the a-file does not parry. Here we check
        // that an enemy piece in hand is not droppable.
        let b = board(&[("a1", "K^"), ("a8", "r"), ("b8", "r")]);
        // A piece of the opponent's case (lowercase) does not belong to First.
        assert!(!has_legal_move(Side::First, OGI, &b, &[piece("f")]));
    }
}
