//! Move → Effect resolution — the single entry point of the legality layer.
//!
//! This is the "Legality" stage of the kernel pipeline
//! (`legality -> apply -> canonicalize -> tick -> terminal`): given a parsed
//! [`Move`] and the current [`Position`], it classifies the half-move, dispatches
//! to the appropriate fine-grained resolver (castling, en passant, promotion,
//! drop, self-check), and yields either a fully resolved [`Effect`] ready for
//! [`crate::apply`] or the precise [`IllegalReason`] that rejects the move.
//!
//! The fine-grained modules of `legality` are the *tools*; this module is the
//! *composition* that turns them into the layer's verdict. It therefore names
//! [`apply::Effect`](crate::apply::Effect) — the shared hand-off vocabulary
//! between the adjacent `legality` and `apply` layers (apply already names
//! [`CastlingMove`](crate::legality::castling::CastlingMove), embedded in
//! `Effect`). Keeping a single `Effect` vocabulary, rather than mirroring it with
//! a legality-owned twin, gives one source of truth for the shape of board
//! effects.
//!
//! Scope boundaries:
//! - **Structural drop legality** is delegated to [`crate::legality::drops`];
//!   **uchifuzume** (drop-mate of a Fu) is a terminal-layer concern and is *not*
//!   evaluated here.
//! - **Transient markers** (`+`/`-`) are *not* recomposed here — that is the role
//!   of [`crate::canonicalize`]. `resolve` reports the mover's token as-is.

use crate::apply::Effect;
use crate::domain::actor::ActorName;
use crate::domain::half_move::Move;
use crate::domain::outcome::IllegalReason;
use crate::domain::piece::Piece;
use crate::domain::side::Side;
use crate::domain::square::Square;
use crate::legality::castling::resolve_castling;
use crate::legality::drops::{drop_is_legal, is_named};
use crate::legality::en_passant::en_passant_capture;
use crate::legality::promotion::resolve_promotion;
use crate::legality::self_check::move_is_safe;
use crate::movement::generate::piece_destinations;
use crate::movement::kind::is_foot_soldier;
use crate::position::Position;

/// File of the king's home square (column `e`).
const KING_FILE: u8 = 4;
/// File of the king's kingside castling target (column `g`).
const KINGSIDE_FILE: u8 = 6;
/// File of the king's queenside castling target (column `c`).
const QUEENSIDE_FILE: u8 = 2;
/// Home rank of the first player (rank 1).
const HOME_RANK_FIRST: u8 = 0;
/// Home rank of the second player (rank 8).
const HOME_RANK_SECOND: u8 = Square::RANK_COUNT - 1;

/// Resolves a parsed half-move against `position` into the board-and-hands
/// [`Effect`] it produces, or the [`IllegalReason`] that rejects it.
///
/// The move is judged from the point of view of the side to move
/// ([`Position::active_side`]); a move by, or onto, the wrong side is reported
/// rather than silently reinterpreted.
pub fn resolve(position: &Position, mv: &Move) -> Result<Effect, IllegalReason> {
    match mv {
        Move::Board { from, to, actor } => resolve_board(position, *from, *to, actor.as_ref()),
        Move::Drop { piece, to } => resolve_drop(position, piece, *to),
    }
}

/// Resolves a board move (ordinary move, capture, castling, en passant or
/// promotion) into its [`Effect`].
fn resolve_board(
    position: &Position,
    from: Square,
    to: Square,
    actor: Option<&ActorName>,
) -> Result<Effect, IllegalReason> {
    let side = position.active_side();
    let variant = position.active_variant();
    let variants = position.variants();
    let piece_at = |square: Square| position.piece_at(square);

    // The source square must carry a piece of the side to move.
    let mover = match piece_at(from) {
        Some(piece) if piece.belongs_to(side) => piece,
        _ => return Err(IllegalReason::NoMoverPieceAtSource),
    };

    // Castling (the variant that castles: chess): the variant's royal moving
    // onto its c/g home square. Castling always lands on an EMPTY square; a
    // two-file displacement onto an OCCUPIED one falls through to the
    // ordinary resolution, where no King reaches it. An ōgi or a xiongqi King
    // never castles: its two-file displacement is an ordinary, unreachable
    // destination.
    //
    // The possibility first, the actor second (*Kernel — Sanki* §I.4,
    // conditions 1 and 2): a castling that is not available is
    // `IllegalCastling` whatever it names, and one that is available names
    // nothing — a castling promotes no piece, so `actor` MUST be `null`, as
    // for every other board move that does not promote.
    if variant.castles()
        && mover.is_royal()
        && is_castle_target(side, from, to)
        && piece_at(to).is_none()
    {
        return match resolve_castling(side, variants, from, to, piece_at) {
            Some(_) if actor.is_some() => Err(IllegalReason::IllegalPromotion),
            Some(castling) => Ok(Effect::Castle(castling)),
            None => Err(IllegalReason::IllegalCastling),
        };
    }

    // Geometric reachability (blocking and friendly-occupancy already excluded
    // by the generator). The closure is consumed by this single call.
    let reachable = piece_destinations(mover, variants, from, |square: Square| {
        piece_at(square).map(Piece::side)
    })
    .contains(&to);

    // En passant: a foot-soldier arrival on an *empty* square may hide a capture
    // whose victim is not on the destination — so the resolution runs whenever
    // the mover is a foot soldier and the destination is empty, INDEPENDENTLY of
    // pseudo-legal reachability. The distinction matters per capturer: a chess
    // Pawn's diagonal step onto an empty square is never pseudo-legal (en
    // passant is also what makes the move reachable), but a post-river xiongqi
    // Soldier's sideways step onto an empty square IS pseudo-legal — gating the
    // resolution on `!reachable` would silently degrade that capture into a
    // quiet step, leaving the victim on the board. `en_passant_capture` itself
    // validates the geometry and the victim's `-` marker, so a plain push or a
    // victimless sideways step resolves to `None` and stays quiet.
    let ep_captured = if is_foot_soldier(mover, variants) && piece_at(to).is_none() {
        en_passant_capture(variants, side, from, to, piece_at)
    } else {
        None
    };

    if !reachable && ep_captured.is_none() {
        // Refine the diagnostic for a destination occupied by a friendly piece;
        // any other unreachable destination is reported as illegal (a finer
        // BlockedPath verdict would require dedicated path analysis).
        return Err(match piece_at(to) {
            Some(piece) if piece.belongs_to(side) => IllegalReason::FriendlyDestination,
            _ => IllegalReason::IllegalDestination,
        });
    }

    // Promotion: resolve the piece that actually lands on `to`. Where the move
    // does not promote — off the promotion rank or zone, or with the option
    // declined (ōgi in its zone, the xiongqi Soldier on its last rank) —
    // `resolve_promotion` returns `None` (the mover is placed unchanged); it
    // rejects a superfluous actor. En passant never lands on a promotion rank,
    // so the two cases never combine.
    let placed = match resolve_promotion(variants, mover, from, to, actor) {
        Ok(Some(promoted)) => promoted,
        Ok(None) => mover,
        Err(_) => return Err(IllegalReason::IllegalPromotion),
    };

    // Victim square: the en passant square if any, otherwise the destination when
    // it carries an enemy piece (a friendly destination was rejected above).
    let captured = match ep_captured {
        Some(square) => Some(square),
        None => piece_at(to).map(|_| to),
    };

    // The move must not leave the mover's own royal in check.
    if !move_is_safe(
        side,
        variants,
        Some(from),
        to,
        placed,
        ep_captured,
        piece_at,
    ) {
        return Err(IllegalReason::LeavesRoyalInCheck);
    }

    Ok(Effect::Board {
        from,
        to,
        placed,
        captured,
    })
}

/// Resolves a drop (placement from the reserve) into its [`Effect`].
fn resolve_drop(
    position: &Position,
    name: &ActorName,
    to: Square,
) -> Result<Effect, IllegalReason> {
    let side = position.active_side();
    let variants = position.variants();
    let piece_at = |square: Square| position.piece_at(square);

    // Find the held piece the actor names. "Droppable" is the universal rule
    // — the token's case matches its holder's side — and the token is one a
    // table lists in the hand; its name is read in the piece vocabulary of
    // the variant of its **style** (`is_named`; *Kernel — Sanki* §I.4,
    // condition 1), so that `fu` and `prisoner` tell an ōgi player's `F` from
    // its `F'`, and a name outside that vocabulary names nothing. No gate on
    // the mover's variant is needed above that: a chess player's table lists
    // no piece in the hand, and under canonical play a chess or a xiongqi
    // tray holds opponent-case pieces only — but for the Cannon a xiongqi
    // player takes back from an ōgi player's Prisoner. Held pieces of one
    // name are interchangeable for dropping, so the first match is taken;
    // the exact held token is placed, its derivation marker with it.
    let held = position
        .hand(side)
        .find(|(piece, _)| piece.belongs_to(side) && is_named(*piece, name, variants))
        .map(|(piece, _)| piece)
        .ok_or(IllegalReason::IllegalDrop)?;

    // Structural drop legality (empty destination; a square the piece can
    // move from; nifu).
    // Uchifuzume is evaluated by the terminal layer, not here.
    if drop_is_legal(held, to, variants, piece_at).is_err() {
        return Err(IllegalReason::IllegalDrop);
    }

    // A drop must not leave the mover's own royal in check.
    if !move_is_safe(side, variants, None, to, held, None, piece_at) {
        return Err(IllegalReason::LeavesRoyalInCheck);
    }

    Ok(Effect::Drop { piece: held, to })
}

/// Whether `from -> to` is a castling attempt for `side`: the king stands on its
/// home `e` square and moves onto the `c` or `g` square of the same home rank.
#[inline]
const fn is_castle_target(side: Side, from: Square, to: Square) -> bool {
    let home = match side {
        Side::First => HOME_RANK_FIRST,
        Side::Second => HOME_RANK_SECOND,
    };
    from.rank() == home
        && from.file() == KING_FILE
        && to.rank() == home
        && (to.file() == KINGSIDE_FILE || to.file() == QUEENSIDE_FILE)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )]

    use super::resolve;
    use crate::apply::Effect;
    use crate::domain::half_move::Move;
    use crate::domain::outcome::IllegalReason;
    use crate::domain::piece::Piece;
    use crate::domain::square::Square;
    use crate::legality::castling::CastlingMove;
    use crate::position::Position;
    use sashite_epin::Identifier as Epin;

    fn pos(feen: &str) -> Position {
        Position::parse(feen).expect("valid Sanki FEEN")
    }

    fn sq(s: &str) -> Square {
        Square::parse(s).expect("valid square")
    }

    fn piece(token: &str) -> Piece {
        Piece::new(Epin::parse(token).expect("valid EPIN token"))
    }

    fn board_move(from: &str, to: &str) -> Move {
        Move::Board {
            from: sq(from),
            to: sq(to),
            actor: None,
        }
    }

    #[test]
    fn quiet_move_produces_a_board_without_capture() {
        let p = pos("4k^3/8/8/8/8/8/8/R3K^3 / W/w");
        let effect = resolve(&p, &board_move("a1", "a4")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("a1"),
                to: sq("a4"),
                placed: piece("R"),
                captured: None,
            }
        );
    }

    #[test]
    fn ordinary_capture_carries_the_destination_square() {
        let p = pos("r3k^3/8/8/8/8/8/8/R3K^3 / W/w");
        let effect = resolve(&p, &board_move("a1", "a8")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("a1"),
                to: sq("a8"),
                placed: piece("R"),
                captured: Some(sq("a8")),
            }
        );
    }

    #[test]
    fn no_piece_at_source() {
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 / W/w");
        assert_eq!(
            resolve(&p, &board_move("a1", "a2")),
            Err(IllegalReason::NoMoverPieceAtSource)
        );
    }

    #[test]
    fn friendly_destination_diagnosed() {
        // Rook a1; friendly King on e1 blocks arrival along the rank.
        let p = pos("4k^3/8/8/8/8/8/8/R3K^3 / W/w");
        assert_eq!(
            resolve(&p, &board_move("a1", "e1")),
            Err(IllegalReason::FriendlyDestination)
        );
    }

    #[test]
    fn unreachable_destination() {
        // b3 is on no rook line from a1.
        let p = pos("4k^3/8/8/8/8/8/8/R3K^3 / W/w");
        assert_eq!(
            resolve(&p, &board_move("a1", "b3")),
            Err(IllegalReason::IllegalDestination)
        );
    }

    #[test]
    fn kingside_castling_produces_a_castle() {
        // King e1, Rook `+R` on h1; path clear and unattacked.
        let p = pos("4k^3/8/8/8/8/8/8/4K^2+R / W/w");
        let effect = resolve(&p, &board_move("e1", "g1")).expect("legal castling");
        assert_eq!(
            effect,
            Effect::Castle(CastlingMove {
                king_from: sq("e1"),
                king_to: sq("g1"),
                rook_from: sq("h1"),
                rook_to: sq("f1"),
            })
        );
    }

    #[test]
    fn castling_without_right_is_illegal() {
        // Same geometry but the Rook is `R` (without the `+` marker).
        let p = pos("4k^3/8/8/8/8/8/8/4K^2R / W/w");
        assert_eq!(
            resolve(&p, &board_move("e1", "g1")),
            Err(IllegalReason::IllegalCastling)
        );
    }

    #[test]
    fn castling_names_no_piece() {
        // An available castling under an actor: the possibility holds, the
        // actor rule does not (§I.4, condition 2) — on either wing, for
        // either seat, whatever the name.
        for (feen, from, to) in [
            ("4k^3/8/8/8/8/8/8/4K^2+R / W/w", "e1", "g1"),
            ("4k^3/8/8/8/8/8/8/+R3K^3 / W/w", "e1", "c1"),
            ("4k^2+r/8/8/8/8/8/8/4K^3 / w/W", "e8", "g8"),
            ("+r3k^3/8/8/8/8/8/8/4K^3 / w/W", "e8", "c8"),
        ] {
            let p = pos(feen);
            assert!(resolve(&p, &board_move(from, to)).is_ok(), "{feen}");
            for actor in ["king", "rook", "queen", "tokin"] {
                let named = Move::parse(&format!(r#"["{from}","{to}","{actor}"]"#)).unwrap();
                assert_eq!(
                    resolve(&p, &named),
                    Err(IllegalReason::IllegalPromotion),
                    "{feen} {actor}"
                );
            }
        }
        // The first failing condition names the reason: a castling that is
        // not available is refused as one, whatever it names.
        let without_right = pos("4k^3/8/8/8/8/8/8/4K^2R / W/w");
        let named = Move::parse(r#"["e1","g1","queen"]"#).unwrap();
        assert_eq!(
            resolve(&without_right, &named),
            Err(IllegalReason::IllegalCastling)
        );
    }

    #[test]
    fn en_passant_resolved() {
        // White pawn e5; diminished black pawn `-p` on d5. exd6 e.p.
        let p = pos("4k^3/8/8/3-pP3/8/8/8/4K^3 / W/w");
        let effect = resolve(&p, &board_move("e5", "d6")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("e5"),
                to: sq("d6"),
                placed: piece("P"),
                captured: Some(sq("d5")),
            }
        );
    }

    #[test]
    fn no_en_passant_between_two_xiongqi_players() {
        // Pure xiongqi: a Soldier never double-steps, so the sideways step
        // g6->f6 beside a Soldier on f5 is a quiet step — whatever a crafted
        // token spells (`-s` is no piece at all).
        for victim in ["s", "-s"] {
            let p = pos(&format!("7k^/8/6+S1/5{victim}2/8/8/8/K^7 / C/c"));
            let effect = resolve(&p, &board_move("g6", "f6")).expect("legal");
            assert_eq!(
                effect,
                Effect::Board {
                    from: sq("g6"),
                    to: sq("f6"),
                    placed: piece("+S"),
                    captured: None,
                },
                "{victim}"
            );
        }
    }

    #[test]
    fn cross_variant_soldier_takes_chess_pawn_en_passant() {
        // First plays xiongqi, Second plays chess: Soldier g6 takes the
        // double-stepped `-p` on f5 via the sideways step onto f6. The step
        // onto the EMPTY skipped square is pseudo-legally reachable, and MUST
        // still resolve as the en-passant capture of f5 — not as a quiet step.
        let p = pos("7k^/8/6+S1/5-p2/8/8/8/K^7 / C/w");
        let effect = resolve(&p, &board_move("g6", "f6")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("g6"),
                to: sq("f6"),
                placed: piece("+S"),
                captured: Some(sq("f5")),
            }
        );
    }

    #[test]
    fn victimless_sideways_step_stays_quiet() {
        // Same geometry with no `-` victim behind the skipped square: the
        // sideways step is an ordinary quiet move, no capture is invented.
        let p = pos("7k^/8/6+S1/8/8/8/8/K^7 / C/c");
        let effect = resolve(&p, &board_move("g6", "f6")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("g6"),
                to: sq("f6"),
                placed: piece("+S"),
                captured: None,
            }
        );
    }

    #[test]
    fn chess_double_step_is_not_misread_as_en_passant() {
        // A `+P` double step lands on an empty square with the EP resolution now
        // running unconditionally for foot soldiers: it must stay capture-less.
        let p = pos("4k^3/8/8/8/8/8/4+P3/4K^3 / W/w");
        let effect = resolve(&p, &board_move("e2", "e4")).expect("legal");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("e2"),
                to: sq("e4"),
                placed: piece("+P"),
                captured: None,
            }
        );
    }

    #[test]
    fn chess_promotion_with_actor() {
        let p = pos("4k^3/1P6/8/8/8/8/8/4K^3 / W/w");
        let mv = Move::Board {
            from: sq("b7"),
            to: sq("b8"),
            actor: Some(crate::domain::actor::ActorName::parse("queen").expect("name")),
        };
        let effect = resolve(&p, &mv).expect("legal promotion");
        assert_eq!(
            effect,
            Effect::Board {
                from: sq("b7"),
                to: sq("b8"),
                placed: piece("Q"),
                captured: None,
            }
        );
    }

    #[test]
    fn chess_promotion_without_actor_is_illegal() {
        // In chess the promotion target must be named by the actor.
        let p = pos("4k^3/1P6/8/8/8/8/8/4K^3 / W/w");
        assert_eq!(
            resolve(&p, &board_move("b7", "b8")),
            Err(IllegalReason::IllegalPromotion)
        );
    }

    #[test]
    fn move_leaving_the_royal_in_check() {
        // White rook pinned on e2 in front of the King e1, black rook on e8: any
        // sideways move of the rook exposes the King.
        let p = pos("k^3r3/8/8/8/8/8/4R3/4K^3 / W/w");
        assert_eq!(
            resolve(&p, &board_move("e2", "a2")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
    }

    #[test]
    fn ogi_drop_legal() {
        // ōgi: the first player holds a Fu; drop on e5.
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 F/ J/j");
        let mv = Move::Drop {
            piece: crate::domain::actor::ActorName::parse("fu").expect("name"),
            to: sq("e5"),
        };
        let effect = resolve(&p, &mv).expect("legal drop");
        assert_eq!(
            effect,
            Effect::Drop {
                piece: piece("F"),
                to: sq("e5"),
            }
        );
    }

    #[test]
    fn drop_piece_absent_from_hand() {
        // No Chariot (rook) in hand: illegal drop.
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 F/ J/j");
        let mv = Move::Drop {
            piece: crate::domain::actor::ActorName::parse("rook").expect("name"),
            to: sq("e5"),
        };
        assert_eq!(resolve(&p, &mv), Err(IllegalReason::IllegalDrop));
    }

    #[test]
    fn non_ogi_drop_is_illegal_even_with_a_crafted_hand() {
        // A chess player with a crafted own-case Rook in hand: the drop is
        // rejected — the chess table lists no piece in the hand, and no
        // vocabulary names it there.
        let p = pos("4k^3/8/8/8/8/8/8/4K^3 R/ W/w");
        let mv = Move::Drop {
            piece: crate::domain::actor::ActorName::parse("rook").expect("name"),
            to: sq("e5"),
        };
        assert_eq!(resolve(&p, &mv), Err(IllegalReason::IllegalDrop));
        // Nor a xiongqi player's crafted own-case Chariot, under either of
        // its names.
        let p = pos("4k^3/8/8/8/8/8/8/K^7 R/ C/j");
        for name in ["chariot", "rook"] {
            let mv = Move::Drop {
                piece: crate::domain::actor::ActorName::parse(name).expect("name"),
                to: sq("e5"),
            };
            assert_eq!(resolve(&p, &mv), Err(IllegalReason::IllegalDrop), "{name}");
        }
    }

    fn drop(name: &str, to: &str) -> Move {
        Move::Drop {
            piece: crate::domain::actor::ActorName::parse(name).expect("name"),
            to: sq(to),
        }
    }

    #[test]
    fn a_drop_places_the_token_its_name_designates() {
        // Ōgi against xiongqi: `fu` is the ōgi player's `F`, `prisoner` its
        // `F'`, `cannon` the xiongqi player's `c` — the held token itself is
        // placed, its derivation marker with it.
        let ogi = pos("4k^3/8/8/8/8/8/8/K^7 FF'/c J/c");
        assert_eq!(
            resolve(&ogi, &drop("fu", "e5")),
            Ok(Effect::Drop {
                piece: piece("F"),
                to: sq("e5"),
            })
        );
        assert_eq!(
            resolve(&ogi, &drop("prisoner", "e5")),
            Ok(Effect::Drop {
                piece: piece("F'"),
                to: sq("e5"),
            })
        );
        // The Cannon is in the other hand.
        assert_eq!(
            resolve(&ogi, &drop("cannon", "e5")),
            Err(IllegalReason::IllegalDrop)
        );
        let xiongqi = pos("4k^3/8/8/8/8/8/8/K^7 FF'/c c/J");
        assert_eq!(
            resolve(&xiongqi, &drop("cannon", "e5")),
            Ok(Effect::Drop {
                piece: piece("c"),
                to: sq("e5"),
            })
        );
        for name in ["fu", "prisoner"] {
            assert_eq!(
                resolve(&xiongqi, &drop(name, "e5")),
                Err(IllegalReason::IllegalDrop),
                "{name}"
            );
        }
        // An inert token — the other camp's case — is never dropped: the
        // xiongqi player's ōgi tokens, and a Cannon were it in the ōgi hand.
        let inert = pos("4k^3/8/8/8/8/8/8/K^7 c/FR c/J");
        for name in ["fu", "rook", "cannon"] {
            assert_eq!(
                resolve(&inert, &drop(name, "e5")),
                Err(IllegalReason::IllegalDrop),
                "{name}"
            );
        }
        let inert = pos("4k^3/8/8/8/8/8/8/K^7 c/FR J/c");
        assert_eq!(
            resolve(&inert, &drop("cannon", "e5")),
            Err(IllegalReason::IllegalDrop)
        );
        // A drop that leaves the mover's own King in check is refused for
        // that: the Prisoner made the screen of a Cannon aimed at its King.
        let aimed = pos("k^7/8/8/4c3/8/8/8/4K^3 F'/ J/c");
        assert_eq!(
            resolve(&aimed, &drop("prisoner", "e3")),
            Err(IllegalReason::LeavesRoyalInCheck)
        );
    }

    #[test]
    fn drop_nifu_is_illegal() {
        // An unpromoted Fu on e3 forbids a second Fu on the e-file.
        let p = pos("4k^3/8/8/8/8/4F3/8/4K^3 F/ J/j");
        let mv = Move::Drop {
            piece: crate::domain::actor::ActorName::parse("fu").expect("name"),
            to: sq("e5"),
        };
        assert_eq!(resolve(&p, &mv), Err(IllegalReason::IllegalDrop));
    }
}
