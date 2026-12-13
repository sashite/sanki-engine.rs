//! The `sanki` rule-system document — `sashite.sanki.rules/1` (*Rule System —
//! Sanki*, ADR-0033): the content-addressed manifest a session names through
//! its `rules` term, built from the engine's own constants and tables so that
//! document and implementation cannot drift apart.
//!
//! The manifest is **data, never code**. It names the kernel by identifier and
//! by the digests of its specification and conformance corpus, references each
//! variant's GGN movement table by digest, and carries the parameters the
//! kernel reads: the piece vocabulary (whose names are the actor vocabulary of
//! Ply contents), the initial setups, the foot-soldier and promotion tables,
//! the drop rules, the capture mutation, the dead-position predicates enabled
//! per pairing, and the session-wide thresholds. `cargo run --release
//! --example rules_manifest` writes it with its digests.
//!
//! The module is also the **consumer's** side of the document: [`verify`]
//! accepts a manifest iff it parameterises exactly this engine — same format,
//! same kernel, GGN tables whose digests are those of the tables this engine
//! generates, every other member equal to what [`document`] writes — so that a
//! session founded under a `rules` digest this engine does not implement is
//! refused rather than misjudged; and [`initial_position`] assembles the
//! position a Game Session must prescribe for a pairing from the variants'
//! initial fragments (*Rule System — Sanki* §Initial position).
//!
//! **Standing.** Since ADR-0034 a rule system is published as an executable
//! module, named by a signed Rule System event: the manifest is no longer
//! published, and no session names one. What is read of this module today is
//! the **parameters** it writes — the `variants`, `pairings` and `session`
//! members, which the reference module reports as `describe.parameters`
//! (*Kernel — Sanki* Appendix B; *Rule System — Sanki* §The module) — and the
//! initial positions. [`FORMAT`], the digests and [`verify`] are kept as they
//! were.

use crate::domain::variant::Variant;
use crate::ggn;
use crate::position::feen::FeenError;
use crate::position::Position;
use crate::terminal::move_cap::HALF_MOVE_CAP;
use crate::terminal::move_limit::HALF_MOVE_LIMIT;
use crate::terminal::repetition::THREEFOLD;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The manifest format this module writes.
pub const FORMAT: &str = "sashite.sanki.rules/1";
/// The kernel the manifest parameterises — this engine: the rules of *Kernel
/// — Sanki* as revised on 14 and 20 October, 10 and 13 December 2026 (the
/// four revisions of its Appendix A). A session founded under
/// `sashite.sanki.kernel/1` keeps
/// the rules it named — those of the module published under that
/// identifier, which this engine no longer computes: [`verify`] refuses a
/// manifest that names it.
pub const KERNEL_ID: &str = "sashite.sanki.kernel/2";
/// The slot selection cap `K` (*Move Encoding — Sanki* §Bounding a slot's
/// candidates), carried by the document so every consumer of a session uses
/// the same one.
pub const CANDIDATE_CAP: u32 = 8;
/// The conformance-corpus categories, in the order they are merged into the
/// content-addressed `corpus.json`.
pub const CORPUS_FILES: [&str; 6] = [
    "legality.json",
    "selection.json",
    "time.json",
    "scenarios.json",
    "clock.json",
    "puzzle.json",
];

/// The initial fragments of a variant facing `against` — the ranks its army
/// occupies at the start, in FEEN order, as the first player (its home ranks,
/// rank 1 last) and as the second (rank 8 first): two ranks for chess, three
/// for ōgi and xiongqi.
///
/// Only ōgi's depends on the opponent: against chess or xiongqi its Gold
/// General starts **promoted**, as the Free Gold `+G`
/// (`rules-of-ogi.md` § Cross-variant play); against ōgi it starts as `G`.
#[must_use]
pub const fn initial_fragments(variant: Variant, against: Variant) -> (&'static str, &'static str) {
    match (variant, against) {
        (Variant::Chess, _) => (
            "+P+P+P+P+P+P+P+P/-RNBQK^BN-R",
            "-rnbqk^bn-r/+p+p+p+p+p+p+p+p",
        ),
        (Variant::Ogi, Variant::Ogi) => ("FFFFFFFF/1B4R1/LNSGK^SNL", "lnsgk^snl/1r4b1/ffffffff"),
        (Variant::Ogi, Variant::Chess | Variant::Xiongqi) => {
            ("FFFFFFFF/1B4R1/LNS+GK^SNL", "lns+gk^snl/1r4b1/ffffffff")
        }
        // Sixteen pieces on three ranks, the same against every opponent,
        // and no marker on any of them (`rules-of-xiongqi.md` § Initial
        // Setup): six Soldiers on the third rank — before their river —,
        // the b- and g-files open before the Cannons, and no royal in check
        // or faced.
        (Variant::Xiongqi, _) => ("S1SSSS1S/1C4C1/RHBEK^BHR", "rhbek^bhr/1c4c1/s1ssss1s"),
    }
}

/// The FEEN of the initial position of a pairing: the second player's fragment
/// from rank 8 down, the empty ranks between the two armies, the first
/// player's fragment down to rank 1, empty hands, the styles, `first` to
/// move — the position a Game Session (kind `3422`) MUST prescribe, and the
/// one every verifier compares its content to (*Rule System — Sanki*
/// §Initial position).
#[must_use]
pub fn initial_feen(first: Variant, second: Variant) -> String {
    let (f, _) = initial_fragments(first, second);
    let (_, s) = initial_fragments(second, first);
    let occupied = f.split('/').count().saturating_add(s.split('/').count());
    let empty = "/8".repeat(8_usize.saturating_sub(occupied));
    format!(
        "{s}{empty}/{f} / {}/{}",
        ggn::style_letter(first),
        ggn::style_letter(second).to_ascii_lowercase()
    )
}

/// The initial position of a pairing, decoded.
///
/// # Errors
///
/// The fragments being the engine's own constants, the decoding cannot fail;
/// the `Result` is the honest signature of [`Position::parse`], and the
/// `initial_fragments_assemble_into_valid_positions` test pins that every
/// pairing decodes and round-trips.
pub fn initial_position(first: Variant, second: Variant) -> Result<Position, FeenError> {
    Position::parse(&initial_feen(first, second))
}

/// The manifest name of a variant.
#[must_use]
pub const fn variant_name(variant: Variant) -> &'static str {
    match variant {
        Variant::Chess => "chess",
        Variant::Ogi => "ogi",
        Variant::Xiongqi => "xiongqi",
    }
}

/// One variant's definition (*Rule System — Sanki* §Variants).
///
/// `initial` is the variant's army facing itself; the initial position of
/// each pairing, where it differs (ōgi's Gold General promoted from the start
/// in a mixed pairing), is in [`pairings`]. `foot_soldier.letter` is the class
/// the move limit reads, for every variant; `foot_soldier.home_rank` is the
/// rank of the double step, for the variant that has one — chess;
/// `foot_soldier.river` lists the ranks past the river per seat, for the
/// variant whose foot-soldier crosses one — xiongqi: the ranks on which it
/// bears `+` (*Kernel — Sanki* §I.7, A3′). `face`
/// lists the letters of the royals that have the face (*Kernel — Sanki* §I.3,
/// A1′): the xiongqi King, no other. `promotion.kind` names the rule
/// (*Kernel — Sanki* §I.4): `last_rank` — mandatory on arrival on the last
/// rank, the actor naming one of the targets; `last_rank_optional` — the
/// mover's choice on any move that ends on the last rank, the actor naming
/// one of the targets or absent; `zone` — the mover's choice on a move that
/// starts or ends in the zone, forced where the piece would have no move
/// left, the single target being the letter under the state `+`.
///
/// `pieces` lists the pieces of the variant's style. One of them stands in
/// no camp of its own: the xiongqi table's **Prisoner**, flagged `derived` —
/// a piece of the xiongqi style that only another camp holds, written with
/// the derivation marker (`F'`). `drops.letters` lists the letters the
/// variant's table gives entries from the hand — for xiongqi its Cannon, and
/// `F` for the Prisoner an ōgi player drops (*Kernel — Sanki* Appendix B).
/// `capture` carries the four cases of the capture mutation (*Kernel —
/// Sanki* §I.6): `returned` — the letter a captured derived token of the
/// capturer's own style comes back as, underived; `turned` — the letter a
/// captured piece of another variant takes as a derived token of the
/// capturer's camp; `foreign` — what any other piece of another variant
/// becomes; `side` — what becomes of the case of a piece of the capturer's
/// own variant.
#[must_use]
pub fn variant_entry(variant: Variant, ggn_digest: &str) -> Value {
    let style = ggn::style_letter(variant).to_string();
    let initial = initial_fragments(variant, variant);
    let face: Vec<String> = variant.face().iter().map(char::to_string).collect();
    match variant {
        Variant::Chess => json!({
            "style": style,
            "pieces": {
                "K": { "name": "king", "royal": true },
                "Q": { "name": "queen", "royal": false },
                "R": { "name": "rook", "royal": false },
                "B": { "name": "bishop", "royal": false },
                "N": { "name": "knight", "royal": false },
                "P": { "name": "pawn", "royal": false }
            },
            "ggn": ggn_digest,
            "initial": { "first": initial.0, "second": initial.1 },
            "foot_soldier": { "letter": "P", "home_rank": { "first": 2, "second": 7 } },
            "face": face,
            "promotion": { "kind": "last_rank", "targets": { "P": ["Q", "R", "B", "N"] } },
            "drops": { "letters": [], "nifu": [], "uchifuzume": [] },
            "capture": {
                "side": "keep", "demote": {}, "foreign": "keep",
                "turned": {}, "returned": {}
            }
        }),
        Variant::Ogi => json!({
            "style": style,
            "pieces": {
                "K": { "name": "king", "royal": true },
                "G": { "name": "gold", "royal": false, "promoted": "freegold" },
                "S": { "name": "silver", "royal": false, "promoted": "promotedsilver" },
                "N": { "name": "knight", "royal": false, "promoted": "promotedknight" },
                "L": { "name": "lance", "royal": false, "promoted": "promotedlance" },
                "B": { "name": "bishop", "royal": false, "promoted": "horse" },
                "R": { "name": "rook", "royal": false, "promoted": "dragon" },
                "F": { "name": "fu", "royal": false, "promoted": "tokin" }
            },
            "ggn": ggn_digest,
            "initial": { "first": initial.0, "second": initial.1 },
            "foot_soldier": { "letter": "F" },
            "face": face,
            "promotion": {
                "kind": "zone",
                "targets": {
                    "F": ["+F"], "L": ["+L"], "N": ["+N"], "S": ["+S"],
                    "G": ["+G"], "B": ["+B"], "R": ["+R"]
                }
            },
            "drops": {
                "letters": ["F", "L", "N", "S", "G", "B", "R"],
                "nifu": ["F"],
                "uchifuzume": ["F"]
            },
            "capture": {
                "side": "flip", "demote": {}, "foreign": "F",
                "turned": { "C": "F" }, "returned": {}
            }
        }),
        Variant::Xiongqi => json!({
            "style": style,
            "pieces": {
                "K": { "name": "king", "royal": true },
                "E": { "name": "empress", "royal": false },
                "R": { "name": "chariot", "royal": false },
                "B": { "name": "bear", "royal": false },
                "H": { "name": "horse", "royal": false },
                "C": { "name": "cannon", "royal": false },
                "S": { "name": "soldier", "royal": false },
                "F": { "name": "prisoner", "royal": false, "derived": true }
            },
            "ggn": ggn_digest,
            "initial": { "first": initial.0, "second": initial.1 },
            "foot_soldier": {
                "letter": "S",
                "river": { "first": [5, 6, 7, 8], "second": [4, 3, 2, 1] }
            },
            "face": face,
            "promotion": {
                "kind": "last_rank_optional",
                "targets": { "S": ["R", "H", "B", "E"] }
            },
            "drops": { "letters": ["C", "F"], "nifu": [], "uchifuzume": [] },
            "capture": {
                "side": "keep", "demote": {}, "foreign": "keep",
                "turned": {}, "returned": { "F": "C" }
            }
        }),
    }
}

/// The parameters of each pairing: the dead-position predicates of the
/// kernel's catalogue it enables (`terminal/dead_position.rs`); its initial
/// position, by seating (`"<first>/<second>"`); and, where an ōgi player
/// sits, the ōgi promotion zone — the three ranks farthest from that player,
/// by the seat it holds.
#[must_use]
pub fn pairings() -> Value {
    let initial = |a: Variant, b: Variant| {
        let mut seatings = serde_json::Map::new();
        for (first, second) in [(a, b), (b, a)] {
            seatings.insert(
                format!("{}/{}", variant_name(first), variant_name(second)),
                Value::String(initial_feen(first, second)),
            );
        }
        Value::Object(seatings)
    };
    let zone = json!({ "first": [6, 7, 8], "second": [3, 2, 1] });
    json!({
        "chess+chess": {
            "initial": initial(Variant::Chess, Variant::Chess),
            "dead_positions": ["lone_royals", "royal_and_bishop_vs_royal", "royal_and_knight_vs_royal", "royals_and_same_colour_bishops"]
        },
        "ogi+ogi": {
            "initial": initial(Variant::Ogi, Variant::Ogi),
            "zone": zone,
            "dead_positions": []
        },
        "xiongqi+xiongqi": {
            "initial": initial(Variant::Xiongqi, Variant::Xiongqi),
            "dead_positions": ["lone_royals"]
        },
        "chess+ogi": {
            "initial": initial(Variant::Chess, Variant::Ogi),
            "zone": zone,
            "dead_positions": ["royals_only_with_inert_hands"]
        },
        "chess+xiongqi": {
            "initial": initial(Variant::Chess, Variant::Xiongqi),
            "dead_positions": ["royals_only_with_inert_hands"]
        },
        "ogi+xiongqi": {
            "initial": initial(Variant::Ogi, Variant::Xiongqi),
            "zone": zone,
            "dead_positions": ["royals_only_with_inert_hands"]
        }
    })
}

/// The complete manifest, given the digests it references: the kernel
/// specification's, the conformance corpus's, and each variant's GGN
/// document's (`[(variant, digest)]`).
#[must_use]
pub fn manifest(
    kernel_digest: &str,
    conformance_digest: &str,
    ggn_digests: &[(Variant, String)],
) -> Value {
    let mut variants = serde_json::Map::new();
    for (variant, digest) in ggn_digests {
        variants.insert(
            variant_name(*variant).to_owned(),
            variant_entry(*variant, digest),
        );
    }
    json!({
        "format": FORMAT,
        "game": "sanki",
        "name": "Sanki — Sashité reference rules",
        "kernel": {
            "id": KERNEL_ID,
            "digest": kernel_digest,
            "conformance": conformance_digest
        },
        "variants": Value::Object(variants),
        "pairings": pairings(),
        "session": {
            "stalemate": "draw",
            "repetition": THREEFOLD,
            "move_limit": HALF_MOVE_LIMIT,
            "move_cap": HALF_MOVE_CAP,
            "irreversible": { "capture": true, "foot_soldier_move": true, "drop": false },
            "candidate_cap": CANDIDATE_CAP
        }
    })
}

/// The lowercase hex SHA-256 of `bytes` — the digest form of every
/// content-addressed document of the rule system (`rules` tag, `kernel.digest`,
/// `kernel.conformance`, `variants.*.ggn`).
#[must_use]
pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether `s` has the form of a digest: exactly 64 lowercase hex digits.
#[must_use]
pub fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The bytes of a document as published: compact JSON, keys sorted (the
/// `serde_json` map is ordered), no trailing newline — what the
/// `rules_manifest` example writes and what the digests are computed over.
#[must_use]
pub fn canonical_bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

/// The published bytes of `variant`'s GGN document.
#[must_use]
pub fn ggn_bytes(variant: Variant) -> Vec<u8> {
    canonical_bytes(&ggn::to_json(&ggn::document(variant)))
}

/// The digest of `variant`'s GGN document, as this engine generates it — the
/// value a manifest parameterising this engine carries in `variants.*.ggn`.
#[must_use]
pub fn ggn_digest(variant: Variant) -> String {
    sha256(&ggn_bytes(variant))
}

/// The complete manifest of this engine, computing the GGN digests itself:
/// [`manifest`] with `[(variant, ggn_digest(variant))]` for the three
/// variants. This is the document [`verify`] compares a candidate to.
#[must_use]
pub fn document(kernel_digest: &str, conformance_digest: &str) -> Value {
    let digests: Vec<(Variant, String)> = [Variant::Chess, Variant::Ogi, Variant::Xiongqi]
        .into_iter()
        .map(|variant| (variant, ggn_digest(variant)))
        .collect();
    manifest(kernel_digest, conformance_digest, &digests)
}

/// A manifest [`verify`] accepted: it parameterises exactly this engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    digest: String,
    kernel_digest: String,
    conformance_digest: String,
}

impl Verified {
    /// The digest of the manifest bytes — the value a session's `rules` tag
    /// carries when it plays under this document.
    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// `kernel.digest`: the kernel specification's digest, as the manifest
    /// states it (not checked here — the specification is a document this
    /// crate does not hold).
    #[must_use]
    pub fn kernel_digest(&self) -> &str {
        &self.kernel_digest
    }

    /// `kernel.conformance`: the conformance corpus's digest, as the manifest
    /// states it (not checked here, for the same reason).
    #[must_use]
    pub fn conformance_digest(&self) -> &str {
        &self.conformance_digest
    }
}

/// Why [`verify`] refused a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesError {
    /// The bytes are not a JSON object.
    Json,
    /// `format` is not [`FORMAT`].
    Format,
    /// `kernel.id` is not [`KERNEL_ID`]: the manifest parameterises a kernel
    /// this engine does not implement.
    Kernel,
    /// `kernel.digest` or `kernel.conformance` is absent or not a digest.
    Digest,
    /// The manifest is well-formed and names this kernel, but the named member
    /// differs from what this engine writes: it parameterises rules this
    /// engine does not implement (a different GGN table, a different
    /// threshold, another piece vocabulary…).
    Mismatch(String),
}

impl core::fmt::Display for RulesError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Json => write!(f, "the manifest is not a JSON object"),
            Self::Format => write!(f, "the manifest format is not {FORMAT}"),
            Self::Kernel => write!(f, "the manifest names a kernel other than {KERNEL_ID}"),
            Self::Digest => write!(f, "kernel.digest or kernel.conformance is not a digest"),
            Self::Mismatch(member) => {
                write!(
                    f,
                    "the manifest member {member} is not what this engine implements"
                )
            }
        }
    }
}

impl core::error::Error for RulesError {}

/// Accepts `bytes` as a rule-system manifest iff it parameterises **exactly
/// this engine**: it is a JSON object whose `format` is [`FORMAT`], whose
/// `kernel.id` is [`KERNEL_ID`], whose `kernel.digest` and
/// `kernel.conformance` have the form of digests, and which is, member for
/// member, the [`document`] this engine writes for those two digests — the
/// GGN digests included, which are those of the tables this engine generates.
///
/// A consumer holding a session's `rules` tag fetches the manifest by digest,
/// checks that [`Verified::digest`] equals the tag (content addressing), and
/// plays the session with this engine. Anything else — another format,
/// another kernel, a table or a threshold this engine does not implement — is
/// refused, so that no session is ever judged under rules other than its own.
///
/// # Errors
///
/// A [`RulesError`] naming the first check that failed; `Mismatch` carries
/// the path of the differing member (`session.move_cap`, `variants.ogi.ggn`…).
pub fn verify(bytes: &[u8]) -> Result<Verified, RulesError> {
    let candidate: Value = serde_json::from_slice(bytes).map_err(|_| RulesError::Json)?;
    let object = candidate.as_object().ok_or(RulesError::Json)?;
    if object.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(RulesError::Format);
    }
    let kernel = object
        .get("kernel")
        .and_then(Value::as_object)
        .ok_or(RulesError::Kernel)?;
    if kernel.get("id").and_then(Value::as_str) != Some(KERNEL_ID) {
        return Err(RulesError::Kernel);
    }
    let digest_member = |name: &str| -> Result<String, RulesError> {
        kernel
            .get(name)
            .and_then(Value::as_str)
            .filter(|s| is_digest(s))
            .map(str::to_owned)
            .ok_or(RulesError::Digest)
    };
    let kernel_digest = digest_member("digest")?;
    let conformance_digest = digest_member("conformance")?;
    let expected = document(&kernel_digest, &conformance_digest);
    if let Some(member) = first_difference(&expected, &candidate, "") {
        return Err(RulesError::Mismatch(member));
    }
    Ok(Verified {
        digest: sha256(bytes),
        kernel_digest,
        conformance_digest,
    })
}

/// The dotted path of the first member at which `actual` differs from
/// `expected`, or `None` when the two values are equal.
fn first_difference(expected: &Value, actual: &Value, path: &str) -> Option<String> {
    let name = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            for (key, value) in e {
                match a.get(key) {
                    None => return Some(name(key)),
                    Some(other) => {
                        if let Some(inner) = first_difference(value, other, &name(key)) {
                            return Some(inner);
                        }
                    }
                }
            }
            a.keys()
                .find(|key| !e.contains_key(*key))
                .map(|key| name(key))
        }
        _ => (expected != actual).then(|| {
            if path.is_empty() {
                "(root)".to_owned()
            } else {
                path.to_owned()
            }
        }),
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

    use super::*;
    use crate::domain::actor::ActorName;
    use crate::domain::side::Side;

    fn sample() -> Value {
        let g = |v: Variant| (v, format!("{:064x}", u8::from(v == Variant::Ogi)));
        manifest(
            "k",
            "c",
            &[g(Variant::Chess), g(Variant::Ogi), g(Variant::Xiongqi)],
        )
    }

    #[test]
    fn piece_names_are_the_actor_vocabulary_of_each_variant() {
        let m = sample();
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let entry = &m["variants"][variant_name(variant)];
            let pieces = entry["pieces"].as_object().unwrap();
            // Every promotion target resolves through the actor vocabulary:
            // a letter of the variant by its name, a promoted form (`+F`) by
            // the promoted name of its letter.
            for (from, targets) in entry["promotion"]["targets"].as_object().unwrap() {
                for target in targets.as_array().unwrap() {
                    let target = target.as_str().unwrap();
                    if let Some(letter) = target.strip_prefix('+') {
                        assert_eq!(letter, from, "{variant:?}: a piece promotes in place");
                        let name = pieces[letter]["promoted"].as_str().unwrap();
                        let actor = ActorName::parse(name).unwrap();
                        assert_eq!(
                            actor.promoted_letter_for(variant),
                            letter.chars().next(),
                            "{variant:?} {target}"
                        );
                        assert_eq!(actor.letter_for(variant), None, "{name} is no drop");
                    } else {
                        let name = pieces[target]["name"].as_str().unwrap();
                        let actor = ActorName::parse(name).unwrap();
                        assert_eq!(
                            actor.letter_for(variant),
                            target.chars().next(),
                            "{variant:?} {target}"
                        );
                    }
                }
            }
            // Every droppable letter is named by its base name, in the
            // vocabulary of the pieces in hand — native, or derived for the
            // piece another camp holds —, and no other letter is.
            let dropped: Vec<&str> = entry["drops"]["letters"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap())
                .collect();
            for (letter, piece) in pieces {
                let derived = piece.get("derived").is_some();
                let l = letter.chars().next().unwrap();
                let actor = ActorName::parse(piece["name"].as_str().unwrap()).unwrap();
                if dropped.contains(&letter.as_str()) {
                    assert_eq!(
                        actor.held_letter_for(variant, derived),
                        Some(l),
                        "{variant:?} {letter}"
                    );
                    assert_eq!(
                        ActorName::for_held(variant, l, derived),
                        Some(actor),
                        "{variant:?} {letter}"
                    );
                } else {
                    assert_eq!(ActorName::for_held(variant, l, derived), None);
                }
                // A letter names one piece: native or derived, not both.
                assert_eq!(ActorName::for_held(variant, l, !derived), None);
            }
            for letter in &dropped {
                assert!(pieces.contains_key(*letter), "{variant:?} {letter}");
            }
            // A promoted name exists exactly for the letters that promote in
            // place.
            for (letter, piece) in pieces {
                let promotes_in_place = entry["promotion"]["targets"][letter]
                    .as_array()
                    .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(&format!("+{letter}"))));
                assert_eq!(
                    piece.get("promoted").is_some(),
                    promotes_in_place,
                    "{variant:?} {letter}"
                );
            }
        }
    }

    /// The capture mutation of *Kernel — Sanki* §I.6, read from the
    /// manifest's parameters alone: A2′, then the first of the four cases of
    /// the capturer's variant that applies.
    fn captured_per_manifest(m: &Value, token: &str, first: Variant, second: Variant) -> String {
        let derived = token.ends_with('\'');
        let bare = token.trim_end_matches('\'').trim_start_matches(['+', '-']);
        let letter = bare.chars().next().unwrap();
        let victim_first = letter.is_ascii_uppercase();
        let (victim, capturer) = if victim_first {
            (first, second)
        } else {
            (second, first)
        };
        // The style of a derived token, between two different variants, is
        // the other player's — the capturer's.
        let foreign = derived && first != second;
        let style = if foreign { capturer } else { victim };
        let capture = &m["variants"][variant_name(capturer)]["capture"];
        let key = letter.to_ascii_uppercase().to_string();
        let cased = |l: &str, of_first: bool| {
            if of_first {
                l.to_ascii_uppercase()
            } else {
                l.to_ascii_lowercase()
            }
        };
        let mark = if derived { "'" } else { "" };
        if style == capturer {
            if foreign {
                if let Some(back) = capture["returned"].get(&key) {
                    return cased(back.as_str().unwrap(), !victim_first);
                }
            }
            return match capture["side"].as_str().unwrap() {
                "flip" => format!("{}{mark}", cased(&key, !victim_first)),
                "keep" => format!("{}{mark}", cased(&key, victim_first)),
                other => panic!("capture.side {other}"),
            };
        }
        if let Some(turned) = capture["turned"].get(&key) {
            return format!("{}'", cased(turned.as_str().unwrap(), !victim_first));
        }
        match capture["foreign"].as_str().unwrap() {
            "keep" => format!("{}{mark}", cased(&key, victim_first)),
            own => cased(own, !victim_first),
        }
    }

    #[test]
    fn the_capture_parameters_are_those_the_engine_applies() {
        use crate::capture::capture_transform;
        use crate::domain::variant::VariantAssignment;
        use sashite_epin::Identifier as Epin;
        let m = sample();
        let variants = [Variant::Chess, Variant::Ogi, Variant::Xiongqi];
        let mut turned = 0;
        let mut returned = 0;
        for first in variants {
            for second in variants {
                let pairing = VariantAssignment::new(first, second);
                for letter in ('A'..='Z').chain('a'..='z') {
                    for state in ["", "+", "-"] {
                        for mark in ["", "'"] {
                            let token = format!("{state}{letter}{mark}");
                            let got = capture_transform(Epin::parse(&token).unwrap(), pairing);
                            let want = captured_per_manifest(&m, &token, first, second);
                            assert_eq!(
                                got.encode().as_str(),
                                want,
                                "{token} under {first:?}/{second:?}"
                            );
                            turned += u32::from(want.ends_with('\'') && mark.is_empty());
                            returned += u32::from(!want.ends_with('\'') && !mark.is_empty());
                        }
                    }
                }
            }
        }
        // Turned: the bare letter `C` an ōgi player takes from another
        // variant's camp — the xiongqi Cannon; chess has no such piece, but
        // the rule reads the letter — under each of the three states a token
        // spells, in the four seatings. Returned: the derived letter `F` a
        // xiongqi player takes from the other camp, likewise. Nothing else.
        assert_eq!((turned, returned), (12, 12));
        // The tables are those of the pairing ōgi–xiongqi alone.
        for variant in variants {
            let capture = &m["variants"][variant_name(variant)]["capture"];
            assert_eq!(
                capture["turned"],
                if variant == Variant::Ogi {
                    json!({ "C": "F" })
                } else {
                    json!({})
                }
            );
            assert_eq!(
                capture["returned"],
                if variant == Variant::Xiongqi {
                    json!({ "F": "C" })
                } else {
                    json!({})
                }
            );
            assert_eq!(capture["demote"], json!({}));
        }
    }

    #[test]
    fn initial_positions_are_valid_and_published_by_seating() {
        let m = sample();
        for first in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            for second in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
                let feen = initial_feen(first, second);
                // The manifest publishes the position under its pairing, by
                // seating.
                let published = m["pairings"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find_map(|pairing| {
                        pairing["initial"].get(format!(
                            "{}/{}",
                            variant_name(first),
                            variant_name(second)
                        ))
                    })
                    .and_then(Value::as_str)
                    .unwrap();
                assert_eq!(published, feen);
                // It decodes, is canonical as written, and is playable.
                let position = initial_position(first, second).expect("valid initial position");
                assert_eq!(position.to_feen(), feen, "canonical as written");
                assert!(!crate::engine::legal_moves(&position).is_empty());
                // Every rank is written: the armies and the empty ranks
                // between them make eight.
                let board = feen.split(' ').next().unwrap();
                assert_eq!(board.split('/').count(), 8, "{feen}");
            }
        }
    }

    #[test]
    fn a_variant_entry_carries_its_army_facing_itself() {
        let m = sample();
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let initial = &m["variants"][variant_name(variant)]["initial"];
            let (f, s) = initial_fragments(variant, variant);
            assert_eq!(initial["first"].as_str(), Some(f));
            assert_eq!(initial["second"].as_str(), Some(s));
            assert!(initial_feen(variant, variant).starts_with(&format!("{s}/")));
        }
    }

    #[test]
    fn the_ogi_gold_starts_promoted_in_a_mixed_pairing_only() {
        for against in [Variant::Chess, Variant::Xiongqi] {
            let (f, s) = initial_fragments(Variant::Ogi, against);
            assert!(f.ends_with("LNS+GK^SNL") && s.starts_with("lns+gk^snl"));
            // The other army is the one it fields against anyone.
            assert_eq!(
                initial_fragments(against, Variant::Ogi),
                initial_fragments(against, against)
            );
        }
        let (f, s) = initial_fragments(Variant::Ogi, Variant::Ogi);
        assert!(!f.contains('+') && !s.contains('+'));
    }

    #[test]
    fn the_zone_is_published_where_an_ogi_player_sits() {
        let m = sample();
        for (key, pairing) in m["pairings"].as_object().unwrap() {
            assert_eq!(pairing.get("zone").is_some(), key.contains("ogi"), "{key}");
        }
        let zone = &m["pairings"]["ogi+ogi"]["zone"];
        for (seat, side) in [("first", Side::First), ("second", Side::Second)] {
            let ranks: Vec<u64> = zone[seat]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r.as_u64().unwrap())
                .collect();
            assert_eq!(
                ranks.len(),
                usize::from(crate::legality::promotion::ZONE_DEPTH)
            );
            for rank in 1..=8_u64 {
                let square = crate::domain::square::Square::parse(&format!("a{rank}")).unwrap();
                assert_eq!(
                    crate::legality::promotion::in_zone(side, square),
                    ranks.contains(&rank),
                    "{seat} rank {rank}"
                );
            }
        }
    }

    #[test]
    fn the_river_is_published_where_a_foot_soldier_crosses_one() {
        let m = sample();
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let foot_soldier = &m["variants"][variant_name(variant)]["foot_soldier"];
            assert_eq!(
                foot_soldier.get("river").is_some(),
                variant.crosses_river(),
                "{variant:?}"
            );
            let Some(river) = foot_soldier.get("river") else {
                continue;
            };
            for (seat, side) in [("first", Side::First), ("second", Side::Second)] {
                let ranks: Vec<u64> = river[seat]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r.as_u64().unwrap())
                    .collect();
                // Half the board, from the rank next to the river to the last
                // rank.
                let expected: &[u64] = if side == Side::First {
                    &[5, 6, 7, 8]
                } else {
                    &[4, 3, 2, 1]
                };
                assert_eq!(ranks, expected, "{seat}");
                for rank in 1..=8_u64 {
                    let square = crate::domain::square::Square::parse(&format!("a{rank}")).unwrap();
                    assert_eq!(
                        variant.past_river(side, square),
                        ranks.contains(&rank),
                        "{seat} rank {rank}"
                    );
                }
            }
        }
        // No river elsewhere: no square is past one.
        for variant in [Variant::Chess, Variant::Ogi] {
            for square in crate::domain::square::Square::all() {
                assert!(!variant.past_river(Side::First, square));
                assert!(!variant.past_river(Side::Second, square));
            }
        }
    }

    #[test]
    fn the_parameters_say_what_the_engine_does() {
        use crate::domain::piece::Piece;
        use crate::domain::square::Square;
        use crate::domain::variant::VariantAssignment;
        use crate::legality::promotion::{resolve_promotion, PromotionError};
        use crate::movement::kind::Kind;
        use sashite_epin::Identifier as Epin;

        let m = sample();
        let sq = |s: &str| Square::parse(s).unwrap();
        for variant in [Variant::Chess, Variant::Ogi, Variant::Xiongqi] {
            let entry = &m["variants"][variant_name(variant)];
            let pairing = VariantAssignment::mirror(variant);

            // `foot_soldier`: the letter of the variant's foot-soldier, for
            // every variant; a home rank where it double-steps, and only
            // there.
            let letter = entry["foot_soldier"]["letter"].as_str().unwrap();
            let letter_char = letter.chars().next().unwrap();
            assert_eq!(
                Kind::of(variant, letter_char, false),
                Some(Kind::FootSoldier),
                "{variant:?}"
            );
            assert_eq!(
                entry["foot_soldier"].get("home_rank").is_some(),
                variant.double_steps(),
                "{variant:?}"
            );

            // `face`: the royals that have it.
            let face: Vec<char> = entry["face"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l.as_str().unwrap().chars().next().unwrap())
                .collect();
            assert_eq!(face, variant.face(), "{variant:?}");
            for l in &face {
                assert_eq!(entry["pieces"][l.to_string()]["royal"], true);
            }

            // `promotion.kind`: read on the foot-soldier's move onto its last
            // rank, without an actor and with its first target.
            let soldier = Piece::new(Epin::parse(letter).unwrap());
            let bare = resolve_promotion(pairing, soldier, sq("d7"), sq("d8"), None);
            let kind = entry["promotion"]["kind"].as_str().unwrap();
            match kind {
                // Mandatory: the bare move is refused.
                "last_rank" => assert_eq!(bare, Err(PromotionError::ActorRequired)),
                // An option: the bare move stands, and so does a later one
                // along the rank.
                "last_rank_optional" => {
                    assert_eq!(bare, Ok(None));
                    assert_eq!(
                        resolve_promotion(pairing, soldier, sq("d8"), sq("e8"), None),
                        Ok(None)
                    );
                }
                // The zone: forced on the last rank for the Fu, and read
                // three ranks deep (`the_zone_is_published…`).
                "zone" => assert_eq!(bare, Err(PromotionError::ActorRequired)),
                other => panic!("unknown promotion kind {other}"),
            }
            assert_eq!(
                kind,
                match variant {
                    Variant::Chess => "last_rank",
                    Variant::Ogi => "zone",
                    Variant::Xiongqi => "last_rank_optional",
                }
            );
            let targets = entry["promotion"]["targets"][letter].as_array().unwrap();
            for target in targets {
                let target = target.as_str().unwrap();
                let name = match target.strip_prefix('+') {
                    Some(base) => entry["pieces"][base]["promoted"].as_str().unwrap(),
                    None => entry["pieces"][target]["name"].as_str().unwrap(),
                };
                let actor = ActorName::parse(name).unwrap();
                let promoted =
                    resolve_promotion(pairing, soldier, sq("d7"), sq("d8"), Some(&actor))
                        .expect("a listed target is a legal promotion")
                        .expect("a named target promotes");
                assert_eq!(promoted.to_string(), target, "{variant:?}");
            }
            // And no other letter of the vocabulary is one.
            for (other, piece) in entry["pieces"].as_object().unwrap() {
                let listed = targets.iter().any(|t| t.as_str() == Some(other.as_str()));
                let actor = ActorName::parse(piece["name"].as_str().unwrap()).unwrap();
                let result = resolve_promotion(pairing, soldier, sq("d7"), sq("d8"), Some(&actor));
                assert_eq!(result.is_ok(), listed, "{variant:?} {other}");
            }
        }
    }

    #[test]
    fn every_pairing_has_a_dead_position_entry() {
        let m = sample();
        let pairings = m["pairings"].as_object().unwrap();
        assert_eq!(pairings.len(), 6);
        for key in [
            "chess+chess",
            "ogi+ogi",
            "xiongqi+xiongqi",
            "chess+ogi",
            "chess+xiongqi",
            "ogi+xiongqi",
        ] {
            assert!(pairings[key]["dead_positions"].is_array(), "{key}");
        }
    }

    #[test]
    fn the_published_initial_position_is_the_well_known_one() {
        // The positions of the rules pages, byte for byte
        // (`rules-of-ogi.md` § Initial position, `interactions-chess-ogi.md`).
        assert_eq!(
            initial_feen(Variant::Ogi, Variant::Ogi),
            "lnsgk^snl/1r4b1/ffffffff/8/8/FFFFFFFF/1B4R1/LNSGK^SNL / J/j"
        );
        assert_eq!(
            initial_feen(Variant::Chess, Variant::Ogi),
            "lns+gk^snl/1r4b1/ffffffff/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/j"
        );
        assert_eq!(
            initial_feen(Variant::Ogi, Variant::Chess),
            "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/FFFFFFFF/1B4R1/LNS+GK^SNL / J/w"
        );
        // `rules-of-xiongqi.md` § Initial Setup; `interactions-chess-xiongqi.md`
        // § Initial Positions.
        assert_eq!(
            initial_feen(Variant::Xiongqi, Variant::Xiongqi),
            "rhbek^bhr/1c4c1/s1ssss1s/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/c"
        );
        assert_eq!(
            initial_feen(Variant::Chess, Variant::Xiongqi),
            "rhbek^bhr/1c4c1/s1ssss1s/8/8/8/+P+P+P+P+P+P+P+P/-RNBQK^BN-R / W/c"
        );
        assert_eq!(
            initial_feen(Variant::Xiongqi, Variant::Chess),
            "-rnbqk^bn-r/+p+p+p+p+p+p+p+p/8/8/8/S1SSSS1S/1C4C1/RHBEK^BHR / C/w"
        );
    }

    const K: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const C: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

    #[test]
    fn verify_accepts_the_engines_own_document() {
        let bytes = canonical_bytes(&document(K, C));
        let verified = verify(&bytes).expect("the engine's own manifest verifies");
        assert_eq!(verified.digest(), sha256(&bytes));
        assert!(is_digest(verified.digest()));
        assert_eq!(verified.kernel_digest(), K);
        assert_eq!(verified.conformance_digest(), C);
        // Whitespace and key order are not the document: a pretty-printed,
        // reordered copy verifies too — under its own digest.
        let pretty = serde_json::to_vec_pretty(&document(K, C)).unwrap();
        let reprinted = verify(&pretty).expect("same members, same rules");
        assert_ne!(reprinted.digest(), verified.digest());
    }

    #[test]
    fn the_document_names_the_kernel_this_engine_implements() {
        assert_eq!(KERNEL_ID, "sashite.sanki.kernel/2");
        assert_eq!(document(K, C)["kernel"]["id"], json!(KERNEL_ID));
    }

    #[test]
    fn verify_refuses_anything_this_engine_does_not_implement() {
        let base = document(K, C);
        let mutate = |f: &dyn Fn(&mut Value)| {
            let mut m = base.clone();
            f(&mut m);
            verify(&canonical_bytes(&m))
        };
        assert_eq!(verify(b"not json"), Err(RulesError::Json));
        assert_eq!(verify(b"[]"), Err(RulesError::Json));
        assert_eq!(
            mutate(&|m| m["format"] = json!("sashite.sanki.rules/2")),
            Err(RulesError::Format)
        );
        // Another kernel: the one before this one, whose sessions keep the
        // module they named, and one that does not exist yet.
        for other in ["sashite.sanki.kernel/1", "sashite.sanki.kernel/3"] {
            assert_eq!(
                mutate(&|m| m["kernel"]["id"] = json!(other)),
                Err(RulesError::Kernel),
                "{other}"
            );
        }
        assert_eq!(
            mutate(&|m| m["kernel"]["digest"] = json!("ABC")),
            Err(RulesError::Digest)
        );
        assert_eq!(
            mutate(&|m| {
                m["kernel"].as_object_mut().unwrap().remove("conformance");
            }),
            Err(RulesError::Digest)
        );
        // A threshold this engine does not implement.
        assert_eq!(
            mutate(&|m| m["session"]["move_cap"] = json!(700)),
            Err(RulesError::Mismatch("session.move_cap".to_owned()))
        );
        // A GGN table that is not the one this engine generates.
        assert_eq!(
            mutate(&|m| m["variants"]["ogi"]["ggn"] = json!(K)),
            Err(RulesError::Mismatch("variants.ogi.ggn".to_owned()))
        );
        // A vocabulary difference, deep in the tree.
        assert_eq!(
            mutate(&|m| m["variants"]["chess"]["pieces"]["Q"]["name"] = json!("empress")),
            Err(RulesError::Mismatch(
                "variants.chess.pieces.Q.name".to_owned()
            ))
        );
        // A member added or removed.
        assert_eq!(
            mutate(&|m| m["session"]["extra"] = json!(1)),
            Err(RulesError::Mismatch("session.extra".to_owned()))
        );
        assert_eq!(
            mutate(&|m| {
                m["pairings"].as_object_mut().unwrap().remove("ogi+ogi");
            }),
            Err(RulesError::Mismatch("pairings.ogi+ogi".to_owned()))
        );
        // A variant removed.
        assert_eq!(
            mutate(&|m| {
                m["variants"].as_object_mut().unwrap().remove("xiongqi");
            }),
            Err(RulesError::Mismatch("variants.xiongqi".to_owned()))
        );
    }

    #[test]
    fn ggn_digests_are_stable_and_distinct() {
        let digests: Vec<String> = [Variant::Chess, Variant::Ogi, Variant::Xiongqi]
            .into_iter()
            .map(ggn_digest)
            .collect();
        assert!(digests.iter().all(|d| is_digest(d)));
        assert_ne!(digests[0], digests[1]);
        assert_ne!(digests[1], digests[2]);
        assert_eq!(ggn_digest(Variant::Ogi), digests[1], "deterministic");
    }

    #[test]
    fn is_digest_is_strict() {
        assert!(is_digest(K));
        assert!(!is_digest(&K.to_uppercase()));
        assert!(!is_digest(&K[..63]));
        assert!(!is_digest(&format!("{}g", &K[..63])));
        assert!(!is_digest(""));
    }

    #[test]
    fn session_thresholds_are_the_engine_constants() {
        let m = sample();
        assert_eq!(m["session"]["repetition"], THREEFOLD);
        assert_eq!(m["session"]["move_limit"], HALF_MOVE_LIMIT);
        assert_eq!(m["session"]["move_cap"], HALF_MOVE_CAP);
        assert_eq!(m["session"]["candidate_cap"], CANDIDATE_CAP);
    }
}
