//! Castling — resolution and legality. Chess castles with its King and
//! xiongqi with its General (`rules-of-chess.md` / `rules-of-xiongqi.md`
//! § *Castling*); **ōgi does not castle** ([`Variant::castles`]).
//!
//! Castling is a royal + rook-class move in a single turn, following the FIDE
//! mechanics. It is detected when the royal moves **two squares horizontally**
//! from its origin square (`e1`/`e8`) onto an **empty** destination. The six
//! FIDE conditions:
//!
//! 1. the royal has never moved;
//! 2. the relevant Rook/Chariot carries the castling right (`+R`);
//! 3. the squares **between** the royal and the Rook are empty;
//! 4. the royal is **not in check**;
//! 5. the royal does **not pass through** an attacked square;
//! 6. the royal does **not land** on an attacked square.
//!
//! The `+R` marker alone encodes conditions 1‑2: canonicalization removes `+R`
//! from both Rooks as soon as the royal moves, and from the relevant Rook as soon
//! as **it** moves. We nonetheless check 3‑6 on the current board, which makes
//! this module independent of the markers' correctness (defense in depth) and
//! reusable by canonicalization.
//!
//! Xiongqi note: the castling destination lies **between** royal and Chariot
//! (`g`/`c` files), so condition 3 also guarantees the empty-destination rule
//! that disambiguates castling from the General's Chariot-range **capture**
//! spanning two files (an occupied destination never resolves as castling).
//! Conditions 4‑6 run through the ordinary attack detection, which includes the
//! enemy General's Chariot-range capture (the "flying general" line).
//!
//! Decoupled from `Position`: operates on a `piece_at` closure, the mover's
//! variant (which royal letter castles) and the opponent's variant (needed for
//! attacks in cross-variant play).

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::movement::attack::is_attacked;
use crate::movement::kind::Kind;

/// King's origin file (file `e`).
const KING_FILE: u8 = 4;
/// Index of the last rank (the first player's rank 8).
const LAST_RANK: u8 = Square::RANK_COUNT - 1;

// Per-side geometry, expressed as files on the King's home rank.
// `between`: squares that must be empty; `path`: squares occupied or crossed by
// the King, which must not be attacked (the King's file included, for the
// "not in check" condition).
const KINGSIDE_BETWEEN: [u8; 2] = [5, 6]; // f, g
const KINGSIDE_PATH: [u8; 3] = [4, 5, 6]; // e, f, g
const QUEENSIDE_BETWEEN: [u8; 3] = [1, 2, 3]; // b, c, d
const QUEENSIDE_PATH: [u8; 3] = [4, 3, 2]; // e, d, c

/// A castling's board effect: the King's and Rook's moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastlingMove {
    /// King's origin square.
    pub king_from: Square,
    /// King's destination square.
    pub king_to: Square,
    /// Rook's origin square.
    pub rook_from: Square,
    /// Rook's destination square.
    pub rook_to: Square,
}

/// If `king_from -> king_to` is a **legal** castling for side `side`, returns its
/// effect (the royal's and Rook's moves); otherwise `None`.
///
/// `variants` is the pairing's assignment. The royal and the Rook are read by
/// what it says they are ([`Kind::of_piece`]): the royal that castles is the
/// mover's own variant's — the King `K` in chess, the General `G` in
/// xiongqi; an ōgi mover never castles — and a token its variant's table does not list (a foreign one,
/// between two different variants) neither castles nor is a castling partner.
/// The royal castles from its plain state: marked in check (`-`), it does
/// not. The opponent's pieces attack the royal's path each by the variant of
/// its style.
#[must_use]
pub fn resolve_castling(
    side: Side,
    variants: VariantAssignment,
    king_from: Square,
    king_to: Square,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Option<CastlingMove> {
    // Ōgi does not castle: its table has no castling possibility.
    if !variants.variant_of(side).castles() {
        return None;
    }
    let rank = home_rank(side);

    // Conditions 1‑2 (royal part): the variant's royal, of the right side, on
    // its origin square.
    if king_from != Square::new(KING_FILE, rank)? {
        return None;
    }
    let king = piece_at(king_from)?;
    if !matches!(
        Kind::of_piece(king, variants),
        Some(Kind::King | Kind::General)
    ) || !king.belongs_to(side)
        // A royal marked in check (`-`) does not castle: the tables list
        // castling under the royal's plain key only. On a canonical position
        // the marker and the attack below say the same thing.
        || king.is_diminished()
    {
        return None;
    }

    // Castling side, determined by the King's destination square.
    let kingside = Square::new(6, rank)?;
    let queenside = Square::new(2, rank)?;
    let (rook_from_file, rook_to_file, between, path): (u8, u8, &[u8], &[u8]) =
        if king_to == kingside {
            (7, 5, &KINGSIDE_BETWEEN, &KINGSIDE_PATH)
        } else if king_to == queenside {
            (0, 3, &QUEENSIDE_BETWEEN, &QUEENSIDE_PATH)
        } else {
            return None; // not a castling (the King does not go to c/g)
        };
    let rook_from = Square::new(rook_from_file, rank)?;
    let rook_to = Square::new(rook_to_file, rank)?;

    // Conditions 1‑2 (Rook part): a Rook of the right side carrying `+R`.
    let rook = piece_at(rook_from)?;
    if Kind::of_piece(rook, variants) != Some(Kind::Rook)
        || !rook.belongs_to(side)
        || !rook.is_enhanced()
    {
        return None;
    }

    // Condition 3: intermediate squares empty.
    for &file in between {
        if piece_at(Square::new(file, rank)?).is_some() {
            return None;
        }
    }

    // Conditions 4‑6: no square on the King's path is attacked.
    let opponent = side.flip();
    for &file in path {
        if is_attacked(Square::new(file, rank)?, opponent, variants, &piece_at) {
            return None;
        }
    }

    Some(CastlingMove {
        king_from,
        king_to,
        rook_from,
        rook_to,
    })
}

/// King's home rank for side `side`.
#[inline]
const fn home_rank(side: Side) -> u8 {
    match side {
        Side::First => 0,
        Side::Second => LAST_RANK,
    }
}

/// The royal's letter for `variant`: the King (`K`) in chess and ōgi, the
/// General (`G`) in xiongqi.
#[inline]
pub(crate) const fn royal_letter(variant: Variant) -> char {
    match variant {
        Variant::Chess | Variant::Ogi => 'K',
        Variant::Xiongqi => 'G',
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

    use super::{resolve_castling, CastlingMove};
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

    fn board<'a>(squares: &'a [(&'a str, &'a str)]) -> impl Fn(Square) -> Option<Piece> + 'a {
        move |s| {
            squares
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map(|(_, tok)| piece(tok))
        }
    }

    fn castle(king_to: &str, b: impl Fn(Square) -> Option<Piece>) -> Option<CastlingMove> {
        resolve_castling(
            Side::First,
            VariantAssignment::new(Variant::Chess, Variant::Chess),
            sq("e1"),
            sq(king_to),
            b,
        )
    }

    #[test]
    fn kingside_castling_legal() {
        let b = board(&[("e1", "K^"), ("h1", "+R")]);
        assert_eq!(
            castle("g1", &b),
            Some(CastlingMove {
                king_from: sq("e1"),
                king_to: sq("g1"),
                rook_from: sq("h1"),
                rook_to: sq("f1"),
            })
        );
    }

    #[test]
    fn queenside_castling_legal() {
        let b = board(&[("e1", "K^"), ("a1", "+R")]);
        assert_eq!(
            castle("c1", &b),
            Some(CastlingMove {
                king_from: sq("e1"),
                king_to: sq("c1"),
                rook_from: sq("a1"),
                rook_to: sq("d1"),
            })
        );
    }

    #[test]
    fn rook_without_right_refused() {
        // Rook without `+R` (has already moved).
        let b = board(&[("e1", "K^"), ("h1", "R")]);
        assert_eq!(castle("g1", &b), None);
    }

    #[test]
    fn intermediate_square_occupied_refused() {
        // Knight on g1: kingside castling impossible.
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("g1", "N")]);
        assert_eq!(castle("g1", &b), None);
        // For queenside castling, b1 must also be empty (without being crossed).
        let b2 = board(&[("e1", "K^"), ("a1", "+R"), ("b1", "n")]);
        assert_eq!(castle("c1", &b2), None);
    }

    #[test]
    fn king_in_check_refused() {
        // Enemy rook on the e-file: King in check (condition 4).
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("e8", "r")]);
        assert_eq!(castle("g1", &b), None);
    }

    #[test]
    fn king_crosses_attacked_square_refused() {
        // Enemy rook attacking f1: the King would cross an attacked square (5).
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("f8", "r")]);
        assert_eq!(castle("g1", &b), None);
    }

    #[test]
    fn king_lands_on_attacked_square_refused() {
        // Enemy rook attacking g1: destination square attacked (condition 6).
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("g8", "r")]);
        assert_eq!(castle("g1", &b), None);
    }

    #[test]
    fn attacked_square_off_path_allowed() {
        // Queenside castling crosses e,d,c; b1 attacked does not prevent it (off path).
        let b = board(&[("e1", "K^"), ("a1", "+R"), ("b8", "r")]);
        assert!(castle("c1", &b).is_some());
    }

    #[test]
    fn not_a_castling_refused() {
        // King by a single square: this is not a castling.
        let b = board(&[("e1", "K^"), ("h1", "+R")]);
        assert_eq!(castle("f1", &b), None);
    }

    #[test]
    fn second_player_kingside_castling() {
        let b = board(&[("e8", "k^"), ("h8", "+r")]);
        assert_eq!(
            resolve_castling(
                Side::Second,
                VariantAssignment::new(Variant::Chess, Variant::Chess),
                sq("e8"),
                sq("g8"),
                &b
            ),
            Some(CastlingMove {
                king_from: sq("e8"),
                king_to: sq("g8"),
                rook_from: sq("h8"),
                rook_to: sq("f8"),
            })
        );
    }

    #[test]
    fn cross_variant_flying_general_blocks() {
        // Xiongqi opponent: its General on e8 attacks e1 at Chariot range, so the
        // King is in check and cannot castle.
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("e8", "g^")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Chess, Variant::Xiongqi),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
    }

    #[test]
    fn ogi_does_not_castle() {
        // The ōgi King has no castling. Two squares toward a Rook in
        // the corner is no move of his — nor toward a Dragon (`+R` is the
        // promoted Rook in ōgi, not a castling right).
        for rook in ["R", "+R"] {
            let squares = [("e1", "K^"), ("h1", rook)];
            let b = board(&squares);
            assert_eq!(
                resolve_castling(
                    Side::First,
                    VariantAssignment::new(Variant::Ogi, Variant::Ogi),
                    sq("e1"),
                    sq("g1"),
                    &b
                ),
                None,
                "{rook}"
            );
            // Nor against a variant that castles: the right is the mover's.
            assert_eq!(
                resolve_castling(
                    Side::First,
                    VariantAssignment::new(Variant::Ogi, Variant::Chess),
                    sq("e1"),
                    sq("g1"),
                    &b
                ),
                None,
                "{rook} against chess"
            );
        }
    }

    #[test]
    fn xiongqi_queenside_castling_legal() {
        // Xiongqi castles with its General (`G^`) and a `+R` Chariot.
        let b = board(&[("e1", "G^"), ("a1", "+R")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Xiongqi, Variant::Xiongqi),
                sq("e1"),
                sq("c1"),
                &b
            ),
            Some(CastlingMove {
                king_from: sq("e1"),
                king_to: sq("c1"),
                rook_from: sq("a1"),
                rook_to: sq("d1"),
            })
        );
    }

    #[test]
    fn xiongqi_king_letter_mismatch_refused() {
        // A xiongqi mover castles with `G`, never with a (foreign) `K` on e1 —
        // and symmetrically a chess/ōgi mover never castles a `G`.
        let b = board(&[("e1", "G^"), ("h1", "+R")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Chess, Variant::Chess),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
    }

    #[test]
    fn xiongqi_occupied_destination_refused() {
        // An enemy piece on g1: never a castling (condition 3 — the destination
        // lies between General and Chariot). The two-file General displacement
        // onto an occupied square resolves as a Chariot-style capture upstream.
        let b = board(&[("e1", "G^"), ("h1", "-R"), ("g1", "n")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Xiongqi, Variant::Xiongqi),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
    }

    #[test]
    fn xiongqi_flying_general_landing_file_refused() {
        // The enemy General on the open g-file attacks the landing square g1
        // at Chariot range (condition 6): castling is illegal.
        let b = board(&[("e1", "G^"), ("h1", "+R"), ("g8", "g^")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Xiongqi, Variant::Xiongqi),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
    }

    // --- Cross-variant scenarios (2026-07-31 reliability review) -----------
    //
    // Every test above pairs the castling side with an opponent of the SAME
    // variant (chess/chess, xiongqi/xiongqi), except
    // `cross_variant_flying_general_blocks`. Conditions 4-6 call `is_attacked`
    // with the pairing, under which each opponent piece attacks by the
    // variant of its own style (not the castling side's), specifically so
    // each variant's own attack patterns (xiongqi's Chariot-range General,
    // ōgi's straight-capturing Fu) are honored when the two sides play
    // different games. A same-variant suite can never exercise that
    // distinction: reading the opponent's pieces by the mover's variant would
    // be invisible to it. The four tests below each pair a castling side with
    // a genuinely different opponent variant, and each hinges on an attack
    // pattern the opponent's variant does not share with the mover's.

    #[test]
    fn cross_variant_chess_king_blocked_by_flying_general_on_transit_square() {
        // Chess King, kingside, against a Xiongqi opponent: the enemy General on
        // f8, with a clear f-file (7 squares, well within the 8x8 board's
        // unbounded slide), attacks the *transit* square f1 at Chariot range
        // (condition 5). This differs from `cross_variant_flying_general_blocks`
        // (mover's own square e1 in check, condition 4) and from
        // `xiongqi_flying_general_landing_file_refused` (landing square,
        // condition 6, same-variant xiongqi/xiongqi): here the attacked square
        // is the square merely crossed, and the two sides play different
        // variants.
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("f8", "g^")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Chess, Variant::Xiongqi),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
        // Without the General the same castling is legal: the refusal above
        // is his line, nothing else.
        let clear = board(&[("e1", "K^"), ("h1", "+R"), ("a8", "g^")]);
        assert!(resolve_castling(
            Side::First,
            VariantAssignment::new(Variant::Chess, Variant::Xiongqi),
            sq("e1"),
            sq("g1"),
            &clear
        )
        .is_some());
    }

    #[test]
    fn cross_variant_chess_king_blocked_by_ogi_fu_on_transit_square() {
        // Chess King, queenside, against an ōgi opponent: the enemy Fu on d2
        // captures *straight* ahead (ōgi's variant-specific foot-soldier
        // pattern, `movement::foot_soldier::attacks`), attacking the transit
        // square d1 (condition 5). A chess Pawn standing on d2 would instead
        // attack c1/e1 *diagonally*, never d1 — so this square is contested
        // only because `resolve_castling` reads the Fu under the opponent's
        // real variant (Ogi), not the mover's (Chess). Compare
        // `cross_variant_chess_king_castles_despite_ogi_fu_attacking_off_path`,
        // where that same straight-only pattern instead lets a legal castling
        // through.
        let b = board(&[("e1", "K^"), ("a1", "+R"), ("d2", "f")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Chess, Variant::Ogi),
                sq("e1"),
                sq("c1"),
                &b
            ),
            None
        );
    }

    #[test]
    fn cross_variant_xiongqi_general_blocked_by_chess_bishop_on_landing_square() {
        // Xiongqi General, kingside, against a chess opponent: the enemy
        // Bishop on d4 attacks the *landing* square g1 diagonally (condition
        // 6). `royal_letter(Xiongqi) == 'G'` must still identify e1's General
        // as the castling royal while the path check runs against a genuinely
        // different opponent variant (Chess) — the reverse pairing of
        // `cross_variant_flying_general_blocks` (there the mover was chess and
        // the opponent xiongqi).
        let b = board(&[("e1", "G^"), ("h1", "+R"), ("d4", "b")]);
        assert_eq!(
            resolve_castling(
                Side::First,
                VariantAssignment::new(Variant::Xiongqi, Variant::Chess),
                sq("e1"),
                sq("g1"),
                &b
            ),
            None
        );
    }

    #[test]
    fn cross_variant_chess_king_castles_despite_ogi_fu_attacking_off_path() {
        // Chess King, kingside, against an ōgi opponent: the enemy Fu on h2
        // attacks only h1 straight ahead (the Rook's square, off the King's
        // path) because the ōgi Fu never captures diagonally. Had
        // `resolve_castling` mistakenly consulted the *mover's* variant
        // (Chess) instead of the opponent's for that attack, the same token
        // would be misread as a diagonally-capturing Pawn and wrongly flag the
        // landing square g1 as attacked (exactly the mechanism blocking
        // `cross_variant_chess_king_blocked_by_ogi_fu_on_transit_square`, which
        // places the analogous piece one file over, where the straight-ahead
        // square *does* lie on the path). This is the suite's only
        // cross-variant test asserting castling stays LEGAL: it guards against
        // cross-variant play spuriously refusing a legitimate castling.
        let b = board(&[("e1", "K^"), ("h1", "+R"), ("h2", "f")]);
        assert!(resolve_castling(
            Side::First,
            VariantAssignment::new(Variant::Chess, Variant::Ogi),
            sq("e1"),
            sq("g1"),
            &b
        )
        .is_some());
    }

    #[test]
    fn a_foreign_token_neither_castles_nor_is_a_castling_partner() {
        // Chess (first) against ōgi (second): between two different variants a
        // token bearing the derivation marker is a piece of the other style,
        // which no table lists — neither a King nor a Rook, whatever it spells.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        let native = board(&[("e1", "K^"), ("h1", "+R")]);
        assert!(resolve_castling(Side::First, pairing, sq("e1"), sq("g1"), &native).is_some());
        let foreign_rook = board(&[("e1", "K^"), ("h1", "+R'")]);
        assert!(
            resolve_castling(Side::First, pairing, sq("e1"), sq("g1"), &foreign_rook).is_none()
        );
        let foreign_king = board(&[("e1", "K^'"), ("h1", "+R")]);
        assert!(
            resolve_castling(Side::First, pairing, sq("e1"), sq("g1"), &foreign_king).is_none()
        );

        // Between two variants of one style the marker is silent (as on the
        // Jade King of an ōgi composition): a chess King so marked castles
        // as the King it spells.
        let chess = VariantAssignment::mirror(Variant::Chess);
        let marked = board(&[("e8", "k^'"), ("h8", "+r")]);
        assert!(resolve_castling(Side::Second, chess, sq("e8"), sq("g8"), &marked).is_some());
    }

    #[test]
    fn a_token_whose_markers_no_table_lists_does_not_castle() {
        let chess = VariantAssignment::mirror(Variant::Chess);
        let castles = |king: &'static str, rook: &'static str| {
            let squares = [("e1", king), ("h1", rook)];
            resolve_castling(Side::First, chess, sq("e1"), sq("g1"), board(&squares)).is_some()
        };
        assert!(castles("K^", "+R"));
        // A royal without its terminal marker, or enhanced, is no King; a
        // Rook bearing the terminal marker is no Rook.
        assert!(!castles("K", "+R"));
        assert!(!castles("+K^", "+R"));
        assert!(!castles("K^", "+R^"));
        // A royal marked in check does not castle, attacked or not: castling
        // is listed under its plain key only.
        assert!(!castles("-K^", "+R"));
    }
}
