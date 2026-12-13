//! Capture transformation — `capture_transform`.
//!
//! When a piece is captured, its EPIN token undergoes a deterministic
//! transformation before entering the **capturer**'s hand. This function is the
//! single source of truth for that rule, **common to all three variants**: there
//! is no per-matchup code. It covers the nine ordered pairs (capturer's variant ×
//! captured piece's variant).
//!
//! The model reduces to two steps (cf. the "Capture Transformation Algorithm" /
//! "All capture cases" sections of `interactions-chess-ogi.md`,
//! `interactions-ogi-xiongqi.md` and `interactions-chess-xiongqi.md`, as well as
//! the "Captures and Pieces in Hand" sections of the per-variant rules):
//!
//! 1. **Base form**: strip the state marker (`+`/`-`), case preserved. On a
//!    chess piece the marker is a transient right; on a xiongqi Soldier it
//!    is the river crossed (`+S`) — the Soldier enters the hand bare, the
//!    same piece, and nothing is demoted (its King's markers never reach a
//!    hand: a royal is never captured); on an ōgi piece
//!    `+` is the **promotion**, so that stripping it **demotes** the piece —
//!    `+F` the Tokin to a Fu, `+R` the Dragon to a Rook, `+G` the Free Gold to
//!    a Gold General (*Kernel — Sanki* §I.6, A2′). A promoted piece never
//!    survives its capture, whoever captures it.
//! 2. **Conversion according to the capturer**:
//!    - **chess** or **xiongqi** capturer: identity (the opponent's case is kept,
//!      hence an *inert* hand by the drop rule);
//!    - **ōgi** capturer taking an **ōgi** piece: case flip (toward the
//!      capturer's side);
//!    - **ōgi** capturer taking a **chess/xiongqi** piece: wholesale conversion
//!      to an **ōgi Fu** in the capturer's side (original type ignored).
//!
//! A held piece's "droppable" character is not encoded here: it follows from the
//! universal rule "droppable iff the case matches the holder's side". Royals are
//! never captured (check decides), so `captured` is never a terminal piece (`^`).

use sashite_epin::sashite_pin::Identifier as Pin;
use sashite_epin::{Identifier as Epin, Letter, Side as PieceSide, State};

use crate::domain::side::Side;
use crate::domain::variant::{Variant, VariantAssignment};

/// Transforms a captured piece into its canonical token in the capturer's hand,
/// according to each side's variant.
///
/// `captured` is the EPIN token of the taken piece (only the opponent is
/// captured: the capturer is the side opposite to `captured`'s).
#[must_use]
pub fn capture_transform(captured: Epin, variants: VariantAssignment) -> Epin {
    let captured_side: Side = captured.side().into();
    let capturer_side = captured_side.flip();
    let captured_variant = variants.variant_of(captured_side);
    let capturer_variant = variants.variant_of(capturer_side);

    let base = to_base(captured);

    match capturer_variant {
        // Chess and Xiongqi do not convert: the base form keeps the (opponent's)
        // case -> the piece is inert in the capturer's hand.
        Variant::Chess | Variant::Xiongqi => base,
        Variant::Ogi => match captured_variant {
            // Intra-ōgi capture: flip the case toward the capturer's side.
            Variant::Ogi => flip_side(base),
            // Capture of a chess/xiongqi piece: wholesale conversion to an ōgi Fu.
            // (The `unwrap_or` is unreachable: `'F'`/`'f'` are always-valid PIN
            // letters — see the tests.)
            Variant::Chess | Variant::Xiongqi => ogi_fu(capturer_side).unwrap_or(base),
        },
    }
}

/// Step 1 — reduction to the base form: stripping the state marker (`+`/`-`),
/// which demotes an ōgi promoted piece. Case and derivation flag preserved.
#[inline]
fn to_base(captured: Epin) -> Epin {
    captured.with_pin(captured.pin().normalized())
}

/// Flips a token's case (side), derivation flag preserved.
#[inline]
fn flip_side(piece: Epin) -> Epin {
    piece.with_pin(piece.pin().flipped())
}

/// A native ōgi Fu, unpromoted and unmarked, in side `side`.
#[inline]
fn ogi_fu(side: Side) -> Option<Epin> {
    let piece_side: PieceSide = side.into();
    let ch = match side {
        Side::First => 'F',
        Side::Second => 'f',
    };
    let letter = Letter::try_from_char(ch).ok()?;
    Some(Epin::new(
        Pin::new(letter, piece_side, State::Normal, false),
        false,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::capture_transform;
    use crate::domain::variant::Variant::{Chess, Ogi, Xiongqi};
    use crate::domain::variant::VariantAssignment;
    use sashite_epin::Identifier as Epin;

    /// Checks that a captured piece yields the expected token under the variant
    /// assignment `va`.
    fn check(captured: &str, va: VariantAssignment, expected: &str) {
        let piece = Epin::parse(captured).expect("valid captured EPIN token");
        let got = capture_transform(piece, va);
        assert_eq!(
            got.encode().as_str(),
            expected,
            "capture of `{captured}` under {va:?} expected `{expected}`",
        );
    }

    // --- Chess vs Ōgi (interactions-chess-ogi.md, "All Capture Cases") ---
    // J/w context: first = ōgi (uppercase), second = chess (lowercase).
    #[test]
    fn chess_ogi_jw() {
        let va = VariantAssignment::new(Ogi, Chess);
        // Chess takes a promoted ōgi piece -> its base form (ōgi case kept),
        // inert: the Tokin a Fu, the Free Gold a Gold General, the Dragon a
        // Rook, the Horse a Bishop.
        check("+F", va, "F");
        check("+G", va, "G");
        check("+R", va, "R");
        check("+B", va, "B");
        check("+S", va, "S");
        check("+N", va, "N");
        check("+L", va, "L");
        // Chess takes an unpromoted ōgi piece -> the same token, inert.
        for token in ["F", "L", "N", "S", "G", "B", "R"] {
            check(token, va, token);
        }
        // Case 3: ōgi takes any chess piece -> ōgi Fu (droppable).
        check("q", va, "F");
        check("+p", va, "F");
        check("-p", va, "F");
        check("+r", va, "F");
        check("-r", va, "F");
        check("n", va, "F");
        check("b", va, "F");
    }

    // Mirror context W/j: first = chess, second = ōgi.
    #[test]
    fn chess_ogi_wj() {
        let va = VariantAssignment::new(Chess, Ogi);
        check("+f", va, "f"); // chess takes ōgi Tokin -> lowercase inert Fu
        check("+g", va, "g"); // the Free Gold -> an inert Gold General
        check("s", va, "s");
        check("Q", va, "f"); // ōgi takes chess piece -> lowercase ōgi Fu (droppable)
        check("+P", va, "f");
        check("-R", va, "f");
    }

    // --- Ōgi vs Xiongqi (interactions-ogi-xiongqi.md) ---
    // J/c context: first = ōgi (uppercase), second = xiongqi (lowercase).
    #[test]
    fn ogi_xiongqi_jc() {
        let va = VariantAssignment::new(Ogi, Xiongqi);
        // Xiongqi takes an ōgi piece -> its base form (a promoted piece
        // demoted), inert.
        check("+F", va, "F");
        check("+G", va, "G");
        check("+R", va, "R");
        check("G", va, "G");
        check("R", va, "R");
        check("B", va, "B");
        check("N", va, "N");
        // Ōgi takes a xiongqi piece -> ōgi Fu (droppable) — the Soldier
        // past its river, `+s`, like the one before it.
        check("s", va, "F");
        check("+s", va, "F");
        check("r", va, "F");
        check("h", va, "F");
        check("b", va, "F");
        check("e", va, "F");
    }

    // Mirror context C/j: first = xiongqi, second = ōgi.
    #[test]
    fn ogi_xiongqi_cj() {
        let va = VariantAssignment::new(Xiongqi, Ogi);
        check("+f", va, "f"); // xiongqi takes ōgi Tokin -> lowercase inert Fu
        check("+b", va, "b");
        check("l", va, "l");
        check("E", va, "f"); // ōgi takes xiongqi piece -> lowercase ōgi Fu (droppable)
        check("S", va, "f");
        check("+S", va, "f");
        check("R", va, "f");
    }

    // --- Chess vs Xiongqi (interactions-chess-xiongqi.md) ---
    // Identity minus markers in both directions; no droppable hand.
    // C/w context via new(Chess, Xiongqi): first = chess, second = xiongqi.
    #[test]
    fn chess_xiongqi() {
        let va = VariantAssignment::new(Chess, Xiongqi);
        // Chess takes a xiongqi piece -> identity, case kept, inert
        // (`interactions-chess-xiongqi.md`, case 1: nothing to strip).
        for token in ["s", "r", "h", "b", "e", "c"] {
            check(token, va, token);
        }
        // The Soldier past its river enters the hand bare: the `+` said
        // where it stood, and a piece in hand stands nowhere.
        check("+s", va, "s");
        // Xiongqi takes a chess piece -> identity, case kept, inert (case 2:
        // the transient markers stripped).
        check("+P", va, "P");
        check("-P", va, "P");
        check("Q", va, "Q");
        check("+R", va, "R");
        check("-R", va, "R");
        check("R", va, "R");
        check("B", va, "B");
        check("N", va, "N");
        check("P", va, "P");
    }

    // Mirror context: first = xiongqi, second = chess (assignment reversed
    // from the test above).
    #[test]
    fn chess_xiongqi_reversed() {
        let va = VariantAssignment::new(Xiongqi, Chess);
        // Chess takes a xiongqi piece -> identity, inert.
        for token in ["S", "R", "H", "B", "E", "C"] {
            check(token, va, token);
        }
        check("+S", va, "S");
        check("+p", va, "p"); // xiongqi takes a chess piece -> identity, inert
        check("-p", va, "p");
        check("q", va, "q");
        check("-r", va, "r");
    }

    // --- Pure variants (mirror matchups) ---
    #[test]
    fn pure_ogi() {
        let va = VariantAssignment::new(Ogi, Ogi);
        // Sente (uppercase) takes Gote (lowercase): demotion + flip to uppercase.
        for (captured, held) in [
            ("f", "F"),
            ("l", "L"),
            ("n", "N"),
            ("s", "S"),
            ("g", "G"),
            ("b", "B"),
            ("r", "R"),
            // A promoted piece never survives its capture.
            ("+f", "F"),
            ("+l", "L"),
            ("+n", "N"),
            ("+s", "S"),
            ("+g", "G"),
            ("+b", "B"),
            ("+r", "R"),
        ] {
            check(captured, va, held);
        }
        // Reverse direction.
        check("+F", va, "f");
        check("+G", va, "g");
        check("N", va, "n");
    }

    #[test]
    fn pure_chess() {
        let va = VariantAssignment::new(Chess, Chess);
        // White takes Black: identity, (lowercase) case kept, inert.
        check("+p", va, "p");
        check("-p", va, "p");
        check("+r", va, "r");
        check("q", va, "q");
        check("n", va, "n");
        // Reverse direction.
        check("+P", va, "P");
    }

    #[test]
    fn pure_xiongqi() {
        let va = VariantAssignment::new(Xiongqi, Xiongqi);
        // Identity kept, type and case: the hand is inert between two
        // xiongqi players, and a promoted Soldier is a full Chariot, Horse,
        // Bear or Empress with its own letter — nothing is demoted.
        for token in ["s", "r", "h", "b", "e", "c"] {
            check(token, va, token);
            let upper = token.to_uppercase();
            check(&upper, va, &upper);
        }
        // The river marker is stripped, as any state marker is (A2′): the
        // Soldier taken past its river is the Soldier taken before it.
        check("+s", va, "s");
        check("+S", va, "S");
    }
}
