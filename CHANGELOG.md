# Changelog

All notable changes to this crate are documented in this file. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.13.1] — 2026-12-15

### Fixed

- **A castling that names a piece is rejected** (*Kernel — Sanki* §I.4,
  condition 2: `actor` is `null` on every board move that does not promote,
  and a castling promotes no piece). `legality::resolve` settled a castling
  without reading its actor, so `["e1","g1","queen"]` was resolved, validated
  and applied as the castling `["e1","g1",null]`: a ply **admitted** that
  `legal_moves` does not **list** — a second spelling of one move, in a
  kernel that has one. An available castling under an actor is now
  `IllegalPromotion`, the reason of every superfluous actor; one that is not
  available stays `IllegalCastling`, the possibility being the first failing
  condition. The defect is as old as the castling branch (it is in 0.10.2,
  the engine of `sashite.sanki.kernel/1`'s module); no vector of the corpus
  showed it, and no legal move was ever affected: `legal_moves`, the status
  of a position and every position a listed ply produces are unchanged.

  Found by holding `apply` to `legal_moves` on random candidate plies, in
  the review of the puzzle validator, which had read a solver move's legality
  off `apply`.

### Added

- **A ply is admitted exactly when it is listed** (`tests/admitted_is_listed.rs`).
  `engine::validate` is held to `engine::legal_moves` on every position of
  the legality cases and on random play in the nine seatings, over three
  kinds of candidate: every listed move, every listed move under every
  other actor, and random triples. Nothing made the two operations agree by
  construction; this does by test. It fails on 0.13.0, on the corpus's own
  castling position.
- **Two legality vectors** (category A, still version 4, 374 vectors —
  `legality.chess-castling-names-no-piece`,
  `legality.chess-castling-does-not-name-its-rook`), judged by `python-chess`
  like every chess-against-chess vector, and carried to
  `web-specs.md/nostr/conformance/legality.json`, byte-identical.

The module built from this engine differs from the one built from 0.13.0:
its digest is another, and the ABI crate records it.

## [0.13.0] — 2026-12-14

The engine of **`sashite.sanki.kernel/2`** (*Kernel — Sanki*, revisions of 14
and 20 October, 10 and 13 December 2026): the ōgi of the shōgi array, the
xiongqi of the King, the Cannon, the Horse and the river, and the pairing
ōgi–xiongqi with its Prisoner. The engine **implements that kernel and says
so** (`rules::KERNEL_ID`): its rules, its GGN tables and its parameters are
those of the text, and its legality corpus is the shared one, that of
`kernel/2` (version 4, 372 vectors).

**Breaking throughout**: the rules of ōgi and of xiongqi, the initial
positions, the canonical FEEN, the tables, the parameters and parts of the
public API change. `0.12.1` remains the engine of `kernel/1`, and the number
is one that a crate built on `^0.12` does not accept.

The release was built one step at a time, and the sections below keep that
order, the latest first. Each describes the engine **as its step left it**:
what an early step says is not yet done is done by a later one. The breaking
changes of the rules and of the API are marked **Breaking** in the steps
that made them, 1 to 5; step 7 changes the class of some `pmn` errors, and
step 6 no line of `src/`.

Built on this release: the session crate (`sashite-sanki-session` 0.16.0) and
the ABI crate (`sashite-sanki-kernel-wasm` 0.2.0), released after it, in that
order; the pinned build of the ABI crate then gives the module of `kernel/2`.

### Step 7 — what is built on the engine

- The crate is numbered **0.13.0**, so that the session crate (0.16.0), the
  ABI crate (0.2.0) and the SEI engines name an engine the published
  `0.12.1` does not satisfy.
- The README names what it had not followed: the usage snippet asks for
  `"0.13"` (it had read `"0.10"` since 0.11), the companion crate is
  `sashite-sanki-session` (the arbiter crate it named was retired with the
  arbiter, ADR-0033), and the kernel the crate implements is stated. The
  façade's module documentation names the session crate too.
- `Cargo.lock`: `serde_json` 1.0.151 → 1.0.157, and `serde`, `serde_core`
  and `serde_derive` 1.0.229 → 1.0.230. `cargo deny check`, which this
  repository's CI runs, refused the former for three RustSec advisories
  (RUSTSEC-2026-0649, -0650 and -0659) and reported the latter as yanked.
  The manifest's requirements are unchanged (`serde_json = "1"`): a crate
  built on this engine resolves its own versions.
- `pmn`'s documentation follows *SEI Rules Document — Sanki* as revised on
  14 December 2026 for `kernel/2`, which carries the rows this module had
  taken ahead of it — the ōgi promotions, the demoted captures, the
  Prisoner taken, returned and dropped (`F'*e7`). The document's
  verification derives the PMN of 82 972 random plies and of the 241
  admitted vectors apart from this module, and finds the same strings.
- **`pmn` — the line between SEI's `invalid` and `illegal` is PMN's
  syntactic validity** (PMN §9.1, §10.1: the grammar, its squares CELL
  coordinates, its pieces EPIN tokens), read once for `well_formed` and
  `from_pmn`, with SEI's one addition — a drop names its piece. What that
  reading refuses is `invalid`; every other string that is no legal,
  canonical move is `illegal`. Found by the review of the rules document,
  which says that a host sending the in-place mutation `square=piece` gets
  `illegal`: the engine answered `invalid` (`e1=G` → `Malformed`), as it
  had under `kernel/1`. Behaviour changes, all on strings that are no Sanki
  move:
  - `illegal`, formerly `invalid`: the in-place mutation (`e1=G`,
    `PmnError::UnsupportedForm`); a movement from a square to itself
    (`e1-e1`, `PmnError::Illegal` — PMN §10.2 holds the matter semantic);
    a CELL coordinate the two-dimensional notation of the board did not
    spell (`e`, `e4B`, `aaa1`: `PmnError::OffBoard`).
  - `invalid`, formerly `illegal`: a capture suffix on a move to an empty
    square (`a1-a4/R` — PMN gives `-` no capture transformation) or on a
    drop (`F*e4/f`); a string that begins with `+` or holds a `.` without
    being a static capture or a drop with capture (`+e2=Q`, `F.`, `..`); a
    mutating drop whose suffix is no token (`F*e4=`); and a drop with
    capture that does not name its piece (`.e4` — SEI §3's *a drop names
    its Piece*, read of both drops PMN has).
  - `invalid`, formerly `illegal` by precedence: a malformed string that
    also names a square off the board (`i9-i8=Q/`) — SEI reports an
    `invalid` first.

  A grammar written apart (regular expressions over PMN §9.1, CELL §6.2
  and EPIN) classes 554 758 strings as `well_formed` does; the crate's own
  test compares the two functions on the 402 234 strings of up to five
  characters over PMN's.

### Step 6 — the corpus

The legality corpus (category A of the Sanki conformance vectors) is that of
`sashite.sanki.kernel/2` **at the source** — `web-specs.md/nostr/conformance/`,
where it replaces the corpus of `kernel/1` — and `tests/conformance/legality.json`
is byte-identical to it again. No rule changes: no line of `src/` is touched.

#### Changed

- **`legality.json` is version 4: every admitted ply carries the irreversible
  bit** (*Kernel — Sanki* §III.1 — "admitted with the next canonical FEEN and
  the irreversible bit"), which `tests/conformance.rs` reads against
  `engine::apply_ply`. A legal vector carries `result`, `status` and
  `irreversible`, all three; a rejected one none of them; `note` is required.
- **The corpus is computed from curated cases kept in the repository** —
  `tests/conformance/legality.cases.json`: for each vector its input and the
  designer's intent (`legal`; the `status` where it is the point of the
  vector; the `reason` of every rejection). `tests/support/corpus.rs`
  computes the vectors and fails on any disagreement between a case and the
  engine; `examples/gen_vectors.rs` — rewritten: it curated additions to the
  corpus of `kernel/1` and aborted on the first of them — writes the file
  with it (`-- --check` compares), and
  `the_vendored_corpus_is_what_its_cases_give` holds the vendored file to
  its cases **byte for byte**. The cases of steps 2 to 4, which lived outside
  the repository, are in it.
- **A position of the corpus is canonical in its tokens and its five
  markers.** The generator refuses a case whose position, given or resulting,
  is not written canonically, shows a token the armies of the pairing do not
  list (the whole token, as `movement::kind::Kind::of_piece` reads it: a
  `+Q`, a `-N`, the Princess or the Tokin `T` of `kernel/1` are nothing), a
  token in hand under a state marker (§I.6, A2′) or a side without its one
  royal, does not bear the river marker, the royal markers, the double-step
  marker, the castling rights and the en passant window as the
  recompositions write them, is an illegal state (the side that has just
  moved in check), or, between ōgi and xiongqi, does not hold the pairing's
  conservation. It does not judge whether a position can be reached. Two
  flags lift a refusal for a position shown on purpose: `illegal_state` (the
  four `royal-markers` cases) and `stale_window` (one case). The 304 vectors
  of step 4 passed the gate as they stood.
- `examples/gen_scenarios.rs` is the scenario half of the former
  `gen_vectors.rs` (category D candidates: repetition, the dead positions,
  the move limit, the move cap), kept apart and unchanged but for one case:
  the Tokin of `scenario.ogi-tokin-move-does-not-reset-the-counter` is
  written `+F`. The nine other scenarios it computes are byte-identical to
  those of the shared corpus. `examples/gen_xiongqi_vectors.rs`, whose cases
  were those of the xiongqi of `kernel/1`, is removed.

#### Added

- **68 vectors** (372): what the corpus lacked once measured against the list
  of §III.1. **Chess against chess** (36 — the pairing had 19): the double
  step and its marker in both seats, the en passant window and its
  look-ahead (opened, withheld from a pinned capturer, closed after one
  ply), queenside and second-seat castling, the three castling refusals (out
  of, through and into check), the rights lost by a King's move, by a Rook's
  move and by a capture, a check that blocks them and a parry that restores
  them, the promotions and their `actor` errors, pins, stalemate. **Chess
  against ōgi** (26 — the pairing had 3), in both seatings: the two initial
  positions, what each player holds of the other's pieces, the Fu that never
  takes in passing, a drop that blocks a castling right, uchifuzume against a
  chess King, the zone by the ōgi player's seat, mates, the drop that parries
  one, the dead position of the pairing and the capture that keeps the game
  alive. **Chess in the second seat against xiongqi** (6): its double step,
  its window opened by a Soldier and closed, its castling, the face on its
  transit. With these the three recompositions of chess are read by the
  corpus where chess is the second player of a mixed pairing — the gap the
  mutation control of step 5 had shown.
- **Every vector was judged by a witness that is not this engine** before it
  was carried to the source — legality, resulting position, status: the 55
  chess-against-chess vectors by `python-chess`, the 153 mirror vectors by
  the two generators written apart, the 164 mixed ones by the three
  balancing engines (three positions no ply produces excepted, which the
  engine of chess against xiongqi refuses to read: those were read by hand);
  and the irreversible bit of the 241 admitted plies was read a second time
  from the rule (§I.8) on the vectors' own tokens. The witnesses are not in
  this repository.

#### Notes

- **The witnesses found no fault in the engine; the gate found the faults of
  the cases.** Of the 68 cases as first written, nine showed a position the
  gate refuses — a King left in check by a Rook on its file or a Queen on its
  diagonal, a castling right written `-` where it is performable —, two
  stated an intent the engine does not meet — a promotion that leaves a dead
  position, a castling whose destination was the square the case had
  occupied —, and one put in the ōgi hand against chess a piece no game puts
  there, which the balancing engine refused to read. The same gate, turned
  on the test step 5 added (`tests/canonical_order.rs`, A2 before A5), showed
  its position to be an illegal state; it is corrected.
- **Four vectors of step 4 showed an ōgi camp with two Rooks against
  xiongqi** (`ogi-xiongqi-cannon-dropped-to-parry-a-check`,
  `…-cannon-not-dropped-off-the-line-of-a-check`,
  `…-check-parried-by-a-cannon-in-hand-is-no-mate`,
  `…-check-with-no-cannon-in-hand-is-mate`): a camp no army presents — in a
  mixed pairing the ōgi player's captures are Fu and Prisoners, never an
  officer. The Rook that only held the g-file is a Lance; ply, status and
  bit are unchanged. Found by reading the corpus against the arithmetic of
  *Puzzle Specification — Sanki* §Static legality, which the gate does not
  make; no other camp of the 613 positions exceeds its army.
- **Categories D and F at the source** carried ōgi and xiongqi positions of
  `kernel/1`: twelve scenario vectors and twelve puzzle vectors, the session
  layer's and the puzzle validator's to recompute (step 7). Eleven of the
  scenario vectors have a chain the rules of `kernel/2` reject and a
  founding position the gate above, turned on them, refuses. *This note
  first said eleven and no other:* the twelfth,
  `scenario.cross-variant-uchifuzume-drop-is-skipped`, has a position of
  `kernel/2` and a chain that replays — and a candidate the selection must
  skip that is no longer illegal, which only the session kernel run on the
  whole vector shows (it did, at step 7). The scenario vectors are
  recomputed since (`scenarios.json` version 11).

### Step 5 — the identifier, and the order of the recompositions

#### Changed

- **Breaking — `rules::KERNEL_ID` is `sashite.sanki.kernel/2`.** The document
  `rules::document` writes names it, and `rules::verify` accepts no other: a
  manifest that names `sashite.sanki.kernel/1` is refused
  (`RulesError::Kernel`) — the sessions founded under that kernel keep the
  module they named, which this engine no longer computes. The parameters of
  Appendix B were completed step by step (`face`, `promotion.kind`,
  `foot_soldier.letter` and `.river`, `capture.turned` and `.returned`, the
  Prisoner among xiongqi's `pieces`, `pairings.<p>.initial` and `.zone`); none
  changes here.
- **A recomposition is skipped in a pairing it does not concern**
  (`canonicalize::canonicalize`): the double-step marker and the en passant
  window without a foot-soldier that double-steps, the castling rights
  without a variant that castles — chess alone does either —, as the river
  marker already was without a river. `double_step::concerns`,
  `en_passant_flag::concerns` and `castling_rights::concerns` say which; each
  `recompose` returns the position as it is where it does not concern the
  pairing, which is what it computed before, token by token: a token bears a
  double-step, an en passant or a castling marker only in the variant whose
  table lists it (`Kind::of_piece`). **No position changes**: the engine of
  step 4 and this one give the same statuses, legal moves, positions and
  irreversible bits, byte for byte, on random games of the nine seatings and
  on positions whose state markers are rewritten at random. Instructions
  counted on a perft from the initial position (callgrind, depth 3): ōgi
  −22 %, xiongqi −18 %, ōgi against xiongqi −19 % and −20 %; chess and its
  pairings +0.2 %.

#### Added

- `tests/canonical_order.rs` — **the order of the five recompositions,
  measured** (*Kernel — Sanki* §I.7). Each ply of random play in the nine
  seatings is recomposed under all 120 orders of the five. Two precedences
  carry weight, and no other: the river marker before the royal markers
  (a Soldier's attacks are those of its token), and the royal markers before
  the castling rights (castling is listed under the bare royal, and a King
  whose check a ply has just parried still bears its `-`). The twenty orders
  that keep both give the canonical position on every ply; each precedence
  is shown necessary on a position written for it — the sixty orders that
  break it, and no other, give another position there — and, in the
  `#[ignore]`d run, about a hundred thousand plies, by random play itself,
  where each of the hundred other orders gives another position on some
  ply. The double-step marker and the en passant window commute, where a
  window opens as where none does.
- `rules::tests::the_document_names_the_kernel_this_engine_implements`.
- **Chess in the second seat of a mixed pairing**: its three markers
  recomposed against an ōgi and against a xiongqi first player
  (`engine::tests::chess_in_the_second_seat_has_its_three_markers_recomposed`),
  and the pairings each recomposition concerns, seat by seat
  (`canonicalize::tests::a_recomposition_concerns_the_pairings_of_its_variant_whichever_its_seat`).
  Nothing in the suite read a result of the double-step marker, of the en
  passant window or of the castling rights there: a recomposition that
  concerned the first seat alone passed every test, the vendored corpus
  included.

#### Notes

- **The order of A3 and A4 is a convention.** `canonicalize`'s documentation
  gave "the double-step marker before the en passant window" as a
  constraint; it is none — the result is the same the other way round —, and
  the documentation now says which two precedences are.
- **The drop of the Prisoner is written `F'*e7`** in PMN: the reading step 4
  took is the writing fixed for `kernel/2` (13 December 2026), which the
  revision of *SEI Rules Document — Sanki* is to carry.
- `rules::FORMAT`, `rules::manifest` and `rules::verify` are those of the
  content-addressed manifest, which ADR-0034 retired from publication: a
  rule system is a module, and what remains read of this document is the
  shape `describe.parameters` reports (*Rule System — Sanki* §The module).
  They are left as they are, for the step that rebuilds the ABI crate to
  decide; the module's documentation, which still had a session name the
  manifest, now says where it stands.

### Step 4 — the pairing ōgi–xiongqi

The rules of `interactions-ogi-xiongqi.md` (revisions of 10 and 13 December
2026) and of *Kernel — Sanki* §I.2, §I.4–I.6: the **Cannon changes camp at
each capture**. Taken by an ōgi player it is a **Prisoner** — written `F'`, a
piece of the xiongqi style that serves in the ōgi camp —, which the ōgi
player drops; taken back by the xiongqi player it is a **Cannon** again,
which the xiongqi player drops. It is the one pairing in which both players
drop. **Nothing changes outside it**: the engine of step 3 bis and this one,
on random games of the seven other seatings, give the same statuses, legal
moves, positions and irreversible bits, byte for byte; the chess and ōgi GGN
documents are byte for byte the same.

#### Added

- **The capture mutation has its four cases** (§I.6), keyed by the capturer's
  variant, the first that applies deciding — `capture::capture_transform`:
  *returned* (a captured derived token of the capturer's own style comes
  back underived, in the capturer's case: xiongqi takes `F'`, holds `c`);
  *turned* (a captured piece of another variant becomes a derived token of
  the capturer's camp: ōgi takes `c`, holds `F'`); *foreign* (any other piece
  of another variant: kept, or an ōgi Fu); *side* (a piece of the capturer's
  own variant: kept, or flipped). "Own" and "another" are read on the
  **style** of the captured piece (`VariantAssignment::variant_of_piece`).
- **The Prisoner** — `Kind::of_foreign(Xiongqi, 'F', false)`, the first
  foreign piece a table lists. It steps and captures as a Silver General,
  forward being its own side's; it **never promotes** — the ōgi zone does not
  concern a piece of the xiongqi style, and the xiongqi table promotes its
  Soldier alone; it is no foot-soldier — its board moves do not reset the
  move limit; it is **no Fu**: nifu does not count it, as the piece dropped
  or as a piece already on the file, uchifuzume does not concern it, and it
  is dropped on any empty square, its last rank included.
- **Both players drop.** A drop is admitted for a token the mover holds in its
  own case that a table lists in the hand (`legality::drops::is_droppable`):
  every ōgi piece but the King, the xiongqi **Cannon**, and the Prisoner. The
  former gate on the mover's variant ("only ōgi drops") is gone from
  `legality::resolve`, `engine::legal_moves` and `terminal::legal_set`:
  checkmate and stalemate count the drops of both players — a xiongqi player
  in check may parry by dropping its Cannon —, and either a Prisoner or a
  Cannon may deliver check or checkmate as it lands. (Outside this pairing
  no capture puts a Cannon in its holder's case: nothing is dropped between
  chess and xiongqi, nor between two xiongqi players.)
- **A drop is named in the vocabulary of the token's style** (§I.4, condition
  1): `fu` an ōgi player's `F`, `prisoner` its `F'`, `cannon` a xiongqi
  player's `C` — `ActorName::for_held` / `held_letter_for` (with `is_held`
  and `names_held`), a third table beside the promotion targets and the
  promoted forms, and `legality::drops::{drop_name, is_named}`. `cannon` is
  no target of the Soldier's promotion, and `prisoner` names nothing an ōgi
  table lists.
- **GGN.** The xiongqi document lists the Prisoner under its **derived** keys
  — `c:F` in the first player's camp, `C:f` in the second's —: its five steps
  from every square, and its drop on every square; and the Cannon's `*`
  entries, on every square. 22 keys (20). Digest
  `19b8389f7510dd5e810f32539afaf31628281a22eb6d5ccea120e06a44201bc3`.
- **Manifest** (`rules::variant_entry`). Xiongqi: `pieces.F` — the Prisoner,
  flagged `"derived": true` —, `drops.letters` `["C", "F"]`,
  `capture.returned` `{"F": "C"}`; ōgi: `capture.turned` `{"C": "F"}`; every
  variant carries `capture.turned` and `capture.returned`, empty elsewhere.
- **PMN** (`pmn`). The hand token of a turned and of a returned capture is
  written (`d3+d4/F'`, `e8+e7/c`); a drop names the hand token as held, the
  Prisoner under its derivation marker (`F'*e7`, beside `F*e7` for the Fu;
  `c*d4` for the Cannon).
- Tests: 77 vectors in the vendored legality corpus — the five capture cases
  in both seatings and the cycle, the Prisoner's steps, its drops and those
  of the Fu beside it, the Cannon's drops, the checks and mates either gives
  as it lands, the drops that parry (the face, a Cannon's line, a Horse's
  leg, a Bear's eye), checkmate and stalemate counting the drops of both
  players, the initial positions — each judged the same, position and status,
  by the balancing engine the pairing was tuned with;
  `corpus_positions_between_ogi_and_xiongqi_hold_two_cannons`
  (`tests/conformance.rs`): every such position, given or resulting, holds
  the pairing's conservation; perft of the pairing in both seatings
  (`tests/perft.rs`), reproduced to depth 5 by that engine; the five rows of
  the document's capture table played through the kernel
  (`tests/golden_captures.rs`); the manifest's
  capture parameters interpreted by the four cases against
  `capture_transform` on every token of the nine pairings
  (`rules::tests::the_capture_parameters_are_those_the_engine_applies`).

#### Changed

- **Breaking — captures between ōgi and xiongqi.** An ōgi player who takes a
  Cannon holds `F'`, no longer `F`; a xiongqi player who takes a Prisoner
  holds its Cannon, in its own case.
- **Breaking — `Kind::of_foreign`** answers `Some(Kind::Silver)` for the
  Prisoner: a derived `F` in the camp that faces xiongqi is a piece — it
  moves, attacks, is dropped and gives check.
- **Breaking — a xiongqi player's own-case Cannon in hand is droppable**, as
  its table lists it. `legality::drops::is_droppable` reads the table of the
  token's style, whatever the holder's variant.
- `pmn::from_pmn` reads a derived drop piece (`F'*e7`): between two different
  variants, in the vocabulary of the other player's style — the Prisoner.
- `ActorName::letter_for` / `for_letter` answer as before: a chess or xiongqi
  promotion target, an ōgi piece in hand — for ōgi, from the one table of
  the pieces in hand, `held_letter_for` / `for_held`'s, which lists those of
  every variant.

#### Fixed

- **PMN of a drop whose held token bears the derivation marker between two
  players of one style** (`F'` in an ōgi hand against ōgi — a hand no rule
  fills, but one a position may show). `to_pmn` wrote the token as held
  (`F'*e4`) and `from_pmn` refused that string as naming no piece: the one
  legal move whose canonical PMN `parse_canonical` did not accept. The
  marker selects nothing there (*Kernel — Sanki* §I.2): `from_pmn` now reads
  the token as the piece it spells, and canonicity says whether the hand
  holds it so written (`F'*e4` is refused as not canonical when the hand
  holds `F`).

#### Notes

- **Readings taken where the texts leave room** — none changes a position a
  legal game reaches. (1) The manifest writes the Prisoner as `pieces.F` with
  `"derived": true`, and lists `F` in xiongqi's `drops.letters`: Appendix B
  names the two members, not their shape. (2) A drop of the Prisoner is
  written `F'*e7` in PMN — the hand token as held (§I.4, E5); `sei-sanki.md`,
  which still describes `kernel/1`, calls `F'*e4` a token no hand holds. (3)
  *Turned* and *returned* read the letter, as §I.6 writes them: a bare `C` in
  a chess camp, which no rule produces, taken by an ōgi player is turned
  too, and a derived `F` in a chess camp taken by a xiongqi player is
  returned. (4) A derived token of the capturer's own style that is not
  listed follows `capture.side`, the token otherwise untouched — under
  `flip` the marker it keeps then spells a piece of the other style: one no
  table lists, but for the letter `F`. (5) The Prisoner's entries are the
  xiongqi table's, whoever faces xiongqi (§I.2): a derived `F` in a chess
  camp, where no rule puts one — a chess player keeps the Cannon it takes,
  inert —, moves, attacks and is dropped as in an ōgi camp.
- **Dead positions.** `royals_only_with_inert_hands` needed no change: a
  Prisoner in the ōgi hand and a Cannon in the xiongqi hand are tokens in
  their holder's case. Under the pairing's conservation — two Cannons or
  Prisoners in every position, each on the board or droppable — no position
  a legal game reaches satisfies it between ōgi and xiongqi: the corpus
  carries no such vector, and the predicate is tested on composed positions
  (`terminal::dead_position`, `engine`).

### Step 3 bis — the two markers of xiongqi

Two state markers are added to the xiongqi of step 3, as the revision of 13
December 2026 of `rules-of-xiongqi.md` and of *Kernel — Sanki* defines them:
the Soldier past its river is written **`+S`**, and the King that faces the
enemy royal **`+K^`**. Both are functions of the position, recomposed after
every ply. **No legal ply changes**: the engine of step 3 and this one, on
random games of the nine pairings, give the same statuses, the same legal
moves, the same irreversible bits and — the two markers stripped — the same
positions; the perft counts are unchanged. The chess and ōgi GGN documents
are byte for byte the same.

#### Added

- **The river marker** (*Kernel — Sanki* §I.7, A3′):
  `canonicalize::river_marker`. The foot-soldier of a variant that has a river
  — `Variant::crosses_river`, xiongqi alone — bears `+` exactly while it
  stands past it — `Variant::past_river`: ranks 5 to 8 for the first seat, 4
  to 1 for the second, the last rank included. It is recomposed **first**:
  the Soldier's sideways capture is listed under `+S` alone, so the squares
  it attacks are those of its token, and the other markers read attacks. The
  marker is not a promotion: `+S` is a foot-soldier still
  (`movement::kind::is_foot_soldier`, the move limit), it promotes on its
  last rank as before, and its `+` is stripped in hand
  (`capture::capture_transform`; PMN writes nothing for it).
- **The `+` of a royal** (A2). `canonicalize::check_marker` now writes the two
  markers of a royal: `-` in check, as before, and `+` on a royal that has
  the face when the enemy royal stands on an open file or rank of it —
  `movement::attack::gives_face`. Where both hold for one royal, which no
  position reached by legal plies shows, the **side to move** decides: `+`
  if it is that royal's, `-` if not; between two xiongqi Kings on an open
  line the King of the side to move bears `+`, the other `-`. No marker
  decides a check: check and royal safety are read on the relations, and a
  King bearing `+` under that rule is in check all the same.
- `rules::variant_entry` publishes `foot_soldier.river` for xiongqi
  (`{ "first": [5, 6, 7, 8], "second": [4, 3, 2, 1] }`).
- Tests: twelve vectors in the vendored legality corpus — the river marker set
  on the ply that crosses, for each seat and against chess, kept, read before
  the check it gives, stripped in hand; the two markers of a royal and the
  side to move deciding between them — and
  `corpus_positions_show_the_markers_a_position_decides`
  (`tests/conformance.rs`): every position of the corpus, given or resulting,
  shows the river and royal markers.

#### Changed

- **Breaking — FEEN.** A canonical xiongqi position writes `+S` / `+s` for a
  Soldier past its river and `+K^` / `+k^` for a King that gives the check of
  the face. This supersedes step 3's "no marker on any xiongqi token but its
  King's `-`": `+S` and `+K^` are xiongqi pieces (`Kind::of`); `-S`, and a
  `+` on any other xiongqi piece, still are not.
- **Breaking — the Soldier's sideways step is read on the token**, not on the
  rank (§I.3, A1): `movement::foot_soldier::{destinations, attacks}` give it
  to `+S` alone — `attacks` takes the token's `enhanced` state —, and
  `legality::en_passant` asks it of the capturer. Rank and marker agree in
  every canonical position; a Soldier written `S` past its river, which no
  canonical position shows, has no sideways step.
  `movement::foot_soldier::crossed_river` (crate-private) gives way to
  `Variant::past_river`.
- `canonicalize::double_step` strips a `+` only from the foot-soldier of a
  variant that double-steps: the Soldier's `+` is not its to touch.
- `canonicalize::canonicalize` runs five recompositions. The river marker is
  skipped in a pairing without a river (`river_marker::concerns`), where it
  has nothing to write. The order of two others is now pinned by a test: the
  royal markers come before the castling rights, which read the castling
  possibility under the royal's plain key — a King whose check the ply has
  just parried still bears its `-` after apply.
- **GGN documents.** The xiongqi document has 20 keys: the King under `+K^`
  as under `K^` and `-K^` — the same eight steps —, and the Soldier under `S`
  (its forward step) and `+S` (its forward step and its sideways
  possibilities, the en passant capture among them). The river is in the
  marker, not in the table: each key is listed from every square, as `+P`
  is. Square for square, the entries of `S` before the river and of `+S`
  past it are those the single key `S` had. The xiongqi digest changes; the
  chess and ōgi ones do not.
- The 47 xiongqi and chess–xiongqi vectors of the legality corpus that show a
  Soldier past its river or a facing King are rewritten with their markers
  (moves, legality and statuses unchanged), as are the fixtures and the
  golden FEENs.

### Step 3 — the xiongqi of `kernel/2`

Xiongqi is rebuilt as `rules-of-xiongqi.md` (revision of 10 December 2026)
defines it — sixteen pieces a side on three ranks, a King that has the
**face**, Horses and Cannons, a Soldier without a double step whose promotion
is an option — with the chess–xiongqi pairing of
`interactions-chess-xiongqi.md`. The rules of chess and of ōgi are untouched:
their conformance vectors and perft counts are unchanged, and random games of
the four pairings without xiongqi replay identically; the ōgi GGN document is
byte for byte the same, the chess one only loses the xiongqi Soldier as an en
passant victim (below).

#### Added

- **The face** (*Kernel — Sanki* §I.3, A1′). `movement::attack::is_faced`: a
  royal whose variant gives it the face — `Variant::face`, the xiongqi King's
  alone — threatens every square of its file and of its rank that an unbroken
  run of empty squares joins it to, and captures nothing there.
  `movement::attack::is_threatened` is *attacked or faced*, and is what check
  (`legality::check::in_check`), the check marker (A2), royal safety (A6) and
  the squares a castling royal stands on (A5) now read. Between a xiongqi King
  and a chess or an ōgi King the face is one-sided; between two xiongqi Kings
  it is mutual, so that no ply may leave them on an open common line. The face
  is no movement: it is in no GGN document, and `is_attacked` /
  `attackers_of` / `attacks_from` are unchanged.
- **The pieces.** `Kind` gains `Bear` (one square diagonally, or two over an
  empty *eye*), `XiongqiHorse` (the knight's squares, each through an empty
  *leg*) and `Cannon` (the Chariot's slide onto empty squares, the capture of
  the first piece beyond exactly one *screen*), and loses `General`. The
  xiongqi royal is a `King` (`K^`), stepping as the chess King; the `Empress`
  is a Bishop and a chess Knight. New geometry components:
  `movement::lame` (`HORSE`, `BEAR_FAR`) and `movement::cannon`.
- **Optional promotion** (`legality::promotion`): any Soldier move that ends
  on the last rank — the forward move that reaches it, or a sideways step or
  capture along it — may promote to the Chariot, the Horse, the Bear or the
  Empress (`chariot`, `horse`, `bear`, `empress`), or carry no actor and
  leave the Soldier a Soldier. `engine::legal_moves` lists such a move five
  times.
- `terminal::move_limit::BoardMove` — a board move as the move limit reads
  it.
- `rules::variant_entry` publishes `face` for the three variants, and
  `promotion.kind = "last_rank_optional"` for xiongqi.
- Tests: the xiongqi and chess–xiongqi vectors of the vendored legality corpus
  (119, replacing 32), computed by the engine and confirmed one by one —
  xiongqi against xiongqi by a generator written apart from this crate, chess
  against xiongqi by the balancing engine the pairing was tuned with; perft
  from the three xiongqi starts.

#### Changed

- **Breaking — xiongqi.** The initial position
  (`rhbek^bhr/1c4c1/s1ssss1s/…/S1SSSS1S/1C4C1/RHBEK^BHR`); the letters `K`,
  `E`, `R`, `B`, `H`, `C`, `S` — `G` and `N` are no longer xiongqi's; no
  castling, no double step, and no marker on any xiongqi token but its King's
  `-` (`+R`, `-R`, `+S`, `-S` are no xiongqi pieces); the Soldier moves and
  captures one square forward, and one square sideways past the river — all it
  has on its last rank; promotion is optional and never to a Cannon.
- **Breaking — en passant is one-way.** Only a chess Pawn double-steps, so
  only a chess Pawn is ever taken en passant: by another Pawn, or by a xiongqi
  Soldier's sideways step onto the skipped square. No Soldier is marked, and a
  Pawn never takes one en passant.
- **Breaking — the move limit.** A foot-soldier's step along its rank that
  neither captures nor promotes — the Soldier's sideways step — is not
  irreversible and does not reset the counter (*Kernel — Sanki* §I.8).
  `terminal::move_limit::{clock_resets, advanced_clock}` take the board move
  (`Option<BoardMove>`) where they took the mover.
- **Breaking.** `Variant::castles` and `Variant::double_steps` are true for
  chess alone. `movement::stepper::destinations` loses its `captures` flag:
  no piece steps onto empty squares only any more.
- **Castling against xiongqi.** A chess King castles neither out of, nor
  through, nor into an open file or rank of the xiongqi King; the Rook's `+`
  and `-` follow.
- **GGN documents.** The xiongqi document is that of the new pieces: 16 keys
  — seven pieces a side, and the King in check —, the Cannon's capture as one
  possibility per screen square (the one `deny` of the three documents), the
  Horse's leg and the Bear's eye as `must: empty` squares, the Soldier's
  sideways possibilities from its last rank; no castling, no state. The chess
  document loses one possibility per en passant square — the xiongqi Soldier
  (`c:-s`) is no longer a victim — and is otherwise unchanged; the ōgi
  document is unchanged. The chess and xiongqi digests change.
- **Dead positions.** Unchanged in their predicates; two lone Kings, a xiongqi
  King among them, cannot mate — the face gives a check the other King always
  steps out of — so the delivered-mate-first order of `terminal::classify` no
  longer meets `insufficient` on the same ply.

#### Not changed by this step

The ōgi–xiongqi pairing is not yet that of `kernel/2`: an ōgi player captures
every xiongqi piece as a Fu, the Cannon included — no Prisoner (`F'`), no
Cannon returned to the hand, no xiongqi drop —, and the xiongqi GGN document
has neither the Cannon's `*` entries nor the Prisoner's. The capture mutation
and the dead-position predicates still read a piece by its side's variant.
`examples/gen_vectors.rs` and `examples/gen_xiongqi_vectors.rs` still curate
`kernel/1` cases, and stop on the first.

### Step 2 — the ōgi of `kernel/2`

Ōgi is rebuilt as `rules-of-ogi.md` (revision of 14 October 2026) defines it:
three ranks a side, eighteen pieces, the promotion zone, every piece but the
King in hand. The rules of chess and of xiongqi are untouched — their
conformance vectors and perft counts are unchanged, and random games of the
four pairings without ōgi replay identically; their GGN documents only lose
the ōgi Fu as an en passant victim (below).

#### Added

- **The pieces.** `Kind` gains `Gold`, `Silver`, `Lance`, `OgiKnight`,
  `Dragon`, `Horse` and `FreeGold`, and loses `Princess` and `Tokin`. In an ōgi
  camp the state `+` is the **promotion**: `+F`, `+S`, `+N` and `+L` move as
  the Gold General, `+G` is the Free Gold (the Gold General's six directions,
  at range), `+B` the Horse, `+R` the Dragon. The letters `I` and `T` are no
  longer ōgi's.
- **Zone promotion** (`legality::promotion`): a board move of an unpromoted
  piece — any but the King — that starts or ends in the mover's three farthest
  ranks may promote it; the actor names the promoted form (`tokin`,
  `promotedlance`, `promotedknight`, `promotedsilver`, `freegold`, `horse`,
  `dragon`) or is absent. Where the piece would have no move left (a Fu or a
  Lance on the last rank, a Knight on either of the last two) the actor is
  required. `ZONE_DEPTH`, `in_zone` and `must_promote` are public.
- **`ActorName::for_promoted` / `promoted_letter_for`** — the promoted forms,
  beside the base names. The base names of the ōgi pieces are `fu`, `lance`,
  `knight`, `silver`, `gold`, `bishop` and `rook` (*SEI Rules Document —
  Sanki*, revision note of 14 October 2026).
- **`Variant::castles` / `Variant::double_steps`** — what a variant's markers
  mean: chess and xiongqi castle and double-step, ōgi does neither.
- **`movement::kind::is_foot_soldier(piece, variants)`**, **`Kind::is_royal`**,
  **`Kind::bears_diminished`** and **`Piece::enhanced`**.
- `rules::pairings()` publishes the **initial position** of each pairing, by
  seating, and the **zone** of the pairings where an ōgi player sits; a variant
  entry describes its promotion as `{ kind, targets }` and, for ōgi, each
  piece's promoted name.
- Tests: the ōgi vectors of the vendored legality corpus (77, replacing 16),
  computed by the engine and — for ōgi against ōgi — confirmed one by one by a
  generator written apart from this crate; perft from the three ōgi starts.

#### Changed

- **Breaking — ōgi.** The initial position (`rules::initial_fragments` takes
  the opponent's variant: against chess or xiongqi the Gold General starts
  promoted, as the Free Gold); no castling, no double step, no en passant; the
  Tokin is `+F`; promotion is the mover's choice and is named; every piece but
  the King is dropped, never where it would have no move left
  (`DropError::NoFutureMove` replaces `FuOnLastRank`); nifu counts unpromoted
  Fu only; a captured promoted piece is demoted — stripping the state is the
  demotion, whoever captures.
- **Breaking.** `Piece::is_foot_soldier` is removed: a foot-soldier is told by
  the pairing (`movement::kind::is_foot_soldier`), an ōgi Silver being written
  `S` like a xiongqi Soldier. `Kind::of` and `Kind::of_foreign` take the state
  `+` as part of what the token is, and so does `pseudo_legal_destinations`
  (its fourth parameter, formerly the double-step eligibility); `Kind::lists`
  is folded into `Kind::of_piece`.
- **Breaking.** `legality::promotion::resolve_promotion`,
  `legality::drops::drop_is_legal` and `terminal::move_limit::{clock_resets,
  advanced_clock}` take the pairing.
- **GGN documents.** The ōgi document is that of the new pieces: 32 keys, the
  promoted forms under their `+` key, the hand under `*` for the seven
  unpromoted pieces. The chess and xiongqi documents lose one possibility per
  en passant square — the ōgi Fu (`j:-f`) is no longer a victim — and are
  otherwise unchanged; all three digests change.
- **PMN.** An ōgi promotion is written `=+F` (the token of the piece placed);
  the capture suffix is written whenever the hand receives another piece than
  the one captured, a demoted one included (`a1+a4/r` for a chess Rook taking a
  Dragon) — what the revision note of *SEI Rules Document — Sanki* announces
  for `kernel/2`, ahead of the rewriting of its sections.

#### Not changed by this step

Xiongqi and the ōgi–xiongqi pairing are those of `kernel/1`; the capture
mutation and the dead-position predicates still read a piece by its side's
variant. `examples/gen_vectors.rs` still curates `kernel/1` ōgi cases, and
stops on the first.

### Step 1 — what a piece is

No rule changes in this step — the three GGN documents, the conformance
vectors and the perft counts were reproduced byte for byte — but the engine no
longer reads a piece's movement from its letter alone, and several public
signatures change accordingly.

A piece is identified as its QPI identifies it (*Kernel — Sanki* §I.2): by the
variant of its **style**, its letter, its markers, and whether it is *native*
(standing in the camp of the player who has that style) or *foreign* (a token
bearing the derivation marker, between two different variants — a piece of the
other player's style). Between two variants of one style the marker selects
nothing (the Jade King `k^'` of an ōgi composition). `kernel/1` produces no
foreign piece and its tables list none; `kernel/2` will list one, the
Prisoner.

#### Added

- **`VariantAssignment::variant_of_piece`**, with `style_side_of` and
  `is_foreign` — the variant of a piece's style, and the side of the player who
  has it. `VariantAssignment::mirror(variant)` builds a same-variant pairing.
- **`movement::kind::Kind`** — the movement class of a piece: `Kind::of` for a
  native piece of a variant, `Kind::of_foreign` for a foreign one (none so
  far), `Kind::of_piece` for a token of a pairing, read whole, its markers
  included. The generator, the
  attack relation, castling, en passant and the drops all go by it, so that
  they cannot disagree on what a token is.
- **`movement::generate::piece_destinations(piece, variants, …)`** — the
  pseudo-legal destinations of a piece of a position. `pseudo_legal_destinations`
  remains the geometry of one native entry of a variant's table.
- **`ggn::qpi_in(piece, variants)`** — the QPI of a piece in a pairing, native
  or derived (`c:F`, `C:f`; QPI §5). GGN condition and table lookups use it.
- **`Piece::is_derived`**.
- **`legality::drops::is_droppable(piece, variants)`** — whether a held token
  is one its variant's table lists in the hand.
- A differential test on tokens no rule produces
  (`ggn_matches_the_engine_on_tokens_no_rule_produces`): derivation markers,
  letters of another vocabulary and markers no rule produces, scattered over
  the boards and the hands of random positions of the nine pairings; the
  engine's legal set and attack relation are those of the documents on every
  one.

#### Changed

- **Breaking.** `movement::attack::{is_attacked, attackers_of, attacks_from}`,
  `legality::check::in_check` and `legality::self_check::move_is_safe` take the
  pairing (`VariantAssignment`) where they took one side's `Variant`: each
  piece is read under the variant of its own style. For a same-variant call,
  pass `VariantAssignment::mirror(variant)`.
- **Breaking.** `legality::castling::resolve_castling` and
  `legality::en_passant::en_passant_capture` take the pairing in place of the
  variant arguments (`resolve_castling` loses one parameter: the mover's
  variant is the pairing's for its side).
- **Breaking.** `ggn::{possible_destinations, possible_drops, attacked}` take a
  resolver `Fn(Variant) -> &GgnDocument` in place of one document: a piece is
  read in the document of the variant of its style, so that one side's pieces
  may be read in two documents.
- **The vocabulary is strict.** A token its variant's table does not list has
  no movement and no attack, castles with nothing, neither captures nor is
  captured en passant, and is not dropped. That is: a letter outside the
  variant's vocabulary; a foreign token; a letter of the vocabulary under
  markers no rule produces on that piece (`+Q`, `N^`, a royal without its
  `^`) — `Kind::of_piece`; and, in a hand, anything but a plain token of a
  droppable letter (`+F`, a Tokin) — `legality::drops::is_droppable`. Both
  predicates are checked, token by token, against the keys and the `*` sources
  of the three GGN documents. Before, the generator and the attack relation
  resolved a letter without asking which variant it belonged to, nor under
  which markers. No position reached by play under `kernel/1` is affected,
  and — the derived token aside, on which it is silent outside the Jade
  King — *Puzzle Specification — Sanki* already refuses such tokens in a
  Composition (static legality, check 3).
- A royal marked in check (`-K^`) does not castle, attacked or not: the
  documents list castling under the royal's plain key only. On a canonical
  position the marker and the attack say the same thing.

#### Fixed

- `engine::legal_moves` listed a drop once per held **token** of its letter: a
  hand holding a bare token and one bearing the derivation marker (`FF'`,
  which no rule produces) listed each drop twice. A drop is named by its
  piece, and is now listed once.

## [0.12.1] — 2026-09-28

### Added

- **`pmn::well_formed`** — the position-free half of `parse_canonical`: the
  checks that yield SEI's `invalid` (a string that is not a PMN move, a drop
  without its piece), so that a host or an engine reports an `invalid` before
  any `unsupported` or `illegal`, as SEI §8.4 orders them.

## [0.12.0] — 2026-09-27

The engine speaks the notation of the **Sashité Engine Interface** (SEI,
`sashite.dev/specs/sei/1.0.0/`): the canonical [PMN](https://sashite.dev/specs/pmn/1.0.0/)
of every legal move, as *SEI Rules Document — Sanki* (`sashite.sanki.kernel/1`,
`web-specs.md/rules/sei-sanki.md`) fixes it, and its correspondence with the
Ply content `[source, destination, actor]`. No rule changes.

### Added

- **`pmn`** — `to_pmn(position, move)`, the canonical PMN of a legal move,
  derived from the legality layer's `Effect`: `-`/`+` for a move and an
  ordinary capture, `~` for a castling and an en passant capture (and nothing
  else), `=L` if and only if the move promotes (`=T` for a fu although the
  mover has no choice), `/T` if and only if the token entering the capturer's
  hand differs from the victim's bare letter (always for an ōgi capturer; for a
  chess or xiongqi capturer, only a tokin, demoted to `f`), `L*dst` for a
  drop, the piece always named. `from_pmn(position, pmn)` reads the content
  back, structurally; `parse_canonical(position, pmn)` does what an SEI host
  or engine needs — reads, validates under the full rule system, and refuses a
  well-formed string that is not *the* canonical one — with a `PmnError` that
  tells SEI's `invalid` (malformed, a drop without its piece) from its
  `illegal` (off-board, a form no Sanki move takes, an unknown piece, an
  illegal move, a non-canonical spelling).
- **`ActorName::for_letter`** — the inverse of `letter_for`: the name a
  variant gives a base letter (a promotion target in chess and xiongqi, a
  droppable piece in ōgi).
- **`tests/pmn.rs`** — every admitted vector of the legality corpus (eight
  pinned to their PMN), and random games on the nine pairings: for each legal
  move, the PMN is re-derived from the positions before and after alone,
  independently of the legality layer, and every other spelling of the same
  content is refused. The same derivation, in a Python script kept with the
  rules document, gives byte-identical strings on the corpus and on 96 341
  random plies played through the published module.

## [0.11.1] — 2026-09-05

The engine is compiled into the **reference module** of the `sanki` rule
system ([ADR-0034](https://github.com/sashite/web-specs.md/blob/main/adr/adr-0034-reference-build.md),
*Kernel ABI — Sanki*): two small changes the module's determinism and
totality requirements ask of its sources. No rule changes.

### Added

- **`engine::apply_ply`** — `apply` with the one extra fact the session
  kernel reads from the same resolution: the **irreversible** bit (a capture,
  or a board move of an unpromoted foot soldier — `terminal::move_limit::
  clock_resets`, the rule the kernel's step applies). A consumer applying a
  move to a position without a session behind it — the module's `apply`
  operation — reads the bit here rather than re-deriving it. Pinned to the
  kernel's step by test across a rook move, a pawn double step, a capture,
  castling and an ōgi drop.

### Changed

- **`clock::tick` walks the periods iteratively.** Bank exhaustion rolled the
  overspend into the next period by recursion, one frame per exhausted period;
  the number of periods is the founding's (kind `3420` admits any), so a
  consumer's stack depended on an input. The walk is now a loop with the same
  arithmetic — pinned by a test rolling a ply through ten thousand one-second
  banks — so that no recursion in the engine follows an input-sized structure
  (*Kernel ABI — Sanki* §Determinism and totality).

## [0.11.0] — 2026-09-04

The engine becomes **both sides of the `sanki` rule system** (ADR-0033): it
generates the content-addressed manifest and the GGN tables a session names
through its `rules` term, and it verifies a manifest it is handed — accepting
only one that parameterises exactly this engine. Verified against the
published document: `rules::verify` accepts the manifest at
`77fdae02bbdfa49b97d0c4f67b7990811e564293263eec40668618679c5a94ea`
(`blobs.sanki.app`), whose three GGN digests are the ones this engine
generates.

### Added

- **`ggn` — the GGN export of the three variants' movement tables** (ADR-0033,
  *Rule System — Sanki*). `ggn::document(variant)` generates the complete
  [Geometry Gameplay Notation 1.0.0](https://sashite.dev/specs/ggn/1.0.0/)
  document of a variant from the engine's own geometry — every piece, both
  sides, every state (`+`/`-` markers, the royal's check marker), every source
  including the hand, every destination, with the LCN pre-conditions of each
  possibility: blocking, capture, the double step keyed on `+`, *en passant*
  keyed on the victim's `-` (the three victim classes of cross-variant play),
  castling keyed on the rook's `+` and the royal's non-check state, ōgi drops.
  `ggn::satisfied`, `possible_destinations`, `possible_drops` and `attacked`
  evaluate a document against a position — `attacked` being the kernel's A1
  attack relation, derived from the document alone. Output is deterministic
  (sorted keys), about 1.2 MB per variant in plain JSON, ~80 KB gzipped.
- **`tests/ggn_differential.rs`** — the inventory's spike 10.6: on ~67 000
  positions reached by random play from the nine variant pairings, the moves
  the engine admits are exactly the GGN-possible moves the kernel's own filters
  (royal safety, uchifuzume, drop restrictions, hand availability) let through,
  and the engine's `is_attacked` equals the GGN-derived relation on every square
  for both sides. A GGN-possible move rejected for any other reason fails the
  test as an over-generation.

- **`rules` — the `sanki` rule-system manifest** (`sashite.sanki.rules/1`,
  *Rule System — Sanki*): `rules::manifest(kernel_digest, conformance_digest,
  ggn_digests)` builds the content-addressed document a session names through
  its `rules` term, from the engine's own constants and tables — the piece
  vocabulary (whose names are the actor vocabulary of Ply contents), the
  initial setups, the foot-soldier and promotion tables, the drop rules
  (`letters`, `nifu`, `uchifuzume`), the capture mutation, the dead-position
  predicates each pairing enables, and the session thresholds (`repetition`
  3, `move_limit` 100, `move_cap` 600, `candidate_cap` 8). Its tests pin the
  manifest to the engine: every named promotion target and droppable letter
  resolves through `ActorName`, every pairing's initial fragments assemble
  into a canonical, playable position, the thresholds are the engine's.
- **`examples/rules_manifest.rs`** — `cargo run --release --example
  rules_manifest -- --kernel <kernel-sanki.md> --corpus <conformance dir>
  [--out rules/]` writes the three GGN documents, the conformance corpus
  merged into one content-addressed `corpus.json`, and `sanki.rules.json`,
  printing every digest — the last one being the value of the `rules` tag.
  Deterministic: regenerating reproduces the digests.
- **`rules::verify(bytes) -> Result<Verified, RulesError>`** — the consumer's
  side of the manifest. A manifest is accepted iff it is a JSON object whose
  `format` is `sashite.sanki.rules/1`, whose `kernel.id` is
  `sashite.sanki.kernel/1`, whose `kernel.digest` and `kernel.conformance` have
  the form of digests, and which is, member for member, the document this
  engine writes for those two digests (`rules::document`) — the GGN digests
  included, computed from the tables the engine generates (`ggn_digest`).
  Anything else is refused with the path of the first differing member
  (`RulesError::Mismatch("session.move_cap")`, …), so that a session founded
  under rules this engine does not implement is never judged by it. `Verified`
  exposes the manifest's own digest (the `rules` tag value) and the two digests
  it states. Whitespace and key order are not the document: a re-serialised
  copy verifies, under its own digest.
- **`rules::initial_feen(first, second)` and `rules::initial_position`** — the
  position a Game Session (kind `3422`) must prescribe for a pairing,
  assembled from the variants' initial fragments (`rules::initial_fragments`,
  now the single source of the manifest's `initial` members): the second
  player's fragment on ranks 8–7, four empty ranks, the first player's on
  ranks 2–1, empty hands, the styles, `first` to move.
- **`rules::sha256`, `is_digest`, `canonical_bytes`, `ggn_bytes`, `ggn_digest`,
  `document`** — the digest toolkit consumers and the example share. `sha2`
  is now a regular dependency.
- **`examples/verify_rules.rs`** — `cargo run --example verify_rules --
  <sanki.rules.json>` prints the digest of a manifest this engine implements,
  or the first member it does not.

### Changed

- `examples/rules_manifest.rs` builds the manifest through `rules::document`
  and verifies it with `rules::verify` before printing its digest — the
  generator cannot write a manifest the engine would refuse.

### Noted

- **Nifu stays a kernel rule.** GGN matches a QPI value by exact token, and a
  same-side Fu may stand on a file as `F`, `+F` or `-F`; a `deny` object admits
  one value per square, so the three cannot be denied together. The document
  therefore carries the Fu drop's empty-square and last-rank conditions only;
  nifu is a kernel drop restriction the manifest parameterises (`drops.nifu`),
  like uchifuzume. The inventory's row 1.18 moves from "GGN" to "atom +
  parameter" accordingly.

## [0.10.2] — 2026-08-23

A test-data release, of the same nature as [0.10.1] (and as `v0.6.2`, which
re-embedded the corpus without ever reaching this file): **no code changes,
nothing behaves differently**. The shared conformance corpus gained
sixteen `xiongqi` legality vectors, and the client's cross-implementation gate
(`sanki.app.sveltekit`, `scripts/conformance-gate.sh`) compares its corpus
byte-for-byte against the one embedded in the **published** crate — so
re-embedding it *is* the release, and `conformance/kernels.json` is repointed
here.

### Added

- **`legality.json` v3 — sixteen `xiongqi` vectors, closing the coverage gap
  the corpus README named.** `xiongqi` had 8 legality vectors and all of them
  were about en passant or castling: nothing exercised the pieces the variant
  is actually made of. It now has 24 — the best-covered variant in the
  category, 51 vectors becoming 67.

  What they pin, and why each one earns its place:

  - **Bear** (4) — the diagonal slide, the refusal to jump, the absence of any
    orthogonal move (that is the Chariot's domain), and its freedom to **cross
    the river**. The last is the sharpest divergence from the xiàngqí Elephant
    the Bear replaces, which may never leave its own half; `rules-of-xiongqi.md`
    states that the river affects Soldiers *only*, and nothing tested it.
  - **Empress** (4) — the Chariot slide, an L-jump reaching `f2` from `d1` with
    **both** intervening squares occupied, the Chariot component blocked on its
    file, and **no diagonal slide at all**: the Empress is Chariot + Knight, not
    Chariot + Bear, which is its one real difference from the Western Queen.
  - **Soldier and the river** (4) — the sideways step illegal before the
    crossing and legal after it, the refusal to capture diagonally at any point
    of the board, and the double step.
  - **Promotion by choice** (4) — the *same* Soldier on the *same* square
    promoting to an Empress and to a Knight, both legal, which is what proves
    the choice is genuine rather than a fixed transformation (contrast the ōgi
    Fu, whose Tokin promotion is forced and carries no actor); plus `general`
    and `soldier` refused as targets.

- **`examples/gen_xiongqi_vectors.rs`** — the generator that produced them,
  shipped with them because the corpus's provenance rule requires it: inputs are
  curated with the designer's intent, expected values are computed by
  `kernel::step`, and **generation fails on any disagreement**. It did fail
  once, usefully — an Empress sliding `d1→d7` leaves a bare General covered on
  both a7 (rank) and b8 (knight jump), so the intended "ongoing" was in fact a
  stalemate; the vector gained a second black piece rather than the intent being
  asserted over the engine. Without this file in the crate, nobody can
  regenerate the sixteen.

### Changed

- **The corpus README's castling provenance note, discharged.** The nine
  `ogi-*`/`xiongqi-*` castling vectors and the `castling-canonicality-*` vector
  had carried, since v2, an exception saying they were spec-derived by hand
  because "the engine does not implement ōgi/xiongqi castling yet, so they are
  the target it must match". The engine has implemented castling for all three
  variants since 0.7.0 (`legality::castling`, `royal_letter()` mapping chess and
  ōgi to `K` and xiongqi to `G`), and the ten vectors agree with it. Confirmed
  by running the suite, and mutation-tested to prove the check has teeth:
  flipping `legality.ogi-kingside-castling-e1-g1` makes `legality_conformance`
  fail. They are hand-written and machine-confirmed; regenerating them is
  optional tidying, and a future disagreement is an ordinary bug again.

409 tests pass unchanged, the two normally-`#[ignore]`d heavy ones included
(`differential_rule_engine` — 9 cases, no divergence — and `perft_deep`).

## [0.10.1] — 2026-08-21

A documentation-only patch, promoted to a release by the conformance gate:
the client's cross-implementation gate (`sanki.app.sveltekit`,
`conformance/kernels.json`) pins crates.io releases whose embedded corpus is
byte-identical to the client's, and the kind renumbering below — inert for
behaviour — touched one conformance note (`clock.json`). Re-embedding the
corpus is the release; no code changes.

### Changed

- **Documentation only — the Event Timestamp Attestation kind is now `3410` (decision M-14, 2026-08-11).** The two doc-comment references (`clock`, `domain::time`) read `3410` instead of the NIP-03-adjacent `1041`. Same nature as the entry below: this crate holds no attestation constant, **nothing behaves differently**, and the correction ships with this patch.

- **Documentation only — the suite's kind numbers moved out of NIP-90's reserved range.** Every reference in the doc comments, the README and the conformance notes now reads `3418`–`3441` instead of `6418`–`6441`.

  This crate holds no kind constant — it is the rules engine, and it names a kind
  only to say which suite event a rule serves. **Nothing here behaves
  differently**, and a consumer on either numbering links against it unchanged.
  (Written to ride along with the next substantive release; the conformance
  gate promoted it to this patch instead — see the release note above.)

  [NIP-90](https://github.com/nostr-protocol/nips/blob/master/90.md) reserves
  `5000-7000` in one block and pairs a job request with its result at a fixed
  offset of a thousand, so a Ply at `6423` *was* the result of job request
  `5423` to anything that knows NIP-90 (`web-specs.md` README §Kind numbers).
  402 tests pass unchanged.

## [0.10.0] — 2026-08-07

Publishes the attack relation the crate already computed, in the two readings
its own callers could not reach.

### Added

- **`movement::attack::attackers_of(target, by, by_variant, piece_at)`** — the
  squares holding a piece of side `by` that attacks `target`, in board order.
  `is_attacked` answers whether that set is empty and nothing more, which is all
  check detection needs; a caller that must **count** the attackers or read
  their **kinds** had no way to ask. Both facts decide real questions about a
  position — a double check is two attackers, a smothered mate is one and it is
  a Knight — and answering them outside the crate meant reimplementing the
  dispatch, with a second table of letters to keep in step with this one.

- **`movement::attack::attacks_from(from, from_variant, target, piece_at)`** —
  the binary relation both other readings are built on: does the piece standing
  on `from` attack `target`. It was already here as the private `piece_attacks`,
  reachable only through a whole-board scan. Exposed directly, it also answers
  "does this piece **defend** that one", since the relation ignores the occupant
  of `target`.

  `from_variant` is the variant of the side the piece on `from` belongs to. The
  parameter earns its place on the foot-soldiers alone — a chess Pawn bears on
  its forward diagonals, an ōgi Fu straight ahead — so in a cross-variant
  position the other camp's variant answers about a different piece. The doc
  comment says so, and a test pins it.

### Changed

- Nothing. `is_attacked` keeps its signature, its short-circuit and its
  behaviour; `attackers_of` is a slower reading offered beside it, never a
  replacement. A test asserts the two never disagree — over every square of a
  mixed board, `is_attacked` equals the non-emptiness of `attackers_of` — and a
  second asserts `attacks_from` is exactly membership in `attackers_of`, over
  every ordered pair of squares.

## [0.9.0] — 2026-08-01

Moves the crate onto the reviewed notation stack — `sashite-feen` 0.2,
`sashite-qi` 0.2, and `sashite-sin` / `sashite-pin` / `sashite-epin` 1.1 — and
closes a latent defect that bump brought to the surface.

### Fixed

- **`Position::new` accepted boards that are not 8×8.** The geometry was checked
  only on the FEEN path, in `Position::parse`; the constructor itself validated
  the styles and nothing else. It is public, so this was reachable:

  ```rust
  let qi = Qi::new(&[9, 9], first, second)?;  // a shōgi board
  let position = Position::new(qi)?;          // accepted
  ```

  Everything downstream assumes 8×8 — `Square` addresses exactly 64 cells — so
  the resulting `Position` answered every lookup about squares that do not
  exist, and the whole rules engine ran on it. `Position::new` now rejects any
  other geometry with the new `PositionError::NotSankiBoard`, which makes
  "a `Position` is an 8×8 Sanki board" an invariant of the type rather than a
  property of one construction path. `Position::parse` keeps its own check as a
  cheap early-out — it rejects before `to_qi()` materializes a board that FEEN
  would allow to be 255×255 — and returns the same `FeenError::NotSankiBoard`
  as before, so nothing about its behaviour changes.

### Changed

- **`sashite-feen` 0.1 → 0.2 and `sashite-qi` 0.1 → 0.2**, necessarily together:
  FEEN 0.2 depends on and re-exports `Qi` 0.2, so bumping one alone would put
  two incompatible `Qi` types in the graph and `Feen::to_qi()` would stop
  matching this crate's own alias. `sashite-sin`, `sashite-pin` and
  `sashite-epin` move to 1.1 in the lockfile (their `"1"` requirement is
  unchanged).

  What the crate gains from them: an encoder that can no longer emit a FEEN
  string its own parser rejects, `Display` implementations that honour the
  format spec, and corrected error messages on the token types.

- **`sashite_feen::encode` is now fallible**, because `Qi` admits positions FEEN
  cannot spell. `Position::to_feen` keeps its `-> String` signature: with the
  geometry now guaranteed at construction, and 64 squares encoding to well under
  a kilobyte even when every one is occupied by a four-byte token, neither
  failure mode is reachable. The single `expect` this requires is the crate's
  first exception to its `expect_used = "deny"` policy; it is scoped with
  `#[expect(…, reason = …)]` — so it self-reports if it ever becomes redundant —
  and `to_feen_never_fails_on_any_reachable_position` asserts the implication it
  rests on (*whatever `Position::new` accepts, `encode` can spell*) rather than
  leaving it as prose. Removing either half of the geometry guard makes that
  test fail, which was verified by doing it.

### Added

- `new_rejects_any_board_that_is_not_8x8`, covering shōgi (9×9), xiangqi (10×9),
  one- and three-dimensional boards, the near misses 8×7 and 7×8, and a 64-cell
  board of the wrong shape — the right number of squares is not the invariant.

## [0.8.2] — 2026-07-31

Closes every remaining coverage gap flagged by the 0.8.1 reliability review.
Test-only: no production code changed, no doc changed, no API changed. Every
new fixture below was independently verified against the engine before being
committed as a hard assertion, and every one of them passes as specified —
this wave found zero further defects, only untested territory.

### Added

- **Cross-variant castling** (`legality::castling`), previously exercised
  only within a single variant at a time: `cross_variant_ogi_king_blocked_by_flying_general_on_transit_square`,
  `cross_variant_chess_king_blocked_by_ogi_fu_on_transit_square`,
  `cross_variant_xiongqi_general_blocked_by_chess_bishop_on_landing_square`,
  `cross_variant_chess_king_castles_despite_ogi_fu_attacking_off_path`.
- **Perft on a mixed pairing.** `tests/perft.rs` gains `MIXED_START`
  (the chess/ōgi FEEN already frozen in `golden_feen.rs`) and
  `perft_mixed_regression` (depths 1–2) in the default suite; the `#[ignore]`d
  `perft_deep` gains the same pairing at depth 3 (9,792) and depth 4
  (240,261). Ōgi's and xiongqi's own default-suite depths are unchanged —
  deepening either measured too slow for the non-ignored suite.
- **Uchifuzume against a chess King, against a xiongqi General, and from
  `Side::Second`** (all four combinations): `mating_fu_drop_is_uchifuzume_against_a_chess_king`,
  `..._against_a_xiongqi_general`, `..._for_a_second_side_dropper`,
  `..._for_a_second_side_dropper_against_a_xiongqi_general` in
  `terminal::uchifuzume`, plus the matching full-stack façade tests in
  `engine.rs`: `validate_rejects_a_mating_fu_drop_against_a_chess_king`,
  `..._against_a_xiongqi_general`, `validate_and_apply_reject_a_mating_fu_drop_by_a_second_side_dropper`,
  `legal_moves_exclude_the_mating_fu_drop_by_a_second_side_dropper`. The
  original uchifuzume tests only ever mated an ōgi King from `Side::First`.
- **`capture.rs`'s missing mirrored orderings**: `ogi_xiongqi_cj` and
  `chess_xiongqi_reversed` complete the direction matrix — every
  `VariantAssignment` pairing the capture-transform rule names is now tested
  in both orderings.
- **Movement edge cases**: file-a/file-h wraparound guards for the chess
  Pawn's diagonal capture and the post-river xiongqi Soldier's sideways
  capture (`movement::foot_soldier`); directional coverage for King, Queen,
  Bishop, Knight, Princess, and Tokin in `movement::generate` and
  `movement::attack`.
- **Three new conformance vectors** via `examples/gen_vectors.rs` —
  `legality.ogi-chess-capture-converts-to-a-droppable-ogi-fu`,
  `legality.ogi-xiongqi-general-captures-tokin-at-chariot-range`,
  `legality.mixed-uchifuzume-ogi-fu-drop-mates-xiongqi-general-is-illegal` —
  each verified against the engine by the generator itself before being
  written. `corpus-additions/legality-additions.json` now holds 25 vectors;
  merging them into the shared `tests/conformance/legality.json` corpus
  remains out of scope for this generator (a separate PR against the shared
  spec, as before).
- **Three new `tests/corpus/differential.tsv` seed lines**: a pure xiongqi
  quiet move, a mixed ōgi/xiongqi quiet move, and a mixed xiongqi/chess
  back-rank checkmate. The file's header and each mixed-pairing line now say
  explicitly that this widens self-consistent variety only — it is not a
  cross-implementation proof without a genuine second reference engine.

## [0.8.1] — 2026-07-31

A maintainer-requested reliability re-read of the whole crate. No behaviour
changes in a release build; everything below is documentation, an added
debug-only safety net, and new regression coverage.

### Fixed

- **`README.md`'s install snippet still pinned `sashite-sanki-engine = "0.7"`**
  after the 0.8.0 bump.
- **`Square::offset`'s doc comment pointed at the wrong module** for per-side
  "forward" orientation (`position::style`, which has no such concept) — it's
  `movement::forward`.
- **`Verdict::is_consistent`'s doc claimed an invariant its own constructors
  didn't enforce.** `Verdict::drawn`/`Verdict::decisive` now `debug_assert!`
  that the `Status` passed in actually matches the constructor's `ResultKind`,
  so a mismatched pairing (e.g. `decisive(Status::Stalemate, ..)`) panics in
  debug/test builds instead of silently producing a `Verdict` that fails its
  own `is_consistent()`. No shipping call site was ever affected — every one
  was traced during the review; this is a tripwire against a future one.

### Added

- **Three regression tests closing a coverage gap in the 0.8.0 fix.** The
  original fix and its tests exercised exactly one direction: chess capturing
  against a mated ōgi side. `engine::status_checkmate_with_inert_tray_reversed_direction`
  (ōgi mated, chess holding the inert tray), `engine::status_checkmate_with_inert_tray_xiongqi_capturer`
  (xiongqi as the inert-tray capturer — `capture`'s "chess or xiongqi
  capturer" rule names both, but only chess had a test), and
  `engine::status_stalemate_with_inert_cross_variant_tray` (the same pattern
  reached through `has_pseudo_legal_move`/stalemate rather than checkmate).
  Each was independently confirmed to reproduce `Ongoing` against the
  published, unpatched `sashite-sanki-engine` 0.7.0 before being added here.

## [0.8.0] — 2026-07-31

### Fixed

- **A checkmate with a cross-variant inert tray on the board could be misread
  as `Ongoing`.** `engine::status` and the kernel's `classify_terminal` each
  built their droppable-move probe from the union of both hands.
  `crate::capture`'s inert-tray rule keeps a captured piece's *original* case
  when the capturer is chess or xiongqi (documented, intentional: the token
  can then never satisfy `belongs_to` for the capturer) — but that same token
  *does* satisfy `belongs_to` for the side it was captured **from**. Unioned,
  it read as a phantom droppable reserve for whichever side was actually to
  move, letting a genuine checkmate escape detection whenever the mated
  side's own hand was empty and the opponent's inert tray happened to carry
  material cased as the mated side. Observed on a real chess-versus-ōgi game
  (`1.Ne5-c6+ Kd8-e8 2.Qb8xc8#`): the position after `2.Qb8xc8` has zero
  legal moves and the mover in check, yet `status` answered `Ongoing`.

### Changed — breaking

- **`terminal::legal_set::has_full_legal_move` takes two hand parameters** —
  `hand` (`side`'s own) and `opponent_hand` (the *other* side's own, read only
  by the uchifuzume sub-check) — replacing the single, unioned `hand` the
  fixed bug depended on. `has_legal_move` and `has_pseudo_legal_move` keep
  their existing single-hand signature; their contract is now stated
  explicitly in the module doc: `hand` must be `side`'s own pieces, never a
  union of both. **Breaking** for any direct caller of `has_full_legal_move`
  — the façade's four entry points (`legal_moves`, `validate`, `apply`,
  `status`) are unaffected in shape, only in (corrected) behaviour.

### Added

- Regression coverage at three layers:
  `terminal::legal_set::opponent_hand_never_counts_as_the_side_to_moves_own_reserve`
  (a token cased as `side` must not manufacture a drop when it only appears in
  `opponent_hand`), `engine::status_checkmate_with_inert_cross_variant_tray`
  and `kernel::step::checkmate_terminates_game_with_inert_cross_variant_tray`
  (the real game line above, replayed through the position-only façade and
  through the session kernel respectively).

## [0.7.0] — 2026-07-27

### Added

- **Castling in ōgi and xiongqi** (deciders' ruling, 2026-07-27 —
  `rules-of-ogi.md` / `rules-of-xiongqi.md` § *Castling*): all three variants
  now castle with the FIDE mechanics — the chess and ōgi **King**, and the
  xiongqi **General** (`G^`), each with a `+R`-bearing rook-class corner piece.
  `legality::castling::resolve_castling` takes the mover's variant (which royal
  letter castles); resolution, `legal_moves` enumeration, the terminal legal-set
  probe, and the `+R`/`-R`/`R` marker recomposition all cover the three
  variants. Ōgi specifics: a Rook dropped from hand is plain `R` and never
  castles (drops never confer the right); an opposing drop can transiently
  block a castling (`-R`). Xiongqi specifics: a two-file General displacement
  onto an **occupied** square resolves as the ordinary Chariot-style capture,
  never as castling (castling lands on an empty square); the flying-general
  line blocks conditions 4–6 through ordinary attack detection; a
  promotion-born Chariot never acquires the right.

### Changed

- **Canonical initial FEENs** (`backend-logic.md` § *Initial positions*): the
  ōgi and xiongqi back ranks now start `-R…-R` like chess (right retained,
  castling blocked by the occupied squares in between). Golden and perft
  fixtures updated; the frozen ōgi/xiongqi perft counts are unchanged (from the
  standard start, no castling is reachable within the tested depths — kingside
  needs f1/g1 vacated first, which takes two own plies before the castle).
- **Vendored conformance corpus** re-synced to `legality.json` **v2**
  (2026-07-27): nine stale xiongqi back ranks now carry the castling markers,
  nine input positions with the active royal in check now carry the canonical
  `-K^`/`-G^` marker, the mutual flying-general state in
  `insufficiency-xiongqi-last-capture` is repaired (black General moved to a8 —
  facing Generals across an open file is an illegal state), and nine castling
  vectors are added. `examples/gen_vectors.rs` regenerates all 22 curated
  additions byte-identically to the corpus (provenance restored); its emitter
  now omits `result`/`status` on illegal vectors, per the corpus format.

## [0.6.1] — 2026-07-26

### Fixed

- **The clock anchor never rewinds (time-accounting §Elapsed time).** An applied
  PREMOVE carries an anterior attestation — timed before its predecessor even
  landed — and `SessionState::advance` anchored the successor on it verbatim,
  billing the NEXT mover for time before the position was theirs to answer: a
  4-second reply read as 13 and flagged (`played-Ply timeout`) on the flagged
  player's own half-move. The anchor now advances monotonically —
  `max(last_attestation, attestation_at)`: the moment the position became
  answerable. The premove itself still charges zero (the existing anterior
  clamp). Pinned across implementations by the shared conformance vector
  `scenario.premove-anchor-never-rewinds` (arbiter corpus), which fails on
  0.6.0 and passes here.

## [0.6.0] — 2026-07-22

### Added

- **Absolute move cap — `movecap` (300 full moves / 600 half-moves).** A new
  global termination, applied identically to every variant and cross-variant
  pairing: a game still ongoing once **600 half-moves** have been played is an
  automatic draw (`50 / 50`), whatever the position — the non-resetting ceiling
  the FIDE 50-move rule (`movelimit`) does not provide. It sits **last** in the
  terminal ordering, so a decisive ending on the 600th half-move outranks it.
  New module `terminal/move_cap` (`HALF_MOVE_CAP = 600`, `cap_reached`), the
  status `Status::MoveCap` (`"movecap"`, rule-system source, draw), and
  `SessionState::move_cap_reached` — derived from the existing half-move counter,
  with no new per-ply state. See `web-specs.md/rules/rules/sanki-global-rules.md`
  and `statuses-sanki.md`.

### Changed

- **BREAKING — `Status` gained the `MoveCap` variant.** Exhaustive matches over
  `Status` in downstream code must add a `MoveCap` arm, and `Status::ALL` is now
  of length **10** (was 9). The suite's arbiter/player crates consume the
  `Status` API (`as_str` / `parse` / `result_kind`), not variant matches, and are
  unaffected.
- **BREAKING — `terminal::TerminalConditions` gained the `move_cap_reached`
  field.** Literal constructions of `TerminalConditions` must set it: the kernel
  populates it from `SessionState::move_cap_reached`, and the position-only
  `engine::status` reports it absent (like the other history-dependent facts).

## [0.5.1] — 2026-07-19

### Fixed

- **Legal-set en passant agrees with `resolve` on crafted markers.** The
  pseudo-legal loop of `terminal/legal_set.rs` judged a foot-soldier's step
  onto an empty square as a quiet move (royal safety tested with the would-be
  en-passant victim still on the board). For the post-river xiongqi Soldier the
  sideways step onto the skipped square is pseudo-legal, so on a CRAFTED `-`
  marker whose capture would be self-check the enumeration could count an
  escape `resolve` rejects — classifying a checkmate as ongoing. The loop now
  resolves `en_passant_capture` for a foot-soldier landing on an empty square
  and folds the victim into the safety probe, exactly as `resolve` does.
  Unreachable on canonical positions (the canonicality conditions only set `-`
  when the capture is self-safe); defense in depth against crafted inputs
  (deciders' confirmation, 2026-07-19).

## [0.5.0] — 2026-07-19

Correctness release following a global audit of the crate against the rule
specifications (rules-of-*.md, interactions-*.md, playing-principles.md,
statuses-sanki.md).

### Fixed

- **Xiongqi-mechanism en passant now actually captures.** `resolve` ran the
  en-passant resolution only when the destination was not pseudo-legally
  reachable — correct for the chess Pawn (whose diagonal step onto an empty
  square is never pseudo-legal) but wrong for the post-river xiongqi Soldier,
  whose sideways step onto the empty skipped square IS pseudo-legal: the
  "capture" applied as a quiet step, the double-stepped victim survived (its
  `-` marker merely cleared), and the self-check filter judged the wrong
  board — so a Soldier EP capture that was the only escape from check was
  rejected while `status` counted it, letting the façade disagree with
  itself. The resolution now runs for every foot-soldier arrival on an empty
  square, independently of reachability; pure-xiongqi and cross-variant
  (Soldier takes Pawn / takes Fu) captures work end to end, victim credited
  to the capturer's tray. Defense in depth: the Soldier's sideways EP now
  also requires the crossed river explicitly.
- **No phantom drops for chess/xiongqi holders.** The legal-move existence
  predicates counted drops for any holder with an own-case piece in hand,
  while `resolve` rejects every non-ōgi drop — on a crafted position,
  `status` could report Ongoing where `legal_moves` was empty. Both
  `legal_set` and `resolve_drop` now gate drops on the holder's variant being
  ōgi, so the classification and the move list always agree.
- **Promotion requires a forward move onto the last rank** (playing-principles
  §5): a xiongqi Soldier stepping sideways ALONG the last rank (crafted
  positions only) no longer promotes nor demands an actor.
  `resolve_promotion` takes the source square to decide forwardness.
- **A castling right cannot survive the King being off home.** On a crafted
  FEEN carrying `+R`/`-R` with the King away from `e1`/`e8`, recomposition now
  strips the right permanently instead of downgrading it to "transiently
  blocked" forever.
- **Forward timestamp overflow saturates instead of clamping to zero.** The
  premove clamp (`elapsed = max(0, t − anchor)`) no longer swallows the
  pathological case of an anchor near `i64::MIN`: the elapsed saturates and
  the mover flags, rather than an astronomically late ply passing free.

### Changed — breaking

- **The `illegalmove` status is retired** — the vocabulary now carries exactly
  the nine statuses of statuses-sanki.md, which abolishes `illegalmove` ("an
  illegal Ply is skipped, never a loss"): `Status::IllegalMove` is removed,
  `Status::ALL` has nine entries, and `Status::parse("illegalmove")` is
  rejected.
- **`kernel::step` returns a new `StepResult` enum.** An illegal ply is a
  **rejection**, never a termination: `StepResult::Illegal { state, reason }`
  hands the untouched `SessionState` back (the player keeps the turn, clocks
  unmoved); `StepResult::Advanced { outcome, next }` carries an applied ply.
  `Outcome` loses its now-meaningless `reason` field and describes applied
  plies only.
- **`resolve_promotion` gains the `from` square** (forwardness above).

### Changed

- **Checkmate outranks a same-ply `insufficient`** — the King-vs-General
  simultaneity (a mating capture that also reduces to the cross-variant
  K-vs-G dead pair) is ruled `checkmate`, per the deciders' ruling of
  2026-07-19: the "declared drawn outright" reading of K-vs-G spares ongoing
  positions a forced shuffle, it does not annul a delivered mate. The
  classification order was already correct; its false justifying comment is
  fixed and the precedence is pinned by a test.
- The kernel is wired through `terminal::move_limit` and
  `terminal::repetition` for the half-move-clock reset rule and both
  thresholds — previously duplicated logic, now a single source of truth.
- The differential corpus/status vocabulary uses `rejected` for an illegal
  move (formerly the retired `illegalmove` token).

## [0.4.0] — 2026-07-19

### Changed — breaking

- **The `engine` façade now applies the full rule system, uchifuzume
  included.** `engine::validate`, `engine::apply`, and `engine::legal_moves`
  previously stopped at the `legality` layer's `resolve`, so a mating Fu drop
  (uchifuzume, ōgi) was reported legal by the façade while the kernel — and
  therefore the arbiter — rejected it. The three entry points now share a
  single `resolve_full` composition (resolve + uchifuzume guard), aligning the
  façade exactly with the kernel's legality. Façade consumers (clients,
  players) no longer need their own uchifuzume guard.
- **New `IllegalReason::Uchifuzume` variant** (the taxonomy refinement the
  enum's documentation announced), returned by the façade and by the kernel —
  which previously reported the case as `IllegalReason::IllegalDrop`. An
  exhaustive `match` on `IllegalReason` must add the new arm.

### Changed

- **Checkmate/stalemate classification is now uchifuzume-exact.**
  `terminal::legal_set` gains `has_full_legal_move` — the legal-move existence
  predicate under the full rule system, excluding uchifuzume drops — used by
  `engine::status` and the kernel's terminal classification. The plain
  `has_legal_move` keeps its resolve-level reading: it is the base the full
  reading refines, and the reading `is_uchifuzume`'s inner mate test uses for
  the opponent's escapes (exact there — no escape from an adjacent Fu check
  can be a drop — and what guarantees the two functions never recurse). The
  two readings differ only in the vanishingly rare configuration where a
  player's sole legal move would be a mating Fu drop that blocks a distant
  check.
- **`is_uchifuzume` gains the single-square fast gate**: a drop can only be an
  uchifuzume when the opponent's royal stands exactly one square forward of
  the drop square (a drop blocks lines but never discovers one), so at most
  one square per position is ever probed — making the guard essentially free.

### Added

- `terminal::uchifuzume::is_uchifuzume_drop(position, piece, to)` — the
  `Position`-level convenience the façade and the kernel share.

## [0.3.0] — 2026-07-13

### Changed — breaking

- **Dead-position detection is now variant-specific** (rules update of
  2026-07-13, rules-of-*.md §Dead-Position Detection). The former unified
  insufficient-material rule ("only the two royals on the board and no
  droppable hand") is replaced by per-pairing detection:
  - **pure chess** — King vs King, King + Bishop vs King, King + Knight vs
    King, and Kings + Bishops only with all Bishops on same-coloured squares
    (pieces in hand ignored: the chess hand is inert);
  - **pure ōgi** — **no detection**: captures never remove material from play,
    so no materially dead configuration is reachable from the standard start
    (previously, a composed lone-Kings-empty-hands position would have been
    declared drawn);
  - **pure xiongqi** — General vs General only (inert hand ignored);
  - **mixed pairings** — unchanged: only royals on the board and no droppable
    hand, preserving the King-vs-General ruling of 2026-07-10
    (interactions-*-xiongqi.md §End of Game).
- **`terminal::insufficient` renamed to `terminal::dead_position`**, and
  `is_insufficient_material(piece_at, first_hand, second_hand)` becomes
  `is_dead_position(variants, piece_at, first_hand, second_hand)` — the
  detection needs the session's `VariantAssignment`. The termination status
  keeps the protocol token `insufficient` (statuses-sanki.md); nothing changes
  on the wire.

### Added

- Legality vectors and a chain scenario for the chess material-only dead
  positions in `examples/gen_vectors.rs` / `corpus-additions/` — positive
  (K+B vs K, K+N vs K, same-coloured Bishops) and negative (two Knights,
  opposite-coloured Bishops, pure-ōgi lone Kings) cases, pending their merge
  into the shared conformance corpus.
- **Property-based tests** (the crate's first use of `proptest`) on
  `terminal::dead_position`: hands never influence the pure-chess verdict,
  side-swap invariance, a Queen/Rook/Pawn is never dead, same-coloured
  Bishops are dead (and one opposite-coloured Bishop revives), Knight pairs
  and mixes are never dead, pure ōgi never declares, and the mixed-pairing
  verdict is exactly the droppable-hand criterion.
- Kernel-level integration tests pinning the new behaviour through
  `kernel::step`: a capture into K+B vs K terminates with `insufficient`;
  pure-ōgi lone Kings play on.

### Documentation

- The 50-move rule is stated as **automatic** (`move_limit` docs no longer say
  the draw "may be declared"), matching the updated rules — the engine's
  behaviour was already automatic.

## [0.2.0] — 2026-06-13

### Changed — breaking

- **`SessionState::step` renamed to `half_move`.** The accessor reports the
  1-based **play-order position** of the next ply (the count of half-moves so
  far, plus one) — it always did, but the name clashed with the revised
  Sanki vocabulary, where a Ply's kind-`6423` `step` is each signer's own move
  ordinal. The counter is unchanged; only `SessionState::step()` becomes
  `SessionState::half_move()`. The mapping from a play-order position to a
  `(signer, step)` slot is the consuming application's concern (e.g.
  `sashite-sanki-arbiter`).

## [0.1.1] — 2026-06-08

- Added a `prelude` of common re-exports, a tested README doctest, and the
  `deny.toml` cargo-deny configuration.

## [0.1.0] — 2026-06-08

Initial release: position model and FEEN, the `[source, destination, actor]`
move model, per-variant legal-move generation, move application and
canonicalization, terminal/status detection, time-control accounting, and the
pure per-ply kernel.
