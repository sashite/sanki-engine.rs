//! Capture transformation — `capture_transform`.
//!
//! When a piece is captured, its EPIN token undergoes a deterministic
//! transformation before entering the **capturer**'s hand. This function is the
//! single source of truth for that rule, **common to all three variants**: there
//! is no per-matchup code. It covers the nine ordered pairs (capturer's variant ×
//! captured piece's variant).
//!
//! The model is that of *Kernel — Sanki* §I.6 (cf. the "All capture cases"
//! sections of `interactions-chess-ogi.md`, `interactions-ogi-xiongqi.md` and
//! `interactions-chess-xiongqi.md`, as well as the "Captures and Pieces in
//! Hand" sections of the per-variant rules):
//!
//! 1. **Base form** (A2′): strip the state marker (`+`/`-`), case preserved. On a
//!    chess piece the marker is a transient right; on a xiongqi Soldier it
//!    is the river crossed (`+S`) — the Soldier enters the hand bare, the
//!    same piece, and nothing is demoted (its King's markers never reach a
//!    hand: a royal is never captured); on an ōgi piece
//!    `+` is the **promotion**, so that stripping it **demotes** the piece —
//!    `+F` the Tokin to a Fu, `+R` the Dragon to a Rook, `+G` the Free Gold to
//!    a Gold General. A promoted piece never survives its capture, whoever
//!    captures it.
//! 2. **Conversion according to the capturer** — four cases, parameters of the
//!    capturer's variant (the manifest's `variants.<v>.capture`), the first
//!    that applies deciding:
//!    - **returned** (`{"F": "C"}` for xiongqi, empty elsewhere): a captured
//!      *derived* token of the capturer's own style, of a listed letter, comes
//!      back as the letter listed for it, underived, in the capturer's case —
//!      a xiongqi player who takes a Prisoner `F'` holds its own Cannon again;
//!    - **turned** (`{"C": "F"}` for ōgi, empty elsewhere): a captured piece
//!      of *another* variant, of a listed letter, becomes the derived token
//!      of the letter listed for it, in the capturer's case — it changes camp
//!      and keeps its style: an ōgi player who takes a Cannon holds a
//!      Prisoner `F'`;
//!    - **foreign**: what any other piece of another variant becomes — kept
//!      as is, in the victim's case (chess, xiongqi), or replaced by a letter
//!      of the capturer's variant in the capturer's case (ōgi: a Fu);
//!    - **side**: for a piece of the capturer's own variant, the token put in
//!      the capturer's case (`flip`: ōgi capturing ōgi) or left in the
//!      victim's (`keep`: chess, xiongqi).
//!
//! "Its own variant" and "another variant" are read on the **style** of the
//! captured piece ([`VariantAssignment::variant_of_piece`]): a derived token
//! between two different variants is a piece of the capturer's own style.
//!
//! A held piece's "droppable" character is not encoded here: it follows from the
//! universal rule "droppable iff the case matches the holder's side" — the
//! Prisoner and the Cannon change camp at each capture, each time into their
//! holder's case. Royals are never captured (check decides), so `captured` is
//! never a terminal piece (`^`).

use sashite_epin::sashite_pin::Identifier as Pin;
use sashite_epin::{Identifier as Epin, Letter, Side as PieceSide, State};

use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::variant::{Variant, VariantAssignment};

/// What a capturer does with the case of a piece of its own variant
/// (`capture.side`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SideRule {
    /// The token stays in the victim's case: inert.
    Keep,
    /// The token is put in the capturer's case: droppable.
    Flip,
}

/// What a capturer makes of a piece of another variant that it does not turn
/// (`capture.foreign`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ForeignRule {
    /// The token stays as it is, in the victim's case: inert.
    Keep,
    /// The token is replaced by this letter of the capturer's variant, in
    /// the capturer's case.
    Letter(char),
}

/// `capture.side` of each variant.
const fn side_rule(capturer: Variant) -> SideRule {
    match capturer {
        Variant::Ogi => SideRule::Flip,
        Variant::Chess | Variant::Xiongqi => SideRule::Keep,
    }
}

/// `capture.foreign` of each variant.
const fn foreign_rule(capturer: Variant) -> ForeignRule {
    match capturer {
        Variant::Ogi => ForeignRule::Letter('F'),
        Variant::Chess | Variant::Xiongqi => ForeignRule::Keep,
    }
}

/// `capture.turned` of each variant: the letter a captured piece of another
/// variant, of `letter`, takes as a **derived** token of the capturer's camp.
const fn turned(capturer: Variant, letter: char) -> Option<char> {
    match (capturer, letter) {
        // The Cannon an ōgi player takes: a Prisoner.
        (Variant::Ogi, 'C') => Some('F'),
        _ => None,
    }
}

/// `capture.returned` of each variant: the letter a captured **derived**
/// token of the capturer's own style, of `letter`, takes as it comes back,
/// underived.
const fn returned(capturer: Variant, letter: char) -> Option<char> {
    match (capturer, letter) {
        // The Prisoner a xiongqi player takes: its Cannon again.
        (Variant::Xiongqi, 'F') => Some('C'),
        _ => None,
    }
}

/// Transforms a captured piece into its canonical token in the capturer's hand,
/// according to each side's variant.
///
/// `captured` is the EPIN token of the taken piece (only the opponent is
/// captured: the capturer is the side opposite to `captured`'s).
#[must_use]
pub fn capture_transform(captured: Epin, variants: VariantAssignment) -> Epin {
    let victim = Piece::new(captured);
    let capturer_side = victim.side().flip();
    let capturer = variants.variant_of(capturer_side);
    // The variant of the victim's style: its camp's for a bare token, the
    // capturer's for a derived one between two different variants.
    let style = variants.variant_of_piece(victim);
    let letter = victim.kind_letter();

    let base = to_base(captured);

    // (The `unwrap_or(base)` below are unreachable: every listed letter is a
    // valid PIN letter — see the tests.)
    if style == capturer {
        // Returned: a derived token of the capturer's own style comes back
        // underived, in the capturer's case.
        if variants.is_foreign(victim) {
            if let Some(back) = returned(capturer, letter) {
                return token(back, capturer_side, false).unwrap_or(base);
            }
        }
        // Side: a piece of the capturer's own variant.
        return match side_rule(capturer) {
            SideRule::Flip => flip_side(base),
            SideRule::Keep => base,
        };
    }
    // Turned: a piece of another variant changes camp and keeps its style.
    if let Some(prisoner) = turned(capturer, letter) {
        return token(prisoner, capturer_side, true).unwrap_or(base);
    }
    // Foreign: any other piece of another variant.
    match foreign_rule(capturer) {
        ForeignRule::Keep => base,
        ForeignRule::Letter(own) => token(own, capturer_side, false).unwrap_or(base),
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

/// The plain token of `letter` (uppercase) in side `side`, bare or — with
/// `derived` — under the derivation marker.
#[inline]
fn token(letter: char, side: Side, derived: bool) -> Option<Epin> {
    let piece_side: PieceSide = side.into();
    let ch = match side {
        Side::First => letter.to_ascii_uppercase(),
        Side::Second => letter.to_ascii_lowercase(),
    };
    let letter = Letter::try_from_char(ch).ok()?;
    Some(Epin::new(
        Pin::new(letter, piece_side, State::Normal, false),
        derived,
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
        // ... but the Cannon, which is turned: a Prisoner, in the ōgi
        // player's case, the style kept (case 5 of the document's table).
        check("c", va, "F'");
        // Xiongqi takes the Prisoner on the board -> its own Cannon again,
        // in its own case (case 3): returned.
        check("F'", va, "c");
    }

    // The cycle is not limited: each capture changes the camp of the one
    // piece, Cannon in the xiongqi camp, Prisoner in the ōgi camp.
    #[test]
    fn the_cannon_and_the_prisoner_change_camp_at_each_capture() {
        for (va, cannon, prisoner) in [
            (VariantAssignment::new(Ogi, Xiongqi), "c", "F'"),
            (VariantAssignment::new(Xiongqi, Ogi), "C", "f'"),
        ] {
            let mut token = cannon.to_owned();
            for _ in 0..4 {
                let next = if token == cannon { prisoner } else { cannon };
                check(&token, va, next);
                token = next.to_owned();
            }
        }
    }

    // Turned and returned are the pairing ōgi–xiongqi's alone.
    #[test]
    fn the_cannon_is_turned_by_an_ogi_capturer_alone() {
        // A chess player keeps the Cannon it takes, inert.
        check("c", VariantAssignment::new(Chess, Xiongqi), "c");
        check("C", VariantAssignment::new(Xiongqi, Chess), "C");
        // Between two xiongqi players it is a piece of the capturer's own
        // variant: kept, inert.
        check("c", VariantAssignment::new(Xiongqi, Xiongqi), "c");
        // An ōgi player turns the Cannon alone: the letter `C` of another
        // variant — chess has none — and no other xiongqi letter.
        for token in ["s", "r", "h", "b", "e"] {
            check(token, VariantAssignment::new(Ogi, Xiongqi), "F");
        }
        for token in ["q", "r", "b", "n", "p"] {
            check(token, VariantAssignment::new(Ogi, Chess), "F");
        }
    }

    // A derived token no rule produces is still a piece of the capturer's
    // own style: neither turned nor made a Fu, it follows `capture.side`.
    #[test]
    fn a_derived_token_no_rule_produces_follows_the_side_rule() {
        let jc = VariantAssignment::new(Ogi, Xiongqi);
        // Of the xiongqi style, in the ōgi camp, of a letter xiongqi does
        // not take back: kept as it is, in the victim's case.
        check("S'", jc, "S'");
        check("+S'", jc, "S'");
        check("C'", jc, "C'");
        // Of the ōgi style, in the xiongqi camp: flipped to the ōgi
        // player's case, the token otherwise untouched — `flip` is read to
        // the letter (§I.6), so the marker it keeps now spells a piece of
        // the other style in the ōgi camp: one no table lists, but for the
        // letter `F`, the Prisoner.
        check("r'", jc, "R'");
        check("+r'", jc, "R'");
        check("f'", jc, "F'");
        // Between two players of one style the marker selects nothing: the
        // token is the piece it spells, and keeps its marker.
        check("f'", VariantAssignment::new(Ogi, Ogi), "F'");
        check("c'", VariantAssignment::new(Xiongqi, Xiongqi), "c'");
        check("p'", VariantAssignment::new(Chess, Chess), "p'");
    }

    // Every letter a rule lists builds a token (the `unwrap_or` fallbacks
    // of `capture_transform` are unreachable).
    #[test]
    fn every_listed_letter_builds_a_token() {
        for side in [
            crate::domain::side::Side::First,
            crate::domain::side::Side::Second,
        ] {
            for derived in [false, true] {
                for letter in ['F', 'C'] {
                    assert!(super::token(letter, side, derived).is_some());
                }
            }
        }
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
        check("C", va, "f'"); // the Cannon -> a lowercase Prisoner (droppable)
        check("f'", va, "C"); // xiongqi takes the Prisoner -> its Cannon again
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
