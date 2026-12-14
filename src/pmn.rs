//! Canonical **PMN** of Sanki moves — the notation the Sashité Engine Interface
//! (SEI) carries — and its correspondence with the Ply content
//! `[source, destination, actor]`, as fixed by *SEI Rules Document — Sanki*
//! (`web-specs.md/rules/sei-sanki.md`, revision of 14 December 2026 for
//! `sashite.sanki.kernel/2`): the actor suffix of an ōgi promotion names the
//! `+`-marked piece placed; the capture suffix is written whenever the token
//! that enters the hand is another piece than the one captured — a demoted
//! ōgi piece, a Cannon turned a Prisoner, a Prisoner returned a Cannon
//! (*Kernel — Sanki* §I.6); and the drop of the Prisoner names the hand
//! token as held, `F'*e7`. That document was checked against this module by
//! a derivation written apart (its §Verification).
//!
//! Every legal move has exactly one PMN string:
//!
//! | Effect | PMN | Example |
//! |---|---|---|
//! | move to an empty square | `src-dst` | `e2-e4` |
//! | ordinary capture | `src+dst[/captured]` | `e4+d5`, `e1+d1/F`, `d3+d4/F'`, `e8+e7/c` |
//! | castling | `src~dst` (the royal's squares) | `e1~g1` |
//! | en passant | `src~dst` (the capturer's squares) — never a suffix: the victim is a chess Pawn, the capturer a chess or xiongqi player | `b5~a6`, `a6~b6` |
//! | promotion | `src-dst=actor`, `src+dst=actor[/captured]` | `a7-a8=Q`, `d5-d6=+S`, `b3+b1=+r/l` |
//! | drop | `piece*dst` | `F*e4`, `g*f7`, `F'*e7`, `c*d4` |
//!
//! - `~` is written for a castling and for an en passant capture, and for
//!   nothing else; `+` for a capture on the destination square; `-` otherwise.
//! - `=actor` is present if and only if the move promotes: the token of the
//!   piece placed, in the mover's case — the target letter without marker for
//!   chess and xiongqi (`=Q`), the same letter under the promotion marker for
//!   ōgi (`=+F`, `=+r`). The transient state markers the mover loses or gains
//!   are recompositions of the position (Kernel — Sanki §I.7) and are never
//!   written.
//! - `/captured` is present if and only if the move captures and the token that
//!   enters the capturer's hand is another piece than the one captured — by its
//!   letter, its case, or its promotion: always for an ōgi capturer — a Fu
//!   (`/F`), or, for a xiongqi Cannon, a Prisoner (`/F'`); for a chess or
//!   xiongqi capturer, only when the victim is a promoted ōgi piece, which
//!   enters the hand demoted (`/r` for a Dragon), or, for a xiongqi capturer,
//!   a Prisoner, which comes back a Cannon (`/c`) (*Kernel — Sanki* §I.6).
//! - A drop names the dropped piece: the hand token as held — without a
//!   state, in the dropper's case, and, for the Prisoner an ōgi player drops
//!   against xiongqi, under its derivation marker (`F'*e7`), which tells it
//!   from the Fu (`F*e7`). A drop without its piece is **malformed** for SEI
//!   (`invalid`).
//!
//! [`to_pmn`] derives the string of a legal move from the position, through the
//! legality layer's [`Effect`]; [`from_pmn`] reads the content back, structurally;
//! [`parse_canonical`] does what an SEI host or engine needs: reads, validates,
//! and refuses a well-formed string that is not *the* canonical one — membership
//! in the legal set is not canonicity (`e1-g1` for a castling, `e4-d5` for a
//! capture, `a1+a4` where the hand receives a demoted piece all map to legal
//! contents).

use crate::apply::Effect;
use crate::capture::capture_transform;
use crate::domain::actor::ActorName;
use crate::domain::half_move::Move;
use crate::domain::outcome::IllegalReason;
use crate::domain::piece::Piece;
use crate::domain::square::Square;
use crate::domain::variant::Variant;
use crate::legality::resolve::resolve;
use crate::position::Position;
use core::fmt::{self, Write as _};
use sashite_epin::Identifier as Epin;

/// Why a PMN string could not be read as a Sanki move, in SEI's terms: the first
/// two variants are `invalid` (the string is not a PMN the rules document can
/// carry), the others `illegal` (a well-formed string that names no legal,
/// canonical move of the position).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PmnError {
    /// Not a PMN string: one PMN's grammar does not read, its squares CELL
    /// coordinates and its pieces EPIN tokens (PMN §10.1; SEI: `invalid`).
    Malformed,
    /// A drop written without its piece, `*e4` (SEI: `invalid`; the rules
    /// document requires the piece).
    DropWithoutPiece,
    /// A square the 8×8 board does not have (SEI: `illegal`, the geometry is
    /// the rules').
    OffBoard,
    /// A well-formed PMN form that no Sanki move takes: the Pass Move, a static
    /// capture, an in-place mutation, a drop with capture, a mutating drop
    /// (SEI: `illegal`).
    UnsupportedForm,
    /// A dropped or promotion piece that no vocabulary of the pairing names,
    /// or a token no hand holds — a drop piece under a state or the terminal
    /// marker (SEI: `illegal`).
    UnknownPiece,
    /// The move the string names is not legal in the position (SEI: `illegal`).
    Illegal(IllegalReason),
    /// The move is legal, but the string is not its canonical PMN (SEI:
    /// `illegal`); `canonical` is the one string the rules document writes.
    NotCanonical {
        /// The canonical PMN of the move the string names.
        canonical: String,
    },
}

impl PmnError {
    /// True for the errors SEI reports as `invalid` (a malformed request), false
    /// for those it reports as `illegal`.
    #[must_use]
    pub const fn is_invalid(&self) -> bool {
        matches!(self, Self::Malformed | Self::DropWithoutPiece)
    }
}

impl fmt::Display for PmnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("not a PMN move"),
            Self::DropWithoutPiece => f.write_str("a drop must name its piece"),
            Self::OffBoard => f.write_str("a square is outside the 8x8 board"),
            Self::UnsupportedForm => f.write_str("a PMN form no Sanki move takes"),
            Self::UnknownPiece => f.write_str("a piece the mover's variant does not name"),
            Self::Illegal(reason) => write!(f, "illegal move: {reason:?}"),
            Self::NotCanonical { canonical } => {
                write!(f, "not the canonical PMN of the move ({canonical})")
            }
        }
    }
}

impl core::error::Error for PmnError {}

/// The canonical PMN of `mv` in `position`.
///
/// # Errors
/// The [`IllegalReason`] of the legality layer when `mv` is not legal in
/// `position`: only a legal move has a canonical PMN.
pub fn to_pmn(position: &Position, mv: &Move) -> Result<String, IllegalReason> {
    // The full rule system first (uchifuzume included), then the effect.
    crate::engine::validate(position, mv)?;
    let effect = resolve(position, mv)?;
    let mut out = String::with_capacity(12);
    match effect {
        Effect::Drop { piece, to } => {
            // The hand token, exactly as held (bare, in the dropper's case).
            let _ = write!(out, "{piece}*{to}");
        }
        Effect::Castle(castling) => {
            let _ = write!(out, "{}~{}", castling.king_from, castling.king_to);
        }
        Effect::Board {
            from,
            to,
            placed,
            captured,
        } => {
            let mover = position
                .piece_at(from)
                .ok_or(IllegalReason::NoMoverPieceAtSource)?;
            let operator = match captured {
                None => '-',
                Some(square) if square == to => '+',
                Some(_) => '~',
            };
            let _ = write!(out, "{from}{operator}{to}");
            // The move promotes exactly when the piece placed is not the one
            // that moved: another letter (chess, xiongqi), or the same letter
            // under the promotion marker (ōgi).
            if placed != mover {
                let _ = write!(out, "={placed}");
            }
            if let Some(square) = captured {
                let victim = position
                    .piece_at(square)
                    .ok_or(IllegalReason::IllegalDestination)?;
                let token = capture_transform(victim.epin(), position.variants());
                // The capture changed the piece — its letter, its case, or,
                // for an ōgi piece, its promotion, which no hand keeps. A
                // stripped transient marker (a chess `+r`) is no change.
                let demoted = victim.is_enhanced()
                    && position.variants().variant_of_piece(victim) == Variant::Ogi;
                if cased_letter(token) != cased_letter(victim.epin()) || demoted {
                    out.push('/');
                    let _ = write!(out, "{}", Piece::new(token));
                }
            }
        }
    }
    Ok(out)
}

/// Reads a PMN string as a Ply content, structurally: the squares, the operator's
/// form, the dropped piece's name and the promotion target under the mover's
/// variant. Legality and canonicity are [`parse_canonical`]'s.
///
/// The string is first read by PMN's grammar alone ([`well_formed`]): what
/// that reading refuses is `invalid`, and every other error of this function
/// is `illegal` — SEI reports the first class before the second.
///
/// # Errors
/// See [`PmnError`]; this function never returns `NotCanonical`, and returns
/// `Illegal` for one string only, which names no Ply content: a movement from
/// a square to itself.
pub fn from_pmn(position: &Position, pmn: &str) -> Result<Move, PmnError> {
    match shape(pmn)? {
        Shape::Foreign => Err(PmnError::UnsupportedForm),
        Shape::Drop { piece, dst } => read_drop(position, piece, dst),
        Shape::Board { src, dst, actor } => read_board(position.active_variant(), src, dst, actor),
    }
}

/// A PMN string as PMN's grammar reads it (PMN §9.1), without a position.
enum Shape<'a> {
    /// `src(-|+|~)dst[=actor][/captured]`: a movement.
    Board {
        src: &'a str,
        dst: &'a str,
        actor: Option<Epin>,
    },
    /// `piece*dst`: a drop on an empty square, the piece placed as held.
    Drop { piece: &'a str, dst: &'a str },
    /// A well-formed PMN move of a form no Sanki move takes: the Pass Move
    /// `...`, the static capture `+square[/captured]`, the in-place mutation
    /// `square=piece`, the drop with capture `piece.dst…` and the mutating
    /// drop `piece*dst=actor`.
    Foreign,
}

/// Reads `pmn` by PMN's grammar (PMN §9.1) — the position-free reading that
/// tells `invalid` from everything else.
///
/// The line is PMN's syntactic validity (PMN §10.1): the grammar, its
/// squares CELL coordinates and its pieces EPIN tokens. SEI adds one rule,
/// `invalid` too: a drop names its piece (SEI §3, read here of both drops
/// PMN has, `*` and `.`). What PMN holds to be semantic — a square the board
/// does not have, a movement from a square to itself — is not this
/// function's.
fn shape(pmn: &str) -> Result<Shape<'_>, PmnError> {
    if pmn == "..." {
        return Ok(Shape::Foreign);
    }
    // A drop: `[piece](*|.)dst[=actor][/captured]`, the capture suffix being
    // the capturing drop's alone.
    if let Some(at) = pmn.find(['*', '.']) {
        let (piece, after) = pmn.split_at(at);
        let capturing = after.starts_with('.');
        let rest = after.get(1..).ok_or(PmnError::Malformed)?;
        let (dst, suffixes) = rest.split_at(rest.find(['=', '/']).unwrap_or(rest.len()));
        spelled(dst)?;
        let (actor, captured) = read_suffixes(suffixes)?;
        if captured.is_some() && !capturing {
            return Err(PmnError::Malformed);
        }
        if piece.is_empty() {
            // PMN reads it; SEI does not.
            return Err(PmnError::DropWithoutPiece);
        }
        Epin::parse(piece).map_err(|_| PmnError::Malformed)?;
        return Ok(if capturing || actor.is_some() {
            Shape::Foreign
        } else {
            Shape::Drop { piece, dst }
        });
    }
    // A static capture: `+square[/captured]`.
    if let Some(rest) = pmn.strip_prefix('+') {
        let (square, suffix) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        spelled(square)?;
        read_suffixes(suffix)?;
        return Ok(Shape::Foreign);
    }
    let at = pmn.find(['-', '+', '~', '=']).ok_or(PmnError::Malformed)?;
    let (src, after) = pmn.split_at(at);
    let rest = after.get(1..).ok_or(PmnError::Malformed)?;
    spelled(src)?;
    if after.starts_with('=') {
        // An in-place mutation: `square=piece`.
        Epin::parse(rest).map_err(|_| PmnError::Malformed)?;
        return Ok(Shape::Foreign);
    }
    // A movement: `src(-|+|~)dst[=actor][/captured]`, the capture suffix
    // being a capture's or a special move's — never that of `-`.
    let (dst, suffixes) = rest.split_at(rest.find(['=', '/']).unwrap_or(rest.len()));
    spelled(dst)?;
    let (actor, captured) = read_suffixes(suffixes)?;
    if captured.is_some() && after.starts_with('-') {
        return Err(PmnError::Malformed);
    }
    Ok(Shape::Board { src, dst, actor })
}

/// A square as PMN writes one: a CELL coordinate, on the board or not.
fn spelled(text: &str) -> Result<(), PmnError> {
    if is_cell(text) {
        Ok(())
    } else {
        Err(PmnError::Malformed)
    }
}

/// Reads a drop `piece*dst`.
///
/// The piece is named in the vocabulary of the variant of its **style**
/// (*Kernel — Sanki* §I.4, condition 1): the mover's own for a bare token;
/// the other player's for a derived one, between two different variants —
/// the Prisoner an ōgi player drops against xiongqi, `F'`. Between two
/// players of one style the derivation marker selects nothing (§I.2): the
/// token is the piece it spells, and whether the hand holds it so written is
/// canonicity's ([`parse_canonical`]).
fn read_drop(position: &Position, piece: &str, dst: &str) -> Result<Move, PmnError> {
    let to = read_square(dst)?;
    let epin = Epin::parse(piece).map_err(|_| PmnError::Malformed)?;
    if !matches!(epin.state(), sashite_epin::State::Normal) || epin.is_terminal() {
        // A well-formed token that no hand holds.
        return Err(PmnError::UnknownPiece);
    }
    let variants = position.variants();
    let foreign = epin.is_derived() && variants.first != variants.second;
    let side = position.active_side();
    let style = variants.variant_of(if foreign { side.flip() } else { side });
    let letter = epin.letter().as_char().to_ascii_uppercase();
    let name = ActorName::for_held(style, letter, foreign).ok_or(PmnError::UnknownPiece)?;
    Ok(Move::Drop { piece: name, to })
}

/// Reads a movement, its parts already told apart by [`shape`].
fn read_board(
    variant: Variant,
    src: &str,
    dst: &str,
    actor: Option<Epin>,
) -> Result<Move, PmnError> {
    let from = read_square(src)?;
    let to = read_square(dst)?;
    if from == to {
        // Well-formed (PMN §10.2 holds it semantic), and no Ply content.
        return Err(PmnError::Illegal(IllegalReason::IllegalDestination));
    }
    let actor = match actor {
        None => None,
        // The promotion is named in the content; whether the move promotes at
        // all is legality's.
        Some(token) => {
            let letter = token.letter().as_char().to_ascii_uppercase();
            let name = match variant {
                // Ōgi: the promoted form, the letter under `+`.
                Variant::Ogi => match token.state() {
                    sashite_epin::State::Enhanced => ActorName::for_promoted(variant, letter),
                    _ => None,
                },
                // Chess, xiongqi: the target, another letter. (A xiongqi
                // Soldier that declines writes no suffix, and has no actor.)
                Variant::Chess | Variant::Xiongqi => ActorName::for_letter(variant, letter),
            };
            Some(name.ok_or(PmnError::UnknownPiece)?)
        }
    };
    Ok(Move::Board { from, to, actor })
}

/// Reads `[=actor][/captured]`, in that order, each an EPIN token; returns the
/// actor's token and the captured token's letter.
fn read_suffixes(suffixes: &str) -> Result<(Option<Epin>, Option<char>), PmnError> {
    let mut actor = None;
    let mut captured = None;
    let mut rest = suffixes;
    if let Some(after) = rest.strip_prefix('=') {
        let end = after.find('/').unwrap_or(after.len());
        let (token, tail) = after.split_at(end);
        actor = Some(Epin::parse(token).map_err(|_| PmnError::Malformed)?);
        rest = tail;
    }
    if let Some(token) = rest.strip_prefix('/') {
        captured = Some(read_token_letter(token)?);
        rest = "";
    }
    if !rest.is_empty() {
        return Err(PmnError::Malformed);
    }
    Ok((actor, captured))
}

/// The letter of a suffix token, which must be a valid EPIN identifier.
fn read_token_letter(token: &str) -> Result<char, PmnError> {
    let epin = Epin::parse(token).map_err(|_| PmnError::Malformed)?;
    Ok(cased_letter(epin))
}

/// The token's letter in the case of its side: uppercase for `first`, lowercase
/// for `second`.
fn cased_letter(epin: Epin) -> char {
    let letter = epin.letter().as_char();
    if epin.is_first() {
        letter.to_ascii_uppercase()
    } else {
        letter.to_ascii_lowercase()
    }
}

/// A square of the 8×8 board: `Malformed` for a text that is no CELL
/// coordinate, `OffBoard` for a coordinate the board does not have — another
/// square of the notation (`i9`), or a coordinate of another number of
/// dimensions (`e`, `e4B`).
fn read_square(text: &str) -> Result<Square, PmnError> {
    if !is_cell(text) {
        return Err(PmnError::Malformed);
    }
    Square::parse(text).map_err(|_| PmnError::OffBoard)
}

/// Whether `text` is a CELL coordinate (CELL §6): one or more dimensions —
/// lowercase letters, then a positive integer, then uppercase letters, and
/// round again.
fn is_cell(text: &str) -> bool {
    let mut rest = text.as_bytes();
    let mut dimension = 0_u8;
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let run = rest
            .iter()
            .take_while(|byte| match dimension {
                0 => byte.is_ascii_lowercase(),
                1 => byte.is_ascii_digit(),
                _ => byte.is_ascii_uppercase(),
            })
            .count();
        if run == 0 || (dimension == 1 && rest.first() == Some(&b'0')) {
            return false;
        }
        rest = rest.get(run..).unwrap_or_default();
        dimension = match dimension {
            0 => 1,
            1 => 2,
            _ => 0,
        };
    }
    true
}

/// Whether `pmn` is well-formed for SEI, without a position: the checks that
/// yield `invalid` — a string PMN's grammar does not read (PMN §9.1, §10.1),
/// a drop without its piece. Everything
/// a position decides (`illegal`) is left to [`parse_canonical`], and so are
/// the well-formed PMN forms no Sanki move takes. SEI reports an `invalid`
/// before an `unsupported` or an `illegal`, so a host or an engine runs this
/// over every move first; [`from_pmn`] reads a string the same way, and
/// returns an `invalid` error exactly where this function does.
///
/// # Errors
/// [`PmnError::Malformed`] or [`PmnError::DropWithoutPiece`], and nothing else.
pub fn well_formed(pmn: &str) -> Result<(), PmnError> {
    shape(pmn).map(|_| ())
}

/// Reads `pmn` as a legal move of `position` written in its canonical form —
/// what an SEI engine does with every move of `moves`, and an SEI host with the
/// engine's `best` before it plays it.
///
/// # Errors
/// See [`PmnError`]: a malformed string, a string naming no legal move, or a
/// well-formed string that is not the move's canonical PMN.
pub fn parse_canonical(position: &Position, pmn: &str) -> Result<Move, PmnError> {
    let mv = from_pmn(position, pmn)?;
    let canonical = to_pmn(position, &mv).map_err(PmnError::Illegal)?;
    if canonical == pmn {
        Ok(mv)
    } else {
        Err(PmnError::NotCanonical { canonical })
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

    use super::{from_pmn, parse_canonical, to_pmn, well_formed, PmnError};
    use crate::domain::half_move::Move;
    use crate::position::Position;

    fn position(feen: &str) -> Position {
        Position::parse(feen).expect("valid FEEN")
    }

    fn content(s: &str) -> Move {
        Move::parse(s).expect("valid content")
    }

    /// (position, content, canonical PMN) — the examples of the rules document.
    const CASES: &[(&str, &str, &str)] = &[
        // E1 quiet
        (
            "4k^3/8/8/8/8/8/8/R3K^3 / W/w",
            r#"["a1","a4",null]"#,
            "a1-a4",
        ),
        // E1 capture, chess capturer: no suffix
        (
            "4k^3/8/8/8/r7/8/8/R3K^3 / W/w",
            r#"["a1","a4",null]"#,
            "a1+a4",
        ),
        // E1 capture, ōgi capturer of a chess piece: `/F`
        (
            "4k^3/8/8/8/r7/8/8/R3K^3 / J/w",
            r#"["a1","a4",null]"#,
            "a1+a4/F",
        ),
        // E1 capture, ōgi vs ōgi: flip
        (
            "4k^3/8/8/8/r7/8/8/R3K^3 / J/j",
            r#"["a1","a4",null]"#,
            "a1+a4/R",
        ),
        // E1 capture, chess capturing an ōgi piece as it stands: no suffix
        (
            "4k^3/8/8/8/s7/8/8/R3K^3 / W/j",
            r#"["a1","a4",null]"#,
            "a1+a4",
        ),
        // E1 capture, chess capturing a tokin: demoted, victim's case
        (
            "4k^3/8/8/8/+f7/8/8/R3K^3 / W/j",
            r#"["a1","a4",null]"#,
            "a1+a4/f",
        ),
        // E1 capture, ōgi capturing a dragon: demoted and flipped
        (
            "4k^3/8/8/8/+r7/8/8/R3K^3 / J/j",
            r#"["a1","a4",null]"#,
            "a1+a4/R",
        ),
        // E4 promotion, chess (choice)
        (
            "4k^3/P7/8/8/8/8/8/4K^3 / W/w",
            r#"["a7","a8","queen"]"#,
            "a7-a8=Q",
        ),
        // E4 promotion, ōgi: entering the zone, taken…
        (
            "4k^3/8/8/F7/8/8/8/4K^3 / J/w",
            r#"["a5","a6","tokin"]"#,
            "a5-a6=+F",
        ),
        // …or declined: an ordinary move
        (
            "4k^3/8/8/F7/8/8/8/4K^3 / J/w",
            r#"["a5","a6",null]"#,
            "a5-a6",
        ),
        // E4 promotion, ōgi, forced on the last rank
        (
            "4k^3/F7/8/8/8/8/8/4K^3 / J/w",
            r#"["a7","a8","tokin"]"#,
            "a7-a8=+F",
        ),
        // E4 promotion, ōgi, leaving the zone
        (
            "4k^3/8/3S4/8/8/8/8/4K^3 / J/j",
            r#"["d6","c5","promotedsilver"]"#,
            "d6-c5=+S",
        ),
        // E4 promotion by capture, second player's fu taking a chess piece
        (
            "4k^3/8/8/8/8/8/1f6/RR2K^3 / j/W",
            r#"["b2","b1","tokin"]"#,
            "b2+b1=+f/f",
        ),
        // E4 promotion by capture, second player's rook taking an ōgi lance
        (
            "4k^3/8/8/8/8/1r6/8/1L2K^3 / j/J",
            r#"["b3","b1","dragon"]"#,
            "b3+b1=+r/l",
        ),
        // E2 castling
        (
            "4k^3/8/8/8/8/8/8/4K^2+R / W/w",
            r#"["e1","g1",null]"#,
            "e1~g1",
        ),
        // E3 en passant: the second player's pawn takes the marked pawn on b4
        (
            "4k^3/8/8/8/p-P6/8/8/4K^3 / w/W",
            r#"["a4","b3",null]"#,
            "a4~b3",
        ),
        // E5 drop, first then second player
        (
            "4k^3/8/8/8/8/8/8/4K^3 F/ J/w",
            r#"[null,"e4","fu"]"#,
            "F*e4",
        ),
        (
            "4k^3/8/8/8/8/8/8/4K^3 /f j/W",
            r#"[null,"e5","fu"]"#,
            "f*e5",
        ),
        // E5 drop of another piece than the Fu
        (
            "4k^3/8/8/8/8/8/8/4K^3 GR/ J/w",
            r#"[null,"e4","rook"]"#,
            "R*e4",
        ),
        (
            "4k^3/8/8/8/8/8/8/4K^3 /ns j/J",
            r#"[null,"d5","knight"]"#,
            "n*d5",
        ),
        // Ōgi against xiongqi (*Kernel — Sanki* §I.6). An ōgi capturer of a
        // xiongqi piece: a Fu…
        (
            "7k^/8/8/8/+s7/8/8/R3K^3 / J/c",
            r#"["a1","a4",null]"#,
            "a1+a4/F",
        ),
        // … but of the Cannon, which is turned: a Prisoner, `/F'`.
        (
            "7k^/8/8/8/c7/8/8/R3K^3 / J/c",
            r#"["a1","a4",null]"#,
            "a1+a4/F'",
        ),
        // A xiongqi capturer of an ōgi piece: no suffix, the piece is kept…
        (
            "r6k^/8/8/8/F7/8/8/4K^3 / c/J",
            r#"["a8","a4",null]"#,
            "a8+a4",
        ),
        // … but of a Prisoner, which is returned: its Cannon again, `/c`.
        (
            "r6k^/8/8/8/F'7/8/8/4K^3 / c/J",
            r#"["a8","a4",null]"#,
            "a8+a4/c",
        ),
        // A Prisoner's board move: no suffix, even into the ōgi zone.
        (
            "7k^/8/8/3F'4/8/8/8/4K^3 / J/c",
            r#"["d5","d6",null]"#,
            "d5-d6",
        ),
        // E5 drops: the hand token as held — the Prisoner under its
        // derivation marker, the Fu bare, the xiongqi player's Cannon.
        (
            "7k^/8/8/8/8/8/8/4K^3 FF'/ J/c",
            r#"[null,"e7","prisoner"]"#,
            "F'*e7",
        ),
        (
            "7k^/8/8/8/8/8/8/4K^3 FF'/ J/c",
            r#"[null,"e7","fu"]"#,
            "F*e7",
        ),
        (
            "7k^/8/8/8/8/8/8/4K^3 /c c/J",
            r#"[null,"d4","cannon"]"#,
            "c*d4",
        ),
        // The seats swapped.
        (
            "7K^/8/8/8/8/8/8/4k^3 C/f' C/j",
            r#"[null,"d4","cannon"]"#,
            "C*d4",
        ),
        (
            "7K^/8/8/8/8/8/8/4k^3 C/f' j/C",
            r#"[null,"e2","prisoner"]"#,
            "f'*e2",
        ),
    ];

    #[test]
    fn to_pmn_matches_the_rules_document() {
        for (feen, mv, pmn) in CASES {
            let p = position(feen);
            assert_eq!(to_pmn(&p, &content(mv)).as_deref(), Ok(*pmn), "{feen} {mv}");
        }
    }

    #[test]
    fn from_pmn_reads_the_content_back() {
        for (feen, mv, pmn) in CASES {
            let p = position(feen);
            assert_eq!(from_pmn(&p, pmn), Ok(content(mv)), "{pmn}");
            assert_eq!(parse_canonical(&p, pmn), Ok(content(mv)), "{pmn}");
        }
    }

    #[test]
    fn non_canonical_spellings_are_refused() {
        let cases: &[(&str, &str, &str)] = &[
            ("4k^3/8/8/8/8/8/8/4K^2+R / W/w", "e1-g1", "e1~g1"),
            ("4k^3/8/8/8/r7/8/8/R3K^3 / W/w", "a1-a4", "a1+a4"),
            ("4k^3/8/8/8/r7/8/8/R3K^3 / J/w", "a1+a4", "a1+a4/F"),
            ("4k^3/8/8/8/r7/8/8/R3K^3 / J/w", "a1+a4/f", "a1+a4/F"),
            ("4k^3/8/8/8/+f7/8/8/R3K^3 / W/j", "a1+a4", "a1+a4/f"),
            ("4k^3/8/8/8/+r7/8/8/R3K^3 / J/j", "a1+a4", "a1+a4/R"),
            ("4k^3/8/8/8/+r7/8/8/R3K^3 / J/j", "a1+a4/r", "a1+a4/R"),
            ("4k^3/8/8/8/s7/8/8/R3K^3 / W/j", "a1+a4/s", "a1+a4"),
            ("4k^3/8/8/F7/8/8/8/4K^3 / J/w", "a5-a6=+f", "a5-a6=+F"),
            ("4k^3/8/8/F7/8/8/8/4K^3 / J/w", "a5+a6=+F", "a5-a6=+F"),
            ("4k^3/8/8/8/p-P6/8/8/4K^3 / w/W", "a4+b3", "a4~b3"),
            ("4k^3/8/8/8/p-P6/8/8/4K^3 / w/W", "a4-b3", "a4~b3"),
        ];
        for (feen, spelled, canonical) in cases {
            let p = position(feen);
            assert_eq!(
                parse_canonical(&p, spelled),
                Err(PmnError::NotCanonical {
                    canonical: (*canonical).to_owned()
                }),
                "{spelled}"
            );
        }
    }

    #[test]
    fn an_ogi_promotion_is_named_by_the_promoted_form_of_the_mover() {
        use crate::domain::outcome::IllegalReason;

        let forced = position("4k^3/F7/8/8/8/8/8/4K^3 / J/w");
        // Where the Fu would have no move left, declining is no legal move.
        assert_eq!(
            parse_canonical(&forced, "a7-a8"),
            Err(PmnError::Illegal(IllegalReason::IllegalPromotion))
        );
        // The promoted form of another piece is not the Fu's.
        assert!(matches!(
            parse_canonical(&forced, "a7-a8=+S"),
            Err(PmnError::Illegal(_))
        ));
        // A token that is no promoted form of ōgi names nothing: a bare
        // letter, a chess piece, a promoted King.
        for unknown in ["a7-a8=F", "a7-a8=Q", "a7-a8=+Q", "a7-a8=+K", "a7-a8=-F"] {
            assert_eq!(
                from_pmn(&forced, unknown),
                Err(PmnError::UnknownPiece),
                "{unknown}"
            );
        }
        // Outside the zone a promotion is refused.
        let outside = position("4k^3/8/8/8/F7/8/8/4K^3 / J/w");
        assert!(matches!(
            parse_canonical(&outside, "a4-a5=+F"),
            Err(PmnError::Illegal(_))
        ));
        assert!(parse_canonical(&outside, "a4-a5").is_ok());
    }

    /// Every string of up to five characters over the characters PMN is
    /// written with: `from_pmn` reports an `invalid` error exactly where
    /// `well_formed` refuses, with the same error — SEI's two classes cannot
    /// drift apart between the two functions.
    #[test]
    fn from_pmn_and_well_formed_draw_one_line_between_invalid_and_illegal() {
        const ALPHABET: [char; 13] = [
            'e', 'i', '1', '9', 'F', 'q', '+', '-', '~', '=', '/', '*', '.',
        ];
        let positions = [
            position("4k^3/8/8/8/8/8/8/4K^3 F/ J/w"),
            position("4k^3/8/8/8/8/8/8/4K^3 / W/c"),
        ];
        let mut strings = vec![String::new()];
        let mut from = 0;
        for _ in 0..5 {
            let upto = strings.len();
            for at in from..upto {
                for c in ALPHABET {
                    let mut next = strings[at].clone();
                    next.push(c);
                    strings.push(next);
                }
            }
            from = upto;
        }
        let (mut refused, mut read) = (0_u32, 0_u32);
        for text in &strings {
            let formed = well_formed(text);
            assert!(
                matches!(
                    formed,
                    Ok(()) | Err(PmnError::Malformed | PmnError::DropWithoutPiece)
                ),
                "{text}"
            );
            for p in &positions {
                match (from_pmn(p, text), &formed) {
                    (Err(error), Err(expected)) => assert_eq!(&error, expected, "{text}"),
                    (Err(error), Ok(())) => assert!(!error.is_invalid(), "{text}: {error:?}"),
                    (Ok(_), Ok(())) => read += 1,
                    (Ok(_), Err(_)) => panic!("{text}: read, yet not well-formed"),
                }
            }
            if formed.is_err() {
                refused += 1;
            }
        }
        assert_eq!(strings.len(), 402_234);
        assert!(refused > 0 && read > 0);
    }

    #[test]
    fn well_formed_is_the_position_free_half_of_from_pmn() {
        for ok in [
            "e2-e4",
            "e4+d5",
            "e1~g1",
            "a7-a8=Q",
            "b2+b1=+f/f",
            "d6-c5=+S",
            "F*e4",
            "...",
            "+e2",
            "F.e4",
            "i9-i8",
            "+F*e4",
        ] {
            assert_eq!(well_formed(ok), Ok(()), "{ok}");
        }
        assert_eq!(well_formed("*e4"), Err(PmnError::DropWithoutPiece));
        for bad in [
            "e1e2", "e1-", "e1-e2=Q/", "", "e2-e4=", "-e4", "Q*", "e01-e2", "E1-e2", "e1-1e",
        ] {
            assert_eq!(well_formed(bad), Err(PmnError::Malformed), "{bad}");
        }
    }

    #[test]
    fn invalid_and_illegal_are_told_apart() {
        let p = position("4k^3/8/8/8/8/8/8/4K^3 F/ J/w");
        assert_eq!(from_pmn(&p, "*e4"), Err(PmnError::DropWithoutPiece));
        assert!(from_pmn(&p, "*e4").unwrap_err().is_invalid());
        assert_eq!(from_pmn(&p, "e1e2"), Err(PmnError::Malformed));
        // A movement from a square to itself is PMN (§10.2 holds the matter
        // semantic), and a square is any CELL coordinate: `illegal`, both.
        assert_eq!(well_formed("e1-e1"), Ok(()));
        assert_eq!(
            from_pmn(&p, "e1-e1"),
            Err(PmnError::Illegal(
                crate::domain::outcome::IllegalReason::IllegalDestination
            ))
        );
        assert!(matches!(
            parse_canonical(&p, "e1-e1"),
            Err(PmnError::Illegal(_))
        ));
        for off in [
            "e-e2", "e1-e4B", "aaa1-e2", "e1-e1000", "e1A-e2", "e1Ab2-e2",
        ] {
            assert_eq!(well_formed(off), Ok(()), "{off}");
            assert_eq!(from_pmn(&p, off), Err(PmnError::OffBoard), "{off}");
        }
        assert_eq!(from_pmn(&p, "e1-"), Err(PmnError::Malformed));
        assert_eq!(from_pmn(&p, "e1-e2=Q/"), Err(PmnError::Malformed));
        assert_eq!(from_pmn(&p, "i9-i8"), Err(PmnError::OffBoard));
        assert_eq!(from_pmn(&p, "..."), Err(PmnError::UnsupportedForm));
        assert_eq!(from_pmn(&p, "+e2"), Err(PmnError::UnsupportedForm));
        assert_eq!(from_pmn(&p, "F.e4"), Err(PmnError::UnsupportedForm));
        // The in-place mutation is a PMN form — `illegal`, not `invalid`.
        assert_eq!(from_pmn(&p, "e1=G"), Err(PmnError::UnsupportedForm));
        assert!(!from_pmn(&p, "e1=G").unwrap_err().is_invalid());
        assert_eq!(from_pmn(&p, "i9=G"), Err(PmnError::UnsupportedForm));
        for foreign in [
            "+e2/f",
            "F.e4=+F/f",
            "e1=+G",
            "e1=F'",
            "F*e4=+F",
            "+i9",
            "F.i9",
        ] {
            assert_eq!(well_formed(foreign), Ok(()), "{foreign}");
            assert_eq!(
                from_pmn(&p, foreign),
                Err(PmnError::UnsupportedForm),
                "{foreign}"
            );
        }
        // What PMN's grammar does not read is `invalid`, whatever it looks like.
        for bad in [
            "e1=",
            "e1=?",
            "=G",
            "e1=G/f",
            "+",
            "+?",
            "+e2=Q",
            "+e2/",
            "+e2/?",
            "..",
            "....",
            "F.",
            "F.?",
            "?.e4",
            "F.e4=",
            "F.e4/",
            "F*e4/f",
            "F*e4=",
            "F*e4=?",
            "?*e4",
            "F**e4",
            "*",
            ".",
            "*?",
            "*e4/f",
            "e1-e2/f",
            "e1-e2=Q/f",
            "i9-i8=Q/",
            "?*i9",
            "e1--e2",
            "e1+e2=Q=Q",
            "e1+e2/f/f",
        ] {
            assert_eq!(well_formed(bad), Err(PmnError::Malformed), "{bad}");
            assert_eq!(from_pmn(&p, bad), Err(PmnError::Malformed), "{bad}");
        }
        // A drop names its piece — both drops PMN has.
        for nameless in ["*e4", ".e4", "*i9", "*e4=+F", ".e4/f"] {
            assert_eq!(
                well_formed(nameless),
                Err(PmnError::DropWithoutPiece),
                "{nameless}"
            );
            assert_eq!(
                from_pmn(&p, nameless),
                Err(PmnError::DropWithoutPiece),
                "{nameless}"
            );
        }
        assert_eq!(from_pmn(&p, "+F*e4"), Err(PmnError::UnknownPiece));
        assert_eq!(from_pmn(&p, "F'*e4"), Err(PmnError::UnknownPiece));
        assert_eq!(from_pmn(&p, "Q*e4"), Err(PmnError::UnknownPiece));
        assert!(!from_pmn(&p, "Q*e4").unwrap_err().is_invalid());
        // Well-formed, wrong case for the dropper: reads as the piece, then
        // fails canonicity (the first player's hand holds `F`, written `F`).
        assert!(matches!(
            parse_canonical(&p, "f*e4"),
            Err(PmnError::NotCanonical { .. })
        ));
        // Well-formed, legal content, but an illegal move.
        assert!(matches!(
            parse_canonical(&p, "e1-e3"),
            Err(PmnError::Illegal(_))
        ));
    }

    #[test]
    fn the_marker_selects_nothing_in_a_drop_between_two_players_of_one_style() {
        // *Kernel — Sanki* §I.2: between two ōgi players `F'` is the Fu it
        // spells. Read as the Fu, it is the canonical string of the drop
        // exactly when the hand holds the token so written — a hand no rule
        // fills, but one a position may show —, so that the string `to_pmn`
        // writes for a legal drop is always one `parse_canonical` accepts.
        let fu = content(r#"[null,"e4","fu"]"#);
        let bare = position("4k^3/8/8/8/8/8/8/4K^3 F/ J/j");
        assert_eq!(from_pmn(&bare, "F'*e4"), Ok(fu.clone()));
        assert_eq!(
            parse_canonical(&bare, "F'*e4"),
            Err(PmnError::NotCanonical {
                canonical: "F*e4".to_owned()
            })
        );
        let marked = position("4k^3/8/8/8/8/8/8/4K^3 F'/ J/j");
        assert_eq!(to_pmn(&marked, &fu).as_deref(), Ok("F'*e4"));
        assert_eq!(parse_canonical(&marked, "F'*e4"), Ok(fu.clone()));
        assert_eq!(
            parse_canonical(&marked, "F*e4"),
            Err(PmnError::NotCanonical {
                canonical: "F'*e4".to_owned()
            })
        );
        // Between two xiongqi players, likewise: `C'` is the Cannon it
        // spells; and `F'` is the letter `F`, which xiongqi does not have in
        // a camp of its own — no Prisoner without another style to face.
        let cannon = content(r#"[null,"e4","cannon"]"#);
        let mirror = position("k^7/8/8/8/8/8/8/4K^3 C'/ C/c");
        assert_eq!(to_pmn(&mirror, &cannon).as_deref(), Ok("C'*e4"));
        assert_eq!(parse_canonical(&mirror, "C'*e4"), Ok(cannon));
        for unknown in ["F'*e4", "f'*e4", "F*e4"] {
            assert_eq!(
                from_pmn(&mirror, unknown),
                Err(PmnError::UnknownPiece),
                "{unknown}"
            );
        }
        // Every legal drop of these hands round-trips.
        for feen in [
            "4k^3/8/8/8/8/8/8/4K^3 F'/ J/j",
            "4k^3/8/8/8/8/8/8/4K^3 FF'/ J/j",
            "k^7/8/8/8/8/8/8/4K^3 C'/ C/c",
            "7k^/8/8/8/8/8/8/4K^3 FF'/c J/c",
            "7k^/8/8/8/8/8/8/4K^3 FF'/c c/J",
        ] {
            let p = position(feen);
            let mut drops = 0;
            for mv in crate::engine::legal_moves(&p) {
                if mv.is_drop() {
                    let written = to_pmn(&p, &mv).expect("a legal drop");
                    assert_eq!(parse_canonical(&p, &written), Ok(mv), "{feen} {written}");
                    drops += 1;
                }
            }
            assert!(drops > 50, "{feen}");
        }
    }

    #[test]
    fn a_dropped_piece_is_named_in_the_vocabulary_of_its_style() {
        use crate::domain::outcome::IllegalReason;
        // Ōgi against xiongqi, the ōgi player to move: `F'` is the Prisoner,
        // whether or not the hand holds one — that is legality's.
        let ogi = position("7k^/8/8/8/8/8/8/4K^3 F/c J/c");
        assert_eq!(
            from_pmn(&ogi, "F'*e4"),
            Ok(content(r#"[null,"e4","prisoner"]"#))
        );
        assert_eq!(
            parse_canonical(&ogi, "F'*e4"),
            Err(PmnError::Illegal(IllegalReason::IllegalDrop))
        );
        assert_eq!(from_pmn(&ogi, "F*e4"), Ok(content(r#"[null,"e4","fu"]"#)));
        // The Cannon is no piece of the ōgi vocabulary, in either case, and
        // no ōgi piece but the Prisoner is derived.
        for unknown in ["C*e4", "c*e4", "C'*e4", "R'*e4", "S'*e4", "+F'*e4"] {
            assert_eq!(
                from_pmn(&ogi, unknown),
                Err(PmnError::UnknownPiece),
                "{unknown}"
            );
        }
        // The xiongqi player to move: its Cannon, and nothing else — not the
        // Fu, not the Prisoner, not a Chariot.
        let xiongqi = position("7k^/8/8/8/8/8/8/4K^3 F/c c/J");
        assert_eq!(
            from_pmn(&xiongqi, "c*e4"),
            Ok(content(r#"[null,"e4","cannon"]"#))
        );
        assert_eq!(
            parse_canonical(&xiongqi, "c*e4"),
            from_pmn(&xiongqi, "c*e4")
        );
        for unknown in ["F*e4", "f*e4", "F'*e4", "f'*e4", "r*e4", "s*e4", "c'*e4"] {
            assert_eq!(
                from_pmn(&xiongqi, unknown),
                Err(PmnError::UnknownPiece),
                "{unknown}"
            );
        }
        // The wrong case reads as the piece, then fails canonicity.
        assert_eq!(
            parse_canonical(&xiongqi, "C*e4"),
            Err(PmnError::NotCanonical {
                canonical: "c*e4".to_owned()
            })
        );
        // Against chess no table lists a derived piece.
        let chess = position("4k^3/8/8/8/8/8/8/4K^3 F/ J/w");
        assert_eq!(from_pmn(&chess, "F'*e4"), Err(PmnError::UnknownPiece));
        // No xiongqi player holds a Cannon to drop against chess or against
        // xiongqi; the name is its table's all the same.
        let cw = position("k^7/8/8/8/8/8/8/4K^3 / C/w");
        assert_eq!(
            parse_canonical(&cw, "C*e4"),
            Err(PmnError::Illegal(IllegalReason::IllegalDrop))
        );
    }
}
