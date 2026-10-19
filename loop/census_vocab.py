#!/usr/bin/env python3
"""census_vocab.py - the emitter-anchored vocabulary for census refusal payloads.

Every census record's (kind, residual, predicate) triple names an EMITTER
SITE in the source tree, not a diagnosis of the geometric situation. This
tool is the mechanical bridge: it maps each triple to its emission site, the
site's meaning, and the formal claim scope - licensed and unlicensed.

House rule (loop/STATE.md 2026-10-19): no STATE/ledger/adjudication prose
interprets a census payload without the lookup printed beside it. An unknown
triple is an instrument defect (exit 2), never a free interpretation.

Modes:
  --check              re-resolve every dictionary entry against the tree
  --record FILE [...]  look up the triples of census records ( loud on unknown )
  --self-test          check + a synthetic-record lookup

Stdlib only (house rule for loop/*.py).
"""
import argparse
import json
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
S = os.path.join(REPO, "vendor", "truck", "truck-shapeops", "src", "boolean")

# (kind, residual, predicate-substring) -> emitter site + formal claim scope.
# kind is matched lowercased against the record's normalized kind; dict-shaped
# kinds (serde enum forms) normalize to their variant name. None = wildcard.
VOCAB = [
    {
        "key": ("classification_parity", "R3-split", "cover_complete"),
        "site": "vendor/truck/truck-shapeops/src/boolean/nsplit.rs",
        "symbol": "nary_split::incomplete_cover",
        "anchor": "fn incomplete_cover",
        "meaning": (
            "R2's cover is not a completeness certificate (the exhaustiveness "
            "tier is not Complete, or excluded cells exist). R3 refuses to "
            "partition a cover R2 did not close."
        ),
        "licensed": [
            "control reached the split stage",
            "the cover was not a completeness certificate",
        ],
        "unlicensed": [
            "which cells are excluded or why (needs the witness list)",
            "any parity-arithmetic diagnosis",
            "that R3 itself computed anything",
        ],
    },
    {
        "key": ("classification_parity", "R4-classify", "fragments"),
        "site": "vendor/truck/truck-shapeops/src/boolean/nclassify.rs",
        "symbol": "classify::parity",
        "anchor": "fn parity(",
        "meaning": (
            "The typed parity refusal at classification: two fragments' "
            "crossing parities disagree (A6.3 kind 4). This is the actual "
            "inside/outside parity arithmetic failing."
        ),
        "licensed": [
            "control reached classification",
            "a parity disagreement between the two named fragments",
        ],
        "unlicensed": ["anything about the cover's completeness"],
    },
    {
        "key": ("not_built", "R2-contact", "missing field: the rational control net"),
        "site": "vendor/truck/truck-shapeops/src/boolean/contact.rs",
        "symbol": "contact::spline_net_missing",
        "anchor": "fn spline_net_missing",
        "literals": ["CARRIER_LINK", "rational control net"],
        "meaning": (
            "The authored spline records interpolation samples only; the "
            "spline carrier refuses to re-derive a rational control net (D9). "
            "A recording-layer gap (the fixture predates net recording), not "
            "a geometric verdict."
        ),
        "licensed": [
            "the named leaf/face's authored spline carries no net",
            "the refusal is a recording-layer gap",
        ],
        "unlicensed": ["anything about the geometry's correctness"],
    },
    {
        "key": ("budget", "R0-normalize", None),
        "site": "truck123d/src/csg/normalize.rs",
        "symbol": "csg normalize NotBuilt(R0-normalize)",
        "anchor": 'link: "R0-normalize"',
        "meaning": (
            "The row's construction tree contains a node the tree compiler "
            "has no implementation for. A structural gap at the authoring/"
            "normalization layer, BEFORE any geometry runs. No carrier, "
            "cover or classification statement is licensed."
        ),
        "licensed": [
            "the tree compiler refused a node kind at normalization",
        ],
        "unlicensed": [
            "anything about carriers, covers, cells or geometry",
        ],
    },
    {
        "key": ("budget", None, None),
        "site": "vendor/truck/truck-shapeops/src/boolean/nary.rs",
        "symbol": "R2-contact budget Unresolved",
        "anchor": 'TraceFailure::new("R2-contact", "budget")',
        "meaning": (
            "A pair was located but not certified within budget - a "
            "conditioning frontier, not a geometric verdict."
        ),
        "licensed": ["a pair was located and its certification budget ran out"],
        "unlicensed": ["which pair, or why certification failed"],
    },
    {
        "key": ("not_built", None, None),
        "site": "vendor/truck/truck-shapeops/src/boolean/nary.rs",
        "symbol": "not_built(link)",
        "anchor": "pub(crate) fn not_built(",
        "meaning": (
            "A named pipeline link is NotBuilt: machinery absent on this "
            "path. A structural gap, never a geometric verdict."
        ),
        "licensed": ["the named link has no implementation on this path"],
        "unlicensed": ["any geometric diagnosis"],
    },
]


def normalize_kind(kind):
    if isinstance(kind, str):
        return kind.strip().lower()
    if isinstance(kind, dict):
        # serde enum form: {"not_built": {"link": "R2-contact"}}
        return next(iter(kind)).strip().lower()
    return str(kind).strip().lower()


def extract_triple(record):
    """Pull (kind, residual, predicate, backing) from a census record."""
    rp = record.get("refusal_property") or {}
    k = rp.get("kernel") or {}
    ev = k.get("evidence") or {}
    return (
        normalize_kind(k.get("kind")),
        ev.get("residual") or k.get("residual"),
        ev.get("predicate") or k.get("predicate"),
        k.get("backing"),
    )


def match(kind, residual, predicate):
    """Two-pass matching: exact-residual entries win; wildcard-residual
    entries match only if nothing exact did, and are flagged (a wildcard
    match licenses less - it says nothing about the stage)."""
    wildcard = None
    for entry in VOCAB:
        e_kind, e_res, e_pred = entry["key"]
        if e_kind != kind:
            continue
        if e_res is not None and e_res != residual:
            continue
        if e_pred is not None and (not predicate or e_pred not in predicate):
            continue
        if e_res is not None:
            return entry, False
        wildcard = wildcard or entry
    return (wildcard, True) if wildcard else (None, False)


def check():
    ok = True
    for entry in VOCAB:
        path = os.path.join(REPO, entry["site"])
        problems = []
        if not os.path.isfile(path):
            problems.append(f"site missing: {entry['site']}")
        else:
            text = open(path, encoding="utf-8", errors="replace").read()
            if entry["anchor"] not in text:
                problems.append(f"anchor not found: {entry['anchor']!r}")
            for literal in entry.get("literals", []):
                if literal not in text:
                    problems.append(f"literal missing: {literal!r}")
        if problems:
            ok = False
            print(f"FAIL {entry['symbol']}: " + "; ".join(problems))
        else:
            print(f"ok   {entry['symbol']} <- {entry['site']}")
    return ok


def lookup(path):
    record = json.load(open(path, encoding="utf-8-sig"))
    kind, residual, predicate, backing = extract_triple(record)
    entry, wildcard = match(kind, residual, predicate)
    print(f"record: {os.path.basename(path)}")
    print(f"  kind={kind!r} residual={residual!r} backing={backing!r}")
    if predicate:
        print(f"  predicate={predicate[:140]!r}")
    if entry is None:
        print("  UNMAPPED TRIPLE - instrument defect; interpret nothing, file it")
        return False
    if wildcard:
        print("  WILDCARD MATCH (no exact-residual entry) - stage-local claims NOT licensed")
    print(f"  emitter: {entry['site']}::{entry['symbol']}")
    print(f"  meaning: {entry['meaning']}")
    print(f"  licensed claims:   {'; '.join(entry['licensed'])}")
    print(f"  unlicensed claims: {'; '.join(entry['unlicensed'])}")
    return True


def self_test():
    if not check():
        return False
    # A synthetic record shaped exactly like the V4 mono row must resolve.
    synthetic = {
        "refusal_property": {
            "kernel": {
                "kind": "classification_parity",
                "backing": "inconclusive",
                "evidence": {
                    "causes": ["ClassificationParity (Inconclusive)"],
                    "predicate": "cover_complete",
                    "residual": "R3-split",
                },
            }
        }
    }
    tmp = os.path.join(os.environ.get("TEMP", "/tmp"), "census_vocab_selftest.json")
    json.dump(synthetic, open(tmp, "w", encoding="utf-8"))
    ok = lookup(tmp)
    os.remove(tmp)
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--check", action="store_true")
    ap.add_argument("--record", action="append", default=[])
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        sys.exit(0 if self_test() else 1)
    if args.check:
        sys.exit(0 if check() else 1)
    if args.record:
        ok = all(lookup(p) for p in args.record)
        sys.exit(0 if ok else 2)
    ap.print_help()
    sys.exit(1)


if __name__ == "__main__":
    main()
