# Conformance corpus (legality, clock)

`legality.json` and `clock.json` are the engine's copies of two files of the
shared Sanki conformance corpus — `web-specs.md/nostr/conformance/`,
categories A and E. Each is **byte-identical** to its counterpart there: a
change is made on both sides at once. The `selection.json`, `time.json` and
`scenarios.json` vectors need the session layer and are exercised by the
`sashite-sanki-session` crate.

## Category A — `legality.json`

Version 4, 374 vectors, the rules of `sashite.sanki.kernel/2`
(`rules::KERNEL_ID`). A vector is a position, a ply, and — for an admitted
ply — the next canonical position, its status and the **irreversible bit**
(*Kernel — Sanki* §III.1); a rejected ply carries `"legal": false` and nothing
else.

The file is **computed, never written**:

```text
legality.cases.json ──▶ tests/support/corpus.rs ──▶ legality.json
   (inputs, intent)        (the engine computes)       (the vectors)
```

- **`legality.cases.json`** holds the curated cases: `id`, `note`, `position`,
  `move`, `legal`, and the intent the designer stated beyond legality —
  `status` (the status of the resulting position, where it is the point of
  the vector) and `reason` (the name of the `IllegalReason`, on every
  rejection).
- **`tests/support/corpus.rs`** computes the vectors, and fails on any
  disagreement between a case and the engine. It also refuses a case whose
  position, given or resulting, is not one the corpus may show: a FEEN not
  written canonically; a token the armies of the pairing do not list, its
  markers read with it (the engine's own table: a `+Q`, a `-N`, the Princess
  of an earlier ōgi are nothing), a token in hand under a state marker
  (§I.6, A2′), a side without its one royal; a position that does not bear
  its five markers as the recompositions write them (§I.7); an illegal
  state — the side that has just moved in check; between ōgi and xiongqi, a
  position that does not hold the pairing's conservation (two Cannons or
  Prisoners). Whether a position can be *reached* it does not judge: the
  count of the pieces, two Fu on a file, an inert token in an ōgi hand are
  admitted (`nomove` in chess is shown on such a position). Two flags lift a
  refusal for a position shown on purpose though no ply produces it:
  `"illegal_state"` (four cases, which pin the marker a royal bears where it
  is at once in check and giving the check of the face) and `"stale_window"`
  (one case: an en passant window shown open where the capture is illegal).
- **`cargo run --release --example gen_vectors`** writes `legality.json`;
  with `-- --check` it compares and writes nothing.

`tests/conformance.rs` holds five tests:

- `legality_conformance` replays every vector through `kernel::step`, as any
  consumer of the corpus does, with none of the generator's code;
- `the_vendored_corpus_is_what_its_cases_give` holds the file to its cases,
  byte for byte, whether or not the generator has been run;
- `the_gate_refuses_what_the_corpus_may_not_show` gives the generator a
  position or a case per refusal, and each flag both ways;
- `corpus_positions_between_ogi_and_xiongqi_hold_two_cannons` and
  `corpus_positions_show_the_markers_a_position_decides` read every position,
  given or resulting, apart from the generator.

To add a vector: add its case, run the generator, and copy `legality.json` to
the shared corpus.

## Category E — `clock.json`

The per-ply time-accounting arithmetic, run by `tests/conformance_clock.rs`
against `clock::tick`. It names no position: no kernel revision has touched
it.
