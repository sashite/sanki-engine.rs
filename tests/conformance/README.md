# Vendored conformance corpus (legality, clock)

`legality.json` and `clock.json` are **vendored copies** of the shared Sanki
conformance vectors. **Source of truth:** `web-specs.md/nostr/conformance/` —
re-sync on any change. `legality.json` is run by `tests/conformance.rs` against
the engine's `validate` / `apply` / `status`; `clock.json` (category E, the
per-ply time-accounting arithmetic) by `tests/conformance_clock.rs` against
`clock::tick`. The `selection.json` / `time.json` / `scenarios.json` vectors are
exercised by the arbiter crate.

**Ahead of the source of truth.** The engine implements
`sashite.sanki.kernel/2` (`rules::KERNEL_ID`), and the corpus it vendors is
that kernel's, while the shared corpus still pins `kernel/1`, the deployed
module. The ōgi vectors of `legality.json`
are those of the ōgi of `kernel/2` (`rules-of-ogi.md`, revision of 14 October
2026), and its xiongqi and chess–xiongqi vectors those of the xiongqi of
`kernel/2` (`rules-of-xiongqi.md` and `interactions-chess-xiongqi.md`,
revisions of 10 and 13 December 2026 — the latter writes the Soldier past its
river `+S` and the King that gives the check of the face `+K^`), and its
ōgi–xiongqi vectors those of `interactions-ogi-xiongqi.md` (same revisions:
the Prisoner `F'`, the Cannon that changes camp at each capture, the drops of
both players): computed by this engine, they are to be carried to the source
of truth, which still holds the ōgi and the xiongqi of `kernel/1`, when the
corpus itself is revised. Every ōgi–xiongqi position of the corpus holds the
pairing's conservation — two Cannons or Prisoners —, so that a reader that
rejects any other count rejects none of them.
