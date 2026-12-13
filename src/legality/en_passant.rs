//! En passant — detecting and resolving the captured square.
//!
//! En passant is **asymmetric** depending on the **capturer**'s variant:
//!
//! - **Pawn** (chess): captures **diagonally forward** onto the skipped square;
//! - **Soldier** (xiongqi) having crossed the river, `+S`: captures
//!   **sideways** onto the skipped square;
//! - **Fu** (ōgi): **never** captures en passant (it only captures straight).
//!
//! The **victim** is an enemy foot-soldier that just played the double step,
//! hence carrying the diminished `-` marker — a chess Pawn, `-P`: the ōgi Fu
//! and the xiongqi Soldier have no double step, hence are never victims. So
//! en passant occurs between two chess players, and one way between chess and
//! xiongqi — the Soldier takes the Pawn, never the reverse
//! (`interactions-chess-xiongqi.md` § En passant). The victim's square is
//! deduced uniformly: one rank **beyond** the destination square, in the
//! opponent's marching direction — `to.offset(0, forward(side.flip()))`.
//!
//! This module reads only the **geometry** and the **markers**; royal safety (the
//! capture must not expose one's own royal) is checked separately by
//! [`crate::legality::self_check`]. The `-` marker, moreover, is only set at
//! canonicalization when the capture is actually legal.

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::domain::variant::{Variant, VariantAssignment};
use crate::movement::forward;
use crate::movement::kind::Kind;

/// If side `side`'s foot-soldier move `from -> to` is a legal en-passant
/// capture in the pairing `variants`, returns the square of the **captured**
/// foot-soldier (distinct from `to`); otherwise `None`.
///
/// Conditions checked: `from` indeed carries a foot-soldier of `side`; `to` is
/// the skipped (empty) square; the geometry matches the capturer's mechanism —
/// that of `side`'s own variant; and the square behind `to` carries a
/// **diminished enemy** foot-soldier. Capturer and victim are foot-soldiers by
/// what the pairing says they are ([`Kind::of_piece`]), not by their letter: a
/// token its variant's table does not list captures nothing and is no victim.
#[must_use]
pub fn en_passant_capture(
    variants: VariantAssignment,
    side: Side,
    from: Square,
    to: Square,
    piece_at: impl Fn(Square) -> Option<Piece>,
) -> Option<Square> {
    let is_foot_soldier = |piece: Piece| Kind::of_piece(piece, variants) == Some(Kind::FootSoldier);
    // The capturer must be a foot-soldier of `side`.
    let mover = match piece_at(from) {
        Some(mover) if is_foot_soldier(mover) && mover.belongs_to(side) => mover,
        _ => return None,
    };
    // The capture occurs on the skipped square, which is empty.
    if piece_at(to).is_some() {
        return None;
    }
    // Geometry specific to the capturer's mechanism.
    let geometry_ok = match variants.variant_of(side) {
        // The ōgi Fu never captures en passant.
        Variant::Ogi => false,
        // Pawn: one diagonal forward step.
        Variant::Chess => is_diagonal_forward_step(side, from, to),
        // Soldier: one sideways step — the possibility of the Soldier past
        // its river, `+S` (*Kernel — Sanki* §I.3, A1; §I.7, A4). On any
        // position the engine itself produces the marker is there (the
        // Soldier stands on the rank of the skipped square — the Pawn's home
        // rank plus one —, which is past the river for it); a Soldier
        // written `S` has no sideways step, to capture en passant or
        // otherwise (rules-of-xiongqi §Illegal Moves).
        Variant::Xiongqi => is_sideways_step(from, to) && mover.is_enhanced(),
    };
    if !geometry_ok {
        return None;
    }
    // The victim sits one rank beyond `to`, in the opponent's marching direction,
    // and must be a diminished enemy foot-soldier.
    let captured = to.offset(0, forward(side.flip()))?;
    match piece_at(captured) {
        Some(victim)
            if victim.belongs_to(side.flip())
                && is_foot_soldier(victim)
                && victim.is_diminished() =>
        {
            Some(captured)
        }
        _ => None,
    }
}

/// True if `to` is reached from `from` by a diagonal forward step (the Pawn's
/// mechanism).
#[inline]
fn is_diagonal_forward_step(side: Side, from: Square, to: Square) -> bool {
    let fwd = forward(side);
    from.offset(-1, fwd) == Some(to) || from.offset(1, fwd) == Some(to)
}

/// True if `to` is reached from `from` by a one-square sideways step (the
/// Soldier's mechanism).
#[inline]
fn is_sideways_step(from: Square, to: Square) -> bool {
    from.offset(-1, 0) == Some(to) || from.offset(1, 0) == Some(to)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::en_passant_capture;
    use crate::domain::piece::Piece;
    use crate::domain::side::Side;
    use crate::domain::square::Square;
    use crate::domain::variant::{Variant, VariantAssignment};
    use sashite_epin::Identifier as Epin;

    const CHESS: VariantAssignment = VariantAssignment::mirror(Variant::Chess);
    const XIONGQI: VariantAssignment = VariantAssignment::mirror(Variant::Xiongqi);
    const CHESS_OGI: VariantAssignment = VariantAssignment::new(Variant::Chess, Variant::Ogi);
    const OGI_CHESS: VariantAssignment = VariantAssignment::new(Variant::Ogi, Variant::Chess);
    const XIONGQI_CHESS: VariantAssignment =
        VariantAssignment::new(Variant::Xiongqi, Variant::Chess);
    const CHESS_XIONGQI: VariantAssignment =
        VariantAssignment::new(Variant::Chess, Variant::Xiongqi);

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

    #[test]
    fn chess_pawn_diagonal_capture() {
        // White pawn e5; black pawn d5 having just played d7->d5 (`-p`).
        let b = board(&[("e5", "P"), ("d5", "-p")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::First, sq("e5"), sq("d6"), &b),
            Some(sq("d5"))
        );
    }

    #[test]
    fn chess_pawn_without_marker_refused() {
        // The black pawn is not diminished: no en-passant right.
        let b = board(&[("e5", "P"), ("d5", "p")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::First, sq("e5"), sq("d6"), &b),
            None
        );
    }

    #[test]
    fn chess_pawn_occupied_destination_refused() {
        // d6 occupied -> this would be an ordinary capture, not en passant.
        let b = board(&[("e5", "P"), ("d5", "-p"), ("d6", "n")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::First, sq("e5"), sq("d6"), &b),
            None
        );
    }

    #[test]
    fn no_en_passant_between_two_xiongqi_players() {
        // The Soldier never double-steps and never bears `-`: beside a
        // Soldier, whatever the token spells, a sideways step captures
        // nothing en passant.
        for victim in ["s", "-s", "+s"] {
            let squares = [("g6", "+S"), ("f5", victim)];
            let b = board(&squares);
            assert_eq!(
                en_passant_capture(XIONGQI, Side::First, sq("g6"), sq("f6"), &b),
                None,
                "{victim}"
            );
        }
    }

    #[test]
    fn an_ogi_fu_is_never_taken_en_passant() {
        // The Fu has no double step, hence no diminished state — a
        // chess Pawn beside one takes nothing on the square behind it, whatever
        // the token spells.
        for fu in ["f", "-f", "+f"] {
            let squares = [("e5", "P"), ("d5", fu)];
            let b = board(&squares);
            assert_eq!(
                en_passant_capture(CHESS_OGI, Side::First, sq("e5"), sq("d6"), &b),
                None,
                "{fu}"
            );
        }
    }

    #[test]
    fn cross_xiongqi_soldier_takes_chess_pawn() {
        // Red xiongqi soldier g6 — past its river, `+S` — takes a diminished
        // black chess pawn f5 (`-p`) having played f7->f5, by its sideways
        // step onto the skipped f6.
        let b = board(&[("g6", "+S"), ("f5", "-p")]);
        assert_eq!(
            en_passant_capture(XIONGQI_CHESS, Side::First, sq("g6"), sq("f6"), &b),
            Some(sq("f5"))
        );
        // From the other adjacent file (e6): same victim.
        let b2 = board(&[("e6", "+S"), ("f5", "-p")]);
        assert_eq!(
            en_passant_capture(XIONGQI_CHESS, Side::First, sq("e6"), sq("f6"), &b2),
            Some(sq("f5"))
        );
        // Without the marker the same step is a quiet move.
        let b3 = board(&[("g6", "+S"), ("f5", "p")]);
        assert_eq!(
            en_passant_capture(XIONGQI_CHESS, Side::First, sq("g6"), sq("f6"), &b3),
            None
        );
        // The worked geometry of `interactions-chess-xiongqi.md`, the Soldier
        // in the second seat: the Pawn e2-e4, a Soldier on d3 or f3 steps
        // onto e3 and removes the Pawn from e4.
        for from in ["d3", "f3"] {
            let squares = [(from, "+s"), ("e4", "-P")];
            let b = board(&squares);
            assert_eq!(
                en_passant_capture(CHESS_XIONGQI, Side::Second, sq(from), sq("e3"), &b),
                Some(sq("e4")),
                "{from}"
            );
        }
        // The Soldier's forward move is never an en passant capture.
        let b = board(&[("e4", "+s"), ("e2", "-P")]);
        assert_eq!(
            en_passant_capture(CHESS_XIONGQI, Side::Second, sq("e4"), sq("e3"), &b),
            None
        );
    }

    #[test]
    fn a_chess_pawn_never_takes_a_xiongqi_soldier_en_passant() {
        // One way only: the Soldier has no double step, so the Pawn beside it
        // takes nothing on the square behind it, whatever the token spells.
        for soldier in ["s", "-s", "+s"] {
            let squares = [("e5", "P"), ("d5", soldier)];
            let b = board(&squares);
            assert_eq!(
                en_passant_capture(CHESS_XIONGQI, Side::First, sq("e5"), sq("d6"), &b),
                None,
                "{soldier}"
            );
        }
    }

    #[test]
    fn xiongqi_pre_river_sideways_capture_refused() {
        // A crafted `-p` victim on a low rank does not grant a pre-river
        // Soldier the sideways capture (rules-of-xiongqi §Illegal Moves — no
        // sideways step before the river). g3 is before First's river (ranks
        // 5+), and the Soldier there is written `S`.
        let b = board(&[("g3", "S"), ("f2", "-p")]);
        assert_eq!(
            en_passant_capture(XIONGQI_CHESS, Side::First, sq("g3"), sq("f3"), &b),
            None
        );
    }

    #[test]
    fn the_sideways_capture_is_the_marked_soldiers() {
        // The possibility is that of the token `+S`, not of a rank: past the
        // river a Soldier written `S` — which no canonical position shows —
        // captures nothing en passant, and the marker alone decides.
        for (square, to, victim) in [("g6", "f6", "f5"), ("g3", "f3", "f2")] {
            let plain = [(square, "S"), (victim, "-p")];
            assert_eq!(
                en_passant_capture(
                    XIONGQI_CHESS,
                    Side::First,
                    sq(square),
                    sq(to),
                    board(&plain)
                ),
                None,
                "S on {square}"
            );
            let marked = [(square, "+S"), (victim, "-p")];
            assert_eq!(
                en_passant_capture(
                    XIONGQI_CHESS,
                    Side::First,
                    sq(square),
                    sq(to),
                    board(&marked)
                ),
                Some(sq(victim)),
                "+S on {square}"
            );
        }
    }

    #[test]
    fn ogi_fu_never_captures() {
        // Same geometric configuration as a Pawn capture: refused in ōgi.
        let b = board(&[("e5", "F"), ("d5", "-p")]);
        assert_eq!(
            en_passant_capture(OGI_CHESS, Side::First, sq("e5"), sq("d6"), &b),
            None
        );
    }

    #[test]
    fn non_foot_soldier_capturer_refused() {
        // A Rook on e5 does not capture en passant, whatever the geometry.
        let b = board(&[("e5", "R"), ("d5", "-p")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::First, sq("e5"), sq("d6"), &b),
            None
        );
    }

    #[test]
    fn second_player_diagonal_capture() {
        // Symmetry: black pawn d4 takes a white pawn e4 (`-P`) on square e3.
        let b = board(&[("d4", "p"), ("e4", "-P")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::Second, sq("d4"), sq("e3"), &b),
            Some(sq("e4"))
        );
    }

    #[test]
    fn a_token_its_variant_does_not_list_neither_captures_nor_is_captured() {
        // A foreign token — the derivation marker between two different
        // variants — is no Soldier and no Pawn, whatever its letter; nor is a
        // letter of the other camp's vocabulary.
        // (Xiongqi against chess, where a Soldier does take a marked Pawn.)
        let takes = |capturer: &'static str, victim: &'static str| {
            let squares = [("e6", capturer), ("d5", victim)];
            en_passant_capture(
                XIONGQI_CHESS,
                Side::First,
                sq("e6"),
                sq("d6"),
                board(&squares),
            )
        };
        assert_eq!(takes("+S", "-p"), Some(sq("d5")));
        for capturer in ["S'", "+S'", "P", "+P", "F", "S", "-S"] {
            assert_eq!(takes(capturer, "-p"), None, "{capturer}");
        }
        for victim in ["-p'", "-s", "-f", "p", "+p"] {
            assert_eq!(takes("+S", victim), None, "{victim}");
        }
        // Between two variants of one style the marker is silent.
        let b = board(&[("e5", "P'"), ("d5", "-p'")]);
        assert_eq!(
            en_passant_capture(CHESS, Side::First, sq("e5"), sq("d6"), &b),
            Some(sq("d5"))
        );
    }
}
