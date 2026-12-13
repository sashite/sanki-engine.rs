//! Attack detection — the **heart of check detection**.
//!
//! Three readings of one relation, from the coarsest to the finest:
//!
//! - [`is_attacked`] — "is `target` attacked by at least one piece of side
//!   `by`?". Short-circuits on the first attacker; this is the check test.
//! - [`attackers_of`] — *which* pieces of side `by` attack `target`. Scans the
//!   whole board, so it costs more than [`is_attacked`] and answers more: a
//!   caller that must count the attackers, or read their kinds, needs this one
//!   (a double check is two attackers, a smothered mate is one and it is a
//!   Knight).
//! - [`attacks_from`] — does the piece standing on `from` attack `target`. The
//!   binary relation the other two are built on, for a caller that already
//!   knows which piece it is asking about.
//!
//! All three ignore the occupant of `target`: a square is attacked whatever
//! stands on it, including a piece of the attacker's own side. That is what
//! makes [`attacks_from`] answer "does this piece **defend** that one".
//!
//! Beside the attack stands the **face** (*Kernel — Sanki* §I.3, A1′):
//! [`is_faced`] — "does a royal of side `by` that has the face stand on the
//! file or the rank of `target`, every square between them empty?". The face
//! is no movement and no capture: it is the second way a square is
//! **threatened**, and [`is_threatened`] — attacked or faced — is the relation
//! check, royal safety and castling read. Nothing else reads the face, save
//! the `+` of the royal that gives it ([`gives_face`]; §I.7, A2).
//!
//! The module is **decoupled from `Position`**: it receives a `piece_at` closure
//! and the pairing's variants, which makes it pure and directly testable.
//! Callers (check detection, castling legality, *uchifuzume*) provide
//! `|s| position.piece_at(s)`, `position.variants()` and `by`.
//!
//! The dispatch relies on each piece's [`Kind`] — the variant of its **style**,
//! its type letter (canonical uppercase), whether it is native or foreign, and
//! its markers — building on the already-verified geometric components. The kind is resolved
//! **per piece** ([`Kind::of_piece`]): a piece bearing the derivation marker,
//! between two different variants, is read in the other side's table although
//! it attacks *for* its own side — and attacks nothing when that table does not
//! list it, as is the case of every such token but one: the Prisoner, `F'` in
//! the camp that faces xiongqi.
//!
//! | Token | Piece (variant) | Attack |
//! |-------|-----------------|--------|
//! | `K` | King (chess/ōgi/xiongqi) | one step (8 directions) |
//! | `Q` | Queen (chess) | 8-direction slide |
//! | `R` | Rook / Chariot | orthogonal slide |
//! | `B` | Bishop (chess/ōgi) | diagonal slide |
//! | `N` | Knight (chess) | the eight L-leaps |
//! | `E` | Empress (xiongqi) | diagonal slide + the eight L-leaps |
//! | `B` | Bear (xiongqi) | one diagonal step, or two over an empty eye |
//! | `H` | Horse (xiongqi) | the eight L-leaps, each through an empty leg |
//! | `C` | Cannon (xiongqi) | orthogonally, beyond exactly one screen |
//! | `P`, `F`, `S` | Pawn, Fu, Soldier | variant-specific capture pattern — the Soldier's sideways capture under `+S` alone |
//! | `G`, `+F`, `+S`, `+N`, `+L` | Gold General and its like (ōgi) | one step, six directions (side-dependent) |
//! | `S` | Silver General (ōgi) | one step, five directions (side-dependent) |
//! | `F'` | Prisoner (xiongqi style, in the other camp) | as the Silver General, forward being its own side's |
//! | `N` | Knight (ōgi) | two forward leaps |
//! | `L` | Lance (ōgi) | forward slide |
//! | `+R` | Dragon (ōgi) | orthogonal slide + diagonal step |
//! | `+B` | Horse (ōgi) | diagonal slide + orthogonal step |
//! | `+G` | Free Gold (ōgi) | slide, the Gold General's six directions |
//!
//! A token its variant's table does not list attacks nothing, and has no face.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::VariantAssignment;
use crate::movement::kind::Kind;
use crate::movement::{
    cannon, foot_soldier, gold_directions, lame, lance_direction, leaper, ogi_knight_offsets,
    silver_directions, slider, stepper, Occupancy,
};

/// True if `target` is attacked by at least one piece of side `by` in the
/// position described by `piece_at`, each piece attacking by the variant of
/// its style under `variants`.
#[must_use]
pub fn is_attacked(
    target: Square,
    by: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    // Occupancy relative to the attacker: any piece, friendly or enemy, blocks a
    // slider (the target square itself is not tested by the components).
    let occupancy = |s: Square| Occupancy::of(piece_at(s).map(Piece::side), by);
    Square::all().any(|from| match piece_at(from) {
        Some(piece) if piece.belongs_to(by) => {
            piece_attacks(variants, piece, by, from, target, &occupancy)
        }
        _ => false,
    })
}

/// The squares holding a piece of side `by` that attacks `target`, in board
/// order, each piece attacking by the variant of its style under `variants`.
///
/// The set [`is_attacked`] only reports the emptiness of. Use it where the
/// *number* of attackers or their *kinds* decide the answer; prefer
/// [`is_attacked`] where only "any at all" matters, since this one has no early
/// exit.
///
/// The occupant of `target` is not tested, so an attacker of a square held by
/// its own side is listed: `attackers_of(b, side, …).contains(&a)` reads as
/// "`a` defends `b`".
#[must_use]
pub fn attackers_of(
    target: Square,
    by: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Vec<Square> {
    let occupancy = |s: Square| Occupancy::of(piece_at(s).map(Piece::side), by);
    Square::all()
        .filter(|&from| match piece_at(from) {
            Some(piece) if piece.belongs_to(by) => {
                piece_attacks(variants, piece, by, from, target, &occupancy)
            }
            _ => false,
        })
        .collect()
}

/// True if `target` is **faced** by side `by` (*Kernel — Sanki* §I.3, A1′): a
/// royal of `by` whose variant gives it the face ([`Variant::face`] — the
/// xiongqi King) stands on the file or on the rank of `target`, every square
/// strictly between the two being empty.
///
/// The face is not an attack: it captures nothing, gives no destination, and
/// has no entry in the movement tables. It counts where a rule says
/// *threatened* ([`is_threatened`]) and nowhere else. As for the attack, the
/// occupant of `target` is not tested.
///
/// [`Variant::face`]: crate::domain::variant::Variant::face
#[must_use]
pub fn is_faced(
    target: Square,
    by: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    // No royal of either style has the face in this pairing: nothing to
    // walk.
    if variants.first.face().is_empty() && variants.second.face().is_empty() {
        return false;
    }
    // The first piece met along each of the four lines from `target`.
    slider::ORTHOGONAL.iter().any(|&(df, dr)| {
        let mut sq = target;
        while let Some(next) = sq.offset(df, dr) {
            if let Some(piece) = piece_at(next) {
                return piece.belongs_to(by) && has_face(piece, variants);
            }
            sq = next;
        }
        false
    })
}

/// Whether `piece` is a royal that has the face: a token the variant of its
/// style lists ([`Kind::of_piece`]) as a royal, of a letter that variant gives
/// the face — whatever its state marker: the xiongqi King has it written
/// `K^`, `-K^` or `+K^`.
fn has_face(piece: Piece, variants: VariantAssignment) -> bool {
    piece.is_royal()
        && variants
            .variant_of_piece(piece)
            .face()
            .contains(&piece.kind_letter())
        && Kind::of_piece(piece, variants).is_some_and(Kind::is_royal)
}

/// True if the piece standing on `from` **gives the check of the face**
/// (*Kernel — Sanki* §I.7, A2): it is a royal that has the face
/// ([`Variant::face`]), and a piece of the other side marked `^` stands on its
/// file or on its rank, every square strictly between the two being empty.
///
/// This is the face read from the royal that gives it — the relation its `+`
/// marker writes —, where [`is_faced`] reads it from the square that receives
/// it. False if `from` is empty.
///
/// [`Variant::face`]: crate::domain::variant::Variant::face
#[must_use]
pub fn gives_face(
    from: Square,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    let Some(royal) = piece_at(from) else {
        return false;
    };
    if !has_face(royal, variants) {
        return false;
    }
    // The first piece met along each of the four lines from the royal.
    slider::ORTHOGONAL.iter().any(|&(df, dr)| {
        let mut sq = from;
        while let Some(next) = sq.offset(df, dr) {
            if let Some(piece) = piece_at(next) {
                return !piece.belongs_to(royal.side()) && piece.is_royal();
            }
            sq = next;
        }
        false
    })
}

/// True if `target` is **threatened** by side `by` (*Kernel — Sanki* §I.3):
/// [attacked](is_attacked) or [faced](is_faced). Every rule that mentions
/// check or the safety of a royal is phrased in this relation — the check
/// marker (A2), the squares a castling royal stands on (A5) and royal safety
/// (A6).
#[must_use]
pub fn is_threatened(
    target: Square,
    by: Side,
    variants: VariantAssignment,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    is_faced(target, by, variants, &piece_at) || is_attacked(target, by, variants, &piece_at)
}

/// True if the piece standing on `from` attacks `target`; false if `from` is
/// empty.
///
/// The piece attacks by the variant of its style under `variants`
/// ([`VariantAssignment::variant_of_piece`]) — never by the active side's:
/// the letter alone does not settle the geometry, and the pairing does.
#[must_use]
pub fn attacks_from(
    from: Square,
    variants: VariantAssignment,
    target: Square,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> bool {
    match piece_at(from) {
        Some(piece) => {
            let side = piece.side();
            let occupancy = |s: Square| Occupancy::of(piece_at(s).map(Piece::side), side);
            piece_attacks(variants, piece, side, from, target, &occupancy)
        }
        None => false,
    }
}

/// True if `piece` (of side `side`) placed on `from` attacks `target`, the
/// piece being what the pairing says it is ([`Kind::of_piece`]).
fn piece_attacks(
    variants: VariantAssignment,
    piece: Piece,
    side: Side,
    from: Square,
    target: Square,
    occupancy: &impl Fn(Square) -> Occupancy,
) -> bool {
    let Some(kind) = Kind::of_piece(piece, variants) else {
        // Not listed by the variant of its style: attacks nothing.
        return false;
    };
    let variant = variants.variant_of_piece(piece);
    match kind {
        // King (chess/ōgi/xiongqi): one step in the eight adjacent directions.
        // The xiongqi King's face is not an attack ([`is_faced`]).
        Kind::King => stepper::attacks(from, &stepper::KING, target),
        // Queen (chess).
        Kind::Queen => slider::attacks(from, &slider::OCTILINEAR, target, occupancy),
        // Rook (chess/ōgi) / Chariot (xiongqi).
        Kind::Rook => slider::attacks(from, &slider::ORTHOGONAL, target, occupancy),
        // Bishop (chess/ōgi).
        Kind::Bishop => slider::attacks(from, &slider::DIAGONAL, target, occupancy),
        // Knight (chess), never blocked.
        Kind::Knight => leaper::attacks(from, &leaper::KNIGHT, target),
        // Empress (xiongqi): Bishop + chess Knight.
        Kind::Empress => {
            slider::attacks(from, &slider::DIAGONAL, target, occupancy)
                || leaper::attacks(from, &leaper::KNIGHT, target)
        }
        // Bear (xiongqi): one diagonal step, or two over an empty eye.
        Kind::Bear => {
            stepper::attacks(from, &slider::DIAGONAL, target)
                || lame::attacks(from, &lame::BEAR_FAR, target, occupancy)
        }
        // Horse (xiongqi): blocked on its leg.
        Kind::XiongqiHorse => lame::attacks(from, &lame::HORSE, target, occupancy),
        // Cannon (xiongqi): beyond exactly one screen — its slide onto empty
        // squares attacks nothing.
        Kind::Cannon => cannon::attacks(from, target, occupancy),
        // Foot-soldier: capture pattern specific to the variant.
        Kind::FootSoldier => {
            foot_soldier::attacks(variant, side, from, piece.is_enhanced(), target)
        }
        // Gold General (ōgi) and the pieces promoted to its movement.
        Kind::Gold => stepper::attacks(from, &gold_directions(side), target),
        // Silver General (ōgi).
        Kind::Silver => stepper::attacks(from, &silver_directions(side), target),
        // Lance (ōgi): straight forward, blockable.
        Kind::Lance => slider::attacks(from, &lance_direction(side), target, occupancy),
        // The ōgi Knight, never blocked.
        Kind::OgiKnight => leaper::attacks(from, &ogi_knight_offsets(side), target),
        // Dragon (ōgi): the Rook's slide, and one step diagonally.
        Kind::Dragon => {
            slider::attacks(from, &slider::ORTHOGONAL, target, occupancy)
                || stepper::attacks(from, &slider::DIAGONAL, target)
        }
        // Horse (ōgi): the Bishop's slide, and one step orthogonally.
        Kind::Horse => {
            slider::attacks(from, &slider::DIAGONAL, target, occupancy)
                || stepper::attacks(from, &slider::ORTHOGONAL, target)
        }
        // Free Gold (ōgi): slides in the Gold General's six directions.
        Kind::FreeGold => slider::attacks(from, &gold_directions(side), target, occupancy),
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

    use super::{attackers_of, attacks_from, gives_face, is_attacked, is_faced, is_threatened};
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    /// The same-variant pairings these tests are played in.
    const CHESS: VariantAssignment = VariantAssignment::mirror(Variant::Chess);
    const OGI: VariantAssignment = VariantAssignment::mirror(Variant::Ogi);
    const XIONGQI: VariantAssignment = VariantAssignment::mirror(Variant::Xiongqi);

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    /// Builds a piece from its EPIN token (e.g. `"R"`, `"k^"`, `"+P"`).
    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN"))
    }

    /// Immutable board described by a `(square, token)` list.
    fn board<'a>(squares: &'a [(&'a str, &'a str)]) -> impl Fn(Square) -> Option<Piece> + 'a {
        move |s| {
            squares
                .iter()
                .find(|(name, _)| sq(name) == s)
                .map(|(_, tok)| piece(tok))
        }
    }

    #[test]
    fn rook_attacks_in_line_but_blocked() {
        // White rook on a1; target a8. Clear line -> attack.
        let b = board(&[("a1", "R")]);
        assert!(is_attacked(sq("a8"), Side::First, CHESS, &b));
        // A blocker on a4 (whatever the side) cuts the attack beyond it.
        let b2 = board(&[("a1", "R"), ("a4", "p")]);
        assert!(!is_attacked(sq("a8"), Side::First, CHESS, &b2));
        assert!(is_attacked(sq("a4"), Side::First, CHESS, &b2)); // captures the blocker
    }

    #[test]
    fn queen_attacks_all_eight_directions() {
        let b = board(&[("d4", "Q")]);
        assert!(is_attacked(sq("d8"), Side::First, CHESS, &b)); // orthogonal
        assert!(is_attacked(sq("a1"), Side::First, CHESS, &b)); // diagonal
        assert!(!is_attacked(sq("e6"), Side::First, CHESS, &b)); // neither line
    }

    #[test]
    fn bishop_attacks_diagonally_only() {
        let b = board(&[("d4", "B")]);
        assert!(is_attacked(sq("a1"), Side::First, CHESS, &b)); // diagonal
        assert!(is_attacked(sq("h8"), Side::First, CHESS, &b)); // diagonal
        assert!(!is_attacked(sq("d8"), Side::First, CHESS, &b)); // not orthogonal
    }

    #[test]
    fn knight_leaps_over() {
        let b = board(&[("d4", "N"), ("d5", "p"), ("d3", "p")]);
        assert!(is_attacked(sq("e6"), Side::First, CHESS, &b));
        assert!(is_attacked(sq("f5"), Side::First, CHESS, &b));
        assert!(!is_attacked(sq("d6"), Side::First, CHESS, &b));
    }

    #[test]
    fn pawn_attacks_diagonally_not_straight() {
        let b = board(&[("e4", "P")]);
        assert!(is_attacked(sq("d5"), Side::First, CHESS, &b));
        assert!(is_attacked(sq("f5"), Side::First, CHESS, &b));
        assert!(!is_attacked(sq("e5"), Side::First, CHESS, &b));
    }

    #[test]
    fn king_attacks_adjacent_squares() {
        let b = board(&[("e4", "K^")]);
        assert!(is_attacked(sq("e5"), Side::First, CHESS, &b));
        assert!(is_attacked(sq("d3"), Side::First, CHESS, &b));
        assert!(!is_attacked(sq("e6"), Side::First, CHESS, &b));
    }

    #[test]
    fn a_foreign_token_no_table_lists_attacks_nothing() {
        // Chess (first) against ōgi (second). A first-side token bearing the
        // derivation marker is a piece of the ōgi style standing in the chess
        // camp — `j:F`, `j:R`, `j:P` — and the ōgi table lists no such
        // piece: sharing a letter with
        // a Fu, a Rook or a Pawn does not make it one.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        for token in ["F'", "R'", "P'", "+P'", "K^'"] {
            let squares = [("e4", token)];
            let b = board(&squares);
            for target in Square::all() {
                assert!(
                    !is_attacked(target, Side::First, pairing, &b),
                    "{token} {target}"
                );
                assert!(
                    !is_attacked(target, Side::Second, pairing, &b),
                    "{token} {target}"
                );
                assert!(!attacks_from(sq("e4"), pairing, target, &b), "{token}");
            }
        }
        // The bare tokens beside them are the chess pieces they spell.
        let b = board(&[("e4", "R"), ("b4", "P")]);
        assert!(is_attacked(sq("e8"), Side::First, pairing, &b));
        assert!(is_attacked(sq("a5"), Side::First, pairing, &b));
        assert_eq!(
            attackers_of(sq("e8"), Side::First, pairing, &b),
            vec![sq("e4")]
        );
    }

    #[test]
    fn the_prisoner_attacks_the_five_squares_of_a_silver_general() {
        // Ōgi (first) against xiongqi (second): `F'` is the Prisoner — the
        // one foreign token a table lists —, and attacks straight forward
        // and on the four diagonals, forward being its own side's.
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        let squares = [("d4", "F'")];
        let b = board(&squares);
        for target in Square::all() {
            let expected = ["c5", "d5", "e5", "c3", "e3"].contains(&target.to_string().as_str());
            assert_eq!(
                is_attacked(target, Side::First, pairing, &b),
                expected,
                "{target}"
            );
            assert_eq!(attacks_from(sq("d4"), pairing, target, &b), expected);
            assert!(!is_attacked(target, Side::Second, pairing, &b), "{target}");
        }
        // Ōgi second: forward is toward rank 1.
        let pairing = VariantAssignment::new(Variant::Xiongqi, Variant::Ogi);
        let squares = [("d4", "f'")];
        let b = board(&squares);
        for target in Square::all() {
            let expected = ["c3", "d3", "e3", "c5", "e5"].contains(&target.to_string().as_str());
            assert_eq!(
                is_attacked(target, Side::Second, pairing, &b),
                expected,
                "{target}"
            );
        }
        // The Fu beside it attacks one square.
        let pairing = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        let squares = [("d4", "F")];
        let b = board(&squares);
        assert!(is_attacked(sq("d5"), Side::First, pairing, &b));
        assert!(!is_attacked(sq("c5"), Side::First, pairing, &b));
    }

    #[test]
    fn a_letter_outside_its_variants_vocabulary_attacks_nothing() {
        // A bare `F` in a chess camp is no chess piece: it has no entry in the
        // chess table, and so no attack.
        let pairing = VariantAssignment::new(Variant::Chess, Variant::Ogi);
        let b = board(&[("e4", "F")]);
        for target in Square::all() {
            assert!(!is_attacked(target, Side::First, pairing, &b), "{target}");
        }
    }

    #[test]
    fn a_token_whose_markers_no_table_lists_attacks_nothing() {
        // A letter of the vocabulary under a state or a terminal marker no
        // rule produces on that piece is not that piece.
        for token in ["+Q", "-Q", "Q^", "+N", "B^", "K", "+K^", "R^", "P^"] {
            let squares = [("e4", token)];
            let b = board(&squares);
            for target in Square::all() {
                assert!(!is_attacked(target, Side::First, CHESS, &b), "{token}");
            }
        }
        // The markers a rule does produce leave the attack as it is.
        for token in ["+R", "-R", "R"] {
            let squares = [("e4", token)];
            assert!(is_attacked(sq("e8"), Side::First, CHESS, board(&squares)));
        }
        let squares = [("e4", "-K^")];
        assert!(is_attacked(sq("d5"), Side::First, CHESS, board(&squares)));
    }

    #[test]
    fn the_marker_is_silent_between_two_variants_of_one_style() {
        // The Jade King of an ōgi composition attacks as the King it is.
        let ogi = OGI;
        let jade = board(&[("e5", "k^'")]);
        let plain = board(&[("e5", "k^")]);
        for target in Square::all() {
            assert_eq!(
                is_attacked(target, Side::Second, ogi, &jade),
                is_attacked(target, Side::Second, ogi, &plain),
                "{target}"
            );
        }
        assert!(is_attacked(sq("d4"), Side::Second, ogi, &jade));
    }

    // --- Xiongqi ------------------------------------------------------------

    #[test]
    fn xiongqi_king_attacks_one_step_and_nothing_at_range() {
        // The King attacks its eight neighbours, as the chess King: the
        // capture at Chariot range of the earlier General is gone, and the
        // face is no attack.
        let b = board(&[("e1", "K^")]);
        assert!(is_attacked(sq("e2"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("d2"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("e8"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("e3"), Side::First, XIONGQI, &b));
        assert!(attackers_of(sq("e8"), Side::First, XIONGQI, &b).is_empty());
    }

    #[test]
    fn empress_combines_bishop_and_chess_knight() {
        let b = board(&[("d4", "E")]);
        assert!(is_attacked(sq("h8"), Side::First, XIONGQI, &b)); // bishop
        assert!(is_attacked(sq("e6"), Side::First, XIONGQI, &b)); // knight
        assert!(!is_attacked(sq("d8"), Side::First, XIONGQI, &b)); // no chariot
        assert!(!is_attacked(sq("d5"), Side::First, XIONGQI, &b));
        // The leap is never blocked; the slide is.
        let b = board(&[("d4", "E"), ("d5", "s"), ("e5", "s")]);
        assert!(is_attacked(sq("e6"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("c6"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("f6"), Side::First, XIONGQI, &b));
    }

    #[test]
    fn bear_attacks_two_squares_at_most_over_an_empty_eye() {
        let b = board(&[("d4", "B")]);
        assert!(is_attacked(sq("e5"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("f6"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("g7"), Side::First, XIONGQI, &b));
        let b = board(&[("d4", "B"), ("e5", "s")]);
        assert!(is_attacked(sq("e5"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("f6"), Side::First, XIONGQI, &b));
        // The same letter in a chess camp is a Bishop, and reaches g7.
        let b = board(&[("d4", "B")]);
        assert!(is_attacked(sq("g7"), Side::First, CHESS, &b));
    }

    #[test]
    fn horse_attacks_through_an_empty_leg() {
        let b = board(&[("e4", "H")]);
        assert!(is_attacked(sq("f6"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("c3"), Side::First, XIONGQI, &b));
        let b = board(&[("e4", "H"), ("e5", "+S")]);
        assert!(!is_attacked(sq("f6"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("d6"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("g5"), Side::First, XIONGQI, &b));
    }

    #[test]
    fn cannon_attacks_beyond_exactly_one_screen() {
        // Alone on its line it attacks nothing: its slide is no attack.
        let b = board(&[("b2", "C")]);
        for target in Square::all() {
            assert!(!is_attacked(target, Side::First, XIONGQI, &b), "{target}");
        }
        // One screen, of either side: every square beyond it, up to and
        // including the next piece.
        for screen in ["S", "s"] {
            let squares = [("b2", "C"), ("b5", screen), ("b7", "h")];
            let b = board(&squares);
            assert!(!is_attacked(sq("b3"), Side::First, XIONGQI, &b));
            assert!(!is_attacked(sq("b4"), Side::First, XIONGQI, &b));
            assert!(is_attacked(sq("b6"), Side::First, XIONGQI, &b));
            assert!(is_attacked(sq("b7"), Side::First, XIONGQI, &b));
            assert!(
                !is_attacked(sq("b8"), Side::First, XIONGQI, &b),
                "two screens"
            );
            assert_eq!(
                names(&attackers_of(sq("b7"), Side::First, XIONGQI, &b))
                    .iter()
                    .filter(|s| *s == "b2")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn soldier_attacks_ahead_and_aside_past_the_river() {
        // Past the river the Soldier is written `+S`.
        let b = board(&[("e4", "S"), ("c5", "+S"), ("g8", "+S")]);
        assert!(is_attacked(sq("e5"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("d4"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("b5"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("d5"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("c6"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("f8"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("h8"), Side::First, XIONGQI, &b));
        assert!(
            !is_attacked(sq("d6"), Side::First, XIONGQI, &b),
            "never diagonally"
        );
        assert!(
            !is_attacked(sq("e3"), Side::First, XIONGQI, &b),
            "never backward"
        );
        // The sideways capture is the possibility of the token, not of the
        // rank (*Kernel — Sanki* §I.3, A1): a Soldier written `S` attacks
        // ahead alone wherever it stands, and one written `+S` aside too —
        // which is why the river marker is recomposed before any marker
        // that reads an attack.
        let b = board(&[("c5", "S"), ("e3", "+S")]);
        assert!(is_attacked(sq("c6"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("b5"), Side::First, XIONGQI, &b));
        assert!(!is_attacked(sq("d5"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("d3"), Side::First, XIONGQI, &b));
        assert!(is_attacked(sq("f3"), Side::First, XIONGQI, &b));
        // A token no table lists attacks nothing.
        let b = board(&[("c5", "-S")]);
        assert!(!is_attacked(sq("c6"), Side::First, XIONGQI, &b));
    }

    // --- The face (A1′) -----------------------------------------------------

    /// The pairing in which the face is one-sided: xiongqi first, chess second.
    const XIONGQI_CHESS: VariantAssignment =
        VariantAssignment::new(Variant::Xiongqi, Variant::Chess);

    #[test]
    fn the_face_runs_along_the_open_file_and_rank_at_any_distance() {
        let b = board(&[("d4", "K^")]);
        for target in Square::all() {
            let on_a_line = target != sq("d4")
                && (target.file() == sq("d4").file() || target.rank() == sq("d4").rank());
            assert_eq!(
                is_faced(target, Side::First, XIONGQI_CHESS, &b),
                on_a_line,
                "{target}"
            );
            // Not on a diagonal, and never for the other side.
            assert!(!is_faced(target, Side::Second, XIONGQI_CHESS, &b));
        }
    }

    #[test]
    fn a_piece_of_either_side_closes_the_face() {
        for blocker in ["S", "p"] {
            let squares = [("e1", "K^"), ("e4", blocker)];
            let b = board(&squares);
            assert!(is_faced(sq("e2"), Side::First, XIONGQI_CHESS, &b));
            assert!(is_faced(sq("e3"), Side::First, XIONGQI_CHESS, &b));
            // The square of the blocker itself is faced: its occupant is not
            // tested, as for an attack.
            assert!(is_faced(sq("e4"), Side::First, XIONGQI_CHESS, &b));
            assert!(!is_faced(sq("e5"), Side::First, XIONGQI_CHESS, &b));
            assert!(!is_faced(sq("e8"), Side::First, XIONGQI_CHESS, &b));
        }
    }

    #[test]
    fn the_face_is_a_threat_and_not_an_attack() {
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert!(is_faced(sq("e8"), Side::First, XIONGQI_CHESS, &b));
        assert!(!is_attacked(sq("e8"), Side::First, XIONGQI_CHESS, &b));
        assert!(is_threatened(sq("e8"), Side::First, XIONGQI_CHESS, &b));
        assert!(attackers_of(sq("e8"), Side::First, XIONGQI_CHESS, &b).is_empty());
        assert!(!attacks_from(sq("e1"), XIONGQI_CHESS, sq("e8"), &b));
        // A square is threatened when it is attacked, too.
        assert!(is_threatened(sq("d2"), Side::First, XIONGQI_CHESS, &b));
        assert!(!is_threatened(sq("c3"), Side::First, XIONGQI_CHESS, &b));
    }

    #[test]
    fn only_a_royal_whose_variant_lists_it_has_the_face() {
        // One-sided against chess: the chess King faces nothing.
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert!(!is_faced(sq("e1"), Side::Second, XIONGQI_CHESS, &b));
        assert!(!is_threatened(sq("e1"), Side::Second, XIONGQI_CHESS, &b));
        // Nor does an ōgi King, in either seat.
        let ogi_xiongqi = VariantAssignment::new(Variant::Ogi, Variant::Xiongqi);
        assert!(!is_faced(sq("e8"), Side::First, ogi_xiongqi, &b));
        assert!(is_faced(sq("e1"), Side::Second, ogi_xiongqi, &b));
        // Mutual between two xiongqi Kings.
        assert!(is_faced(sq("e8"), Side::First, XIONGQI, &b));
        assert!(is_faced(sq("e1"), Side::Second, XIONGQI, &b));
        // No face at all between chess and ōgi, in any pairing of the two.
        for pairing in [
            CHESS,
            OGI,
            VariantAssignment::new(Variant::Chess, Variant::Ogi),
            VariantAssignment::new(Variant::Ogi, Variant::Chess),
        ] {
            for target in Square::all() {
                for side in [Side::First, Side::Second] {
                    assert!(!is_faced(target, side, pairing, &b), "{target}");
                }
            }
        }
        // No other xiongqi piece has it — a Chariot attacks along the file,
        // which is another relation —, nor does a token the table does not
        // list: a King without `^`, under either state.
        for token in ["R", "C", "E", "S", "+S", "K", "+K", "-K"] {
            let squares = [("e1", token)];
            let b = board(&squares);
            assert!(!is_faced(sq("e8"), Side::First, XIONGQI, &b), "{token}");
        }
        // The King has its face whatever its state marker: in check, and
        // giving the check of the face.
        for token in ["K^", "-K^", "+K^"] {
            let squares = [("e1", token)];
            let b = board(&squares);
            assert!(is_faced(sq("e8"), Side::First, XIONGQI, &b), "{token}");
        }
    }

    #[test]
    fn a_royal_gives_the_face_to_the_enemy_royal_alone() {
        // The xiongqi King e1 and the chess King e8 on the open file: the
        // xiongqi King gives the face, the chess King — which has none —
        // does not.
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert!(gives_face(sq("e1"), XIONGQI_CHESS, &b));
        assert!(!gives_face(sq("e8"), XIONGQI_CHESS, &b));
        // Along a rank; and whatever the two state markers.
        let b = board(&[("a4", "-K^"), ("h4", "+k^")]);
        assert!(gives_face(sq("a4"), XIONGQI_CHESS, &b));
        // Between two xiongqi Kings it is mutual.
        let b = board(&[("e1", "K^"), ("e8", "k^")]);
        assert!(gives_face(sq("e1"), XIONGQI, &b));
        assert!(gives_face(sq("e8"), XIONGQI, &b));
        // A piece between them, of either side, and the face is given to
        // no one: it is given to a royal, not to the piece that stands first
        // on the line, and not to an empty line.
        for blocker in ["R", "r", "S", "p"] {
            let squares = [("e1", "K^"), ("e4", blocker), ("e8", "k^")];
            assert!(
                !gives_face(sq("e1"), XIONGQI_CHESS, board(&squares)),
                "{blocker}"
            );
        }
        let b = board(&[("e1", "K^"), ("e8", "r"), ("d8", "k^")]);
        assert!(!gives_face(sq("e1"), XIONGQI_CHESS, &b));
        let b = board(&[("e1", "K^")]);
        assert!(!gives_face(sq("e1"), XIONGQI_CHESS, &b));
        // Never to a royal of its own side, never diagonally, and never from
        // a square that holds no royal with the face.
        let b = board(&[("e1", "K^"), ("e8", "K^"), ("h4", "k^")]);
        assert!(!gives_face(sq("e1"), XIONGQI_CHESS, &b));
        let b = board(&[("a1", "K^"), ("h8", "k^")]);
        assert!(!gives_face(sq("a1"), XIONGQI_CHESS, &b));
        let b = board(&[("e1", "R"), ("e8", "k^")]);
        assert!(!gives_face(sq("e1"), XIONGQI_CHESS, &b));
        assert!(!gives_face(sq("e4"), XIONGQI_CHESS, &b));
        // No chess or ōgi King gives it.
        for pairing in [
            VariantAssignment::mirror(Variant::Chess),
            VariantAssignment::mirror(Variant::Ogi),
            VariantAssignment::new(Variant::Chess, Variant::Ogi),
        ] {
            let b = board(&[("e1", "K^"), ("e8", "k^")]);
            assert!(!gives_face(sq("e1"), pairing, &b));
            assert!(!gives_face(sq("e8"), pairing, &b));
        }
    }

    #[test]
    fn a_xiongqi_piece_attacks_exactly_where_it_captures() {
        // Every xiongqi piece captures where it attacks — the Cannon over its
        // screen, the Horse through its leg, the Bear through its eye, the
        // Soldier aside under its river marker: on any board, what a piece
        // attacks is what the generator lets it take.
        use crate::movement::generate::piece_destinations;

        let mut seed: u32 = 0x85EB_CA6B;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for token in ["K^", "-K^", "+K^", "E", "R", "B", "H", "C", "S", "+S"] {
            for lower in [false, true] {
                let token = if lower {
                    token.to_lowercase()
                } else {
                    token.to_owned()
                };
                let side = if lower { Side::Second } else { Side::First };
                for from in Square::all() {
                    let mut cells: Vec<(Square, Piece)> = vec![(from, piece(&token))];
                    for square in Square::all() {
                        if square != from && next() % 4 == 0 {
                            let blocker = if next() % 2 == 0 { "S" } else { "s" };
                            cells.push((square, piece(blocker)));
                        }
                    }
                    let b = |s: Square| cells.iter().find(|(c, _)| *c == s).map(|(_, p)| *p);
                    for target in Square::all() {
                        if target == from {
                            continue;
                        }
                        let enemy = if lower { piece("R") } else { piece("r") };
                        let with_target = |s: Square| if s == target { Some(enemy) } else { b(s) };
                        let occupancy = |s: Square| with_target(s).map(Piece::side);
                        let takes = piece_destinations(piece(&token), XIONGQI, from, occupancy)
                            .contains(&target);
                        assert_eq!(
                            attacks_from(from, XIONGQI, target, with_target),
                            takes,
                            "{token} {from} -> {target}"
                        );
                        assert_eq!(
                            attackers_of(target, side, XIONGQI, with_target).contains(&from),
                            takes,
                            "{token} {from} -> {target} (attackers_of)"
                        );
                    }
                }
            }
        }
    }

    /// Every piece ōgi fields, as a first-side token.
    const OGI_TOKENS: [&str; 15] = [
        "K^", "G", "S", "N", "L", "B", "R", "F", "+G", "+S", "+N", "+L", "+B", "+R", "+F",
    ];

    #[test]
    fn gold_mover_attacks_no_backward_diagonal() {
        // First's Tokin on e4: orthogonals + forward diagonals (e5 on the +rank side).
        for token in ["G", "+F", "+S", "+N", "+L"] {
            let squares = [("e4", token)];
            let b = board(&squares);
            assert!(is_attacked(sq("e5"), Side::First, OGI, &b), "{token}"); // forward
            assert!(is_attacked(sq("d5"), Side::First, OGI, &b), "{token}"); // forward diagonal
            assert!(is_attacked(sq("e3"), Side::First, OGI, &b), "{token}"); // orthogonal backward
            assert!(!is_attacked(sq("d3"), Side::First, OGI, &b), "{token}"); // backward diagonal: no
            assert!(!is_attacked(sq("e6"), Side::First, OGI, &b), "{token}"); // a step, no slide
        }
    }

    #[test]
    fn gold_mover_attacks_are_mirrored_for_the_second_side() {
        // Second's Tokin on e4: the vertical mirror — forward diagonals point
        // toward the lower ranks (d3, not d5).
        for token in ["g", "+f", "+s", "+n", "+l"] {
            let squares = [("e4", token)];
            let b = board(&squares);
            assert!(is_attacked(sq("e3"), Side::Second, OGI, &b), "{token}"); // forward
            assert!(is_attacked(sq("d3"), Side::Second, OGI, &b), "{token}"); // forward diagonal
            assert!(is_attacked(sq("e5"), Side::Second, OGI, &b), "{token}"); // orthogonal backward
            assert!(!is_attacked(sq("d5"), Side::Second, OGI, &b), "{token}"); // backward diagonal: no
        }
    }

    #[test]
    fn free_gold_attacks_in_line_where_the_gold_general_steps() {
        let b = board(&[("d4", "+G"), ("d6", "f")]);
        assert!(is_attacked(sq("h8"), Side::First, OGI, &b)); // forward diagonal, to the edge
        assert!(is_attacked(sq("a4"), Side::First, OGI, &b)); // orthogonal, to the edge
        assert!(is_attacked(sq("d6"), Side::First, OGI, &b)); // the blocker itself
        assert!(!is_attacked(sq("d7"), Side::First, OGI, &b)); // nothing beyond it
        assert!(!is_attacked(sq("c3"), Side::First, OGI, &b)); // backward diagonal: no
        assert!(!is_attacked(sq("a1"), Side::First, OGI, &b));
    }

    #[test]
    fn dragon_and_horse_add_one_step_to_their_slide() {
        let dragon = board(&[("d4", "+R")]);
        assert!(is_attacked(sq("d8"), Side::First, OGI, &dragon)); // rook
        assert!(is_attacked(sq("e5"), Side::First, OGI, &dragon)); // diagonal step
        assert!(!is_attacked(sq("f6"), Side::First, OGI, &dragon)); // no diagonal slide
        let horse = board(&[("d4", "+B")]);
        assert!(is_attacked(sq("h8"), Side::First, OGI, &horse)); // bishop
        assert!(is_attacked(sq("d5"), Side::First, OGI, &horse)); // orthogonal step
        assert!(!is_attacked(sq("d6"), Side::First, OGI, &horse)); // no orthogonal slide
    }

    #[test]
    fn silver_lance_and_ogi_knight_attack_forward() {
        let silver = board(&[("e4", "S")]);
        assert!(is_attacked(sq("e5"), Side::First, OGI, &silver));
        assert!(is_attacked(sq("d3"), Side::First, OGI, &silver)); // backward diagonal
        assert!(!is_attacked(sq("e3"), Side::First, OGI, &silver)); // not straight back
        assert!(!is_attacked(sq("d4"), Side::First, OGI, &silver)); // not sideways
        let lance = board(&[("e4", "l"), ("e2", "F")]);
        assert!(is_attacked(sq("e3"), Side::Second, OGI, &lance));
        assert!(is_attacked(sq("e2"), Side::Second, OGI, &lance));
        assert!(!is_attacked(sq("e1"), Side::Second, OGI, &lance)); // blocked
        assert!(!is_attacked(sq("e5"), Side::Second, OGI, &lance)); // never backward
        let knight = board(&[("e4", "N"), ("e5", "f"), ("d5", "f"), ("f5", "f")]);
        assert!(is_attacked(sq("d6"), Side::First, OGI, &knight)); // it leaps
        assert!(is_attacked(sq("f6"), Side::First, OGI, &knight));
        assert!(!is_attacked(sq("c5"), Side::First, OGI, &knight)); // not the chess Knight's
        assert!(!is_attacked(sq("d2"), Side::First, OGI, &knight)); // nor backward
    }

    #[test]
    fn an_ogi_piece_attacks_exactly_where_it_captures() {
        // Every ōgi piece captures as it moves: on any board, what a piece
        // attacks is what the generator lets it take.
        use crate::movement::generate::piece_destinations;

        let mut seed: u32 = 0x9E37_79B9;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        for token in OGI_TOKENS {
            for lower in [false, true] {
                let token = if lower {
                    token.to_lowercase()
                } else {
                    token.to_owned()
                };
                let side = if lower { Side::Second } else { Side::First };
                for from in Square::all() {
                    // A scattering of blockers of both sides around the piece.
                    let mut cells: Vec<(Square, Piece)> = vec![(from, piece(&token))];
                    for square in Square::all() {
                        if square != from && next() % 5 == 0 {
                            let blocker = if next() % 2 == 0 { "F" } else { "f" };
                            cells.push((square, piece(blocker)));
                        }
                    }
                    let b = |s: Square| cells.iter().find(|(c, _)| *c == s).map(|(_, p)| *p);
                    for target in Square::all() {
                        if target == from {
                            continue;
                        }
                        // The same board, an enemy standing on the target.
                        let enemy = if lower { piece("F") } else { piece("f") };
                        let with_target = |s: Square| if s == target { Some(enemy) } else { b(s) };
                        let occupancy = |s: Square| with_target(s).map(Piece::side);
                        let takes = piece_destinations(piece(&token), OGI, from, occupancy)
                            .contains(&target);
                        assert_eq!(
                            attacks_from(from, OGI, target, with_target),
                            takes,
                            "{token} {from} -> {target}"
                        );
                        assert_eq!(
                            attackers_of(target, side, OGI, with_target).contains(&from),
                            takes,
                            "{token} {from} -> {target} (attackers_of)"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_attacking_side_counts() {
        // An enemy rook (lowercase) does not attack on First's behalf.
        let b = board(&[("a1", "r")]);
        assert!(!is_attacked(sq("a8"), Side::First, CHESS, &b));
        assert!(is_attacked(sq("a8"), Side::Second, CHESS, &b));
    }

    // --- attackers_of ------------------------------------------------------

    fn names(squares: &[Square]) -> Vec<String> {
        squares.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn attackers_of_lists_every_attacker_and_only_them() {
        // Two rooks bear on e4: Re1 up the file, Ra4 along the rank. Rh4 is cut
        // off by the enemy pawn on f4. Nf6 leaps in. The enemy rook on e8 is
        // not First's. The friendly bishop on b8 runs b8-f4, missing e4.
        let b = board(&[
            ("e1", "R"),
            ("a4", "R"),
            ("h4", "R"),
            ("f4", "p"),
            ("f6", "N"),
            ("b8", "B"),
            ("e8", "r"),
        ]);
        let found = attackers_of(sq("e4"), Side::First, CHESS, &b);
        assert_eq!(names(&found), ["e1", "a4", "f6"]);
        assert!(is_attacked(sq("e4"), Side::First, CHESS, &b));
        // The side filter cuts both ways: Second's own rook bears down the file,
        // and Second's pawn on f4 bears away from e4, not onto it.
        let theirs = attackers_of(sq("e4"), Side::Second, CHESS, &b);
        assert_eq!(names(&theirs), ["e8"]);
    }

    #[test]
    fn attackers_of_counts_a_double_check() {
        // The discriminating case the count exists for: the royal on g8 is
        // attacked by the rook AND the knight, and by nothing else.
        let b = board(&[("g8", "k^"), ("g1", "R"), ("f6", "N"), ("a1", "K^")]);
        assert_eq!(attackers_of(sq("g8"), Side::First, CHESS, &b).len(), 2);
    }

    #[test]
    fn attackers_of_includes_a_defender_of_its_own_side() {
        // `defends` is this relation applied to an occupied square: the knight
        // on f6 attacks h7, where First's own rook stands.
        let b = board(&[("f6", "N"), ("h7", "R")]);
        let found = attackers_of(sq("h7"), Side::First, CHESS, &b);
        assert_eq!(names(&found), ["f6"]);
    }

    #[test]
    fn attackers_of_is_empty_exactly_when_is_attacked_is_false() {
        // The invariant that keeps the two readings from ever disagreeing,
        // checked on every square of a mixed board.
        let b = board(&[
            ("d4", "Q"),
            ("g1", "N"),
            ("c2", "P"),
            ("e5", "p"),
            ("h8", "k^"),
            ("b1", "K^"),
        ]);
        for target in Square::all() {
            for side in [Side::First, Side::Second] {
                assert_eq!(
                    is_attacked(target, side, CHESS, &b),
                    !attackers_of(target, side, CHESS, &b).is_empty(),
                    "disagreement on {target} for {side:?}"
                );
            }
        }
    }

    // --- attacks_from ------------------------------------------------------

    #[test]
    fn attacks_from_is_the_per_piece_relation() {
        let b = board(&[("a1", "R"), ("a4", "p"), ("h1", "R")]);
        assert!(attacks_from(sq("a1"), CHESS, sq("a4"), &b));
        assert!(!attacks_from(sq("a1"), CHESS, sq("a8"), &b));
        // The other rook reaches a1 along the rank — nothing between them.
        assert!(attacks_from(sq("h1"), CHESS, sq("a1"), &b));
    }

    #[test]
    fn attacks_from_an_empty_square_is_false() {
        let b = board(&[("a1", "R")]);
        assert!(!attacks_from(sq("d4"), CHESS, sq("d8"), &b));
    }

    #[test]
    fn attacks_from_ignores_the_target_occupant() {
        // A piece defends its own side's piece, and attacks the enemy's, by the
        // same relation.
        let b = board(&[("d4", "B"), ("f6", "P"), ("b6", "p")]);
        assert!(attacks_from(sq("d4"), CHESS, sq("f6"), &b));
        assert!(attacks_from(sq("d4"), CHESS, sq("b6"), &b));
    }

    #[test]
    fn attacks_from_reads_the_variant_of_the_piece_on_the_square() {
        // The one geometry the letter does not settle. A chess Pawn on e4 bears
        // on the two forward diagonals; an ōgi Fu bears straight ahead. Same
        // square, same side, different variant, disjoint answers — which is why
        // the parameter is the variant of THAT piece's side.
        let pawn = board(&[("e4", "P")]);
        assert!(attacks_from(sq("e4"), CHESS, sq("d5"), &pawn));
        assert!(!attacks_from(sq("e4"), CHESS, sq("e5"), &pawn));

        let fu = board(&[("e4", "F")]);
        assert!(attacks_from(sq("e4"), OGI, sq("e5"), &fu));
        assert!(!attacks_from(sq("e4"), OGI, sq("d5"), &fu));
    }

    #[test]
    fn attacks_from_agrees_with_attackers_of_on_every_pair() {
        // The two public readings are one relation: for every ordered pair of
        // squares, membership in `attackers_of` is `attacks_from`.
        let b = board(&[
            ("d4", "+G"),
            ("e6", "+F"),
            ("c3", "F"),
            ("b2", "N"),
            ("g3", "+B"),
            ("f2", "R"),
            ("g7", "b"),
            ("a8", "k^"),
            ("h1", "K^"),
        ]);
        for target in Square::all() {
            let listed = attackers_of(target, Side::First, OGI, &b);
            for from in Square::all() {
                let owned = b(from).is_some_and(|p| p.belongs_to(Side::First));
                let direct = owned && attacks_from(from, OGI, target, &b);
                assert_eq!(
                    listed.contains(&from),
                    direct,
                    "disagreement on {from} -> {target}"
                );
            }
        }
    }
}
