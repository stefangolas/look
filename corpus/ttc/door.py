"""Text-to-cad corpus door (PB-008-TTC-HARNESS).

A plain, process-per-script door: the harness never reimplements cadgen's
daemon/store (spec boundary), it spawns one fresh python process per corpus
row and this module runs that row's geometry entry end to end.

Regime: the OCC baseline engine. The vendored corpus scripts are genuine
build123d scripts that import ``cadgen.build123d``; that module is a lazy,
transparent re-export of the genuine ``build123d`` package, so this door
answers the ``cadgen`` import with the installed build123d module (PEP 562
style) and never wraps or "improves" a build123d name. ``compound_from_instances``
(a cadgen composition helper the Falcon-Heavy tree uses to place repeated
engine instances) is answered with the equivalent plain build123d composition;
no cadgen daemon/store surface is reimplemented.

Outputs for one row:

* an STL file at the requested path (STL, never STEP -- the TR-NRB-001
  boundary for swept/constructive parts holds on the corpus side too);
* a JSON record on stdout: door version, entry, type, build wall time
  (local evidence only, never published -- BENCHMARKS doctrine), the geometry
  facts (solid count, volume, bounding box) and the STL triangle count.

The tessellation linear-deflection tolerance is scaled to the part's bounding
box diagonal so the same door serves a 0.5 m engine nozzle and a 70 m launch
vehicle (an absolute deflection that suits one makes the other absurd).

Usage:

    python door.py [--engine occ|truck] <tree_src_dir> <module> <entry> <args_json> <stl_path>

``--engine`` selects the regime: ``occ`` (default, the OCC baseline) or
``truck`` (the kernel-engine regime landed by TTC-EXECUTOR-BINDING, which
answers the corpus imports with the truck drop-in module and computes the
geometry facts through the deterministic kernel executor).

The truck drop-in's authoring surface (AUTHOR-FRAME-CARRIERS) records every
census call as a data row: ``Vector`` answers the corpus direction math as
pure client-side data (never a kernel row); ``Plane(origin, x_dir, z_dir)``
and the ``Plane.XY/XZ/YZ`` markers record an orthonormal frame (x/z
orthonormalized in fixed order, ``y = z cross x``); ``Pos`` records a
translation frame; ``Rotation``/``Rot`` record an Euler frame; ``Location``
generalizes beyond translation/pure-z to the same frame data; and placing
algebra (``frame * shape``) records the placement. A frame's ``.offset``
composes a translation along the frame normal. Profile rows (``Spline`` /
``Circle`` / ``Polyline``) feed ``loft``/``extrude``/``revolve`` only where
the executor answers the facts exactly; a genuinely open carrier (a
spline-section loft, a partial arc, a boolean op) refuses TYPED naming the
carrier -- never approximated, never an untyped door failure.

No cargo, no kernel, no GIL policy applies here: this file is a fixture-side
test harness, not production code. Determinism: identical ordered input yields
identical geometry facts; wall time is recorded but never asserted.
"""

from __future__ import annotations

import faulthandler
import hashlib
import importlib
import json
import math
import os
import shutil
import struct
import sys
import time
import types
from collections.abc import Mapping
from pathlib import Path

DOOR_VERSION = "1"
TRUCK_DOOR_VERSION = "3"
_REAL_BUILD123D = None


def _import_real_build123d():
    """Import the genuine installed ``build123d`` package even when the caller
    aliased ``sys.modules['build123d']`` to the truck drop-in module."""
    global _REAL_BUILD123D
    if _REAL_BUILD123D is not None:
        return _REAL_BUILD123D
    cur = sys.modules.get("build123d")
    if cur is not None and not getattr(cur, "_IS_TRUCK_DOOR", False):
        _REAL_BUILD123D = cur
        return cur
    saved = sys.modules.pop("build123d", None)
    try:
        real = importlib.import_module("build123d")
        _REAL_BUILD123D = real
        return real
    finally:
        if saved is not None:
            sys.modules["build123d"] = saved

# The engine regime (TTC-EXECUTOR-BINDING). ``occ`` is the OCC baseline
# (unchanged, the differential oracle and reference recorder); ``truck`` is
# the kernel-engine regime the executor binding lands: the alias installs the
# truck bridge module instead of build123d and the geometry facts come from
# the deterministic kernel executor behind ``truck123d.bd_*``.
ENGINE = "occ"


def install_truck_alias():
    """Answer the corpus imports ``cadgen.build123d`` with the truck drop-in:
    a build123d-named, data-recording surface over the native geometry bridge.

    The corpus scripts run UNMODIFIED on the kernel engine regime: every
    census name this surface answers has the build123d signature (never
    improved) and records one data row; all geometry (volume, bounding box,
    triangles) is computed by the native executor (``truck123d.bd_facts`` /
    ``truck123d.bd_stl``) when the door measures or exports. Nothing
    geometric computes in Python. A name whose carrier form the executor does
    not cover raises the mapped ``truck123d.Refused`` exception -- loud, never
    a silent fallback to OCC.
    """
    global _T123D
    import truck123d

    _T123D = truck123d
    # LP-ARM-BLOSSOM-1 Part A: the flux-arm census knob. `LOOK_FLUX_ARM=1`
    # arms the A4W contact-arc producer through the pyo3 re-export BEFORE the
    # measurement entry runs; unset (or any other value) leaves the landed
    # disarmed default byte-identical. The census driver runs the row twice
    # (armed + unarmed) and records `flux_arm_census()` for both.
    if os.environ.get("LOOK_FLUX_ARM", "") not in ("", "0"):
        truck123d.set_flux_arm_enabled(True)
    cadgen = types.ModuleType("cadgen")
    bd = _build_truck_module()
    cadgen.build123d = bd
    cadgen.__path__ = []

    def _compound_from_instances(name, instances):
        objs = []
        for prototype, location, instance_name in instances:
            if isinstance(
                prototype,
                (
                    Compound,
                    _Part,
                    _BooleanResult,
                    _BlendRewriteResult,
                    _ShellRewriteResult,
                    _DirectEditResult,
                ),
            ):
                placed = prototype.moved(location)
            else:
                _refuse("instance prototype is not a part or compound carrier")
            placed.label = instance_name
            objs.append(placed)
        return bd.Compound(obj=objs, children=objs, label=name)

    cadgen.compound_from_instances = _compound_from_instances
    sys.modules["cadgen"] = cadgen
    return bd


# The native geometry bridge (set by install_truck_alias).
_T123D = None

# RZ-12/RZ-45: the CSG-realization door flag. The realize pipeline is the
# DEFAULT: unset/empty (or any value other than `0`) routes the door's
# facts/mesh queries to the realize entry (`truck123d.bd_realize`).
# `LOOK_REALIZE=0` is the escape hatch that keeps the landed legacy path
# byte-identical.
_REALIZE = os.environ.get("LOOK_REALIZE", "1") != "0"


# ---------------------------------------------------------------------------
# FHC-G7: self-describing refusal records.
#
# The stable machine slugs of the refusal vocabulary. The authoritative table
# is `truck123d/src/marshal.rs::refusal_code_for_case`; this mirror maps the
# door's payload cases to the same slugs so the `ttc_door_run.v2` record is
# self-describing even on the door-side `_refuse` path. One slug per case/verb
# class: agents branch on codes and bug reports dedupe on them.
# ---------------------------------------------------------------------------
REFUSAL_CODES = {
    "empty": "E_EMPTY",
    "unsupported_envelope": "E_UNSUPPORTED_ENVELOPE",
    "construct_refused": "E_CONSTRUCT_REFUSED",
    "unmapped_refusal": "E_UNMAPPED_REFUSAL",
    "numerically_unresolved": "E_NUMERICALLY_UNRESOLVED",
    "composition_margin_exhausted": "E_COMPOSITION_MARGIN_EXHAUSTED",
    "input_outside_backward_budget": "E_INPUT_OUTSIDE_BACKWARD_BUDGET",
    "contradictory": "E_CONTRADICTORY",
    "collapsed": "E_COLLAPSED",
    "forward_tolerance_exceeded": "E_FORWARD_TOLERANCE_EXCEEDED",
    "nesting_invalid": "E_NESTING_INVALID",
}

# The register's category boundaries (docs/F1_HYPERCAR_GAP_REGISTER.md): the
# processing phase a payload case belongs to. `phase` is one of
# `authoring | extraction | admission | solver | facts | emit`.
REFUSAL_PHASES = {
    "empty": "admission",
    "unsupported_envelope": "admission",
    "construct_refused": "extraction",
    "unmapped_refusal": "admission",
    "numerically_unresolved": "solver",
    "composition_margin_exhausted": "solver",
    "input_outside_backward_budget": "solver",
    "contradictory": "facts",
    "collapsed": "solver",
    "forward_tolerance_exceeded": "solver",
}

# FHC-B-PLANAR-REGION-BOOLEAN: the verb -> kernel boolean-mode map of a planar
# profile boolean. A non-nested (or fuse/intersect) region is recorded as the
# prism BooleanOp with the mapped mode.
_REGION_BOOLEAN_MODES = {
    "cut": "subtract",
    "subtract": "subtract",
    "fuse": "union",
    "union": "union",
    "intersect": "intersect",
}

# The door-side known-gap lookup table (FHC-G7). Keyed by
# `(refusal_code, verb, carrier-prefix)` -> `{register, section, hint}`. This
# is documentation as data, maintained BY HAND; unknown combinations simply
# omit the block and hints are never auto-generated.
_GAP_REGISTER = "docs/F1_HYPERCAR_GAP_REGISTER.md"
KNOWN_GAPS = (
    ("E_UNSUPPORTED_ENVELOPE", None, "spline_loft", "1",
     "canonical cylinder unions need rational-patch flux - tracked"),
    ("E_UNSUPPORTED_ENVELOPE", None, "rotational", "1",
     "rotational (rational) patches need rational-patch flux - tracked"),
    ("E_UNSUPPORTED_ENVELOPE", "probe", "occ_probe", "2",
     "OCC probe query surface - mechanical"),
    ("E_UNSUPPORTED_ENVELOPE", None, "face_data_row", "3",
     "drop-in Face data-row attribute surface - mechanical"),
    ("E_NEEDS_CLOSED_PROFILE", None, None, "4",
     "revolve needs a closed profile - named carrier (hypercar/brakes)"),
    ("E_SINGULAR_PARAMETRIZATION", None, None, "4b",
     "degenerate planar fan cap - mechanical+ (suspension rows)"),
    ("E_EMPTY", None, None, "4",
     "empty operation domain - diagnosis pending"),
    ("E_RATIONAL_FLUX_INCONCLUSIVE", None, None, "1",
     "rational-patch flux proof obligation - FHC-G1"),
    ("E_NOT_A_KERNEL_ROW", None, None, "3",
     "drop-in data-row surface - mechanical"),
    ("E_NESTING_INVALID", None, "face_boolean", "4b",
     "planar multi-contour section nesting (crossing/outside rings) - FHC-B"),
)


def _known_gap(code, verb, carrier):
    """The hand-maintained known-gap block for `(code, verb, carrier-prefix)`,
    or `None` when the combination is not registered."""
    for rule_code, rule_verb, prefix, section, hint in KNOWN_GAPS:
        if code != rule_code:
            continue
        if rule_verb is not None and verb != rule_verb:
            continue
        if prefix is not None and (carrier is None or not carrier.startswith(prefix)):
            continue
        return {"register": _GAP_REGISTER, "section": section, "hint": hint}
    return None


def _client_meta(exc, key, flat=None):
    """One client-namespace metadata field (E-R5, G13).

    Reads `exc.client[key]` when the client namespace is populated (the door's
    own writes), falling back to the legacy flat attribute `flat` (or `key`)
    for records built before the namespace landed."""
    client = getattr(exc, "client", None)
    if isinstance(client, dict):
        value = client.get(key)
        if value is not None:
            return value
    return getattr(exc, flat or key, None)


def _augment_refusal(exc, verb=None, carrier=None, phase=None, via=None):
    """Threads the door-side refusal metadata onto the E-R5 *client* namespace
    of a typed exception (G13).

    Python writes ONLY `client.*`; the `kernel` namespace belongs to the
    kernel and is never assigned here. The `typed`/`refusal_code` markers are
    neither kernel nor client and stay top-level. Fields the site cannot
    supply stay absent; partial enrichment is acceptable."""
    try:
        client = getattr(exc, "client", None)
        if not isinstance(client, dict):
            client = {}
            exc.client = client
        if getattr(exc, "typed", None) is None:
            exc.typed = True
        if via is not None:
            client["call_site"] = via
        if verb is not None:
            client["verb"] = verb
        if carrier is not None:
            client["carrier"] = carrier
        if phase is not None:
            client["phase"] = phase
        if client.get("label") is None:
            label = getattr(exc, "label", None)
            if label is not None:
                client["label"] = label
        if getattr(exc, "refusal_code", None) is None:
            payload = getattr(exc, "payload", None)
            if isinstance(payload, dict):
                code = REFUSAL_CODES.get(payload.get("case"))
                if code is not None:
                    exc.refusal_code = code
    except Exception:
        pass
    _record_op_trace(exc, verb=verb, carrier=carrier, phase=phase)
    return exc


def _kernel_node(node):
    """The kernel's view of a recorded node tree.

    RZ-45: the executor now declares the additive spline control net (``net``)
    on its spline edge vocabulary, so the recording crosses the boundary
    verbatim. This is representation, never a geometry change: the samples and
    every recorded fact are unchanged. The helper remains the ONE boundary
    point so any future boundary-only shaping stays visible here.
    """
    return node


_REFUSED_CLASS_NAMES = frozenset((
    "Refused",
    "RefusalNotBuilt",
    "RefusalInconclusive",
    "RefusalDisproven",
    "RefusalUnsupported",
    "RefusalEmpty",
))


def _is_refused_exc(exc):
    """True when ``exc`` is ``truck123d.Refused`` or any typed subclass."""
    if _T123D is not None:
        refused_cls = getattr(_T123D, "Refused", None)
        if isinstance(refused_cls, type) and isinstance(exc, refused_cls):
            return True
    return type(exc).__name__ in _REFUSED_CLASS_NAMES


def _is_unresolved_exc(exc):
    """True when ``exc`` is ``truck123d.Unresolved`` or any subclass."""
    if _T123D is not None:
        unresolved_cls = getattr(_T123D, "Unresolved", None)
        if isinstance(unresolved_cls, type) and isinstance(exc, unresolved_cls):
            return True
    return type(exc).__name__ == "Unresolved"


def _is_kernel_refusal_exc(exc):
    return _is_refused_exc(exc) or _is_unresolved_exc(exc)


def _kernel_realize(node, verb=None, carrier=None, phase=None, via=None):
    """Calls the realize entry (`truck123d.bd_realize`) and threads the refusal
    metadata onto a typed refusal before re-raising. Reached only under
    `LOOK_REALIZE=1`; the unset door never routes here (byte-identical)."""
    try:
        return _T123D.bd_realize(json.dumps(_kernel_node(node)))
    except BaseException as exc:
        if _is_kernel_refusal_exc(exc):
            _augment_refusal(exc, verb=verb, carrier=carrier, phase=phase, via=via)
        raise


def _kernel_realize_facts(node, verb=None, carrier=None, phase=None, via=None):
    """Calls ``truck123d.bd_realize_facts`` with typed refusal augmentation and
    swallowed-refusal tracking."""
    try:
        return json.loads(_T123D.bd_realize_facts(json.dumps(_kernel_node(node))))
    except BaseException as exc:
        if _is_kernel_refusal_exc(exc):
            _augment_refusal(exc, verb=verb, carrier=carrier, phase=phase, via=via)
        _record_swallowed_refusal(exc)
        raise


def _kernel_facts(node, verb=None, carrier=None, phase=None, via=None):
    """Calls the native facts entry and threads the refusal metadata onto a
    typed refusal before re-raising. A successful call is unchanged.

    RZ-12: under `LOOK_REALIZE=1` the query runs through the realize entry
    (`bd_realize`); unset keeps the landed `bd_facts` path byte-identical.

    RZ-57: `bd_realize` answers with the realization report (witness and the
    V6 observation), not with the facts row. A facts query therefore runs
    realize FIRST -- so a kernel refusal is raised and propagated verbatim,
    never converted into a probe refusal -- and only then asks `bd_facts` for
    the facts row. The order is the contract: a probe whose facts answer is
    missing may refuse only when no kernel refusal is in flight."""
    if _REALIZE:
        if hasattr(_T123D, "bd_realize_facts"):
            raw = _kernel_realize_facts(node, verb=verb, carrier=carrier, phase=phase, via=via)
            vol = float(raw["volume"])
            return json.dumps({
                "volume": vol,
                "volume_bracket": [vol, vol],
                "area": float(raw["area"]),
                "bbox": raw["bbox"],
                "solid_count": int(raw.get("member_count", 1)),
                "faces": int(raw.get("faces", 0)),
                "edges": int(raw.get("edges", 0)),
                "valid": bool(raw.get("valid", True)),
            })
        _kernel_realize(node, verb=verb, carrier=carrier, phase=phase, via=via)
        try:
            return _T123D.bd_facts(json.dumps(_kernel_node(node)))
        except BaseException as exc:
            if _is_kernel_refusal_exc(exc):
                _augment_refusal(exc, verb=verb, carrier=carrier, phase=phase, via=via)
            raise
    try:
        return _T123D.bd_facts(json.dumps(_kernel_node(node)))
    except BaseException as exc:
        if _is_kernel_refusal_exc(exc):
            _augment_refusal(exc, verb=verb, carrier=carrier, phase=phase, via=via)
        raise


# ---------------------------------------------------------------------------
# FHC-G5: the swallowed-refusal record.
#
# The corpus builders probe a kernel row through OCC idioms and swallow the
# drop-in refusal in a bare `except Exception` before wrapping it in an
# untyped error (`floor._loft_stack`: `is_valid_shape` -> `False` -> `raise
# RuntimeError("floor loft failed: None")`). The corpus trees are untouchable,
# so the door makes the swallowed case VISIBLE instead: every door-side probe
# that catches a typed refusal records it here. The door is a plain
# process-per-script harness (one row per process), so the slot is per-build.
# `_error_record` surfaces the recorded typed refusal in place of the untyped
# wrapper, preserving the wrapper verbatim under `swallowed_wrapper`.
# ---------------------------------------------------------------------------

_SWALLOWED_REFUSAL = None


# BC-SHIM-2 Part C: the never-refuse trace mode (OBSERVATION ONLY).
# `LOOK_NEVER_REFUSE=1` makes the alias layer record every refusal as a trace
# event on the run record. The existing refusal path is wrapped, not replaced:
# a raising site still raises, a swallowed site still swallows, and the run
# continues exactly where it already did. The flag defaults off, so the unset
# record is byte-identical.
_NEVER_REFUSE = os.environ.get("LOOK_NEVER_REFUSE", "") not in ("", "0")
_OP_TRACE: list = []

# BC-SHIM-2A: the authoring-layer DRY-TRACE. `LOOK_DRY_TRACE=1` records every
# op where it is CALLED (the alias layer), before any kernel dispatch, and
# short-circuits the boolean verbs to a typed skip marker. The op inventory is
# an AUTHORING-LAYER fact: a row whose first boolean hangs in the kernel volume
# funnel never refuses and so never appears at the refusal boundary -- the
# blindness BC-010 found (empty `op_trace` at the first boolean). The dry trace
# cannot be blind: the ops are recorded at the call site, no funnel runs, and
# the constructive verbs still build their data rows so later call structure is
# preserved. Off by default: the unset record and behavior are byte-identical.
_DRY_TRACE = os.environ.get("LOOK_DRY_TRACE", "") not in ("", "0")
_TRACE_BUILD_BUDGET_S = 5.0


def _dry_trace_active():
    """True when the authoring-layer dry trace is armed (`LOOK_DRY_TRACE=1`)."""
    return os.environ.get("LOOK_DRY_TRACE", "") not in ("", "0")


def _never_refuse_active():
    """True when either trace mode is armed (the op trace is attached then)."""
    return _NEVER_REFUSE or _dry_trace_active()


def _declared_type(value):
    """The DECLARED type name of one traced argument -- never geometry."""
    if value is None:
        return "None"
    if isinstance(value, _SkipMarker):
        return "skip_marker"
    if isinstance(value, _Part):
        solid = getattr(value, "_solid", None)
        if isinstance(solid, dict) and solid.get("kind"):
            return "_Part(%s)" % solid["kind"]
        return "_Part"
    if isinstance(value, _Shape):
        return type(value).__name__
    if isinstance(value, (list, tuple)):
        return "[%s]" % ",".join(_declared_type(item) for item in value)
    return type(value).__name__


def _trace_context():
    """The (call_depth, call_site_module) of the authoring-layer call.

    `call_depth` counts the door frames between `_trace_op` and the first
    non-door frame; `call_site_module` is that frame's module (the corpus
    module that invoked the op). Pure data, never geometry."""
    try:
        frame = sys._getframe(2)
    except ValueError:
        return 0, None
    depth = 0
    while frame is not None and frame.f_globals.get("__name__") == __name__:
        depth += 1
        frame = frame.f_back
    module = frame.f_globals.get("__name__") if frame is not None else None
    return depth, module


def _trace_op(verb, args=()):
    """Append one authoring-layer op event at the call site.

    Records `{verb, arg_types, call_depth, call_site_module}` where `arg_types`
    are DECLARED types (e.g. ``["_Part(loft)", "skip_marker"]``), never
    geometry. A no-op unless the dry trace is armed (``LOOK_NEVER_REFUSE``
    alone keeps its old refusal-only meaning), so the unset alias is
    byte-identical. This is the ONE choke point every solid-producing and probe
    entry point routes through (the judgement recorded in BC-SHIM-2A)."""
    if not _dry_trace_active():
        return
    depth, module = _trace_context()
    _OP_TRACE.append({
        "verb": verb,
        "arg_types": [_declared_type(arg) for arg in args],
        "call_depth": depth,
        "call_site_module": module,
    })


def _authoring_build(verb):
    """Wrap one constructive verb: record the op, then build in dry trace.

    In dry trace the build still runs (its data row feeds later call
    structure) under a soft 5 s budget; exceeding it records a note and the
    trace completes anyway. With the trace unset the wrapper is the identity."""
    def decorate(fn):
        def wrapper(*args, **kwargs):
            _trace_op(verb, args)
            if not _dry_trace_active():
                return fn(*args, **kwargs)
            started = time.perf_counter()
            result = fn(*args, **kwargs)
            elapsed = time.perf_counter() - started
            if elapsed > _TRACE_BUILD_BUDGET_S:
                _OP_TRACE.append({
                    "verb": verb,
                    "note": "constructive build exceeded the 5s dry-trace budget; recorded and continued",
                    "slow_s": round(elapsed, 3),
                })
            return result

        wrapper.__name__ = getattr(fn, "__name__", verb)
        wrapper.__doc__ = fn.__doc__
        return wrapper

    return decorate


def _refusal_trace_event(exc, verb=None, carrier=None, phase=None, code=None):
    """One typed skip marker: verb, carrier, phase, refusal code, client site."""
    payload = getattr(exc, "payload", None)
    if code is None:
        code = getattr(exc, "refusal_code", None)
    if code is None and isinstance(payload, dict):
        code = REFUSAL_CODES.get(payload.get("case"))
    if verb is None:
        verb = _client_meta(exc, "verb")
    if carrier is None:
        carrier = _client_meta(exc, "carrier")
    if phase is None:
        phase = _client_meta(exc, "phase")
        if phase is None and isinstance(payload, dict):
            phase = REFUSAL_PHASES.get(payload.get("case"))
    return {
        "kind": type(exc).__name__,
        "verb": verb,
        "carrier": carrier,
        "phase": phase,
        "refusal_code": code,
        "client_site": _client_meta(exc, "call_site", "client_site_via"),
    }


def _record_op_trace(exc, verb=None, carrier=None, phase=None, code=None):
    """Append one refusal trace event (no-op unless a trace mode is armed)."""
    if not _never_refuse_active():
        return
    _OP_TRACE.append(_refusal_trace_event(exc, verb, carrier, phase, code))


def _record_swallowed_refusal(exc):
    """Remember the first typed refusal a door-side probe swallowed (FHC-G5)."""
    global _SWALLOWED_REFUSAL
    if _SWALLOWED_REFUSAL is None and _is_kernel_refusal_exc(exc):
        _SWALLOWED_REFUSAL = exc
    return exc


def _swallowed_refusal_payload():
    """The first swallowed typed refusal as a skip-marker payload (BC-105).

    The never-refuse dry trace answers a boolean with a `_SkipMarker` instead
    of running the kernel construct it would otherwise dispatch; the construct
    refusal a door-side probe already swallowed -- the ACTUAL finding -- was
    recorded in the FHC-G5 slot. This reads that slot once and answers
    ``{verb, refusal_code, refusal_message, client_site}`` so the marker (and
    its op_trace entry) names the refusal instead of discarding it. Answers
    ``None`` when nothing has been swallowed."""
    exc = _SWALLOWED_REFUSAL
    if exc is None:
        return None
    payload = getattr(exc, "payload", None)
    code = getattr(exc, "refusal_code", None)
    if code is None and isinstance(payload, dict):
        code = REFUSAL_CODES.get(payload.get("case"))
    return {
        "verb": _client_meta(exc, "verb"),
        "refusal_code": code,
        "refusal_message": str(exc),
        "client_site": _client_meta(exc, "call_site", "client_site_via"),
    }


def _record_marker_refusal(marker):
    """Record a skip marker's swallowed refusal on its op_trace entry (BC-105).

    The op entry for the marker-producing op was appended just before the
    marker was built (the one choke point ``_trace_op``); annotate it in place.
    A marker built without an immediately preceding op of the same verb (the
    `mirror` arm) appends its own minimal event so the payload is never lost."""
    if not _dry_trace_active() or marker.refusal is None:
        return
    last = _OP_TRACE[-1] if _OP_TRACE else None
    if last is not None and last.get("verb") == marker.verb and "refusal" not in last:
        last["refusal"] = marker.refusal
        return
    _OP_TRACE.append({
        "verb": marker.verb,
        "arg_types": [],
        "refusal": marker.refusal,
    })


def _carrier_name(shape):
    """The recorded carrier-class name of one door row (data only)."""
    solid = getattr(shape, "_solid", None)
    if isinstance(solid, dict):
        kind = solid.get("kind")
        if kind == "loft":
            return "spline_loft"
        if isinstance(kind, str):
            return kind
    node = getattr(shape, "_node_data", None)
    if isinstance(node, dict) and "boolean" in node:
        return "boolean_result"
    return type(shape).__name__


def _refuse(message, code=None, verb=None, carrier=None, phase=None):
    """Raise the mapped truck exception for a name the executor cannot answer
    (typed, never a bare Exception or a silent fallback).

    FHC-G7: the refusal carries the stable `refusal_code` plus the
    verb/carrier/phase metadata in scope at the site. `payload` is unchanged
    (the frozen v1 literal the loop greps)."""
    exc = _T123D.Refused(message)
    exc.payload = {"case": "unsupported_envelope", "envelope": "non_canonical_carrier"}
    exc.refusal_code = code or REFUSAL_CODES["unsupported_envelope"]
    exc.typed = True
    # E-R5/G13: the door writes only the client namespace; the kernel payload
    # literal above is the kernel's own and is never touched.
    _augment_refusal(exc, verb=verb, carrier=carrier, phase=phase,
                     via=sys._getframe(1).f_code.co_name)
    raise exc


class ClientGuardError(ValueError):
    """A row script's own client guard's typed refusal (C6-FIX-TYPED-DOOR).

    The corpus row guards (``mono_tub._fuse_proud`` et al) fail the build on a
    geometric condition the guard states. Raised as a bare ``ValueError`` that
    refusal crosses the door boundary untyped (``kind=ValueError``,
    ``typed=false``) and the structured evidence -- which fuse, which bodies,
    the face arithmetic -- is flattened into the message string, costing an
    instrument packet every time a guard fires.

    This exception carries the guard's name (``guard``), its ``verb``,
    ``phase="client_guard"`` and the structured ``payload`` dict, so
    ``_error_record`` maps it to ``{"kind": "ClientGuard", "typed": true,
    "guard": ..., "payload": {...}}`` with the fields preserved. It subclasses
    ``ValueError`` so any pre-existing ``except ValueError`` around a guard
    keeps catching it: typing is metadata, never a behavior change.

    The harness defines the class and injects it into the row-tree modules at
    import (``_install_client_guard``), so the vendored row scripts reference
    it by name without importing the harness.
    """

    def __init__(self, message, guard=None, verb=None, payload=None,
                 phase="client_guard"):
        super().__init__(message)
        self.guard = guard
        self.verb = verb
        self.phase = phase
        self.payload = payload if payload is not None else {}


# The loft refusal message (kept as one anchored literal; both the empty-list
# and the non-Face-section refusal paths raise it).
_LOFT_REFUSAL = "loft is not a kernel-engine row"


def _num(value):
    """Coerce a numeric literal to float (deterministic descriptor numbers)."""
    if isinstance(value, bool):
        return float(value)
    if isinstance(value, int):
        return float(value)
    return value


class Color(tuple):
    """build123d ``Color(r, g, b, a=1.0)`` -- a client colour data row.

    The RGB(A) channels are pure client metadata (the GLB emit path's per-part
    ``baseColorFactor``); the tuple serializes through the door's
    ``_color_record`` JSON array and is never read by any geometry path.
    """

    __slots__ = ()

    def __new__(cls, r, g=None, b=None, a=1.0):
        if g is None and b is None:
            # build123d also takes one RGB(A) tuple, or a name / hex string
            # (carried verbatim as client metadata).
            if isinstance(r, str):
                return r
            values = tuple(r)
            if len(values) not in (3, 4):
                raise ValueError("a colour needs three or four channels")
            return tuple.__new__(cls, tuple(_num(v) for v in values) + ((1.0,) if len(values) == 3 else ()))
        return tuple.__new__(cls, (_num(r), _num(g), _num(b), _num(a)))


def _color_record(color):
    """The recorded textual form of a client color (pure metadata).

    A string color is carried verbatim; an RGB(A) tuple/list is recorded as its
    JSON array text so the native row always carries a stable string. The value
    is never read by any semantic path (classification, facts arithmetic,
    meshing); it is metadata only.
    """
    if isinstance(color, str):
        return color
    try:
        return json.dumps(color)
    except (TypeError, ValueError):
        return str(color)


# ---------------------------------------------------------------------------
# Vector: the corpus direction-math data row (pure client-side data, never a
# kernel row). `normalized`, `dot`, `cross`, `length` and the scalar /
# difference arithmetic the corpus helpers use all answer here exactly.
# ---------------------------------------------------------------------------


class Vector:
    """build123d ``Vector``: a 3-vector of pure client-side data.

    The corpus uses this for direction math (``.normalized()``, ``.dot``,
    ``.cross``, ``.length``), scalar and difference arithmetic and component
    access (``.X/.Y/.Z``). Every answer is exact float arithmetic on the
    recorded coordinates -- this is data, never a kernel geometry row.
    """

    __slots__ = ("x", "y", "z")

    def __init__(self, *args):
        if len(args) == 1 and isinstance(args[0], Vector):
            other = args[0]
            self.x, self.y, self.z = other.x, other.y, other.z
            return
        if len(args) == 1 and isinstance(args[0], (tuple, list)):
            args = tuple(args[0])
        if len(args) == 1:
            self.x = _num(args[0])
            self.y = 0.0
            self.z = 0.0
            return
        if len(args) not in (2, 3):
            raise TypeError("Vector requires one to three coordinates")
        self.x = _num(args[0])
        self.y = _num(args[1])
        self.z = _num(args[2]) if len(args) == 3 else 0.0

    def center(self, *args, **kwargs):
        """A solid's ``vertices()`` answers its points as Vectors; build123d's
        ``Vertex.center()`` of such a point is the point itself."""
        return Vector(self)

    @property
    def X(self):
        return self.x

    @property
    def Y(self):
        return self.y

    @property
    def Z(self):
        return self.z

    def to_tuple(self):
        return (self.x, self.y, self.z)

    def __iter__(self):
        return iter((self.x, self.y, self.z))

    def __len__(self):
        return 3

    def __getitem__(self, index):
        return (self.x, self.y, self.z)[index]

    def __repr__(self):
        return f"Vector({self.x}, {self.y}, {self.z})"

    def __eq__(self, other):
        try:
            o = other if isinstance(other, Vector) else Vector(other)
        except Exception:
            return NotImplemented
        return (self.x, self.y, self.z) == (o.x, o.y, o.z)

    def __add__(self, other):
        o = _as_vector(other)
        return Vector(self.x + o.x, self.y + o.y, self.z + o.z)

    def __sub__(self, other):
        o = _as_vector(other)
        return Vector(self.x - o.x, self.y - o.y, self.z - o.z)

    def __neg__(self):
        return Vector(-self.x, -self.y, -self.z)

    def __mul__(self, scalar):
        s = _num(scalar)
        return Vector(self.x * s, self.y * s, self.z * s)

    def __rmul__(self, scalar):
        return self.__mul__(scalar)

    def __truediv__(self, scalar):
        s = _num(scalar)
        return Vector(self.x / s, self.y / s, self.z / s)

    def __matmul__(self, other):
        o = _as_vector(other)
        return self.x * o.x + self.y * o.y + self.z * o.z

    def dot(self, other):
        o = _as_vector(other)
        return self.x * o.x + self.y * o.y + self.z * o.z

    def cross(self, other):
        o = _as_vector(other)
        return Vector(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )

    def normalized(self):
        length = self.length
        if length == 0.0:
            return Vector(0.0, 0.0, 0.0)
        return Vector(self.x / length, self.y / length, self.z / length)

    @property
    def length(self):
        return math.sqrt(self.x * self.x + self.y * self.y + self.z * self.z)

    @property
    def wrapped(self):
        return None


def _as_vector(value):
    if isinstance(value, Vector):
        return value
    return Vector(value)


def _vdot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def _vcross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def _vsub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def _vlen(a):
    return math.sqrt(_vdot(a, a))


def _vnormalize(a):
    length = _vlen(a)
    if length == 0.0:
        return (0.0, 0.0, 0.0)
    return (a[0] / length, a[1] / length, a[2] / length)


def _vadd(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def _vscaled(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def _point3(value):
    """A point as a 3-tuple (padding 2-D values on the z=0 sketch plane)."""
    if isinstance(value, Vector):
        return value.to_tuple()
    if isinstance(value, (tuple, list)) and len(value) == 3:
        return (_num(value[0]), _num(value[1]), _num(value[2]))
    if isinstance(value, (tuple, list)) and len(value) == 2:
        return (_num(value[0]), _num(value[1]), 0.0)
    raise TypeError(f"not a point: {value!r}")


# ---------------------------------------------------------------------------
# Placement locators: frames recorded as client data. `world = translate(o) ∘
# R` where R is the full orthonormal 3x3 rotation of the frame (columns x_dir,
# y_dir, z_dir). A locator multiplies a shape (or another locator) on the
# left exactly like build123d's placement algebra.
# ---------------------------------------------------------------------------


class _Frame:
    """A placement frame: origin ``o`` plus the orthonormal rotation columns
    (x_dir, y_dir, z_dir). Pure client-side data; the kernel applies it."""

    __slots__ = ("o", "x_dir", "y_dir", "z_dir")

    def __init__(self, o, x_dir, y_dir, z_dir):
        self.o = _point3(o)
        # The frame axes are stored as Vectors so the corpus's client-layer
        # frame algebra (`pl.origin + pl.z_dir * t`, `d.dot(pl.x_dir)`) answers
        # exactly: a bare tuple would repeat on `tuple * float`.
        self.x_dir = _as_vector(x_dir)
        self.y_dir = _as_vector(y_dir)
        self.z_dir = _as_vector(z_dir)

    @property
    def origin(self):
        """The frame origin as a Vector (the corpus frame algebra reads it)."""
        return Vector(*self.o)

    def __repr__(self):
        return (
            f"{type(self).__name__}(origin={self.o}, x_dir={self.x_dir}, "
            f"z_dir={self.z_dir})"
        )

    def _rotation_columns(self):
        return (self.x_dir, self.y_dir, self.z_dir)

    def IsIdentity(self):
        """build123d/OCC ``Location.IsIdentity()``: whether the recorded frame
        is the identity placement.

        Answered from the recorded placement algebra (the frame's own origin
        and orthonormal columns), never an OCC consultation -- the landed
        identity row of the MONO-3 placement model."""
        def same(a, b):
            return all(abs(a[i] - b[i]) < 1e-12 for i in range(3))

        return (
            same(self.o, (0.0, 0.0, 0.0))
            and same(self.x_dir, (1.0, 0.0, 0.0))
            and same(self.y_dir, (0.0, 1.0, 0.0))
            and same(self.z_dir, (0.0, 0.0, 1.0))
        )

    def Transformation(self):
        """build123d/OCC ``Location.Transformation()``: the recorded exact
        isometry as a placement data row (origin plus the orthonormal rotation
        columns).

        Data only: the kernel applies the isometry (MONO-3), the row never
        consults OCC geometry."""
        return {
            "origin": list(self.o),
            "x_dir": list(self.x_dir),
            "y_dir": list(self.y_dir),
            "z_dir": list(self.z_dir),
        }

    def _is_pure_z(self):
        xd, yd, zd = self.x_dir, self.y_dir, self.z_dir
        if not (abs(zd[0]) < 1e-15 and abs(zd[1]) < 1e-15 and abs(zd[2] - 1.0) < 1e-15):
            return False
        if not (abs(yd[0] + 1.0) < 1e-15 and abs(yd[1]) < 1e-15 and abs(yd[2]) < 1e-15):
            if not (abs(yd[0] - 1.0) < 1e-15 and abs(yd[1]) < 1e-15):
                return False
        c = xd[0]
        s = xd[1]
        if not (abs(xd[2]) < 1e-15 and abs(yd[0] + s) < 1e-15 and abs(yd[1] - c) < 1e-15):
            return False
        return True

    def _z_angle_deg(self):
        # RotZ columns: x_dir = (c, s, 0), y_dir = (-s, c, 0).
        return math.degrees(math.atan2(self.x_dir[1], self.x_dir[0]))

    # -- frame arithmetic (data) ------------------------------------------

    def _map_point(self, p):
        """The frame applied to one local point: o + x_dir*p.x + ..."""
        xd, yd, zd = self.x_dir, self.y_dir, self.z_dir
        return (
            self.o[0] + xd[0] * p[0] + yd[0] * p[1] + zd[0] * p[2],
            self.o[1] + xd[1] * p[0] + yd[1] * p[1] + zd[1] * p[2],
            self.o[2] + xd[2] * p[0] + yd[2] * p[1] + zd[2] * p[2],
        )

    def _map_dir(self, v):
        """The frame's rotation applied to one direction (no translation)."""
        xd, yd, zd = self.x_dir, self.y_dir, self.z_dir
        return (
            xd[0] * v[0] + yd[0] * v[1] + zd[0] * v[2],
            xd[1] * v[0] + yd[1] * v[1] + zd[1] * v[2],
            xd[2] * v[0] + yd[2] * v[1] + zd[2] * v[2],
        )

    def _compose_after(self, other):
        """This frame applied after ``other`` (a locator): R = self.R ∘ other.R,
        o = self.o + self.R(other.o)."""
        xd, yd, zd = self.x_dir, self.y_dir, self.z_dir
        oo = other.o

        def apply_r(p):
            return (
                xd[0] * p[0] + yd[0] * p[1] + zd[0] * p[2],
                xd[1] * p[0] + yd[1] * p[1] + zd[1] * p[2],
                xd[2] * p[0] + yd[2] * p[1] + zd[2] * p[2],
            )

        ox = xd[0] * oo[0] + yd[0] * oo[1] + zd[0] * oo[2]
        oy = xd[1] * oo[0] + yd[1] * oo[1] + zd[1] * oo[2]
        oz = xd[2] * oo[0] + yd[2] * oo[1] + zd[2] * oo[2]
        oxd = apply_r(other.x_dir)
        oyd = apply_r(other.y_dir)
        ozd = apply_r(other.z_dir)
        return _Frame((self.o[0] + ox, self.o[1] + oy, self.o[2] + oz), oxd, oyd, ozd)

    def _rotation_only(self):
        return _Frame((0.0, 0.0, 0.0), self.x_dir, self.y_dir, self.z_dir)

    @property
    def position(self):
        return Vector(*self.o)

    def inverse(self):
        return self._inverse()

    def _inverse(self):
        xd, yd, zd = self.x_dir, self.y_dir, self.z_dir
        ix = (xd[0], yd[0], zd[0])
        iy = (xd[1], yd[1], zd[1])
        iz = (xd[2], yd[2], zd[2])
        o = self.o
        io = (
            -(xd[0] * o[0] + xd[1] * o[1] + xd[2] * o[2]),
            -(yd[0] * o[0] + yd[1] * o[1] + yd[2] * o[2]),
            -(zd[0] * o[0] + zd[1] * o[1] + zd[2] * o[2]),
        )
        return _Frame(io, ix, iy, iz)

    def _is_identity(self, tol=1e-12):
        return (
            abs(self.o[0]) <= tol
            and abs(self.o[1]) <= tol
            and abs(self.o[2]) <= tol
            and abs(self.x_dir[0] - 1.0) <= tol
            and abs(self.y_dir[1] - 1.0) <= tol
            and abs(self.z_dir[2] - 1.0) <= tol
        )

    # -- placement algebra -------------------------------------------------

    def __mul__(self, other):
        if isinstance(other, _Frame):
            return self._compose_after(other)
        if isinstance(other, (list, tuple)):
            return [self.__mul__(item) for item in other]
        if isinstance(other, _Part):
            return _place_part(self, other)
        if isinstance(
            other, (_BlendRewriteResult, _ShellRewriteResult, _DirectEditResult, _FilletResult)
        ):
            return other._placed(self)
        if isinstance(other, _BooleanResult):
            return other._placed(self)
        if isinstance(other, Compound):
            out = Compound(
                children=[self.__mul__(child) for child in other._children],
                label=other.label,
            )
            out.color = other.color
            return out
        if isinstance(other, Face):
            return _place_face(self, other)
        if isinstance(other, Wire):
            return _place_wire(self, other)
        if isinstance(other, Edge):
            return _place_edges(self, [other])[0]
        if isinstance(other, _HelixPath):
            return other._placed(self)
        if other is None:
            return None
        if isinstance(other, _SkipMarker) and other.refusal is not None:
            # BC-105: a placement of a swallowed-refusal marker names the
            # refusal the dry trace discarded, not just the marker's own type.
            refusal = other.refusal
            raise TypeError(
                "cannot place a %s with %r: the marker swallowed a %s refusal "
                "(%s) at %s: %s"
                % (
                    other._type_name,
                    self,
                    refusal.get("refusal_code"),
                    refusal.get("verb"),
                    refusal.get("client_site"),
                    refusal.get("refusal_message"),
                )
            )
        raise TypeError(f"cannot place a {type(other).__name__} with {self!r}")


class Plane(_Frame):
    """build123d ``Plane``: a placement frame data row.

    ``Plane(origin, x_dir, z_dir)`` records a full frame (the x/z axes are
    orthonormalized in fixed order and ``y = z cross x``); ``Plane(origin,
    z_dir)`` picks a deterministic perpendicular x axis. The coordinate-plane
    markers ``Plane.XY`` / ``Plane.XZ`` / ``Plane.YZ`` are both mirror `about`
    carriers (the mirror arm) and frames; ``Plane.marker.offset(d)`` composes a
    translation of ``d`` along the frame normal. Frame algebra forms outside
    this carrier stay recorded client-layer data and refuse typed -- never an
    untyped failure.
    """

    __slots__ = ("name",)

    def __init__(self, *args, origin=None, x_dir=None, z_dir=None, **kwargs):
        marker = kwargs.pop("marker", None)
        if kwargs:
            _refuse("Plane forms beyond a frame row are not census carriers")
        if marker is not None:
            self.name = marker
            _Frame.__init__(self, *_marker_frame(marker))
            return
        if len(args) == 3:
            origin, x_dir, z_dir = args
        elif len(args) == 1 and isinstance(args[0], Plane):
            other = args[0]
            self.name = getattr(other, "name", None)
            _Frame.__init__(self, other.o, other.x_dir, other.y_dir, other.z_dir)
            return
        elif len(args) != 0:
            _refuse("Plane algebra is recorded client-layer data; no kernel row")
        if origin is None and x_dir is None and z_dir is None:
            _refuse("Plane algebra is recorded client-layer data; no kernel row")
        o = (0.0, 0.0, 0.0) if origin is None else _point3(origin)
        if z_dir is None:
            _refuse("Plane algebra is recorded client-layer data; no kernel row")
        # Fixed-order orthonormalization of the recorded x/z frame:
        #   y = normalize(z x x), then x = normalize(y x z).
        z_axis = _vnormalize(_point3(z_dir))
        if x_dir is None:
            x0 = _perp_any(z_axis)
        else:
            x0 = _vnormalize(_point3(x_dir))
        y_axis = _vcross(z_axis, x0)
        if _vlen(y_axis) < 1e-12:
            x0 = _perp_any(z_axis)
            y_axis = _vcross(z_axis, x0)
        y_axis = _vnormalize(y_axis)
        x_axis = _vnormalize(_vcross(y_axis, z_axis))
        self.name = None
        _Frame.__init__(self, o, x_axis, y_axis, z_axis)

    @property
    def location(self):
        """build123d ``Plane.location``: the plane's frame as a Location."""
        loc = Location.__new__(Location)
        _Frame.__init__(loc, self.o, self.x_dir, self.y_dir, self.z_dir)
        return loc

    def rotated(self, euler_deg):
        """``Plane.rotated((rx, ry, rz))`` -- rotate the frame about the world
        axes by the given Euler degrees (the corpus documents world-axis
        composition). Returns a new frame."""
        return _euler_frame(self.o, euler_deg)._compose_after(self._rotation_only())

    def offset(self, distance):
        """Translate the frame by ``distance`` along its normal (z_dir)."""
        zd = self.z_dir
        d = _num(distance)
        o = (self.o[0] + zd[0] * d, self.o[1] + zd[1] * d, self.o[2] + zd[2] * d)
        out = Plane.__new__(Plane)
        out.name = getattr(self, "name", None)
        _Frame.__init__(out, o, self.x_dir, self.y_dir, self.z_dir)
        return out

    def __repr__(self):
        return f"Plane(origin={self.o}, x_dir={self.x_dir}, z_dir={self.z_dir})"


def _perp_any(axis):
    """A deterministic unit vector perpendicular to ``axis``."""
    if abs(axis[0]) < 0.9:
        ref = (1.0, 0.0, 0.0)
    else:
        ref = (0.0, 1.0, 0.0)
    p = _vnormalize(_vsub(ref, _vscaled(axis, _vdot(ref, axis))))
    if _vlen(p) < 1e-12:
        p = _vnormalize(_vsub((0.0, 0.0, 1.0), _vscaled(axis, axis[2])))
    return p


def _euler_frame(origin, euler_deg):
    cols = _euler_rotation(euler_deg)
    return _Frame(_point3(origin), cols[0], cols[1], cols[2])


def _marker_frame(name):
    if name == "xy":
        return ((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
    if name == "xz":
        return ((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 0.0, 1.0), (0.0, -1.0, 0.0))
    if name == "yz":
        return ((0.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (1.0, 0.0, 0.0))
    raise ValueError(f"unknown marker {name}")


def _plane_from_local(self, point):
    """build123d ``Plane.from_local_coords``: plane coordinates to world."""
    p = _point3(point)
    x, y, z = (_point3(v) for v in (self.x_dir, self.y_dir, self.z_dir))
    return Vector(*(self.o[i] + p[0] * x[i] + p[1] * y[i] + p[2] * z[i] for i in range(3)))


def _plane_to_local(self, point):
    """build123d ``Plane.to_local_coords``: world coordinates to the plane's."""
    d = _vsub(_point3(point), self.o)
    return Vector(*(_vdot(d, _point3(v)) for v in (self.x_dir, self.y_dir, self.z_dir)))


Plane.from_local_coords = _plane_from_local
Plane.to_local_coords = _plane_to_local


Plane.XY = Plane(marker="xy")
Plane.XZ = Plane(marker="xz")
Plane.YZ = Plane(marker="yz")


def _euler_rotation(euler_deg):
    """The world-axis Euler rotation (degrees), x then y then z, as columns."""
    rx, ry, rz = (_num(v) for v in euler_deg)
    ax = math.radians(rx)
    ay = math.radians(ry)
    az = math.radians(rz)
    cx, sx = math.cos(ax), math.sin(ax)
    cy, sy = math.cos(ay), math.sin(ay)
    cz, sz = math.cos(az), math.sin(az)
    rx_cols = ((1.0, 0.0, 0.0), (0.0, cx, sx), (0.0, -sx, cx))
    ry_cols = ((cy, 0.0, -sy), (0.0, 1.0, 0.0), (sy, 0.0, cy))
    rz_cols = ((cz, sz, 0.0), (-sz, cz, 0.0), (0.0, 0.0, 1.0))
    m = _mmul(ry_cols, rx_cols)
    m = _mmul(rz_cols, m)
    return m


def _mmul(a, b):
    """Column-major 3x3 product A∘B (each arg is (col_x, col_y, col_z))."""
    out = []
    for bcol in b:
        out.append(
            (
                a[0][0] * bcol[0] + a[1][0] * bcol[1] + a[2][0] * bcol[2],
                a[0][1] * bcol[0] + a[1][1] * bcol[1] + a[2][1] * bcol[2],
                a[0][2] * bcol[0] + a[1][2] * bcol[1] + a[2][2] * bcol[2],
            )
        )
    return tuple(out)


def _rot_columns_from_matrix_cols(cols):
    return cols


class Pos(_Frame):
    """build123d ``Pos``: a translation frame placement row."""

    __slots__ = ()

    def __init__(self, *args):
        if len(args) == 1 and isinstance(args[0], Vector):
            o = args[0].to_tuple()
        elif len(args) == 1 and isinstance(args[0], (tuple, list)) and len(args[0]) == 3:
            o = _point3(args[0])
        elif len(args) == 2:
            o = (_num(args[0]), _num(args[1]), 0.0)
        elif len(args) == 3:
            o = (_num(args[0]), _num(args[1]), _num(args[2]))
        else:
            raise TypeError("Pos expects a position")
        _Frame.__init__(self, o, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))


class Location(_Frame):
    """build123d ``Location``: a placement frame (translation + rotation).

    ``Location(position)`` records a translation; ``Location(position,
    (rx, ry, rz))`` records an Euler frame. The frame data is the same carrier
    the Plane/Pos/Rotation rows record -- never restricted to pure-z."""

    __slots__ = ()

    def __init__(self, *args):
        if len(args) == 0:
            _Frame.__init__(
                self, (0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
            )
            return
        if len(args) == 1:
            position = args[0]
            if isinstance(position, Vector):
                position = position.to_tuple()
            if isinstance(position, (tuple, list)) and len(position) == 3:
                o = _point3(position)
                _Frame.__init__(self, o, (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
                return
        if len(args) == 2:
            position = args[0]
            rotation = args[1]
            if isinstance(position, Vector):
                position = position.to_tuple()
            if isinstance(rotation, _Frame):
                combined = _Frame(rotation.o, rotation.x_dir, rotation.y_dir, rotation.z_dir)
                _Frame.__init__(self, _point3(position), (1.0, 0.0, 0.0),
                                (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
                placed = combined._compose_after(self)
                self.o, self.x_dir, self.y_dir, self.z_dir = (
                    placed.o, placed.x_dir, placed.y_dir, placed.z_dir)
                return
            if (
                isinstance(position, (tuple, list))
                and len(position) == 3
                and isinstance(rotation, (tuple, list))
                and len(rotation) == 3
            ):
                o = _point3(position)
                cols = _euler_rotation(rotation)
                _Frame.__init__(self, o, cols[0], cols[1], cols[2])
                return
        if len(args) == 1 and isinstance(args[0], _Frame):
            _Frame.__init__(self, args[0].o, args[0].x_dir, args[0].y_dir, args[0].z_dir)
            return
        _refuse("Location forms beyond a frame row are not census carriers")


def Rotation(*args, **kwargs):
    """build123d ``Rotation(X, Y, Z)`` (Euler degrees) -- a rotation frame."""
    if len(args) == 1 and isinstance(args[0], (tuple, list)) and len(args[0]) == 3:
        args = tuple(args[0])
    if len(args) == 3:
        cols = _euler_rotation(args)
        return _Frame((0.0, 0.0, 0.0), cols[0], cols[1], cols[2])
    _refuse("Rotation forms beyond an Euler frame are not census carriers")


def Rot(x, y, z):
    """The corpus's Euler-degrees rotation wrapper (a frame row)."""
    return Rotation(x, y, z)


class Axis:
    """build123d ``Axis``: a direction (the corpus's rotate/revolve carrier)."""

    __slots__ = ("direction", "position")

    def __init__(self, origin, direction=None):
        """build123d ``Axis(origin, direction)``; the single-argument form is
        the direction through the world origin."""
        if direction is None:
            origin, direction = (0.0, 0.0, 0.0), origin
        self.position = _as_vector(origin)
        self.direction = _as_vector(direction)

    def _offset(self):
        p = _point3(self.position)
        return None if p == (0.0, 0.0, 0.0) else p

    @property
    def location(self):
        """build123d ``Axis.location``: a frame at ``position`` with +Z along ``direction``."""
        f = _frame_for_axis(self.position, self.direction)
        loc = Location.__new__(Location)
        _Frame.__init__(loc, f.o, f.x_dir, f.y_dir, f.z_dir)
        return loc

    def __repr__(self):
        return f"Axis({self.direction.to_tuple()})"


Axis.X = Axis((1, 0, 0))
Axis.Y = Axis((0, 1, 0))
Axis.Z = Axis((0, 0, 1))


def _frame_for_axis(center, direction):
    """A frame whose z axis is ``direction`` and whose origin is ``center``."""
    d = _vnormalize(_point3(direction))
    ref = (1.0, 0.0, 0.0) if abs(d[2]) > 0.999999 else (0.0, 0.0, 1.0)
    x = _vnormalize(_vsub(ref, _vscaled(d, _vdot(ref, d))))
    y = _vnormalize(_vcross(d, x))
    x = _vnormalize(_vcross(y, d))
    return _Frame(_point3(center), x, y, d)


# ---------------------------------------------------------------------------
# Profile carriers: Edge / Wire / Face as data rows. Points are kept in the
# coordinate space the carrier currently occupies; a frame multiplication
# transforms them (data), so a face placed by `Plane * make_face(wire)` sits
# at its world location.
# ---------------------------------------------------------------------------


def _pad_3(points):
    return [_point3(p) for p in points]


class Edge:
    """build123d ``Edge``: a curve carrier data row (line, spline or circle).

    A line records its endpoints; a spline its defining samples; a circle its
    exact centre, radius and plane normal. None of the three is ever flattened
    at record time: the consuming arm either answers the exact carrier or
    refuses typed."""

    __slots__ = (
        "kind",
        "points",
        "p0",
        "p1",
        "options",
        "center",
        "radius",
        "normal",
        "x_dir",
        "x_radius",
        "y_radius",
        "start_angle",
        "end_angle",
    )

    def __init__(self, kind, points, options=None):
        pts = _pad_3(points)
        if len(pts) < 2:
            raise ValueError("an edge needs at least two points")
        self.kind = kind
        self.points = [Vector(*p) for p in pts]
        self.p0 = self.points[0]
        self.p1 = self.points[-1]
        self.options = dict(options) if options else {}
        self.center = None
        self.radius = None
        self.normal = None
        self.x_dir = None
        self.x_radius = None
        self.y_radius = None
        self.start_angle = None
        self.end_angle = None

    @property
    def wrapped(self):
        # An OCC probe of a kernel-engine curve row cannot be served: refuse
        # typed (never pass `None` into OCP, which dies as an untyped
        # TypeError). Mirrors the placed-row `_Shape.wrapped` refusal. In dry
        # trace the probe is answered from the declared carrier instead so the
        # authoring trace is never interrupted by a probe.
        _trace_op("obox", (self,))
        if _dry_trace_active():
            return _certified_bbox_carrier(_DECLARED_SKIP_BBOX).wrapped
        _refuse(
            "an OCC probe of a kernel-engine row is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="probe",
            carrier="occ_probe",
            phase="extraction",
        )
        return None

    def edge(self):
        """The recorded kernel edge carrier (build123d ``Edge.edge()``).

        The recorded row IS the kernel edge (the executor consumes the
        recorded curve data), so the accessor answers the row itself; a
        ``Wire([...])`` of these edges is the recorded wire carrier."""
        return self

    def edges(self):
        return _EdgeList([self])

    def to_tuple(self):
        return [p.to_tuple() for p in self.points]

    def __repr__(self):
        return f"Edge({self.kind}, {len(self.points)} points)"

    def __matmul__(self, t):
        return self.position_at(t)

    def __mod__(self, t):
        """build123d ``edge % t``: the UNIT tangent at ``t`` (``tangent_at``
        returns the recorded derivative; build123d normalizes)."""
        d = self.tangent_at(t)
        m = math.sqrt(d.x * d.x + d.y * d.y + d.z * d.z)
        if not m > 0.0:
            _refuse("the tangent of this path carrier vanishes")
            return d
        return Vector(d.x / m, d.y / m, d.z / m)

    def __add__(self, other):
        if isinstance(other, Wire):
            return Wire([self] + other.edges)
        if isinstance(other, Edge):
            return Wire([self, other])
        return NotImplemented

    @classmethod
    def make_line(cls, p0, p1):
        return cls("line", [_point3(p0), _point3(p1)])

    @classmethod
    def make_spline(cls, points, *args, **kwargs):
        pts = list(points)
        if len(pts) < 2:
            raise ValueError("spline needs at least two points")
        options = {}
        if args:
            options["positional"] = True
        for key, value in kwargs.items():
            options[key] = value
        return cls("spline", pts, options=options)

    @classmethod
    def make_bspline(
        cls,
        degree,
        knots,
        control_points,
        weights=None,
        periodic=False,
        knot_multiplicities=None,
    ):
        """Construct an explicit rational/non-rational B-spline Edge carrying
        its exact ``SplineNet`` dictionary in ``options['_explicit_net']``."""
        d = int(degree)
        if d < 1:
            raise ValueError("B-spline degree must be >= 1")
        cps = [_point3(p) for p in control_points]
        ks = [float(k) for k in (knots or [])]
        mults = (
            [[float(k), int(m)] for k, m in knot_multiplicities]
            if knot_multiplicities
            else []
        )
        if not ks and not mults:
            raise ValueError("B-spline requires knots or knot_multiplicities")
        if not ks and mults:
            for k_val, m_cnt in mults:
                ks.extend([k_val] * m_cnt)
        if len(ks) != len(cps) + d + 1:
            raise ValueError("invalid B-spline knot/control_point counts")
        if weights is None:
            wts = [1.0] * len(cps)
        else:
            wts = [float(w) for w in weights]
            if len(wts) != len(cps) or any(w <= 0.0 for w in wts):
                raise ValueError("B-spline weights must match control_points and be > 0")
        net = {
            "degree": d,
            "knots": ks,
            "knot_multiplicities": mults,
            "control_points": [list(p) for p in cps],
            "weights": wts,
        }
        p_start = _eval_spline_net(net, 0.0)[0]
        p_end = _eval_spline_net(net, 1.0)[0]
        if periodic:
            sample_pts = [p_start]
            for s in range(1, max(8, len(cps))):
                sample_pts.append(_eval_spline_net(net, s / max(8, len(cps)))[0])
            sample_pts.append(p_end)
        else:
            sample_pts = [p_start, p_end]
        return cls(
            "spline",
            sample_pts,
            options={"_explicit_net": net, "periodic": bool(periodic)},
        )

    @classmethod
    def make_circle(cls, center, radius, normal):
        """A closed circle edge: exact centre, radius and plane normal."""
        obj = cls.__new__(cls)
        obj.kind = "circle"
        obj.points = []
        obj.p0 = None
        obj.p1 = None
        obj.options = {}
        obj.center = Vector(*_point3(center))
        obj.radius = _num(radius)
        obj.normal = Vector(*_vnormalize(_point3(normal)))
        return obj

    @classmethod
    def make_ellipse(cls, center, x_radius, y_radius, normal, x_dir):
        """A closed ellipse edge: exact centre, semi-axes and plane frame.

        ``x_dir`` is the unit in-plane direction of ``x_radius``; the
        ``y_radius`` axis is ``normal cross x_dir`` (fixed right-handed
        convention). The exact conic is recorded, never flattened.
        """
        obj = cls.__new__(cls)
        obj.kind = "ellipse"
        obj.points = []
        obj.p0 = None
        obj.p1 = None
        obj.options = {}
        obj.center = Vector(*_point3(center))
        obj.radius = None
        obj.normal = Vector(*_vnormalize(_point3(normal)))
        obj.x_dir = Vector(*_vnormalize(_point3(x_dir)))
        obj.x_radius = _num(x_radius)
        obj.y_radius = _num(y_radius)
        obj.start_angle = None
        obj.end_angle = None
        return obj

    @classmethod
    def make_arc(cls, center, radius, normal, x_dir, start_angle, end_angle):
        """A circular arc edge: exact centre, radius, plane frame and angles.

        The arc runs counter-clockwise from ``start_angle`` to ``end_angle``
        (degrees) about ``+normal``, with ``x_dir`` the angle-zero direction.
        The exact conic is recorded, never flattened.
        """
        obj = cls.__new__(cls)
        obj.kind = "arc"
        obj.points = []
        obj.p0 = None
        obj.p1 = None
        obj.options = {}
        obj.center = Vector(*_point3(center))
        obj.radius = _num(radius)
        obj.normal = Vector(*_vnormalize(_point3(normal)))
        obj.x_dir = Vector(*_vnormalize(_point3(x_dir)))
        obj.x_radius = None
        obj.y_radius = None
        obj.start_angle = _num(start_angle)
        obj.end_angle = _num(end_angle)
        return obj

    @property
    def length(self):
        """The exact length of a line, arc or circle carrier."""
        if self.kind == "line":
            return _vlen(_vsub(self.p1.to_tuple(), self.p0.to_tuple()))
        if self.kind == "arc":
            return self.radius * math.radians(abs(self.end_angle - self.start_angle))
        if self.kind == "circle":
            return 2.0 * math.pi * self.radius
        _refuse("the length of this curve carrier is not a kernel-engine row")
        return 0.0

    def _arc_point(self, t):
        a = math.radians(self.start_angle + t * (self.end_angle - self.start_angle))
        n = _vnormalize(self.normal.to_tuple())
        x = _vnormalize(self.x_dir.to_tuple())
        y = _vcross(n, x)
        c = self.center.to_tuple()
        return Vector(*(c[i] + self.radius * (math.cos(a) * x[i] + math.sin(a) * y[i]) for i in range(3)))

    def position_at(self, t):
        """The curve at parameter ``t`` as recorded data.

        ``t == 0``/``t == 1`` are the recorded endpoints (exact for a line and
        for the interpolating spline through the recorded samples). A line
        edge answers any parameter by its exact linear arithmetic; a spline
        answers through the same fixed-order interpolation the volume arms
        reconstruct -- never a Python approximation.
        """
        t = _num(t)
        if self.kind == "line":
            if t == 0.0:
                return self.p0
            if t == 1.0:
                return self.p1
            return Vector(
                self.p0.x + t * (self.p1.x - self.p0.x),
                self.p0.y + t * (self.p1.y - self.p0.y),
                self.p0.z + t * (self.p1.z - self.p0.z),
            )
        if self.kind == "spline":
            explicit = (self.options or {}).get("_explicit_net")
            if explicit is not None:
                return Vector(*_eval_spline_net(explicit, t)[0])
            points, tangents = _spline_interpolation(self)
            return Vector(*_path_point(points, t, tangents))
        if self.kind == "arc":
            return self._arc_point(t)
        _refuse("this path carrier has no recorded interpolation")
        return self.p0

    def tangent_at(self, t):
        """The exact tangent of the recorded curve at ``t``.

        A line's tangent is its constant recorded direction; a spline's
        tangent is the derivative of the same fixed-order interpolant the
        volume arms reconstruct. Endpoints stay exact.
        """
        t = _num(t)
        if self.kind == "line":
            return Vector(
                self.p1.x - self.p0.x,
                self.p1.y - self.p0.y,
                self.p1.z - self.p0.z,
            )
        if self.kind == "spline":
            explicit = (self.options or {}).get("_explicit_net")
            if explicit is not None:
                return Vector(*_eval_spline_net(explicit, t)[1])
            points, tangents = _spline_interpolation(self)
            return Vector(*_path_derivative(points, t, tangents))
        _refuse("this path carrier has no recorded derivative")
        return Vector(0.0, 0.0, 0.0)


def Spline(*points, periodic=False, **kwargs):
    """build123d ``Spline(*points, periodic=...)`` -- a spline profile edge.

    The edge records its DEFINING samples (the points the corpus passed) as a
    data row; a consuming verb answers exactly where the executor can (a
    full-arc revolve over recoverable interpolation samples) and refuses typed
    where the exact carrier is genuinely open (a spline-trimmed extrude, a
    spline-section loft)."""
    if kwargs:
        options = dict(kwargs)
    else:
        options = {}
    if periodic:
        options["periodic"] = True
    return Edge.make_spline(list(points), **({} if not options else options))


def Line(p0, p1):
    """build123d ``Line`` -- a straight profile edge."""
    return Edge.make_line(p0, p1)


def circle(radius, **kwargs):
    """build123d ``Circle(radius)`` -- the exact closed-circle section carrier.

    The circle records its exact centre, radius and plane normal (the PB-014
    circle carrier); the kernel answers its analytic area/extrema and the
    loft/sweep arms integrate the true conic, never a flattening polygon. A
    circle option outside the recorded exact vocabulary (an arc size, a
    centred/rotated form) refuses typed naming the option."""
    if kwargs:
        option = sorted(kwargs)[0]
        _refuse(
            "a circle option is not answered exactly by a kernel-engine row: "
            + option
        )
    value = _num(radius)
    if not isinstance(value, float) or not math.isfinite(value) or value <= 0.0:
        _refuse(
            "a circle radius outside the recorded exact vocabulary is not a "
            "kernel-engine row"
        )
    edge = Edge.make_circle((0.0, 0.0, 0.0), value, (0.0, 0.0, 1.0))
    return Face(Wire([edge]))


def Circle(radius, **kwargs):
    """build123d ``Circle(radius)`` -- the exact closed-circle section carrier."""
    return circle(radius, **kwargs)


def Ellipse(x_radius, y_radius, rotation=0.0, **kwargs):
    """build123d ``Ellipse(x_radius, y_radius)`` -- the exact closed-ellipse
    section carrier.

    The ellipse records its exact centre, semi-axes and in-plane frame (the
    ``x_radius`` axis is the local +X direction, the ``y_radius`` axis its
    fixed right-handed completion). Like the circle carrier the kernel answers
    the analytic area/extrema and never flattens the conic. An option outside
    the recorded exact vocabulary refuses typed naming the option.
    """
    if kwargs:
        option = sorted(kwargs)[0]
        _refuse(
            "an ellipse option is not answered exactly by a kernel-engine row: "
            + option
        )
    a = _num(x_radius)
    b = _num(y_radius)
    if not math.isfinite(a) or not math.isfinite(b) or a <= 0.0 or b <= 0.0:
        _refuse(
            "an ellipse semi-axis outside the recorded exact vocabulary is not "
            "a kernel-engine row"
        )
    edge = Edge.make_ellipse(
        (0.0, 0.0, 0.0), a, b, (0.0, 0.0, 1.0), (1.0, 0.0, 0.0)
    )
    face = Face(Wire([edge]))
    if _num(rotation) != 0.0:
        return Rotation(0.0, 0.0, _num(rotation)) * face
    return face


def RegularPolygon(radius, side_count, rotation=0.0, major_radius=True, **kwargs):
    """build123d ``RegularPolygon(radius, side_count)`` -- a regular polygon
    profile (a polygon with a vertex count), routed through the existing
    polygon profile handler.

    The vertices are the inscribed points at ``rotation + k * 2*pi/n`` in the
    local XY plane, so the recorded carrier is the exact closed line loop the
    polygon handler already answers.
    """
    r = _num(radius)
    try:
        n = int(side_count)
    except (TypeError, ValueError):
        _refuse("a polygon side count outside the recorded vocabulary is not a kernel-engine row")
        return None
    if not math.isfinite(r) or r <= 0.0 or n < 3:
        _refuse(
            "a regular polygon outside the recorded exact vocabulary is not a "
            "kernel-engine row"
        )
    theta0 = math.radians(_num(rotation))
    pts = []
    for k in range(n):
        theta = theta0 + 2.0 * math.pi * k / n
        pts.append((r * math.cos(theta), r * math.sin(theta), 0.0))
    return Face(
        Wire([Edge.make_line(pts[i], pts[(i + 1) % n]) for i in range(n)])
    )


def RectangleRounded(width, height, radius, rotation=0.0, **kwargs):
    """build123d ``RectangleRounded(width, height, radius)`` -- a closed
    rounded-rectangle profile: four straight edges plus four exact quarter-arc
    corner segments.

    The profile is centered on the local origin (``width`` along +X, ``height``
    along +Y); ``rotation`` (degrees) rotates it about +Z. The corner arcs are
    exact circular quarter arcs recorded in the line/arc section vocabulary, so
    the kernel answers the exact area and extrema rather than a chord polygon.
    """
    w = _num(width)
    h = _num(height)
    r = _num(radius)
    if (
        not math.isfinite(w)
        or not math.isfinite(h)
        or not math.isfinite(r)
        or w <= 0.0
        or h <= 0.0
        or r <= 0.0
        or 2.0 * r > min(w, h)
    ):
        _refuse(
            "a rounded rectangle outside the recorded exact vocabulary is not "
            "a kernel-engine row"
        )
    hw = 0.5 * w
    hh = 0.5 * h
    z = (0.0, 0.0, 1.0)
    x = (1.0, 0.0, 0.0)
    lines = [
        ((-hw + r, -hh, 0.0), (hw - r, -hh, 0.0)),
        ((hw, -hh + r, 0.0), (hw, hh - r, 0.0)),
        ((hw - r, hh, 0.0), (-hw + r, hh, 0.0)),
        ((-hw, hh - r, 0.0), (-hw, -hh + r, 0.0)),
    ]
    arcs = [
        ((hw - r, -hh + r, 0.0), -90.0, 0.0),
        ((hw - r, hh - r, 0.0), 0.0, 90.0),
        ((-hw + r, hh - r, 0.0), 90.0, 180.0),
        ((-hw + r, -hh + r, 0.0), 180.0, 270.0),
    ]
    edges = []
    for i in range(4):
        edges.append(Edge.make_line(lines[i][0], lines[i][1]))
        center, start, end = arcs[i]
        edges.append(Edge.make_arc(center, r, z, x, start, end))
    face = Face(Wire(edges))
    if _num(rotation) != 0.0:
        return Rotation(0.0, 0.0, _num(rotation)) * face
    return face


def Rectangle(width, height, rotation=0.0, **kwargs):
    """build123d ``Rectangle(width, height)`` -- the unrounded rectangle
    profile: four straight line edges, the unrounded sibling of the landed
    ``RectangleRounded`` vocabulary.

    The profile is centered on the local origin (``width`` along +X, ``height``
    along +Y); ``rotation`` (degrees) rotates it about +Z. The recorded carrier
    is the exact closed line loop the polygon/prism handlers already answer, so
    the kernel certifies the exact area and extrema -- never a chord polygon.
    """
    if kwargs:
        option = sorted(kwargs)[0]
        _refuse(
            "a rectangle option is not answered exactly by a kernel-engine row: "
            + option
        )
    w = _num(width)
    h = _num(height)
    if not math.isfinite(w) or not math.isfinite(h) or w <= 0.0 or h <= 0.0:
        _refuse(
            "a rectangle outside the recorded exact vocabulary is not a "
            "kernel-engine row"
        )
    hw = 0.5 * w
    hh = 0.5 * h
    corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
    edges = [
        Edge.make_line(corners[i], corners[(i + 1) % 4]) for i in range(4)
    ]
    face = Face(Wire(edges))
    if _num(rotation) != 0.0:
        return Rotation(0.0, 0.0, _num(rotation)) * face
    return face


def Helix(pitch, height, radius, center=(0.0, 0.0, 0.0), direction=(0.0, 0.0, 1.0),
          cone_angle=0.0, lefthand=False, **kwargs):
    """build123d ``Helix(pitch, height, radius)`` -- the exact helical path
    carrier: starts at ``center + radius * x`` and climbs ``pitch`` along
    ``direction`` per turn for ``height``. A conical helix (``cone_angle``)
    refuses typed."""
    if _num(cone_angle) != 0.0:
        _refuse("Helix: a conical helix is not a kernel-engine row")
    if not (_num(pitch) > 0.0 and _num(height) > 0.0 and _num(radius) > 0.0):
        _refuse("Helix: pitch, height and radius must be positive")
    axis = _vnormalize(_point3(direction))
    return _HelixPath(_point3(center), axis, _perp_x_for_axis(axis), _num(radius),
                      _num(pitch), _num(height), bool(lefthand))


def _perp_x_for_axis(axis):
    """build123d's angle-zero direction of a helix about ``axis``: +x for the
    default z axis, otherwise a deterministic perpendicular."""
    if axis == (0.0, 0.0, 1.0):
        return (1.0, 0.0, 0.0)
    return _perp_any(axis)


class _HelixPath:
    """The exact helix path ``P(theta) = o + r (cos t x + s sin t y) +
    (pitch t / 2 pi) a`` (``y = a x x``, ``s = -1`` left-handed), with
    ``theta`` in ``[0, 2 pi height / pitch]``. Speed is constant, so the
    normalized parameter of ``@``/``%`` is the arc-length one."""

    kind = "helix"

    def __init__(self, o, a, x, r, pitch, height, lefthand):
        self.o, self.a, self.x = tuple(o), tuple(a), tuple(x)
        self.r, self.pitch, self.height, self.lefthand = r, pitch, height, lefthand

    @property
    def turn(self):
        return 2.0 * math.pi * self.height / self.pitch

    def _y(self):
        return _vcross(self.a, self.x)

    def position_at(self, t):
        th = _num(t) * self.turn
        sgn = -1.0 if self.lefthand else 1.0
        y = self._y()
        k = self.pitch * th / (2.0 * math.pi)
        return Vector(*(self.o[i] + self.r * (math.cos(th) * self.x[i] + sgn * math.sin(th) * y[i])
                        + k * self.a[i] for i in range(3)))

    def tangent_at(self, t):
        th = _num(t) * self.turn
        sgn = -1.0 if self.lefthand else 1.0
        y = self._y()
        k = self.pitch / (2.0 * math.pi)
        return Vector(*(self.turn * (self.r * (-math.sin(th) * self.x[i] + sgn * math.cos(th) * y[i])
                                     + k * self.a[i]) for i in range(3)))

    def __matmul__(self, t):
        return self.position_at(t)

    def __mod__(self, t):
        d = self.tangent_at(t)
        m = d.length
        return Vector(d.x / m, d.y / m, d.z / m)

    @property
    def length(self):
        return self.turn * math.hypot(self.r, self.pitch / (2.0 * math.pi))

    def _placed(self, frame):
        return _HelixPath(frame._map_point(self.o), frame._map_dir(self.a),
                          frame._map_dir(self.x), self.r, self.pitch, self.height,
                          self.lefthand)

    def edge(self):
        return self

    def edges(self):
        return _EdgeList([self])


def _screw_sweep_row(section, helix, options):
    """``sweep(section, helix, is_frenet=True)`` as the exact screw sweep
    row. The Frenet frame of a helix is invariant under the helix's screw
    motion, so the swept solid is the start section moved by that motion
    (kernel ``ScrewSweep``). A non-Frenet sweep (parallel transport twists
    against the screw) refuses typed."""
    if not options.get("is_frenet"):
        _refuse("a non-Frenet sweep along a helix is not a kernel-engine row")
    if not isinstance(section, Face):
        _refuse("a section outside the recorded Face carrier is not a kernel-engine row")
    if len(section.contours) != 1:
        _refuse("a multi-contour helical sweep section is not a kernel-engine row")
    sgn = -1.0 if helix.lefthand else 1.0
    return _Part({
        "kind": "screw_sweep",
        "section": [_edge3(edge) for edge in section.edges],
        "origin": list(helix.o),
        "axis": list(helix.a),
        "lead": sgn * helix.pitch / (2.0 * math.pi),
        "turn": sgn * helix.turn,
    })


def _fillet_arc(prev, cur, nxt, radius):
    """The exact tangent fillet of one polyline corner (build123d
    ``fillet_2d`` semantics).

    The two recorded straight edges ``prev -> cur`` and ``cur -> nxt`` are
    trimmed to the tangent points of a radius-``radius`` circular arc. The
    tangent length is ``radius * tan(turn / 2)`` for the signed turn angle
    ``turn`` (the exterior angle of the corner), the centre lies on the
    interior bisector at ``radius / cos(turn / 2)`` and the arc sweeps by
    ``turn``. All arithmetic is exact in the recorded ``z = 0`` plane; the
    returned tangent points and the exact ``Arc`` edge are the landed carrier
    decomposition, never a flattening. A corner off the ``z = 0`` plane is
    filleted in the plane of its two segments (``_fillet_arc_3d``).
    """
    if prev[2] != 0.0 or cur[2] != 0.0 or nxt[2] != 0.0:
        return _fillet_arc_3d(prev, cur, nxt, radius)
    ax, ay = cur[0] - prev[0], cur[1] - prev[1]
    bx, by = nxt[0] - cur[0], nxt[1] - cur[1]
    la = math.hypot(ax, ay)
    lb = math.hypot(bx, by)
    if la == 0.0 or lb == 0.0:
        raise ValueError("FilletPolyline: a corner repeats an adjacent point")
    ux, uy = ax / la, ay / la
    wx, wy = bx / lb, by / lb
    turn = math.atan2(ux * wy - uy * wx, ux * wx + uy * wy)
    if turn == 0.0:
        # A straight (collinear) corner has no arc: the sharp vertex stays.
        return None
    half = abs(turn) * 0.5
    tangent = radius * math.tan(half)
    if tangent > 0.5 * la or tangent > 0.5 * lb:
        raise ValueError(
            "FilletPolyline: the radius exceeds the recorded corner span"
        )
    t_in = (cur[0] - ux * tangent, cur[1] - uy * tangent, 0.0)
    t_out = (cur[0] + wx * tangent, cur[1] + wy * tangent, 0.0)
    bxn, byn = wx - ux, wy - uy
    bl = math.hypot(bxn, byn)
    if bl == 0.0:
        raise ValueError("FilletPolyline: a corner has no interior bisector")
    bxn, byn = bxn / bl, byn / bl
    distance = radius / math.cos(half)
    center = (cur[0] + bxn * distance, cur[1] + byn * distance, 0.0)
    # `Edge.make_arc` sweeps CCW about `+normal`; a positive turn is CCW and a
    # negative turn is the same arc swept CCW about `-normal`.
    if turn > 0.0:
        normal = (0.0, 0.0, 1.0)
        start = math.degrees(math.atan2(t_in[1] - center[1], t_in[0] - center[0]))
        end = start + math.degrees(turn)
    else:
        normal = (0.0, 0.0, -1.0)
        start = math.degrees(
            math.atan2(-(t_in[1] - center[1]), t_in[0] - center[0])
        )
        end = start + math.degrees(-turn)
    arc = Edge.make_arc(center, radius, normal, (1.0, 0.0, 0.0), start, end)
    return {"in": t_in, "out": t_out, "arc": arc}


def _fillet_arc_3d(prev, cur, nxt, radius, span_check=True):
    """The tangent arc at a corner of a 3-D polyline, in the plane of the two
    segments: the centre is on the interior bisector at ``radius / cos(turn/2)``,
    the tangent points are ``radius * tan(turn/2)`` from the corner, and the
    arc sweeps ``turn`` counter-clockwise about ``u x w``."""
    a = _vsub(cur, prev)
    b = _vsub(nxt, cur)
    la = _vlen(a)
    lb = _vlen(b)
    if la == 0.0 or lb == 0.0:
        raise ValueError("FilletPolyline: a corner repeats an adjacent point")
    u = tuple(c / la for c in a)
    w = tuple(c / lb for c in b)
    cross = _vcross(u, w)
    sin_turn = _vlen(cross)
    cos_turn = sum(u[i] * w[i] for i in range(3))
    if sin_turn == 0.0:
        if cos_turn > 0.0:
            return None
        raise ValueError("FilletPolyline: a corner reverses direction")
    turn = math.atan2(sin_turn, cos_turn)
    half = 0.5 * turn
    tangent = radius * math.tan(half)
    if span_check and (tangent > 0.5 * la or tangent > 0.5 * lb):
        raise ValueError("FilletPolyline: the radius exceeds the recorded corner span")
    t_in = tuple(cur[i] - u[i] * tangent for i in range(3))
    t_out = tuple(cur[i] + w[i] * tangent for i in range(3))
    bis = _vnormalize(tuple(w[i] - u[i] for i in range(3)))
    distance = radius / math.cos(half)
    center = tuple(cur[i] + bis[i] * distance for i in range(3))
    normal = tuple(c / sin_turn for c in cross)
    x_dir = _vnormalize(_vsub(t_in, center))
    arc = Edge.make_arc(center, radius, normal, x_dir, 0.0, math.degrees(turn))
    return {"in": t_in, "out": t_out, "arc": arc}


def FilletPolyline(*points, radius, close=False, **kwargs):
    """build123d ``FilletPolyline(points, radius=..., close=...)`` -- a
    polyline whose corners are replaced by exact tangent arcs.

    A polyline with arc-filleted corners decomposes EXACTLY into line-arc-line
    chains: every piece is a landed carrier (``Line`` and the exact ``Arc``
    conic). The radius semantics are the build123d ``fillet_2d`` call-site
    convention -- each corner is trimmed to the tangent points of a radius
    ``radius`` arc, and ``radius == 0`` keeps a sharp vertex. The recorded
    ``Wire`` is the exact decomposition; the consuming arm either answers it
    (the landed line+arc ``profile_loop``) or refuses typed, never flattened.
    """
    if kwargs:
        option = sorted(kwargs)[0]
        _refuse(
            "a FilletPolyline option is not answered exactly by a "
            "kernel-engine row: " + option,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="FilletPolyline",
            carrier="fillet_polyline",
            phase="authoring",
        )
    pts = [_point3(point) for point in points]
    if len(pts) < 2:
        raise ValueError("FilletPolyline requires two or more points")
    if close and pts[-1] == pts[0]:
        pts.pop()
    n = len(pts)
    if n < 2:
        raise ValueError("FilletPolyline requires two or more points")
    if isinstance(radius, (int, float)):
        radii = [float(radius)] * n
    else:
        radii = [float(value) for value in radius]
    if any(value < 0.0 for value in radii):
        raise ValueError("FilletPolyline radius must be non-negative")

    fillets = {}
    for i in range(n):
        if not close and (i == 0 or i == n - 1):
            continue
        prev = pts[i - 1]
        nxt = pts[(i + 1) % n] if close else pts[i + 1]
        r = radii[i] if close else radii[i - 1]
        if r == 0.0:
            fillets[i] = None
            continue
        fillets[i] = _fillet_arc(prev, pts[i], nxt, r)

    edges = []
    if close:
        for i in range(n):
            previous = fillets.get((i - 1) % n)
            current = fillets.get(i)
            start = previous["out"] if previous else pts[(i - 1) % n]
            end = current["in"] if current else pts[i]
            edges.append(Edge.make_line(start, end))
            if current:
                edges.append(current["arc"])
    else:
        first = fillets.get(1)
        edges.append(Edge.make_line(pts[0], first["in"] if first else pts[1]))
        for i in range(1, n - 1):
            current = fillets.get(i)
            if current:
                edges.append(current["arc"])
            following = fillets.get(i + 1)
            start = current["out"] if current else pts[i]
            end = following["in"] if following else pts[n - 1]
            edges.append(Edge.make_line(start, end))
    return Wire(edges)


def make_hull(*args, **kwargs):
    """build123d ``make_hull(edges)`` over coplanar CIRCLES: the convex hull
    of the disks, bounded by exact outer bitangent segments and the circle
    arcs between their tangent points (suspension_rear lobe plates). Any
    other input refuses typed."""
    edges = []
    for arg in args:
        if isinstance(arg, (list, tuple)):
            edges.extend(arg)
        elif isinstance(arg, Wire):
            edges.extend(arg.edges)
        else:
            edges.append(arg)
    if not edges or any(getattr(e, "kind", None) != "circle" for e in edges):
        _refuse("make_hull: a convex hull of anything but coplanar circles is not a kernel-engine row")
    n = _vnormalize(edges[0].normal.to_tuple())
    origin = edges[0].center.to_tuple()
    frame = _Plane2D(origin, n)
    disks = []
    for e in edges:
        if abs(abs(_vdot(_vnormalize(e.normal.to_tuple()), n)) - 1.0) > 1e-12 or abs(
            _vdot(_vsub(e.center.to_tuple(), origin), n)
        ) > 1e-9 * (1.0 + _vlen(origin)):
            _refuse("make_hull: the circles are not coplanar")
        disks.append((frame.to2(e.center.to_tuple()), _num(e.radius)))
    loop = _disk_hull(disks)
    out = []
    for item in loop:
        if item[0] == "line":
            out.append(Line(frame.to3(item[1]), frame.to3(item[2])))
        else:
            _, c, r, a0, a1 = item
            out.append(Edge.make_arc(frame.to3(c), r, n, frame.ex, math.degrees(a0), math.degrees(a1)))
    return make_face(Wire(out))


def _edge_ends(edge):
    a, b = edge.position_at(0.0), edge.position_at(1.0)
    return a.to_tuple(), b.to_tuple()


def _wire_walk(edges):
    """``(edge, reversed, length)`` in ring order: each edge is walked from
    the end the previous one stopped at (within the S9a scale)."""
    out = []
    at = None
    for i, edge in enumerate(edges):
        a, b = _edge_ends(edge)
        if at is None:
            nxt = _edge_ends(edges[1]) if len(edges) > 1 else (b, a)
            rev = min(_vlen(_vsub(a, nxt[0])), _vlen(_vsub(a, nxt[1]))) < min(
                _vlen(_vsub(b, nxt[0])), _vlen(_vsub(b, nxt[1])))
        else:
            rev = _vlen(_vsub(b, at)) < _vlen(_vsub(a, at))
        out.append((edge, rev, edge.length))
        at = a if rev else b
    return out


class _Plane2D:
    """A deterministic in-plane frame for planar-region arithmetic."""

    def __init__(self, origin, normal):
        self.o = tuple(origin)
        self.n = tuple(normal)
        self.ex = _perp_any(self.n)
        self.ey = _vnormalize(_vcross(self.n, self.ex))

    def to2(self, p):
        d = _vsub(p, self.o)
        return (_vdot(d, self.ex), _vdot(d, self.ey))

    def to3(self, q):
        return tuple(self.o[i] + q[0] * self.ex[i] + q[1] * self.ey[i] for i in range(3))


def _disk_hull(disks):
    """The CCW boundary of the convex hull of disks ``(center2, r)``:
    ``("line", p, q)`` outer bitangents and ``("arc", c, r, a0, a1)`` CCW
    arcs (radians, a1 > a0). Brute force over ordered pairs (the corpus
    hulls 3-6 lobes): the bitangent i->j with outward normal m satisfies
    m.(cj - ci) = ri - rj, and is on the hull iff every disk lies on its
    inner side."""
    kept = []
    for i, (ci, ri) in enumerate(disks):
        inside = any(
            j != i and math.hypot(ci[0] - cj[0], ci[1] - cj[1]) + ri <= rj + 1e-12
            and (math.hypot(ci[0] - cj[0], ci[1] - cj[1]) + ri < rj or j < i)
            for j, (cj, rj) in enumerate(disks)
        )
        if not inside:
            kept.append((ci, ri))
    if len(kept) == 1:
        (c, r), = kept
        return [("arc", c, r, 0.0, math.pi), ("arc", c, r, math.pi, 2.0 * math.pi)]
    scale = max(1.0, max(abs(c[0]) + abs(c[1]) + r for c, r in kept))
    tangents = {}
    for i, (ci, ri) in enumerate(kept):
        for j, (cj, rj) in enumerate(kept):
            if i == j:
                continue
            dx, dy = cj[0] - ci[0], cj[1] - ci[1]
            dist = math.hypot(dx, dy)
            if dist <= abs(ri - rj):
                continue
            alpha = math.atan2(dy, dx) - math.acos((ri - rj) / dist)
            m = (math.cos(alpha), math.sin(alpha))
            level = m[0] * ci[0] + m[1] * ci[1] + ri
            if all(m[0] * ck[0] + m[1] * ck[1] + rk <= level + 1e-9 * scale for ck, rk in kept):
                tangents[i] = (j, alpha)
    if len(tangents) < 2:
        _refuse("make_hull: the disk hull is degenerate")
    start = next(iter(tangents))
    loop, at, seen = [], start, set()
    while at not in seen:
        seen.add(at)
        j, alpha = tangents[at]
        ci, ri = kept[at]
        cj, rj = kept[j]
        p = (ci[0] + ri * math.cos(alpha), ci[1] + ri * math.sin(alpha))
        q = (cj[0] + rj * math.cos(alpha), cj[1] + rj * math.sin(alpha))
        loop.append(("line", p, q))
        if j not in tangents:
            _refuse("make_hull: the disk hull does not close")
        beta = tangents[j][1]
        a0, a1 = alpha, beta
        while a1 <= a0:
            a1 += 2.0 * math.pi
        if a1 - a0 > 1e-12:
            loop.append(("arc", cj, rj, a0, a1))
        at = j
    if at != start:
        _refuse("make_hull: the disk hull does not close")
    return loop


class _Align:
    """build123d ``Align`` -- placement metadata (MIN/CENTER/MAX).

    The primitives (Box, Cylinder, Cone) shift by it as build123d does
    (`_aligned`); the corpus passes it as an ``align=`` keyword.
    """

    __slots__ = ()
    MIN = "min"
    CENTER = "center"
    MAX = "max"


Align = _Align()


def Polyline(*points, close=False, **kwargs):
    """build123d ``Polyline`` -- a chain of straight profile edges.

    The recorded carrier is the exact line loop through the recorded points
    (each consecutive pair one ``Edge``); ``close=True`` appends the closing
    segment when the chain does not already return to its start. A two-point
    chain stays the landed single ``Edge``; a longer chain is the recorded
    ``Wire`` the loft/revolve/extrude loops consume. No point is dropped or
    approximated.
    """
    pts = [_point3(point) for point in points]
    if len(pts) < 2:
        raise ValueError("a polyline needs at least two points")
    edges = [Edge.make_line(pts[i], pts[i + 1]) for i in range(len(pts) - 1)]
    if close and pts[-1] != pts[0]:
        edges.append(Edge.make_line(pts[-1], pts[0]))
    if len(edges) == 1:
        return edges[0]
    return Wire(edges)


def Polygon(*points, **kwargs):
    """build123d ``Polygon`` -- a closed polyline profile (data row); the
    points may also come as one list."""
    if len(points) == 1 and isinstance(points[0], (list, tuple)) and points[0] and not isinstance(
        points[0][0], (int, float)
    ):
        points = tuple(points[0])
    pts = [_point3(p) for p in points]
    if len(pts) < 3:
        _refuse("a polygon profile needs at least three points")
    return Wire([Edge.make_line(pts[i], pts[(i + 1) % len(pts)]) for i in range(len(pts))])


class _EdgeList(list):
    """A wire's or face's edge list; build123d spells it as a call too
    (``wire.edges()``), so calling the list returns it."""

    def __call__(self):
        return self


def _edge_endpoints(edge):
    if getattr(edge, "kind", None) in ("circle", "ellipse"):
        return None
    p0 = getattr(edge, "p0", None)
    p1 = getattr(edge, "p1", None)
    if p0 is None or p1 is None:
        return None
    return (p0.to_tuple(), p1.to_tuple())


def _pts_close(a, b, tol=1e-5):
    return abs(a[0] - b[0]) <= tol and abs(a[1] - b[1]) <= tol and abs(a[2] - b[2]) <= tol


def _chain_wire_edges(edges):
    """Orient and chain edges head-to-tail like OCC ``BRepBuilderAPI_MakeWire``."""
    if len(edges) < 2:
        return edges
    if any(_edge_endpoints(e) is None for e in edges):
        return edges
    already = True
    for i in range(len(edges) - 1):
        _, e0 = _edge_endpoints(edges[i])
        s1, _ = _edge_endpoints(edges[i + 1])
        if not _pts_close(e0, s1):
            already = False
            break
    if already:
        return edges
    remaining = list(edges)
    first = remaining.pop(0)
    s0, e0 = _edge_endpoints(first)
    if not any(_pts_close(e0, _edge_endpoints(r)[0]) or _pts_close(e0, _edge_endpoints(r)[1]) for r in remaining):
        if any(_pts_close(s0, _edge_endpoints(r)[0]) or _pts_close(s0, _edge_endpoints(r)[1]) for r in remaining):
            first = _reverse_edge(first)
            s0, e0 = _edge_endpoints(first)
    chained = [first]
    cur_end = e0
    while remaining:
        matched = None
        for idx, cand in enumerate(remaining):
            cs, ce = _edge_endpoints(cand)
            if _pts_close(cur_end, cs):
                matched = (idx, cand, ce)
                break
            if _pts_close(cur_end, ce):
                matched = (idx, _reverse_edge(cand), cs)
                break
        if matched is None:
            return edges
        idx, oriented, cur_end = matched
        remaining.pop(idx)
        chained.append(oriented)
    return chained


class Wire:
    """build123d ``Wire``: an ordered list of curve carriers."""

    __slots__ = ("_edges",)

    @property
    def edges(self):
        return self._edges

    @edges.setter
    def edges(self, value):
        self._edges = _EdgeList(value)

    def faces(self):
        """build123d sketches (``Polygon``) are faces; a closed wire answers
        its planar face."""
        return [Face(self)]

    def face(self):
        return Face(self)

    @classmethod
    def make_polygon(cls, points, close=True):
        """build123d ``Wire.make_polygon(points, close)``: straight edges
        through ``points``; ``close`` adds the closing edge."""
        pts = [_point3(p) for p in points]
        if len(pts) < 2:
            raise ValueError("a polygon wire needs at least two points")
        edges = [Edge.make_line(pts[i], pts[i + 1]) for i in range(len(pts) - 1)]
        if close and pts[-1] != pts[0]:
            edges.append(Edge.make_line(pts[-1], pts[0]))
        return cls(edges)

    @classmethod
    def make_polyline(cls, points, close=False):
        return cls.make_polygon(points, close=close)

    def __init__(self, edges):
        flat = []
        for edge in edges:
            if isinstance(edge, Wire):
                flat.extend(edge.edges)
            else:
                flat.append(edge)
        self.edges = _chain_wire_edges(flat)

    @property
    def wrapped(self):
        # An OCC probe of a kernel-engine wire row cannot be served: refuse
        # typed, never pass `None` into OCP. In dry trace the probe is answered
        # from the declared carrier instead.
        _trace_op("obox", (self,))
        if _dry_trace_active():
            return _certified_bbox_carrier(_DECLARED_SKIP_BBOX).wrapped
        _refuse(
            "an OCC probe of a kernel-engine row is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="probe",
            carrier="occ_probe",
            phase="extraction",
        )
        return None

    def __iter__(self):
        return iter(self.edges)

    def __len__(self):
        return len(self.edges)

    def __add__(self, other):
        if isinstance(other, Wire):
            return Wire(self.edges + other.edges)
        if isinstance(other, Edge):
            return Wire(self.edges + [other])
        if isinstance(other, (Face, _PrismBoolean, list, tuple)):
            return Face(self).__add__(other)
        return NotImplemented

    def __sub__(self, other):
        return Face(self).__sub__(other)

    def __and__(self, other):
        return Face(self).__and__(other)

    def __repr__(self):
        return f"Wire({len(self.edges)} edges)"

    @property
    def length(self):
        """The exact total length (line/arc edges)."""
        return sum(edge.length for edge in self.edges)

    def __matmul__(self, t):
        return self.position_at(t)

    def position_at(self, t):
        """The point at normalized arc length ``t`` along the wire, walking a
        closed loop in ring order (each edge oriented by the running end)."""
        ring = _wire_walk(self.edges)
        total = sum(length for _edge, _rev, length in ring)
        target = (_num(t) % 1.0) * total if total > 0.0 else 0.0
        run = 0.0
        for edge, rev, length in ring:
            if run + length >= target or edge is ring[-1][0]:
                local = 0.0 if length == 0.0 else (target - run) / length
                return edge.position_at(1.0 - local if rev else local)
            run += length
        return ring[0][0].position_at(0.0)


class Face:
    """build123d ``Face``: a planar region bounded by one wire (data only).

    A face records its boundary edges in the coordinate space it occupies; a
    ``Plane``/``Location`` multiplication (``plane * face``) transforms the
    boundary points (data), so a face placed by an authoring frame sits at its
    world location and ``extrude``/``loft``/``revolve`` read it from there."""

    __slots__ = ("_edges", "wire", "label", "color", "_occ", "contours", "_normal", "_coons_curves")

    @property
    def edges(self):
        return self._edges

    @edges.setter
    def edges(self, value):
        self._edges = _EdgeList(value)

    def face(self):
        return self

    def moved(self, loc):
        """build123d ``Face.moved(location)``: the placed copy."""
        return loc * self

    def locate(self, loc):
        return loc * self

    def __init__(self, obj=None, *args, **kwargs):
        self.label = ""
        self.color = None
        self._occ = None
        self._coons_curves = None
        if isinstance(obj, Wire):
            self.wire = obj
            self.edges = list(obj.edges)
        elif isinstance(obj, Face):
            self.wire = obj.wire
            self.edges = list(obj.edges)
            self.contours = [list(ring) for ring in obj.contours]
            self._normal = getattr(obj, "_normal", None)
            self._coons_curves = getattr(obj, "_coons_curves", None)
            return
        elif obj is None and args and isinstance(args[0], Wire):
            self.wire = args[0]
            self.edges = list(args[0].edges)
        elif obj is None:
            self.wire = Wire([])
            self.edges = []
        else:
            _refuse(
                "this Face form is not a census carrier",
                code="E_NOT_A_KERNEL_ROW",
                verb="face",
                carrier="face_data_row",
                phase="authoring",
            )
        # A single recorded boundary is the landed single-ring section; a
        # planar profile boolean replaces `contours` with the outer + hole
        # rings (the multi-contour section).
        self.contours = [self.edges]
        self._normal = _local_xy_normal(self.edges)

    @classmethod
    def make_surface(cls, exterior, surface_points=None, interior_wires=None):
        """build123d ``Face.make_surface(wire)``: the planar face a closed
        wire bounds; ``interior_wires`` are its holes. Non-planar fills
        (``surface_points``) are not recorded carriers."""
        if surface_points:
            _refuse("a non-planar make_surface fill is not a kernel-engine row")
        if not isinstance(exterior, Wire):
            exterior = Wire(list(exterior))
        if interior_wires:
            return make_face(exterior, *interior_wires)
        return cls(exterior)

    @classmethod
    def make_surface_patch(cls, exterior_edges, tol=1.0e-6):
        """build123d ``Face.make_surface_patch(edges)``: a 4-sided Coons
        surface patch bounded by four compatible boundary edges."""
        edges = list(exterior_edges.edges if isinstance(exterior_edges, Wire) else exterior_edges)
        if len(edges) != 4:
            _refuse("Coons surface patch requires exactly four boundary edges")
        c0, c1, d0, d1 = _orient_coons_four_edges(edges, tol=tol)
        face = cls(Wire(edges))
        face._coons_curves = (c0, c1, d0, d1, float(tol))
        return face

    def wires(self):
        """build123d ``Face.wires()``: the outer contour then each hole."""
        return [Wire(list(ring)) for ring in self.contours]

    def faces(self):
        """The face selection of a recorded planar region.

        The drop-in records a planar region as ONE face, so the selection is
        the carrier itself: the corpus's `(plane * make_face(wire)).faces()[0]`
        idiom reads the section face back for `loft`. The selection is
        iterable and indexable, exactly as the corpus consumes it."""
        return [self]

    def vertices(self):
        """The recorded boundary vertices of the section, as data rows.

        A recorded edge answers its defining samples (a line its endpoints, a
        spline its control samples); an exact conic edge (circle/ellipse/arc)
        records no polyline samples and contributes nothing. Data only -- the
        consuming arm answers the exact carrier or refuses typed, never an
        untyped attribute failure."""
        out = _VertexSelection()
        out._face = self
        seen = set()
        for edge in self.edges:
            for point in getattr(edge, "points", None) or []:
                key = (point.x, point.y, point.z)
                if key not in seen:
                    seen.add(key)
                    out.append(point)
        return out

    def _profile_boolean(self, other, verb):
        """Record a planar two-contour section (the corpus's `Circle(a) -
        Circle(b)` annular profile).

        The landed section representation is one or more oriented rings: the
        outer boundary is this face's boundary and the tool boundary is the
        hole. Contour correspondence and nesting (the tool ring strictly inside
        the outer ring, no crossings) are validated here as data. A strictly
        nested pair records the landed multi-contour section (the existing
        fast path). A coplanar NON-nested pair (a crossing cut that splits the
        outer region, or a tool ring outside the outer boundary) records the
        planar region as the corresponding prism BooleanOp -- extrusion
        commutes with the planar boolean for a straight prism -- so the
        kernel certifies `prism(A) op prism(B)` through the landed funnel;
        there is still no 2D boolean machinery here. Anything the recording
        arm cannot express (a multi-contour sketch, a non-coplanar or
        degenerate tool) refuses typed with `E_NESTING_INVALID`."""
        _trace_op(verb, (self, other))
        if _dry_trace_active():
            # BC-SHIM-2A: the planar profile boolean is recorded and skipped
            # like every other boolean verb; the region algebra stays data.
            return _SkipMarker(verb)
        mode = _REGION_BOOLEAN_MODES.get(verb)
        if isinstance(other, (list, tuple)):
            result = self
            for item in other:
                if mode == "union":
                    result = result + item
                elif mode == "subtract":
                    result = result - item
                else:
                    result = result & item
            return result
        if isinstance(other, Wire):
            other = Face(other)
        if mode is None or not isinstance(other, (Face, _PrismBoolean)):
            _refuse(
                "a planar profile boolean outside the recorded two-contour section "
                "is not a kernel-engine row",
                code="E_UNSUPPORTED_ENVELOPE",
                verb=verb,
                carrier="face_boolean",
                phase="admission",
            )
        if isinstance(other, _PrismBoolean):
            n = getattr(self, "_normal", None)
            base_rings = [_oriented_ring(r, n) for r in self.contours]
            base_pb = (
                _PrismBoolean(base_rings, "subtract", normal=n)
                if len(base_rings) > 1
                else _PrismBoolean(base_rings, mode, normal=n)
            )
            return base_pb._extend(other, mode)
        outer = [list(ring) for ring in self.contours]
        inner = [list(ring) for ring in other.contours]
        if mode == "subtract" and len(outer) == 1 and len(inner) == 1:
            scalloped = _region_minus_circle(outer[0], inner[0])
            if scalloped is not None:
                scalloped._normal = getattr(self, "_normal", None)
                return scalloped
        if mode == "subtract" and len(outer) >= 2 and len(inner) == 1:
            # A further cut of a section that already has holes (the corpus's
            # `RectangleRounded - Circle` repeated per bolt hole). A tool ring
            # strictly inside the outer ring and disjoint from every existing
            # hole is one more hole of the same landed multi-contour section;
            # any other placement records the prism BooleanOp over all the
            # contours (prism(outer) minus prism(each ring)).
            if _contour_encloses(outer[0], inner[0]) and all(
                _contours_disjoint(hole, inner[0]) for hole in outer[1:]
            ):
                result = Face.__new__(Face)
                result.label = ""
                result.color = None
                result._occ = None
                result.edges = list(outer[0])
                result.wire = Wire(result.edges)
                result.contours = outer + [list(inner[0])]
                result._normal = getattr(self, "_normal", None)
                return result
            planes = [_contour_plane(ring) for ring in outer + inner]
            if all(plane is not None for plane in planes):
                (n0, d0) = planes[0]
                if all(
                    abs(abs(_vdot(n0, n)) - 1.0) <= 1e-9
                    and abs(abs(d) - abs(d0)) <= 1e-9 * (1.0 + abs(d0))
                    for (n, d) in planes[1:]
                ):
                    n = getattr(self, "_normal", None)
                    return _PrismBoolean([_oriented_ring(r, n) for r in outer + inner], mode, normal=n)
        if len(outer) > 1 and len(inner) == 1 and mode in ("union", "intersect"):
            planes = [_contour_plane(ring) for ring in outer + inner]
            if all(plane is not None for plane in planes):
                (n0, d0) = planes[0]
                if all(
                    abs(abs(_vdot(n0, n)) - 1.0) <= 1e-9
                    and abs(abs(d) - abs(d0)) <= 1e-9 * (1.0 + abs(d0))
                    for (n, d) in planes[1:]
                ):
                    n = getattr(self, "_normal", None)
                    pb = _PrismBoolean([_oriented_ring(r, n) for r in outer], "subtract", normal=n)
                    return pb._extend(other, mode)
        if len(outer) != 1 or len(inner) != 1:
            n = getattr(self, "_normal", None)
            ni = getattr(other, "_normal", None)
            base_pb = (
                _PrismBoolean([_oriented_ring(r, n) for r in outer], "subtract", normal=n)
                if len(outer) > 1
                else _PrismBoolean([_oriented_ring(outer[0], n)], mode, normal=n)
            )
            rhs_pb = (
                _PrismBoolean([_oriented_ring(r, ni) for r in inner], "subtract", normal=ni)
                if len(inner) > 1
                else other
            )
            return base_pb._extend(rhs_pb, mode)
        nested = _contour_encloses(outer[0], inner[0])
        if mode == "subtract" and nested:
            # The nested fast path is untouched: a strictly-nested cut is the
            # landed two-contour section (the annulus) with bit-identical
            # recorded rows.
            result = Face.__new__(Face)
            result.label = ""
            result.color = None
            result._occ = None
            result.edges = list(outer[0])
            result.wire = Wire(result.edges)
            result.contours = [list(outer[0]), list(inner[0])]
            result._normal = getattr(self, "_normal", None)
            return result
        # The widened route: a coplanar crossing/outside cut, or any fuse /
        # intersect, is recorded as the prism BooleanOp. Non-coplanar or
        # degenerate contours stay typed refusals -- the widening admits
        # crossing/outside rings, it does not admit guessing.
        outer_plane = _contour_plane(outer[0])
        inner_plane = _contour_plane(inner[0])
        if outer_plane is None or inner_plane is None:
            _refuse(
                "a planar profile boolean with a degenerate contour is not a "
                "kernel-engine row",
                code="E_NESTING_INVALID",
                verb=verb,
                carrier="face_boolean",
                phase="admission",
            )
        (no, do), (ni, di) = outer_plane, inner_plane
        if abs(abs(_vdot(no, ni)) - 1.0) > 1e-9 or abs(do - di) > 1e-9 * (
            1.0 + abs(do)
        ):
            _refuse(
                "a planar profile boolean whose contours are not coplanar is "
                "not a kernel-engine row",
                code="E_NESTING_INVALID",
                verb=verb,
                carrier="face_boolean",
                phase="admission",
            )
        n = getattr(self, "_normal", None)
        return _PrismBoolean(
            [_oriented_ring(outer[0], n), _oriented_ring(inner[0], n)], mode, normal=n
        )

    def __sub__(self, other):
        return self._profile_boolean(other, "cut")

    def __and__(self, other):
        return self._profile_boolean(other, "intersect")

    def __add__(self, other):
        return self._profile_boolean(other, "fuse")

    def _occ_face(self):
        """The recorded boundary replayed into the installed OCC kernel.

        The recorded edges ARE the carrier's defining data (line endpoints,
        spline samples, exact conics), so replaying them into OCC is
        marshalling, never invented geometry. The probe (`surfaces.bbox` ->
        `BRepBndLib.Add_s`) then bounds the B-spline control net -- the
        documented control-net ENCLOSURE the corpus tolerates."""
        if self._occ is None:
            self._occ = _occ_face(self.contours)
        return self._occ

    @property
    def wrapped(self):
        # The corpus's `surfaces.bbox` probe needs a real OCC shape to call
        # `BRepBndLib.Add_s`. The recorded boundary is replayed into the
        # installed OCC kernel so the probe is served from the carrier's own
        # defining data; an edge outside the recorded vocabulary refuses typed.
        _trace_op("obox", (self,))
        return self._occ_face().wrapped

    @property
    def area(self):
        """The exact area of the recorded planar region (OCC-evaluated)."""
        _trace_op("volume", (self,))
        return float(self._occ_face().area)

    def bounding_box(self):
        """The carrier-derived enclosure of the recorded boundary.

        `BRepBndLib.Add_s` bounds the B-spline control net (the documented
        N>2 control-net enclosure); OCC parity with the executor's own
        enclosure is a diagnostic, never a gate."""
        _trace_op("bbox", (self,))
        return _occ_bounding_box(self._occ_face())

    def __iter__(self):
        return iter(self.edges)

    def __repr__(self):
        return f"Face({len(self.edges)} edges)"


def _contour_samples(edges, count=64):
    """Sample one recorded contour as planar 3-D points (data only).

    A single circle/ellipse edge samples its exact conic; a line/spline
    boundary samples its recorded vertices. The samples serve the nesting
    validation (no geometry is invented)."""
    if len(edges) == 1 and edges[0].kind == "circle":
        edge = edges[0]
        n = _vnormalize(edge.normal.to_tuple())
        u = _perp_any(n)
        v = _vcross(n, u)
        c = edge.center.to_tuple()
        out = []
        for k in range(count):
            theta = 2.0 * math.pi * k / count
            out.append(
                (
                    c[0] + edge.radius * (math.cos(theta) * u[0] + math.sin(theta) * v[0]),
                    c[1] + edge.radius * (math.cos(theta) * u[1] + math.sin(theta) * v[1]),
                    c[2] + edge.radius * (math.cos(theta) * u[2] + math.sin(theta) * v[2]),
                )
            )
        return out
    if len(edges) == 1 and edges[0].kind == "ellipse":
        edge = edges[0]
        n = _vnormalize(edge.normal.to_tuple())
        u = _vnormalize(edge.x_dir.to_tuple())
        v = _vcross(n, u)
        c = edge.center.to_tuple()
        out = []
        for k in range(count):
            theta = 2.0 * math.pi * k / count
            ct, st = math.cos(theta), math.sin(theta)
            out.append(
                (
                    c[0] + edge.x_radius * ct * u[0] + edge.y_radius * st * v[0],
                    c[1] + edge.x_radius * ct * u[1] + edge.y_radius * st * v[1],
                    c[2] + edge.x_radius * ct * u[2] + edge.y_radius * st * v[2],
                )
            )
        return out
    out = []
    for edge in edges:
        for point in edge.points:
            out.append(point.to_tuple())
    return out


def _contour_contains(edges, point):
    """Whether `point` lies strictly inside one recorded contour (data only)."""
    if len(edges) == 1 and edges[0].kind == "circle":
        edge = edges[0]
        c = edge.center.to_tuple()
        d = _vsub(point, c)
        radial = _vsub(d, _vscaled(_vnormalize(edge.normal.to_tuple()),
                                  _vdot(d, _vnormalize(edge.normal.to_tuple()))))
        return _vlen(radial) < edge.radius
    if len(edges) == 1 and edges[0].kind == "ellipse":
        edge = edges[0]
        c = edge.center.to_tuple()
        n = _vnormalize(edge.normal.to_tuple())
        u = _vnormalize(edge.x_dir.to_tuple())
        v = _vcross(n, u)
        d = _vsub(point, c)
        x = _vdot(d, u) / edge.x_radius
        y = _vdot(d, v) / edge.y_radius
        return (x * x + y * y) < 1.0
    # A line/spline boundary: project into its own plane and use the even-odd
    # ray crossing on the recorded vertices.
    samples = _contour_samples(edges)
    if len(samples) < 3:
        return False
    # The ring's Newell normal: consecutive samples repeat each shared
    # vertex, so the first three points can coincide.
    nx = ny = nz = 0.0
    for i, a in enumerate(samples):
        b = samples[(i + 1) % len(samples)]
        nx += (a[1] - b[1]) * (a[2] + b[2])
        ny += (a[2] - b[2]) * (a[0] + b[0])
        nz += (a[0] - b[0]) * (a[1] + b[1])
    if nx * nx + ny * ny + nz * nz <= 0.0:
        return False
    n = _vnormalize((nx, ny, nz))
    u = _perp_any(n)
    v = _vcross(n, u)
    poly = [(_vdot(p, u), _vdot(p, v)) for p in samples]
    q = (_vdot(point, u), _vdot(point, v))
    inside = False
    j = len(poly) - 1
    for i in range(len(poly)):
        a = poly[i]
        b = poly[j]
        if (a[1] > q[1]) != (b[1] > q[1]):
            x = (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0]
            if q[0] < x:
                inside = not inside
        j = i
    return inside


def _contour_encloses(outer, inner):
    """Whether the inner contour lies strictly inside the outer contour with no
    crossing (the annulus nesting condition, exact for the recorded conics)."""
    samples = _contour_samples(inner)
    if not samples:
        return False
    for point in samples:
        if not _contour_contains(outer, point):
            return False
    return True


def _region_minus_circle(ring, tool):
    """A single-contour planar region (line/arc boundary) minus one CIRCLE
    that crosses the boundary at exactly two points: the boundary outside the
    circle plus the circle arc inside the region (suspension_rear scallops
    cut into a lobe hull). Exact intersections (line x circle quadratic,
    circle x circle). ``None`` for any other configuration (the caller's
    landed routes then answer)."""
    if len(tool) != 1 or tool[0].kind != "circle" or not ring:
        return None
    if any(edge.kind not in ("line", "arc") for edge in ring):
        return None
    circle = tool[0]
    n = _vnormalize(circle.normal.to_tuple())
    frame = _Plane2D(circle.center.to_tuple(), n)
    R = _num(circle.radius)
    hits = []  # (edge index, local t, point2)
    for k, edge in enumerate(ring):
        for t in _circle_crossings(edge, frame, R):
            hits.append((k, t))
    if len(hits) != 2:
        return None
    hits.sort()
    (k0, t0), (k1, t1) = hits
    p0 = ring[k0].position_at(t0).to_tuple()
    p1 = ring[k1].position_at(t1).to_tuple()
    # The loop from hit0 to hit1 (forward) and from hit1 back to hit0.
    if k0 == k1:
        # Both crossings on one edge (a scallop cut into one hull side).
        head, rest = _split_edge(ring[k0], t0)
        middle, tail = _split_edge(rest, (t1 - t0) / (1.0 - t0))
        forward = [middle]
        backward = [tail] + list(ring[k0 + 1:]) + list(ring[:k0]) + [head]
    else:
        pieces0 = _split_edge(ring[k0], t0)
        pieces1 = _split_edge(ring[k1], t1)
        forward = [pieces0[1]] + list(ring[k0 + 1:k1]) + [pieces1[0]]
        backward = [pieces1[1]] + list(ring[k1 + 1:]) + list(ring[:k0]) + [pieces0[0]]
    center2 = (0.0, 0.0)

    def outside(edges):
        probe = edges[len(edges) // 2].position_at(0.5).to_tuple()
        q = frame.to2(probe)
        return math.hypot(q[0], q[1]) > R

    keep = forward if outside(forward) else backward
    if outside(forward) == outside(backward):
        return None
    a0 = math.atan2(*reversed(frame.to2(p0)))
    a1 = math.atan2(*reversed(frame.to2(p1)))
    ends = sorted([a0, a1])
    lo, hi = ends
    cand = [(lo, hi), (hi, lo + 2.0 * math.pi)]
    arc = None
    for s0, s1 in cand:
        mid = 0.5 * (s0 + s1)
        probe = frame.to3((R * math.cos(mid), R * math.sin(mid)))
        if _contour_contains(ring, probe):
            arc = Edge.make_arc(frame.to3(center2), R, n, frame.ex, math.degrees(s0), math.degrees(s1))
            break
    if arc is None:
        return None
    face = make_face(Wire(keep + [arc]))
    return face


def _circle_crossings(edge, frame, R):
    """Parameters in (0, 1) where a line/arc edge crosses the circle of
    radius ``R`` about ``frame``'s origin (in the frame's plane)."""
    out = []
    if edge.kind == "line":
        a = frame.to2(edge.p0.to_tuple())
        b = frame.to2(edge.p1.to_tuple())
        d = (b[0] - a[0], b[1] - a[1])
        qa = d[0] * d[0] + d[1] * d[1]
        qb = 2.0 * (a[0] * d[0] + a[1] * d[1])
        qc = a[0] * a[0] + a[1] * a[1] - R * R
        disc = qb * qb - 4.0 * qa * qc
        if qa > 0.0 and disc > 0.0:
            for sgn in (-1.0, 1.0):
                t = (-qb + sgn * math.sqrt(disc)) / (2.0 * qa)
                if 1e-12 < t < 1.0 - 1e-12:
                    out.append(t)
        return out
    # arc: circle-circle intersection, then the arc's own angle span
    c = frame.to2(edge.center.to_tuple())
    r = edge.radius
    d = math.hypot(c[0], c[1])
    if d == 0.0 or d > R + r or d < abs(R - r):
        return out
    a = (R * R - r * r + d * d) / (2.0 * d)
    h2 = R * R - a * a
    if h2 <= 0.0:
        return out
    h = math.sqrt(h2)
    ux, uy = c[0] / d, c[1] / d
    for sgn in (-1.0, 1.0):
        x = a * ux - sgn * h * uy
        y = a * uy + sgn * h * ux
        p3 = frame.to3((x, y))
        t = _arc_param(edge, p3)
        if t is not None and 1e-12 < t < 1.0 - 1e-12:
            out.append(t)
    return out


def _arc_param(edge, p):
    """The normalized parameter of a point on an arc edge, or ``None``."""
    n = _vnormalize(edge.normal.to_tuple())
    x = _vnormalize(edge.x_dir.to_tuple())
    y = _vcross(n, x)
    d = _vsub(p, edge.center.to_tuple())
    ang = math.degrees(math.atan2(_vdot(d, y), _vdot(d, x)))
    s0, s1 = edge.start_angle, edge.end_angle
    while ang < s0:
        ang += 360.0
    while ang > s0 + 360.0:
        ang -= 360.0
    if s1 == s0:
        return None
    t = (ang - s0) / (s1 - s0)
    return t if 0.0 <= t <= 1.0 else None


def _split_edge(edge, t):
    """A line/arc edge split at parameter ``t``: (head, tail)."""
    if edge.kind == "line":
        m = edge.position_at(t)
        return Line(edge.p0, m), Line(m, edge.p1)
    mid = edge.start_angle + t * (edge.end_angle - edge.start_angle)
    head = Edge.make_arc(edge.center, edge.radius, edge.normal, edge.x_dir, edge.start_angle, mid)
    tail = Edge.make_arc(edge.center, edge.radius, edge.normal, edge.x_dir, mid, edge.end_angle)
    return head, tail


def _flatten_pb_contours(items):
    rings = []
    for item in items:
        if isinstance(item, _PrismBoolean):
            for _m, sub in item._folded:
                rings.extend(_flatten_pb_contours(sub))
            rings.extend(_flatten_pb_contours(item._contours))
        else:
            rings.append(item)
    return rings


def _slab_cover_ring(contours):
    """A rectangle (four recorded line edges) in the contours' common plane
    covering all of them with a margin, oriented like the first contour (so
    its prism sweeps the same slab). ``None`` when the contours are not
    coplanar."""
    contours = _flatten_pb_contours(contours)
    if not contours:
        return None
    plane = _contour_plane(contours[0])
    if plane is None:
        return None
    n, d = plane
    for ring in contours[1:]:
        other = _contour_plane(ring)
        if other is None or abs(abs(_vdot(n, other[0])) - 1.0) > 1e-9 or abs(abs(other[1]) - abs(d)) > 1e-9 * (1.0 + abs(d)):
            return None
    pts = [p for ring in contours for p in _contour_samples(ring)]
    if not pts:
        return None
    origin = tuple(n[i] * d for i in range(3))
    frame = _Plane2D(origin, n)
    q = [frame.to2(p) for p in pts]
    xs, ys = [a for a, _ in q], [b for _, b in q]
    span = max(max(xs) - min(xs), max(ys) - min(ys), 1.0)
    m = 0.25 * span
    lo, hi = (min(xs) - m, min(ys) - m), (max(xs) + m, max(ys) + m)
    corners = [frame.to3(c) for c in ((lo[0], lo[1]), (hi[0], lo[1]), (hi[0], hi[1]), (lo[0], hi[1]))]
    return [_edge3(Line(corners[k], corners[(k + 1) % 4])) for k in range(4)]


def _local_xy_normal(edges):
    """build123d's face normal for a face made in the local XY plane: +z
    regardless of the wire's winding (make_face on Plane.XY extrudes up for
    a clockwise polyline too). ``None`` when the edges do not lie in z = 0
    (the normal is then the ring's own, as before)."""
    pts = _contour_samples(edges) if edges else []
    if pts and all(abs(p[2]) <= 1e-12 for p in pts):
        return (0.0, 0.0, 1.0)
    return None


def _reverse_edge(edge):
    """One recorded edge traversed the other way (exact)."""
    if edge.kind == "line":
        return Line(edge.p1, edge.p0)
    if edge.kind == "spline":
        options = dict(edge.options or {})
        t = options.get("tangents")
        if t is not None:
            options["tangents"] = tuple(
                tuple(-c for c in _point3(v)) for v in (t[1], t[0])
            )
        explicit = options.get("_explicit_net")
        if explicit is not None:
            options["_explicit_net"] = _reverse_explicit_net(explicit)
        if options.get("weights") is not None:
            options["weights"] = list(reversed(options["weights"]))
        return Edge("spline", list(reversed(edge.points)), options=options)
    if edge.kind == "arc":
        n = edge.normal.to_tuple()
        return Edge.make_arc(edge.center, edge.radius, tuple(-c for c in n), edge.x_dir,
                             -edge.end_angle, -edge.start_angle)
    if edge.kind == "circle":
        out = Edge.__new__(Edge)
        for slot in Edge.__slots__ if hasattr(Edge, "__slots__") else ():
            if hasattr(edge, slot):
                setattr(out, slot, getattr(edge, slot))
        out.normal = Vector(*(-c for c in edge.normal.to_tuple()))
        return out
    return edge


def _oriented_ring(ring, normal):
    """``ring`` in the winding whose Newell normal agrees with the face
    normal ``normal`` (build123d extrudes along the face normal, the kernel
    along the ring's own normal). Unchanged when ``normal`` is ``None`` or
    the ring has no plane."""
    if normal is None or not ring:
        return list(ring)
    plane = _contour_plane(ring)
    if plane is None:
        return list(ring)
    if _vdot(plane[0], normal) >= 0.0:
        return list(ring)
    return [_reverse_edge(edge) for edge in reversed(ring)]


def _contours_disjoint(a, b):
    """Two contours of one plane bound disjoint regions: exact for two recorded
    circles (centre distance beyond the radius sum); otherwise neither ring
    has a sample inside the other (the same sampled standard as
    `_contour_encloses`)."""
    if (len(a) == 1 and len(b) == 1 and a[0].kind == "circle"
            and b[0].kind == "circle"):
        ca, cb = a[0].center.to_tuple(), b[0].center.to_tuple()
        gap = math.sqrt(sum((ca[i] - cb[i]) ** 2 for i in range(3)))
        return gap > _num(a[0].radius) + _num(b[0].radius)
    if any(_contour_contains(a, p) for p in _contour_samples(b)):
        return False
    return not any(_contour_contains(b, p) for p in _contour_samples(a))


def _contour_plane(ring):
    """The ``(normal, offset)`` plane of one recorded contour, as data.

    A single exact conic edge answers its recorded plane directly; a
    line/spline boundary answers the Newell normal of its sampled polygon.
    ``None`` when the contour does not determine a plane (fewer than three
    samples, or a degenerate normal). This is the coplanarity guard the widened
    planar-region branch uses: a non-coplanar tool is a form the recording arm
    cannot express and refuses typed rather than being guessed."""
    if len(ring) == 1 and ring[0].kind in ("circle", "ellipse", "arc"):
        edge = ring[0]
        n = _vnormalize(edge.normal.to_tuple())
        return n, _vdot(n, edge.center.to_tuple())
    pts = _contour_samples(ring)
    if len(pts) < 3:
        return None
    normal = [0.0, 0.0, 0.0]
    for i in range(len(pts)):
        a = pts[i]
        b = pts[(i + 1) % len(pts)]
        normal[0] += (a[1] - b[1]) * (a[2] + b[2])
        normal[1] += (a[2] - b[2]) * (a[0] + b[0])
        normal[2] += (a[0] - b[0]) * (a[1] + b[1])
    unit = _vnormalize(tuple(normal))
    if _vlen(unit) == 0.0:
        return None
    return unit, _vdot(unit, pts[0])


def _occ_edge(edge):
    """One recorded edge replayed into the installed OCC kernel (data only)."""
    occ = _import_real_build123d()

    if edge.kind == "line":
        return occ.Edge.make_line(edge.p0.to_tuple(), edge.p1.to_tuple())
    if edge.kind == "spline":
        return occ.Edge.make_spline(
            [point.to_tuple() for point in edge.points],
            periodic=bool(edge.options.get("periodic")),
        )
    if edge.kind == "circle":
        plane = occ.Plane(origin=edge.center.to_tuple(), z_dir=edge.normal.to_tuple())
        return occ.Edge.make_circle(edge.radius, plane=plane)
    if edge.kind == "ellipse":
        plane = occ.Plane(
            origin=edge.center.to_tuple(),
            x_dir=edge.x_dir.to_tuple(),
            z_dir=edge.normal.to_tuple(),
        )
        return occ.Edge.make_ellipse(edge.x_radius, edge.y_radius, plane=plane)
    if edge.kind == "arc":
        plane = occ.Plane(
            origin=edge.center.to_tuple(),
            x_dir=edge.x_dir.to_tuple(),
            z_dir=edge.normal.to_tuple(),
        )
        return occ.Edge.make_circle(
            edge.radius,
            plane=plane,
            start_angle=edge.start_angle,
            end_angle=edge.end_angle,
        )
    _refuse(f"an OCC bounds probe of a {edge.kind} edge carrier is not a kernel-engine row")
    return None


def _occ_face(contours):
    """The OCC face of a recorded section: replay the rings and make the face.

    A single ring is the landed planar face; a multi-contour section makes the
    OCC face with its hole wires (the probe/area path only)."""
    occ = _import_real_build123d()

    if not contours or not contours[0]:
        _refuse("an OCC bounds probe of an empty face boundary is not a kernel-engine row")
    outer = occ.Wire([_occ_edge(edge) for edge in contours[0]])
    if len(contours) == 1:
        return occ.make_face(outer)
    inners = [
        occ.Wire([_occ_edge(edge) for edge in ring]) for ring in contours[1:]
    ]
    return occ.Face(outer, inners)


def _occ_bounding_box(face):
    """The `BRepBndLib.Add_s` enclosure of one OCC face as a `_BoundingBox`."""
    from OCP.Bnd import Bnd_Box
    from OCP.BRepBndLib import BRepBndLib

    box = Bnd_Box()
    BRepBndLib.Add_s(face.wrapped, box, False)
    xmin, ymin, zmin, xmax, ymax, zmax = box.Get()
    return _BoundingBox(Vector(xmin, ymin, zmin), Vector(xmax, ymax, zmax))


def _place_edges(frame, edges):
    out = []
    for edge in edges:
        if edge.kind == "circle":
            center = frame._map_point(edge.center.to_tuple())
            normal = _vnormalize(frame._map_dir(edge.normal.to_tuple()))
            out.append(Edge.make_circle(center, edge.radius, normal))
            continue
        if edge.kind == "ellipse":
            center = frame._map_point(edge.center.to_tuple())
            normal = _vnormalize(frame._map_dir(edge.normal.to_tuple()))
            x_dir = _vnormalize(frame._map_dir(edge.x_dir.to_tuple()))
            out.append(
                Edge.make_ellipse(
                    center, edge.x_radius, edge.y_radius, normal, x_dir
                )
            )
            continue
        if edge.kind == "arc":
            center = frame._map_point(edge.center.to_tuple())
            normal = _vnormalize(frame._map_dir(edge.normal.to_tuple()))
            x_dir = _vnormalize(frame._map_dir(edge.x_dir.to_tuple()))
            out.append(
                Edge.make_arc(
                    center,
                    edge.radius,
                    normal,
                    x_dir,
                    edge.start_angle,
                    edge.end_angle,
                )
            )
            continue
        pts = [frame._map_point(p.to_tuple()) for p in edge.points]
        options = edge.options
        if options and (
            options.get("tangents") is not None or options.get("_explicit_net") is not None
        ):
            options = dict(options)
            if options.get("tangents") is not None:
                # Tangents are directions: they turn with the frame (no
                # translation), or the placed spline keeps sketch-local slopes.
                options["tangents"] = tuple(
                    frame._map_dir(_point3(t)) for t in options["tangents"]
                )
            if options.get("_explicit_net") is not None:
                options["_explicit_net"] = _map_explicit_net(
                    options["_explicit_net"], frame._map_point
                )
        out.append(Edge(edge.kind, pts, options=options))
    return out



def _place_wire(frame, wire):
    return Wire(_place_edges(frame, wire.edges))


def _place_face(frame, face):
    placed = Face.__new__(Face)
    placed.label = getattr(face, "label", "") or ""
    placed.color = getattr(face, "color", None)
    placed._occ = None
    placed.edges = _place_edges(frame, face.edges)
    placed.wire = Wire(placed.edges)
    placed.contours = [_place_edges(frame, ring) for ring in face.contours]
    normal = getattr(face, "_normal", None)
    placed._normal = None if normal is None else frame._map_dir(normal)
    coons = getattr(face, "_coons_curves", None)
    if coons is None:
        placed._coons_curves = None
    else:
        c0, c1, d0, d1, tol = coons
        placed._coons_curves = (
            _map_explicit_net(c0, frame._map_point),
            _map_explicit_net(c1, frame._map_point),
            _map_explicit_net(d0, frame._map_point),
            _map_explicit_net(d1, frame._map_point),
            tol,
        )
    return placed


def make_face(*objs, **kwargs):
    """build123d ``make_face(wire)``: record a planar Face bounded by one or
    more wires.

    A single wire records the landed single-ring section. Multiple wires (the
    corpus's two-ring sketch) record a multi-contour section: the first contour
    is the outer boundary and each following contour is a hole. The recorded
    surface is elementary (the plane the boundaries lie in); carriers outside
    the wire form refuse typed.
    """
    contours = []
    loose = []
    def _consume(obj):
        if isinstance(obj, Wire):
            contours.append(list(obj.edges))
        elif isinstance(obj, Face):
            contours.extend([list(ring) for ring in obj.contours])
        elif isinstance(obj, Edge):
            loose.append(obj)
        elif isinstance(obj, (list, tuple)):
            sub_edges = []
            for item in obj:
                if isinstance(item, Edge):
                    sub_edges.append(item)
                else:
                    if sub_edges:
                        contours.append(sub_edges)
                        sub_edges = []
                    _consume(item)
            if sub_edges:
                contours.append(sub_edges)
        elif obj is None:
            return
        else:
            _refuse("make_face is not a corpus kernel-engine carrier")
    for obj in objs:
        _consume(obj)
    if loose:
        contours.append(loose)
    if not contours or not contours[0]:
        _refuse("make_face is not a corpus kernel-engine carrier")
    if len(contours) == 1:
        return Face(Wire(contours[0]))
    face = Face.__new__(Face)
    face.label = ""
    face.color = None
    face._occ = None
    face.edges = list(contours[0])
    face.wire = Wire(face.edges)
    face.contours = [list(ring) for ring in contours]
    face._normal = _local_xy_normal(face.edges)
    return face


# ---------------------------------------------------------------------------
# Placed construction rows: one solid plus its world frame.
# ---------------------------------------------------------------------------


class _EmptySelection:
    """An empty entity selection: the drop-in records no face topology, so
    ``shape.faces()`` yields nothing and a selection with no recorded edge
    vocabulary yields nothing for the corpus's ``safe_fillet`` ladder."""

    def __iter__(self):
        return iter(())

    def __len__(self):
        return 0

    def __getitem__(self, index):
        if isinstance(index, slice):
            return self
        raise IndexError("empty selection")

    def filter_by(self, axis, reverse=False, tolerance=1e-5):
        return self

    def filter_by_position(self, axis, minimum, maximum, inclusive=(True, True)):
        return self

    def sort_by(self, axis=None, reverse=False):
        return self

    def group_by(self, axis=None, tol_digits=6):
        return []

    def edges(self):
        return self

    def take(self, count):
        return self

    def last(self):
        return self


class _EdgeRef:
    """One recorded edge reference: its local endpoints plus its owning row.

    The base part's own edge vocabulary is what the fillet arm resolves
    against; the reference carries the owner so the recorded fillet row can
    name its depth-1 base (the corpus's ``safe_fillet`` iterates a plain list,
    so the owner cannot ride the selection object)."""

    __slots__ = ("_base", "a", "b", "_kind", "_data")

    def __init__(self, base, a, b, kind="line", data=None):
        self._base = base
        self.a = [float(c) for c in a]
        self.b = [float(c) for c in b]
        self._kind = kind
        self._data = data

    def _selector(self):
        return {"a": list(self.a), "b": list(self.b)}

    def _world(self, p):
        frame = _placed_frame(self._base)
        return tuple(p) if frame is None else _fw(frame, p)

    def _world_direction(self):
        if self._kind != "line":
            return None
        return _vnormalize(_vsub(self._world(self.b), self._world(self.a)))

    def center(self, *args, **kwargs):
        """The edge's world centre (a rim's centre for a circle)."""
        if self._kind == "circle":
            return Vector(*self._world(self._data["center"]))
        mid = tuple(0.5 * (self.a[i] + self.b[i]) for i in range(3))
        return Vector(*self._world(mid))

    @property
    def length(self):
        if self._kind == "circle":
            return 2.0 * math.pi * float(self._data["radius"])
        return _vlen(_vsub(self.b, self.a))

    @property
    def radius(self):
        return float(self._data["radius"]) if self._kind == "circle" else None

    @property
    def geom_type(self):
        return GeomType.CIRCLE if self._kind == "circle" else GeomType.LINE

    def start_point(self):
        return Vector(*self._world(self.a))

    def end_point(self):
        return Vector(*self._world(self.b))

    def position_at(self, t):
        if self._kind == "circle":
            _refuse("a position on a rim edge is not a kernel-engine row")
        t = _num(t)
        return Vector(*self._world(tuple(self.a[i] + t * (self.b[i] - self.a[i]) for i in range(3))))

    def edges(self):
        return _EdgeSelection(self._base, [self])

    def axis(self):
        """The coordinate axis this edge runs along, or ``None``."""
        delta = _vsub(self.b, self.a)
        for name, index in (("x", 0), ("y", 1), ("z", 2)):
            if abs(delta[index]) > 1e-12:
                return name
        return None


class _RealizedEdgeRef:
    """One authoritative logical edge read from the persistent ResultTable
    (Step 3 P1). Coordinates are already in world space and carry a replayable
    manifest-backed handle (``_handle``) rather than positional indices."""

    __slots__ = ("_base", "_handle", "_id", "a", "b", "_kind", "_data")

    def __init__(self, base, row):
        self._base = base
        self._handle = dict(row["handle"])
        self._id = int(row["id"])
        self.a = [float(c) for c in row["start"]]
        self.b = [float(c) for c in row["end"]]
        self._kind = str(row["geom_type"]).lower()
        self._data = row

    def _selector(self):
        return {"a": list(self.a), "b": list(self.b)}

    def _world(self, p):
        return tuple(float(c) for c in p)

    def _world_direction(self):
        d = self._data.get("direction")
        if d is not None:
            return tuple(float(c) for c in d)
        return None

    def center(self, *args, **kwargs):
        return Vector(*[float(c) for c in self._data["center"]])

    def vertices(self):
        """build123d ``Edge.vertices()``: the end points as Vectors, one for a
        closed edge (whose start and end are the same vertex)."""
        out = _VertexSelection()
        out.append(Vector(*self.a))
        if not (self.is_closed or self.a == self.b):
            out.append(Vector(*self.b))
        return out

    def bounding_box(self, *args, **kwargs):
        """The exact box of the edge: its endpoints, plus each coordinate
        extreme of a circular edge that lies on the arc."""
        pts = [tuple(self.a), tuple(self.b)]
        r = self.radius
        axis = self._data.get("axis")
        if self._kind == "circle" and r and axis is not None:
            c = [float(v) for v in self._data["center"]]
            n = _vnormalize(tuple(float(v) for v in axis))
            u = _vnormalize(_vsub(tuple(self.a), tuple(c)))
            full = self.is_closed or self._data["length"] >= 2.0 * math.pi * r * (1 - 1e-12)
            sweep = 2.0 * math.pi if full else float(self._data["length"]) / r

            def at(t, v):
                return tuple(c[i] + r * (math.cos(t) * u[i] + math.sin(t) * v[i]) for i in range(3))

            v = _vcross(n, u)
            end = at(sweep, v)
            if not full and sum((end[i] - self.b[i]) ** 2 for i in range(3)) > sum(
                (at(sweep, _vscaled(v, -1.0))[i] - self.b[i]) ** 2 for i in range(3)
            ):
                v = _vscaled(v, -1.0)
            for i in range(3):
                t0 = math.atan2(v[i], u[i])
                for t in (t0, t0 + math.pi):
                    t = t % (2.0 * math.pi)
                    if full or t <= sweep:
                        pts.append(at(t, v))
        mn = Vector(*[min(p[i] for p in pts) for i in range(3)])
        mx = Vector(*[max(p[i] for p in pts) for i in range(3)])
        return _BoundingBox(mn, mx)

    @property
    def arc_center(self):
        """build123d ``Edge.arc_center``: the circle center of an arc edge
        (the carrier center the row records)."""
        return self.center()

    @property
    def length(self):
        return float(self._data["length"])

    @property
    def radius(self):
        r = self._data.get("radius")
        return float(r) if r is not None else None

    @property
    def geom_type(self):
        return str(self._data["geom_type"]).upper()

    @property
    def convexity(self):
        return str(self._data.get("convexity", "unknown"))

    @property
    def is_closed(self):
        return bool(self._data.get("periodic", False))

    def start_point(self):
        return Vector(*self.a)

    def end_point(self):
        return Vector(*self.b)

    def position_at(self, t):
        t = _num(t)
        if self._kind == "line":
            return Vector(*tuple(self.a[i] + t * (self.b[i] - self.a[i]) for i in range(3)))
        return self.center()

    def tangent_at(self, t=0.5):
        d = self._world_direction()
        if d is not None:
            return Vector(*d)
        _refuse("tangent_at on a non-line realized edge is not a kernel-engine row")

    def edges(self):
        return _EdgeSelection(self._base, [self])

    def axis(self):
        d = self._world_direction()
        if d is None:
            return None
        for name, index in (("x", 0), ("y", 1), ("z", 2)):
            if abs(abs(d[index]) - 1.0) <= 1.0e-6:
                return name
        return None


class _EdgeSelection:
    """The base row's recorded or realized edge vocabulary."""

    def __init__(self, owner, edges=()):
        self._owner = owner
        self._edges = list(edges)

    def __iter__(self):
        return iter(self._edges)

    def __len__(self):
        return len(self._edges)

    def filter_by(self, axis, reverse=False, tolerance=1e-5):
        cos_tol = max(1.0e-6, 1.0 - math.cos(math.radians(float(tolerance)))) if tolerance > 1.0e-4 else 1.0e-6
        sin_tol = max(1.0e-6, math.sin(math.radians(float(tolerance)))) if tolerance > 1.0e-4 else 1.0e-6
        if callable(axis):
            pred = lambda e: bool(axis(e))
        elif axis in (
            GeomType.LINE,
            GeomType.CIRCLE,
            GeomType.ELLIPSE,
            GeomType.BSPLINE,
            GeomType.BEZIER,
        ):
            target = str(axis).upper()
            pred = lambda e: str(e.geom_type).upper() == target
        elif isinstance(axis, Axis):
            d = _axis_direction(axis)
            def pred(e):
                w = e._world_direction()
                return w is not None and abs(abs(_vdot(w, d)) - 1.0) <= cos_tol
        elif isinstance(axis, Plane):
            n = _vnormalize(_point3(axis.z_dir))
            def pred(e):
                w = e._world_direction()
                if w is not None:
                    return abs(_vdot(w, n)) <= sin_tol
                if isinstance(e, _RealizedEdgeRef) and e._data.get("axis") is not None:
                    ea = tuple(float(c) for c in e._data["axis"])
                    return abs(abs(_vdot(ea, n)) - 1.0) <= cos_tol
                return False
        else:
            name = axis if isinstance(axis, str) else getattr(axis, "name", None)
            pred = lambda e: e.axis() == name
        keep = [e for e in self._edges if (not pred(e) if reverse else pred(e))]
        return _EdgeSelection(self._owner, keep)

    def filter_by_position(self, axis, minimum, maximum, inclusive=(True, True)):
        d = _axis_direction(axis)
        lo = float(minimum)
        hi = float(maximum)
        inc_lo, inc_hi = bool(inclusive[0]), bool(inclusive[1])
        eps = 1.0e-9
        keep = []
        for e in self._edges:
            v = _vdot(e.center().to_tuple(), d)
            ok_lo = (v >= lo - eps) if inc_lo else (v > lo + eps)
            ok_hi = (v <= hi + eps) if inc_hi else (v < hi - eps)
            if ok_lo and ok_hi:
                keep.append(e)
        return _EdgeSelection(self._owner, keep)

    def take(self, count):
        return _EdgeSelection(self._owner, self._edges[: int(count)])

    def last(self):
        return _EdgeSelection(self._owner, self._edges[-1:])

    def _key(self, axis):
        if axis == SortBy.LENGTH:
            return lambda e: e.length
        if axis == SortBy.RADIUS:
            return lambda e: e.radius if e.radius is not None else 0.0
        d = _axis_direction(axis)
        return lambda e: _vdot(e.center().to_tuple(), d)

    def sort_by(self, axis=None, reverse=False):
        if axis is None:
            axis = Axis.Z
        return _EdgeSelection(self._owner, sorted(self._edges, key=self._key(axis), reverse=reverse))

    def group_by(self, axis=None, tol_digits=6):
        if axis is None:
            axis = Axis.Z
        key = self._key(axis)
        groups = {}
        order = []
        for e in sorted(self._edges, key=key):
            k = round(key(e), tol_digits)
            if k not in groups:
                groups[k] = []
                order.append(k)
            groups[k].append(e)
        return [_EdgeSelection(self._owner, groups[k]) for k in order]

    def __getitem__(self, index):
        if isinstance(index, slice):
            return _EdgeSelection(self._owner, self._edges[index])
        return self._edges[index]

    def __add__(self, other):
        return _EdgeSelection(self._owner, self._edges + list(other))

    def __gt__(self, axis):
        ordered = self.sort_by(axis)
        if not ordered._edges:
            _refuse("an extreme of an empty edge selection is not a kernel-engine row")
        return ordered._edges[-1]

    def __lt__(self, axis):
        ordered = self.sort_by(axis)
        if not ordered._edges:
            _refuse("an extreme of an empty edge selection is not a kernel-engine row")
        return ordered._edges[0]

    def __rshift__(self, axis):
        groups = self.group_by(axis)
        return groups[-1] if groups else _EdgeSelection(self._owner, [])

    def __lshift__(self, axis):
        groups = self.group_by(axis)
        return groups[0] if groups else _EdgeSelection(self._owner, [])


class _FaceRef:
    """One face of a placed box, cylinder, or realized ResultTable solid."""

    __slots__ = ("_owner", "key", "center", "normal", "_geom_type", "_area", "_edge_ids", "_axis", "_radius")

    def __init__(self, owner, key, center, normal, geom_type="PLANE", area=0.0, edge_ids=None, axis=None, radius=None):
        self._owner = owner
        self.key = key
        self.center = center
        self.normal = normal
        self._geom_type = str(geom_type).upper()
        self._area = float(area)
        self._edge_ids = set(edge_ids) if edge_ids is not None else None
        self._axis = axis
        self._radius = radius

    @property
    def geom_type(self):
        return self._geom_type

    @property
    def area(self):
        return self._area

    def normal_at(self, *args, **kwargs):
        if self.normal is None:
            _refuse("normal_at on a curved face without parameter is not a kernel-engine row")
        return Vector(*self.normal)

    def edges(self):
        all_edges = self._owner.edges()
        if self._edge_ids is not None:
            keep = [
                e for e in all_edges
                if isinstance(e, _RealizedEdgeRef) and e._id in self._edge_ids
            ]
            return _EdgeSelection(self._owner, keep)
        if self.normal is None:
            return _EdgeSelection(self._owner, [])
        n = _vnormalize(_point3(self.normal))
        c = _point3(self.center)
        keep = []
        for e in all_edges:
            pts = [e.center().to_tuple()]
            if not getattr(e, "is_closed", False):
                pts.extend([e.start_point().to_tuple(), e.end_point().to_tuple()])
            if all(abs(_vdot(_vsub(p, c), n)) <= 1.0e-5 for p in pts):
                keep.append(e)
        return _EdgeSelection(self._owner, keep)


def _axis_direction(axis):
    direction = getattr(axis, "direction", None)
    if direction is None:
        _refuse("a face selection by a non-Axis carrier is not a kernel-engine row")
    return _vnormalize(_point3(direction))


class _FaceSelection(list):
    """The face vocabulary of a primitive or realized ResultTable solid."""

    def __init__(self, owner, faces=()):
        super().__init__(faces)
        self._owner = owner

    def sort_by(self, axis=None, reverse=False):
        if axis is None:
            axis = Axis.Z
        if axis == SortBy.AREA:
            return _FaceSelection(self._owner, sorted(self, key=lambda f: f.area, reverse=reverse))
        if axis == SortBy.RADIUS:
            return _FaceSelection(
                self._owner,
                sorted(self, key=lambda f: f._radius if f._radius is not None else 0.0, reverse=reverse),
            )
        d = _axis_direction(axis)
        return _FaceSelection(self._owner, sorted(self, key=lambda f: _vdot(f.center, d), reverse=reverse))

    def filter_by(self, axis, reverse=False, tolerance=1e-5):
        cos_tol = max(1.0e-6, 1.0 - math.cos(math.radians(float(tolerance)))) if tolerance > 1.0e-4 else 1.0e-6
        if callable(axis):
            pred = lambda f: bool(axis(f))
        elif axis in (
            GeomType.PLANE,
            GeomType.CYLINDER,
            GeomType.CONE,
            GeomType.SPHERE,
            GeomType.TORUS,
            GeomType.BSPLINE,
        ):
            target = str(axis).upper()
            pred = lambda f: f.geom_type == target
        elif isinstance(axis, Plane):
            d = _vnormalize(_point3(axis.z_dir))
            pred = lambda f: f.normal is not None and abs(abs(_vdot(f.normal, d)) - 1.0) <= cos_tol
        else:
            d = _axis_direction(axis)
            pred = lambda f: f.normal is not None and abs(abs(_vdot(f.normal, d)) - 1.0) <= cos_tol
        keep = [f for f in self if (not pred(f) if reverse else pred(f))]
        return _FaceSelection(self._owner, keep)

    def filter_by_position(self, axis, minimum, maximum, inclusive=(True, True)):
        d = _axis_direction(axis)
        lo = float(minimum)
        hi = float(maximum)
        inc_lo, inc_hi = bool(inclusive[0]), bool(inclusive[1])
        eps = 1.0e-9
        keep = []
        for f in self:
            v = _vdot(f.center, d)
            ok_lo = (v >= lo - eps) if inc_lo else (v > lo + eps)
            ok_hi = (v <= hi + eps) if inc_hi else (v < hi - eps)
            if ok_lo and ok_hi:
                keep.append(f)
        return _FaceSelection(self._owner, keep)

    def group_by(self, axis=None, tol_digits=6):
        if axis is None:
            axis = Axis.Z
        if axis == SortBy.AREA:
            key = lambda f: f.area
        elif axis == SortBy.RADIUS:
            key = lambda f: f._radius if f._radius is not None else 0.0
        else:
            d = _axis_direction(axis)
            key = lambda f: _vdot(f.center, d)
        groups = {}
        order = []
        for f in sorted(self, key=key):
            k = round(key(f), tol_digits)
            if k not in groups:
                groups[k] = []
                order.append(k)
            groups[k].append(f)
        return [_FaceSelection(self._owner, groups[k]) for k in order]

    def edges(self):
        seen = set()
        out = []
        for f in self:
            for e in f.edges():
                key = getattr(e, "_id", id(e))
                if key not in seen:
                    seen.add(key)
                    out.append(e)
        return _EdgeSelection(self._owner, out)

    def _extreme(self, axis, top):
        d = _axis_direction(axis)
        if not self:
            return _FaceSelection(self._owner, [])
        score = [_vdot(f.center, d) for f in self]
        best = max(score) if top else min(score)
        tied = [f for f, v in zip(self, score) if abs(v - best) <= 1.0e-9]
        if len(tied) != 1:
            _refuse("a face selection whose extreme is tied is not a kernel-engine row")
        return _FaceSelection(self._owner, tied)

    def __gt__(self, axis):
        return self._extreme(axis, True)

    def __lt__(self, axis):
        return self._extreme(axis, False)

    __rshift__ = __gt__
    __lshift__ = __lt__


def _frame_dir(frame, v):
    if frame is None:
        return tuple(v)
    x, y, z = frame.x_dir.to_tuple(), frame.y_dir.to_tuple(), frame.z_dir.to_tuple()
    return tuple(v[0] * x[i] + v[1] * y[i] + v[2] * z[i] for i in range(3))


def _primitive_faces(part):
    """The faces of a placed (unmirrored, unscaled) box or cylinder in world
    coordinates; other carriers record no face topology."""
    solid = getattr(part, "_solid", None)
    if (
        type(part) is not _Part
        or not isinstance(solid, dict)
        or getattr(part, "_mirror", None) is not None
        or getattr(part, "_scale", None) is not None
    ):
        return []
    local = []
    if solid.get("kind") == "box":
        h = (0.5 * solid["length"], 0.5 * solid["width"], 0.5 * solid["height"])
        for k, name in enumerate("xyz"):
            for sign in (1.0, -1.0):
                c = [0.0, 0.0, 0.0]
                c[k] = sign * h[k]
                n = [0.0, 0.0, 0.0]
                n[k] = sign
                local.append((("+" if sign > 0 else "-") + name, tuple(c), tuple(n)))
    elif solid.get("kind") == "cylinder":
        k = "xyz".index(solid.get("axis", "z"))
        half = 0.5 * solid["height"]
        for sign in (1.0, -1.0):
            c = [0.0, 0.0, 0.0]
            c[k] = sign * half
            n = [0.0, 0.0, 0.0]
            n[k] = sign
            local.append((("+" if sign > 0 else "-") + "cap", tuple(c), tuple(n)))
        local.append(("side", (0.0, 0.0, 0.0), None))
    else:
        return []
    frame = _part_frame(part)
    origin = (part._x, part._y, part._z) if frame is None else frame.o
    return [
        _FaceRef(part, key, _vadd(origin, _frame_dir(frame, c)),
                 None if n is None else _frame_dir(frame, n))
        for key, c, n in local
    ]


def offset(objects, amount, openings=None, kind=None, **kwargs):
    """build123d ``offset(solid, amount, openings=...)`` for a placed box or
    cylinder. An inward offset (``amount < 0``) is the shell
    ``part - inner``: the inner solid is the same primitive shrunk by the
    thickness on every face and pushed through each opening face, so no face
    of the cut coincides with a face of the part. Eroding a convex primitive
    gives the same primitive shrunk, so the arc and intersection kinds agree.
    An outward offset of the intersection kind is the primitive grown by the
    amount. A thickness that would empty the primitive, the outward arc kind,
    and any other carrier refuse typed."""
    def refuse(reason):
        _refuse(
            "an offset that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="offset",
            carrier="offset",
            phase="authoring",
        )
    if kwargs:
        refuse(sorted(kwargs)[0])
    if isinstance(objects, _PrismBoolean) and objects._mode == "subtract":
        # A face with holes recorded as a region cut: the holes must lie
        # strictly inside the outer ring and apart from each other.
        rings = objects._contours
        holes = rings[1:]
        if not holes or not all(_contour_encloses(rings[0], h) for h in holes) or not all(
            _contours_disjoint(a, b) for i, a in enumerate(holes) for b in holes[i + 1:]
        ):
            refuse("a region cut whose holes are not nested in its outer ring")
        if openings:
            refuse("openings on a planar face")
        face = Face.__new__(Face)
        face.label, face.color, face._occ = "", None, None
        face.edges = list(rings[0])
        face.wire = Wire(face.edges)
        face.contours = [list(r) for r in rings]
        face._normal = objects._normal
        return _offset_face(face, _num(amount), kind, refuse)
    if isinstance(objects, Face) and not isinstance(objects, _PrismBoolean):
        if openings:
            refuse("openings on a planar face")
        return _offset_face(objects, _num(amount), kind, refuse)
    part = objects
    d = _num(amount)
    if d == 0.0:
        return part
    open_list = [openings] if isinstance(openings, _FaceRef) else list(openings or [])
    use_realized_shell = (
        isinstance(part, _Shape)
        and _REALIZE
        and _T123D is not None
        and hasattr(_T123D, "bd_realize_facts")
        and (
            (not open_list and kind is not None)
            or type(part) is not _Part
            or not _primitive_faces(part)
            or any(isinstance(f, _FaceRef) and isinstance(f.key, int) for f in open_list)
        )
    )
    if use_realized_shell:
        if not open_list:
            kind_name = str(getattr(kind, "name", kind) if kind is not None else "ARC").upper()
            mode = {"INTERSECTION": "solid_intersection", "ARC": "solid_arc"}.get(kind_name)
            if mode is None:
                refuse("the " + kind_name + " join")
            node = {
                "shell_rewrite": {
                    "base": part._node(),
                    "thickness": float(d),
                    "opening_faces": [],
                    "mode": mode,
                }
            }
            if not _dry_trace_active():
                _kernel_realize_facts(
                    node,
                    verb="offset",
                    carrier="solid_offset",
                    phase="admission",
                    via="offset",
                )
            return _ShellRewriteResult(node)
        opening_ids = []
        for f in open_list:
            if not isinstance(f, _FaceRef) or not isinstance(f.key, int):
                refuse("an opening face without a realized FaceId")
            opening_ids.append(int(f.key))
        kind_name = str(getattr(kind, "name", kind) if kind is not None else "AUTO").upper()
        mode = {
            "ARC": "auto",
            "INTERSECTION": "auto",
            "AUTO": "auto",
            "LOCAL": "local",
            "GLOBAL_MITER": "global_miter",
            "GLOBAL_ROUND": "global_round",
        }.get(kind_name)
        if mode is None:
            refuse("the " + kind_name + " join")
        node = {
            "shell_rewrite": {
                "base": part._node(),
                "thickness": float(d),
                "opening_faces": opening_ids,
                "mode": mode,
            }
        }
        if not _dry_trace_active():
            _kernel_realize_facts(
                node,
                verb="offset",
                carrier="shell_rewrite",
                phase="admission",
                via="offset",
            )
        return _ShellRewriteResult(node)
    if type(part) is not _Part or not _primitive_faces(part):
        refuse("only a placed, unmirrored, unscaled box or cylinder")
    solid = dict(part._solid)
    opened = set()
    for face in open_list:
        if not isinstance(face, _FaceRef) or face._owner is not part:
            refuse("an opening that is not a face of this part")
        if face.key == "side":
            refuse("a curved opening face")
        opened.add(face.key)
    kind_name = str(getattr(kind, "name", kind)).upper()
    if d > 0.0:
        if opened or kind_name != "INTERSECTION":
            refuse("an outward offset other than the intersection kind without openings")
        if solid["kind"] == "box":
            for key in ("length", "width", "height"):
                solid[key] = solid[key] + 2.0 * d
        else:
            solid["radius"] = solid["radius"] + d
            solid["height"] = solid["height"] + 2.0 * d
        out = part._copy()
        out._solid = solid
        return out
    t = -d
    shift = [0.0, 0.0, 0.0]
    if solid["kind"] == "box":
        dims = [solid["length"], solid["width"], solid["height"]]
        for k, name in enumerate("xyz"):
            lo, hi = -0.5 * dims[k] + t, 0.5 * dims[k] - t
            if "+" + name in opened:
                hi = 0.5 * dims[k] + t
            if "-" + name in opened:
                lo = -0.5 * dims[k] - t
            if not hi > lo:
                refuse("the thickness empties the box")
            dims[k] = hi - lo
            shift[k] = 0.5 * (hi + lo)
        solid["length"], solid["width"], solid["height"] = dims
    else:
        k = "xyz".index(solid.get("axis", "z"))
        r = solid["radius"] - t
        lo, hi = -0.5 * solid["height"] + t, 0.5 * solid["height"] - t
        if "+cap" in opened:
            hi = 0.5 * solid["height"] + t
        if "-cap" in opened:
            lo = -0.5 * solid["height"] - t
        if not (r > 0.0 and hi > lo):
            refuse("the thickness empties the cylinder")
        solid["radius"] = r
        solid["height"] = hi - lo
        shift[k] = 0.5 * (hi + lo)
    inner = part._copy()
    inner._solid = solid
    inner.label = ""
    moved = _frame_dir(_part_frame(part), shift)
    inner._x, inner._y, inner._z = part._x + moved[0], part._y + moved[1], part._z + moved[2]
    return part - inner


def _segments_cross(a, b, c, d, n):
    """Whether segments ab and cd (coplanar, plane normal n) cross at a point
    interior to both."""
    def side(p, q, r):
        return _vdot(_vcross(_vsub(q, p), _vsub(r, p)), n)
    s1, s2 = side(a, b, c), side(a, b, d)
    s3, s4 = side(c, d, a), side(c, d, b)
    return s1 * s2 < 0.0 and s3 * s4 < 0.0


def _offset_face(face, amount, kind, refuse):
    """build123d ``offset(face, amount, kind)``: the kernel's planar offset
    of the face's loops (lines, arcs and circles; the outer loop and its
    holes). ``kind`` ARC is the Euclidean (round) offset; INTERSECTION
    extends the moved edges to meet (miter). Positive ``amount`` grows the
    face. A neck that splits gives a list of faces; a result with no face
    refuses typed."""
    kind_name = str(getattr(kind, "name", kind) if kind is not None else "ARC").upper()
    join = {"ARC": "round", "INTERSECTION": "miter"}.get(kind_name)
    if join is None:
        refuse("the " + kind_name + " join")
    contours = getattr(face, "contours", [face.edges])
    normal = getattr(face, "_normal", None)
    if normal is None:
        refuse("a face with no recorded plane")
    if amount == 0.0:
        return face

    def row(edge):
        if edge.kind == "line":
            return {"kind": "line", "a": list(edge.p0.to_tuple()), "b": list(edge.p1.to_tuple())}
        if edge.kind == "arc":
            return {
                "kind": "arc",
                "center": list(edge.center.to_tuple()),
                "radius": edge.radius,
                "normal": list(edge.normal.to_tuple()),
                "x_dir": list(edge.x_dir.to_tuple()),
                "start_angle": edge.start_angle,
                "end_angle": edge.end_angle,
            }
        if edge.kind == "circle":
            return {
                "kind": "circle",
                "center": list(edge.center.to_tuple()),
                "radius": edge.radius,
                "normal": list(edge.normal.to_tuple()),
            }
        if edge.kind == "spline":
            return _edge3(edge)
        refuse("a profile edge other than a line, arc, circle or spline")
        return None

    loops = [[row(edge) for edge in ring] for ring in contours]
    n = _vnormalize(tuple(normal))
    seed = (1.0, 0.0, 0.0) if abs(n[0]) < 0.9 else (0.0, 1.0, 0.0)
    x_dir = _vnormalize(_vsub(seed, _vscaled(n, _vdot(seed, n))))
    first = contours[0][0]
    origin = (first.p0 if first.p0 is not None else first.center).to_tuple()
    request = {
        "origin": list(origin),
        "normal": list(n),
        "x_dir": list(x_dir),
        "loops": loops,
        "distance": amount,
        "join": join,
    }
    try:
        result = json.loads(_T123D.bd_offset2d(json.dumps(request)))
    except ValueError as exc:
        refuse(str(exc))
    faces = result["faces"]
    if not faces:
        refuse("an offset that empties the face")

    def edge_of(r):
        if r["kind"] == "line":
            return Edge.make_line(r["a"], r["b"])
        if r["kind"] == "arc":
            return Edge.make_arc(
                r["center"], r["radius"], r["normal"], r["x_dir"], r["start_angle"], r["end_angle"]
            )
        return Edge.make_circle(r["center"], r["radius"], r["normal"])

    out = []
    for item in faces:
        outer = Wire([edge_of(r) for r in item["outer"]])
        holes = [Wire([edge_of(r) for r in h]) for h in item["holes"]]
        face_out = make_face(outer, *holes) if holes else Face(outer)
        face_out._normal = tuple(normal)
        out.append(face_out)
    # A neck that splits gives several faces (build123d's list of faces).
    return out[0] if len(out) == 1 else out

def delete_faces(solid, faces):
    """Delete ``faces`` from ``solid`` and heal adjacent boundary carriers into a closed solid."""
    def refuse(reason):
        _refuse(
            "a delete_faces that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="delete_faces",
            carrier="face_delete",
            phase="authoring",
        )
    if not isinstance(solid, _Shape):
        refuse("only a realized solid shape")
    face_list = [faces] if isinstance(faces, _FaceRef) else list(faces or [])
    face_ids = []
    for f in face_list:
        if not isinstance(f, _FaceRef) or f._owner is not solid or not isinstance(f.key, int):
            refuse("a target face without a realized FaceId on this solid")
        face_ids.append(int(f.key))
    node = {
        "shell_rewrite": {
            "base": solid._node(),
            "thickness": 0.0,
            "opening_faces": face_ids,
            "mode": "face_delete",
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts") and not _dry_trace_active():
        _kernel_realize_facts(
            node,
            verb="delete_faces",
            carrier="face_delete",
            phase="admission",
            via="delete_faces",
        )
    return _ShellRewriteResult(node)


def thicken(to_thicken, amount, normal_override=None, both=False, kind=None, **kwargs):
    """build123d ``thicken(face, amount, both=False, kind=None)`` for planar, curved, or creased faces."""
    def refuse(reason):
        _refuse(
            "a thicken that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="thicken",
            carrier="thicken",
            phase="authoring",
        )
    if kwargs:
        refuse(sorted(kwargs)[0])
    amount = _num(amount)
    kind_name = str(getattr(kind, "name", kind) if kind is not None else "ARC").upper()
    if kind_name not in ("ARC", "INTERSECTION"):
        refuse("the " + kind_name + " join")
    if isinstance(to_thicken, _FaceRef) or (
        isinstance(to_thicken, (list, tuple, _FaceSelection))
        and len(to_thicken) > 0
        and all(isinstance(f, _FaceRef) for f in to_thicken)
    ):
        face_refs = [to_thicken] if isinstance(to_thicken, _FaceRef) else list(to_thicken)
        owner = face_refs[0]._owner
        if not isinstance(owner, _Shape) or any(f._owner is not owner for f in face_refs):
            refuse("faces from a single realized solid")
        face_ids = []
        for f in face_refs:
            if not isinstance(f.key, int):
                refuse("a target face without a realized FaceId")
            face_ids.append(int(f.key))
        if normal_override is not None:
            o = _vnormalize(_point3(normal_override))
            for f in face_refs:
                if f.normal is None or f.geom_type != "PLANE":
                    refuse("a normal override on a curved face")
                n = _vnormalize(tuple(f.normal))
                along = _vdot(n, o)
                if abs(abs(along) - 1.0) > 1.0e-12:
                    refuse("a normal override off the face normal")
                if along < 0.0:
                    amount = -amount
                    break
        if kind_name == "INTERSECTION":
            mode = "thicken_both_intersection" if both else "thicken_intersection"
        else:
            mode = "thicken_both" if both else "thicken"
        node = {
            "shell_rewrite": {
                "base": owner._node(),
                "thickness": float(amount),
                "opening_faces": face_ids,
                "mode": mode,
            }
        }
        if _T123D is not None and hasattr(_T123D, "bd_realize_facts") and not _dry_trace_active():
            _kernel_realize_facts(
                node,
                verb="thicken",
                carrier="thicken_curved",
                phase="admission",
                via="thicken",
            )
        return _ShellRewriteResult(node)
    if isinstance(to_thicken, Face) and getattr(to_thicken, "_coons_curves", None) is not None:
        c0, c1, d0, d1, tol = to_thicken._coons_curves
        p00, t0 = _eval_spline_net(c0, 0.5)
        p01, t1 = _eval_spline_net(c1, 0.5)
        q0, s0 = _eval_spline_net(d0, 0.5)
        q1, s1 = _eval_spline_net(d1, 0.5)
        mid = tuple(0.25 * (p00[k] + p01[k] + q0[k] + q1[k]) for k in range(3))
        n = getattr(to_thicken, "_normal", None)
        if n is None:
            n = _vnormalize(_vcross(_vadd(t0, t1), _vadd(s0, s1)))
        else:
            n = _vnormalize(tuple(n))
        if _vlen(n) == 0.0:
            refuse("Coons face thicken has degenerate normal")
        if normal_override is not None:
            o = _vnormalize(_point3(normal_override))
            along = _vdot(n, o)
            if abs(abs(along) - 1.0) > 1.0e-12:
                refuse("a normal override off the face normal")
            if along < 0.0:
                amount = -amount
        ctrl_pts = [
            tuple(float(v) for v in p)
            for net in (c0, c1, d0, d1)
            for p in net.get("control_points", ())
        ]
        if ctrl_pts:
            patch_span = max(
                max(p[k] for p in ctrl_pts) - min(p[k] for p in ctrl_pts)
                for k in range(3)
            )
        else:
            patch_span = 0.0
        backing_depth = max(patch_span, 2.0 * abs(amount), 1.0e-12)
        delta_lo = _vscaled(n, -backing_depth)
        shift = lambda net, d: _map_explicit_net(net, lambda p: _vadd(p, d))
        line_net = lambda a, b: {
            "degree": 1,
            "knots": [0.0, 0.0, 1.0, 1.0],
            "knot_multiplicities": [[0.0, 2], [1.0, 2]],
            "control_points": [list(a), list(b)],
            "weights": [1.0, 1.0],
        }
        b_c0, b_c1, b_d0, b_d1 = (
            shift(c0, delta_lo),
            shift(c1, delta_lo),
            shift(d0, delta_lo),
            shift(d1, delta_lo),
        )
        p00b, p10b = _eval_spline_net(b_c0, 0.0)[0], _eval_spline_net(b_c0, 1.0)[0]
        p01b, p11b = _eval_spline_net(b_c1, 0.0)[0], _eval_spline_net(b_c1, 1.0)[0]
        p00t, p10t = _eval_spline_net(c0, 0.0)[0], _eval_spline_net(c0, 1.0)[0]
        p01t, p11t = _eval_spline_net(c1, 0.0)[0], _eval_spline_net(c1, 1.0)[0]
        coons_faces = [
            {"c0": b_d0, "c1": b_d1, "d0": b_c0, "d1": b_c1, "tol": tol},
            {"c0": c0, "c1": c1, "d0": d0, "d1": d1, "tol": tol},
            {"c0": b_c0, "c1": c0, "d0": line_net(p00b, p00t), "d1": line_net(p10b, p10t), "tol": tol},
            {"c0": b_d1, "c1": d1, "d0": line_net(p10b, p10t), "d1": line_net(p11b, p11t), "tol": tol},
            {"c0": _reverse_explicit_net(b_c1), "c1": _reverse_explicit_net(c1), "d0": line_net(p11b, p11t), "d1": line_net(p01b, p01t), "tol": tol},
            {"c0": _reverse_explicit_net(b_d0), "c1": _reverse_explicit_net(d0), "d0": line_net(p01b, p01t), "d1": line_net(p00b, p00t), "tol": tol},
        ]
        backing = _Part({"kind": "guided_loft", "guided": {"mode": "coons_shell", "faces": coons_faces}})
        rfaces = backing.faces()
        if not rfaces:
            refuse("Coons face thicken failed to realize backing face")
        target = min(rfaces, key=lambda rf: _vlen(_vsub(rf.center, mid)))
        return thicken(target, amount, both=both, kind=kind)
    if not isinstance(to_thicken, Face) or getattr(to_thicken, "_normal", None) is None:
        refuse("only a planar face or realized shape face")
    if normal_override is not None:
        n = _vnormalize(tuple(to_thicken._normal))
        o = _vnormalize(_point3(normal_override))
        along = _vdot(n, o)
        if abs(abs(along) - 1.0) > 1.0e-12:
            refuse("a normal override off the face normal")
        if along < 0.0:
            amount = -amount
    return extrude(to_thicken, amount, both=both)


class Transition:
    """build123d ``Transition``: how a sweep closes a sharp path corner."""

    RIGHT = "RIGHT"
    ROUND = "ROUND"
    TRANSFORMED = "TRANSFORMED"


class Kind:
    """build123d ``Kind``: the offset join style."""

    ARC = "ARC"
    INTERSECTION = "INTERSECTION"
    TANGENT = "TANGENT"


def _realized_edges(shape):
    """Step 3 P1: query authoritative logical edges from the persistent ResultTable.
    Returns [] if native realize is unavailable or refuses (never raises during recording)."""
    if _T123D is None or not hasattr(_T123D, "bd_realize_edges"):
        return []
    try:
        payload = json.loads(_T123D.bd_realize_edges(json.dumps(shape._node())))
    except Exception:
        return []
    return [_RealizedEdgeRef(shape, row) for row in payload.get("edges", [])]


def _realized_faces(shape):
    """Step 3 P1: query authoritative logical faces from the persistent ResultTable."""
    if _T123D is None or not hasattr(_T123D, "bd_realize_faces"):
        return []
    try:
        payload = json.loads(_T123D.bd_realize_faces(json.dumps(shape._node())))
    except Exception:
        return []
    out = []
    for row in payload.get("faces", []):
        out.append(
            _FaceRef(
                shape,
                int(row["id"]),
                tuple(float(c) for c in row["center"]),
                tuple(float(c) for c in row["normal"]) if row.get("normal") is not None else None,
                geom_type=row.get("geom_type", "OTHER"),
                area=float(row.get("area", 0.0)),
                edge_ids=row.get("edge_ids", []),
                axis=tuple(float(c) for c in row["axis"]) if row.get("axis") is not None else None,
                radius=float(row["radius"]) if row.get("radius") is not None else None,
            )
        )
    return out


def _recorded_edges(shape):
    """The edge vocabulary of one shape: under `_REALIZE` uses the unified
    authoritative ResultTable for primitives and non-primitives alike (Step 3 §3);
    in recording mode uses the fast primitive path for boxes/prisms/cylinders."""
    if _REALIZE:
        realized = _realized_edges(shape)
        if realized:
            return realized
    solid = getattr(shape, "_solid", None)
    if isinstance(solid, dict) and not os.environ.get("LOOK_NO_CUTTER_BLENDS"):
        if solid.get("kind") == "prism" and type(shape) is _Part:
            return _prism_edge_refs(shape, solid)
        if solid.get("kind") == "cylinder":
            return _cylinder_edge_refs(shape, solid)
    if not isinstance(solid, dict) or solid.get("kind") != "box":
        return _realized_edges(shape)
    length = float(solid.get("length", 0.0))
    width = float(solid.get("width", 0.0))
    height = float(solid.get("height", 0.0))
    hx, hy, hz = 0.5 * length, 0.5 * width, 0.5 * height
    edges = []
    for sy in (-hy, hy):
        for sz in (-hz, hz):
            edges.append(_EdgeRef(shape, (-hx, sy, sz), (hx, sy, sz)))
    for sx in (-hx, hx):
        for sz in (-hz, hz):
            edges.append(_EdgeRef(shape, (sx, -hy, sz), (sx, hy, sz)))
    for sx in (-hx, hx):
        for sy in (-hy, hy):
            edges.append(_EdgeRef(shape, (sx, sy, -hz), (sx, sy, hz)))
    return edges


def _certificate_constructive(facts):
    """True when a facts row carries a constructive validity certificate.

    The certificate is the certified volume bracket (MONO-8): a bracket that is
    present, ordered and finite is the constructive validity fact (a scalar
    node's bracket is the degenerate ``[V, V]``), and ``solid_count`` must be
    positive for the row to be a constructed body at all. This is the validity
    probe's answer -- never an OCC ``BRepCheck`` consultation.
    """
    bracket = facts.get("volume_bracket")
    if not isinstance(bracket, (list, tuple)) or len(bracket) != 2:
        return False
    lo, hi = bracket
    if not (isinstance(lo, (int, float)) and isinstance(hi, (int, float))):
        return False
    if not (math.isfinite(lo) and math.isfinite(hi)) or lo > hi:
        return False
    if int(facts.get("solid_count") or 0) <= 0:
        return False
    # A constructed body is positively oriented: the corpus's own
    # `is_valid_shape` rule (a valid shell must enclose positive volume).
    return float(facts.get("volume") or 0.0) > 0.0


class _OcpWrappedHolder:
    __slots__ = ("wrapped",)

    def __init__(self, wrapped):
        self.wrapped = wrapped


def _certified_bbox_carrier(bbox):
    """An OCC box spanning a certified ``[lo, hi]`` bound.

    The corpus's bounds helpers (``surfaces.bbox`` / ``surfaces.obox``) call
    ``BRepBndLib`` on ``shape.wrapped``; a kernel-engine row has no OCC shape,
    so this box is the documented pass-through: its OCC bound is the row's own
    certified carrier-derived enclosure, so the helper reads the certified
    answer and OCC is never consulted for geometry. The box is a fact carrier,
    not the row's geometry.
    """
    from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
    from OCP.gp import gp_Pnt

    lo, hi = bbox
    x0, y0, z0 = float(lo[0]), float(lo[1]), float(lo[2])
    x1 = max(float(hi[0]), x0 + 1.0e-9)
    y1 = max(float(hi[1]), y0 + 1.0e-9)
    z1 = max(float(hi[2]), z0 + 1.0e-9)
    return _OcpWrappedHolder(
        BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape()
    )


def _reversed_net(net):
    """A recorded B-spline net traversed the other way, exactly: control
    points and weights reversed, knots reflected about the parameter range
    (the same curve, parameter t -> a + b - t)."""
    out = dict(net)
    out["control_points"] = list(reversed(net.get("control_points") or []))
    if net.get("weights") is not None:
        out["weights"] = list(reversed(net["weights"]))
    knots = net.get("knots") or []
    if knots:
        a, b = knots[0], knots[-1]
        out["knots"] = [a + b - k for k in reversed(knots)]
    mults = net.get("knot_multiplicities") or []
    if mults:
        a, b = mults[0][0], mults[-1][0]
        out["knot_multiplicities"] = [[a + b - v, m] for v, m in reversed(mults)]
    return out


def _ring_order(records):
    """Recorded line/spline edge rows chained into one boundary ring: each
    next row starts (or, reversed, ends) where the ring stands. A face
    assembled as a half plus its mirror lists both halves in the same
    direction (interior: the floor tub and the bulkhead), and the kernel
    chains only consecutive rows.

    Two ends are one point when they agree within 1e-9 of the section's
    scale (the exact-coincidence class: a recipe such as ``z0 + c sin(a)``
    and ``z0 - c sin(a)`` at ``a = pi`` lands both ends a few ulps apart).
    The joining end then takes the ring's coordinate, in its samples and in
    the first or last control point of its clamped net (the curve's own end),
    so both rows name one point. Points are otherwise reversed, never moved;
    a set that does not chain is returned unchanged (the kernel's own ring
    check then answers)."""
    def ends(row):
        if row["kind"] == "line":
            return row["a"], row["b"]
        return row["points"][0], row["points"][-1]

    def reverse(row):
        out = dict(row)
        if row["kind"] == "line":
            out["a"], out["b"] = row["b"], row["a"]
        else:
            out["points"] = list(reversed(row["points"]))
            if row.get("net"):
                out["net"] = _reversed_net(row["net"])
        return out

    def with_start(row, point):
        out = dict(row)
        if row["kind"] == "line":
            out["a"] = point
            return out
        out["points"] = [point] + list(row["points"][1:])
        net = row.get("net")
        if net and net.get("control_points"):
            net = dict(net)
            net["control_points"] = [list(point)] + list(net["control_points"][1:])
            out["net"] = net
        return out

    def with_end(row, point):
        out = dict(row)
        if row["kind"] == "line":
            out["b"] = point
            return out
        out["points"] = list(row["points"][:-1]) + [point]
        net = row.get("net")
        if net and net.get("control_points"):
            net = dict(net)
            net["control_points"] = list(net["control_points"][:-1]) + [list(point)]
            out["net"] = net
        return out

    if not records or any(r["kind"] not in ("line", "spline") for r in records):
        return records
    scale = 1.0
    for row in records:
        for point in ends(row):
            scale = max(scale, max(abs(float(c)) for c in point))
    tol = 1.0e-9 * scale

    def same(p, q):
        return max(abs(float(a) - float(b)) for a, b in zip(p, q)) <= tol

    remaining = list(records[1:])
    ring = [records[0]]
    while remaining:
        at = ends(ring[-1])[1]
        for k, row in enumerate(remaining):
            a, b = ends(row)
            if same(a, at):
                ring.append(with_start(remaining.pop(k), at))
                break
            if same(b, at):
                ring.append(with_start(reverse(remaining.pop(k)), at))
                break
        else:
            return records
    if not same(ends(ring[-1])[1], ends(ring[0])[0]):
        return records
    ring[-1] = with_end(ring[-1], ends(ring[0])[0])
    return ring


def _mirrored_extrusion_pair(a, b):
    """``extrude(f, -d) + extrude(f, d)`` is exactly ``extrude(f, d,
    both=True)``: one profile swept both ways from its plane (aero splitter
    bands, the body underfloor prism, lighting bars). Recorded as the single
    symmetric prism, not a union of two solids that share their whole base
    cap (a coincident-face boolean the recipe never meant). Exact recipe
    identity; ``None`` when the pair is anything else."""
    if type(a) is not _Part or type(b) is not _Part:
        return None
    sa, sb = a._solid, b._solid
    if not (isinstance(sa, dict) and isinstance(sb, dict)):
        return None
    if sa.get("kind") not in ("prism", "trim_prism", "section_prism") or sa.get("kind") != sb.get("kind"):
        return None
    if sa.get("both") or sb.get("both"):
        return None
    da, db = sa.get("amount"), sb.get("amount")
    if not (isinstance(da, float) and isinstance(db, float)) or da == 0.0 or da != -db:
        return None
    if {k: v for k, v in sa.items() if k != "amount"} != {k: v for k, v in sb.items() if k != "amount"}:
        return None
    place = lambda p: (p._x, p._y, p._z, p._rz, p._rot, p._mirror, p._scale)
    if place(a) != place(b):
        return None
    out = a._copy()
    solid = dict(sa)
    solid["amount"] = abs(da)
    solid["both"] = True
    out._solid = solid
    return out


class _Shape:
    """The base of every placed construction row: one placed solid (a part)
    or a compound of child rows. All geometry lives behind the native
    executor; this side only records data and frames."""

    def rotate(self, axis, angle):
        """build123d ``Shape.rotate(axis, angle)``: a rotated copy, recorded as
        the rigid frame ``Pos(p) * R(direction, angle) * Pos(-p)`` about the
        axis through ``p``. Parts override this with their in-place path."""
        if not isinstance(axis, Axis):
            _refuse("rotate about an axis carrier is not a kernel-engine row")
        if _num(angle) == 0.0:
            return self
        frame = _axis_angle_frame(_point3(axis.direction), _num(angle))
        offset = axis._offset()
        if offset is not None:
            frame = Pos(*offset) * frame * Pos(*_vscaled(offset, -1.0))
        return self.moved(frame)

    @property
    def children(self):
        """build123d ``Shape.children``: empty tuple on non-compound shapes."""
        return ()

    @property
    def shape(self):
        """Compatibility accessor for non-compound/model results."""
        return self

    @property
    def joints(self):
        j = getattr(self, "_joints", None)
        if j is None:
            j = {}
            self._joints = j
        return j

    @property
    def location(self):
        d = getattr(self, "_joint_delta", None)
        if d is not None:
            loc = Location.__new__(Location)
            _Frame.__init__(loc, d.o, d.x_dir, d.y_dir, d.z_dir)
            return loc
        return Location()

    @property
    def wrapped(self):
        """The probe carrier for a kernel-engine row's OCC idioms.

        ``surfaces.bbox`` / ``surfaces.obox`` bound ``shape.wrapped`` and
        ``surfaces.is_valid_shape`` checks it; a kernel-engine row has no OCC
        geometry, so the probe is answered from the row's own certified facts:
        a facts row whose volume certificate (the bracket) is present, ordered
        and finite yields the certified carrier-derived enclosure as an OCC box
        (a fact carrier, never a geometry consultation). A row the certificate
        cannot answer refuses TYPED, naming the missing fact.
        """
        _trace_op("obox", (self,))
        facts = self._facts()
        if _dry_trace_active():
            # BC-SHIM-2A: no kernel row runs in dry trace; the declared extent
            # is the recorded-point box so a bounds gate sees the row's data.
            return _certified_bbox_carrier(facts["bbox"]).wrapped
        if not _certificate_constructive(facts):
            _refuse(
                "an OCC probe of a kernel-engine row is not a kernel-engine row: "
                "the volume certificate (bracket) is missing or non-finite",
                code="E_NOT_A_KERNEL_ROW",
                verb="probe",
                carrier="occ_probe",
                phase="facts",
            )
        return _certified_bbox_carrier(facts["bbox"]).wrapped

    def _facts(self):
        # BC-SHIM-2A: in dry trace the probes answer from the declared recorded
        # extent -- the op inventory is an authoring-layer fact and no kernel
        # funnel runs.
        if _dry_trace_active():
            return _declared_shape_facts(self)
        # FHC-G5: the OCC-probe path (`wrapped` / `is_valid` / `volume`) is the
        # one the corpus builders swallow. Record the typed refusal before the
        # caller's bare `except Exception` can lose it.
        try:
            return json.loads(_kernel_facts(
                self._node(),
                carrier=_carrier_name(self),
                phase="facts",
                via="_facts",
            ))
        except BaseException as exc:
            _record_swallowed_refusal(exc)
            raise

    @property
    def volume(self):
        _trace_op("volume", (self,))
        return float(self._facts()["volume"])

    @property
    def area(self):
        _trace_op("area", (self,))
        return float(self._facts()["area"])

    def remove_faces(self, faces):
        return delete_faces(self, faces)

    def bounding_box(self):
        _trace_op("bbox", (self,))
        mn, mx = self._facts()["bbox"]
        return _BoundingBox(Vector(mn), Vector(mx))

    @property
    def is_valid(self):
        """The certificate's validity: bracket present/finite, body constructive.

        Answers from the row's own facts row, never an OCC ``BRepCheck``; a row
        the facts cannot measure is not valid."""
        _trace_op("validity", (self,))
        try:
            facts = self._facts()
        except Exception:
            return False
        return _certificate_constructive(facts)

    def edges(self):
        return _EdgeSelection(self, _recorded_edges(self))

    def faces(self):
        if _REALIZE:
            faces = _realized_faces(self)
            if faces:
                return _FaceSelection(self, faces)
        faces = _primitive_faces(self)
        if not faces:
            faces = _realized_faces(self)
        if not faces:
            return _EmptySelection()
        return _FaceSelection(self, faces)

    def vertices(self):
        """Unique logical vertices of this solid (Step 3 §3)."""
        out = _VertexSelection()
        seen = set()
        for e in self.edges():
            if getattr(e, "is_closed", False):
                continue
            for pt in (e.start_point(), e.end_point()):
                key = (round(pt.x, 9), round(pt.y, 9), round(pt.z, 9))
                if key not in seen:
                    seen.add(key)
                    out.append(pt)
        return out

    def clean(self):
        """The identity: cleanliness is recorded client metadata, not a bridge
        round-trip, so the row passes through unchanged."""
        return self

    def Located(self, loc):
        """build123d/OCC ``Shape.Located(location)``: the placed copy of this
        row under the landed placement algebra.

        The recorded isometry composes over the row's own frame (MONO-3); a
        non-frame argument refuses typed. A group places its whole subtree."""
        if not isinstance(loc, _Frame):
            _refuse(
                "Located expects a frame carrier",
                code="E_NOT_A_KERNEL_ROW",
                verb="Located",
                carrier="occ_probe",
                phase="authoring",
            )
        if isinstance(self, Compound):
            return self.locate(loc)
        if isinstance(self, _Part):
            return _apply_frame_to_part(self, loc)
        if isinstance(
            self,
            (_BooleanResult, _BlendRewriteResult, _ShellRewriteResult, _DirectEditResult),
        ):
            return self._placed(loc)
        _refuse(
            "Located of a non-placed carrier is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="Located",
            carrier="occ_probe",
            phase="authoring",
        )
        return None

    def ShapeType(self):
        """build123d/OCC ``Shape.ShapeType()``: the recorded carrier kind as a
        type row.

        A placed solid row answers ``"solid"``; a group answers ``"compound"``.
        The answer is the recorded carrier kind, never an OCC topology
        consultation."""
        return "solid"

    def Mass(self):
        """OCC ``GProp_GProps.Mass()``: the certified volume of the row (the
        already-computed per-part fact, unit density)."""
        return self.volume

    def VolumeProperties_s(self, props, *args):
        """OCC ``BRepGProp.VolumeProperties_s``: fill ``props`` with the
        certified volume of the row (the already-computed per-part fact)."""
        props._volume = self.volume
        return props

    def _boolean(self, other, mode, verb=None, admit=True):
        """Record one BooleanOp row over two kernel-engine solids and dispatch.

        The operands' LOCAL geometry is what dispatches; a placed operand's
        frame composes after (the recorded exactness rule), so admission is
        placement-blind and verdict-stable. The row is dispatched through the
        certified funnel at record time so a refused pair raises its typed
        refusal here -- never a silent fallback. BC-070: a boolean of a boolean
        result is the recorded CHAIN cell (depth >= 2); the 2A.7 ledger records
        the composition order and per-step budgets, carriers stay exact and only
        the trims recompute at every step.
        """
        if isinstance(other, (list, tuple)):
            tools = _flatten_boolean_tools(other)
            if not tools:
                return self
            _trace_op(verb or mode, (self,) + tuple(tools))
            if _dry_trace_active():
                base_count = getattr(self, "tool_count", 0)
                return _SkipMarker(verb or mode, tool_count=base_count + len(tools))
            for tool in tools:
                if not isinstance(tool, _Shape):
                    _refuse(
                        "a boolean operand outside a kernel-engine row is not a kernel-engine row",
                        code="E_NOT_A_KERNEL_ROW",
                        verb=verb or mode,
                        carrier="boolean_operand",
                        phase="admission",
                    )
            node = _grouped_boolean_node(self, tools, mode)
            if _T123D is not None:
                _kernel_facts(
                    node,
                    verb=verb or mode,
                    carrier="grouped_{}".format(verb or mode),
                    phase="admission",
                    via="boolean",
                )
            result = _BooleanResult(node)
            result._chain_steps = _extend_chain(self, mode, grouped=len(tools) > 1)
            result.tool_count = len(tools) + 1
            return result
        _trace_op(verb or mode, (self, other))
        if _dry_trace_active():
            # BC-SHIM-2A: the boolean is an authoring-layer fact. Record it and
            # return the typed skip marker; no kernel dispatch runs. This covers
            # the operator forms (__sub__/__add__/__and__) and the fused/cut/
            # intersect methods at the ONE boolean choke point. A marker folded
            # into another boolean grows its declared tool count so a corpus
            # face-count guard advances as a real fuse would.
            base_count = getattr(self, "tool_count", 0)
            return _SkipMarker(verb or mode, tool_count=base_count + 1)
        if not isinstance(other, _Shape):
            _refuse(
                "a boolean operand outside a kernel-engine row is not a kernel-engine row",
                code="E_NOT_A_KERNEL_ROW",
                verb=verb or mode,
                carrier="boolean_operand",
                phase="admission",
            )
        node = _boolean_node(self, other, mode)
        if _T123D is not None and admit:
            _kernel_facts(
                node,
                verb=verb or mode,
                carrier="{}*{}".format(_carrier_name(self), _carrier_name(other)),
                phase="admission",
                via="boolean",
            )
        result = _BooleanResult(node)
        result._chain_steps = _extend_chain(self, mode)
        return result

    def __sub__(self, other):
        return self._boolean(other, "subtract", verb="cut")

    def __add__(self, other):
        mirrored = _mirrored_extrusion_pair(self, other)
        if mirrored is not None:
            return mirrored
        return self._boolean(other, "union", verb="fuse")

    def __and__(self, other):
        return self._boolean(other, "intersect", verb="intersect")

    def fuse(self, *tools, glue=False, tol=None):
        """build123d ``fuse(*tools, glue=False, tol=None)``: the grouped n-ary
        fuse (BC-070).

        ``tol`` is OCCT's fuzzy value. The kernel does not widen its
        coincidence decisions to a caller's fuzz: it fuses exactly, deciding
        near-coincidence by its own graded identity rules, and either
        constructs or refuses typed. The request is kept on the result as
        ``requested_fuzzy`` so a caller can see it was not applied. ``glue``
        is an OCCT speed hint for shared faces and changes no geometry.

        The multi-argument fuse records ONE grouped union over the base and the
        tool list. The native executor flattens the same-mode tree into the
        compound-indicator operation (one grouped execution) rather than a run
        of binary traversals -- the door-side mirror of
        ``bd_bridge::fuse_nary``. The depth-1 two-tool case stays the landed
        binary path. The 2A.7 ledger records the composition order and the
        per-group budget."""
        tools = _flatten_boolean_tools(tools)
        if not tools:
            return self
        _trace_op("fuse", (self,) + tuple(tools))
        if _dry_trace_active():
            base_count = getattr(self, "tool_count", 0)
            return _SkipMarker("fuse", tool_count=base_count + len(tools))
        for tool in tools:
            if not isinstance(tool, _Shape):
                _refuse(
                    "a boolean operand outside a kernel-engine row is not a kernel-engine row",
                    code="E_NOT_A_KERNEL_ROW",
                    verb="fuse",
                    carrier="boolean_operand",
                    phase="admission",
                )
        node = _grouped_boolean_node(self, tools, "union")
        if _T123D is not None:
            _kernel_facts(
                node,
                verb="fuse",
                carrier="grouped_fuse",
                phase="admission",
                via="fuse_grouped",
            )
        result = _BooleanResult(node)
        result._chain_steps = _extend_chain(self, "union", grouped=True)
        result.tool_count = len(tools) + 1
        result.requested_fuzzy = None if tol is None else _num(tol)
        return result

    def cut(self, *tools):
        # The chain is admitted once, at its last step: that node holds every
        # tool and the kernel flattens it into one n-ary operation, so an
        # intermediate admission would only re-measure a growing prefix.
        tools = _flatten_boolean_tools(tools)
        result = self
        for k, tool in enumerate(tools):
            result = result._boolean(tool, "subtract", verb="cut", admit=k + 1 == len(tools))
        return result

    def intersect(self, *tools):
        """build123d ``intersect(*tools)``: grouped all-common semantics.

        With one tool, computes ``self ∩ tool``. With multiple tools, computes
        ``self ∩ tool_0 ∩ tool_1 ∩ ...`` (left-associated intersection over all
        flattened tools, admitted once at the root)."""
        tools = _flatten_boolean_tools(tools)
        if not tools:
            return self
        if len(tools) == 1:
            return self._boolean(tools[0], "intersect", verb="intersect", admit=True)
        _trace_op("intersect", (self,) + tuple(tools))
        if _dry_trace_active():
            base_count = getattr(self, "tool_count", 0)
            return _SkipMarker("intersect", tool_count=base_count + len(tools))
        for tool in tools:
            if not isinstance(tool, _Shape):
                _refuse(
                    "a boolean operand outside a kernel-engine row is not a kernel-engine row",
                    code="E_NOT_A_KERNEL_ROW",
                    verb="intersect",
                    carrier="boolean_operand",
                    phase="admission",
                )
        node = _grouped_boolean_node(self, tools, "intersect")
        if _T123D is not None:
            _kernel_facts(
                node,
                verb="intersect",
                carrier="grouped_intersect",
                phase="admission",
                via="intersect_grouped",
            )
        result = _BooleanResult(node)
        result._chain_steps = _extend_chain(self, "intersect", grouped=True)
        result.tool_count = len(tools) + 1
        return result


# The declared extent a skip marker answers `obox`/`wrapped` with. It is pure
# data (a unit box at the origin), never measured geometry: the dry trace
# answers probes declaratively so no kernel row runs.
_DECLARED_SKIP_BBOX = ((-1.0, -1.0, -1.0), (1.0, 1.0, 1.0))


def _collect_declared_points(node, sink):
    """Collect recorded coordinate triples from a solid descriptor (data only).

    Walks the recorded ``_solid`` dict/list tree; a numeric list of length two
    or three is a recorded point (a 3-D point, or a lathe ``(radius, axial)``
    pair padded with z=0). Used to derive a DECLARED extent in dry trace so a
    probe never consults the kernel."""
    if isinstance(node, dict):
        for value in node.values():
            _collect_declared_points(value, sink)
    elif isinstance(node, (list, tuple)):
        if node and all(
            isinstance(v, (int, float)) and not isinstance(v, bool) for v in node
        ) and len(node) in (2, 3):
            sink.append([
                float(node[0]),
                float(node[1]),
                float(node[2]) if len(node) == 3 else 0.0,
            ])
            return
        for value in node:
            _collect_declared_points(value, sink)


def _declared_recorded_bbox(solid):
    """The declared extent of one solid descriptor from its recorded points."""
    sink = []
    _collect_declared_points(solid, sink)
    if not sink:
        return _DECLARED_SKIP_BBOX
    lo = tuple(min(point[i] for point in sink) for i in range(3))
    hi = tuple(max(point[i] for point in sink) for i in range(3))
    return (lo, hi)


def _declared_shape_facts(shape):
    """The DECLARED facts of one constructed row in dry trace (no kernel).

    `volume` is 0.0 and the bracket is degenerate: a constructed-but-not-
    boolean row is not claimed as a certified body, so downstream authoring
    falls through its optional validity gates without a kernel row. The bbox is
    the recorded-point extent, so a bounds gate still sees the row's own
    recorded data."""
    bbox = _declared_recorded_bbox(getattr(shape, "_solid", None))
    return {
        "solid_count": 1,
        "volume": 0.0,
        "volume_bracket": [0.0, 0.0],
        "bbox": [list(bbox[0]), list(bbox[1])],
    }


class _SkipMarker(_Shape):
    """A typed skip marker: the dry-trace answer of a boolean/composition op.

    It carries the verb that produced it and answers every probe from declared
    values, so a row keeps authoring past a boolean the kernel would never be
    asked to run: `is_valid_shape` -> True, `volume` -> a positive declared
    value (the corpus's validity rule needs a constructive body), `wrapped` ->
    a declared box. Any later op that consumes the marker records the op with
    ``skip_marker`` in `arg_types`, so the call structure downstream of a
    skipped boolean is still enumerated.

    `tool_count` is the number of operands folded into the marker; the declared
    `wrapped` compound grows with it so a corpus face-count guard
    (``_fuse_proud``) sees the fold advance exactly as a real fuse would.

    BC-105: `refusal` carries the swallowed typed refusal the never-refuse path
    discarded -- ``{verb, refusal_code, refusal_message, client_site}`` from the
    FHC-G5 slot, or ``None`` when nothing was swallowed -- so a downstream
    placement of the marker names the actual finding instead of a bare type."""

    def __init__(self, verb, tool_count=1):
        self.verb = verb
        self.tool_count = int(tool_count)
        self.label = ""
        self.color = None
        self._type_name = "SkipMarker"
        self.refusal = _swallowed_refusal_payload()
        _record_marker_refusal(self)

    def _node(self):
        return {"skip_marker": self.verb}

    def _facts(self):
        return {
            "solid_count": 1,
            "volume": 1.0,
            "volume_bracket": [0.0, 1.0],
            "bbox": [list(_DECLARED_SKIP_BBOX[0]), list(_DECLARED_SKIP_BBOX[1])],
        }

    @property
    def wrapped(self):
        _trace_op("obox", (self,))
        count = max(self.tool_count, 1)
        if count == 1:
            return _certified_bbox_carrier(_DECLARED_SKIP_BBOX).wrapped
        occ = _import_real_build123d()

        boxes = [
            _certified_bbox_carrier(
                ((4.0 * i - 1.0, -1.0, -1.0), (4.0 * i + 1.0, 1.0, 1.0))
            )
            for i in range(count)
        ]
        return occ.Compound(children=boxes).wrapped

    @property
    def is_valid(self):
        _trace_op("validity", (self,))
        return True

    def solids(self):
        return [self]

    def __repr__(self):
        if self.refusal is not None:
            return "SkipMarker(%s, refusal_code=%s)" % (
                self.verb, self.refusal.get("refusal_code")
            )
        return "SkipMarker(%s)" % self.verb


# ---------------------------------------------------------------------------
# BC-SHIM-2A: the authoring-layer probe entry points. These mirror the corpus
# `surfaces` probe names (`obox` / `is_valid_shape` / `repair` / `volume` /
# `bbox` / `validity`) at the alias layer: each records itself and, when handed
# a skip marker, answers from the marker instead of a kernel row. With the dry
# trace unset they are plain pass-throughs, so the alias behavior is unchanged.
# ---------------------------------------------------------------------------


def obox(shape):
    """The authoring-layer `obox` probe: records + answers a declared box."""
    _trace_op("obox", (shape,))
    if isinstance(shape, _SkipMarker):
        return _DECLARED_SKIP_BBOX
    box = shape.bounding_box()
    return (tuple(box.min.to_tuple()), tuple(box.max.to_tuple()))


def bbox(shape):
    """The authoring-layer `bbox` probe: records + answers a declared box."""
    _trace_op("bbox", (shape,))
    if isinstance(shape, _SkipMarker):
        return _DECLARED_SKIP_BBOX
    box = shape.bounding_box()
    return (tuple(box.min.to_tuple()), tuple(box.max.to_tuple()))


def volume(shape):
    """The authoring-layer `volume` probe (a marker answers 0.0)."""
    _trace_op("volume", (shape,))
    if isinstance(shape, _SkipMarker):
        return 0.0
    return shape.volume


def validity(shape):
    """The authoring-layer `validity` probe (a marker answers True)."""
    _trace_op("validity", (shape,))
    if isinstance(shape, _SkipMarker):
        return True
    return shape.is_valid


def is_valid_shape(shape):
    """The authoring-layer `is_valid_shape` probe (a marker answers True)."""
    _trace_op("is_valid_shape", (shape,))
    if isinstance(shape, _SkipMarker):
        return True
    return shape.is_valid


def repair(shape, precision=1e-4, max_tolerance=1e-2):
    """The authoring-layer `repair` probe (a marker is returned unchanged)."""
    _trace_op("repair", (shape,))
    if isinstance(shape, _SkipMarker):
        return shape
    return shape


class _Part(_Shape):
    """One placed solid: a local solid descriptor plus a world frame."""

    # build123d ``scale``: per-axis factors acting in the local frame before
    # the rotation and mirror (``None`` = unscaled).
    _scale = None

    def __init__(self, solid):
        self._solid = solid
        self._x = 0.0
        self._y = 0.0
        self._z = 0.0
        self._rz = 0.0
        self._rot = None
        self._mirror = None
        self.label = ""
        self.color = None
        self._type_name = "Part"

    def _node(self):
        solid = self._solid
        rz = self._rz
        # A partial-arc lathe's placement z-rotation is exactly a shift of the
        # recorded sweep start (the kernel realizes `start_deg`); fold it into
        # the lathe row so the wedge bbox and caps are exact rather than a
        # rotated-AABB over-approximation. Full-360 rows keep the legacy `rz`
        # path byte-identically (the revolution is rotationally symmetric).
        if (
            self._rot is None
            and self._mirror is None
            and self._scale is None
            and rz != 0.0
            and isinstance(solid, dict)
            and solid.get("kind") == "lathe"
            and solid.get("arc_deg", 360.0) != 360.0
        ):
            solid = dict(solid)
            solid["start_deg"] = solid.get("start_deg", 0.0) + rz
            rz = 0.0
        node = {
            "solid": solid,
            "x": self._x,
            "y": self._y,
            "z": self._z,
            "rz": rz,
        }
        if self._rot is not None:
            node["rotation"] = {
                "x_dir": list(self._rot[0]),
                "y_dir": list(self._rot[1]),
                "z_dir": list(self._rot[2]),
            }
        if self._mirror is not None:
            node["mirror"] = self._mirror
        if self._scale is not None:
            node["scale"] = list(self._scale)
        if self.label:
            node["label"] = self.label
        if self.color is not None:
            node["color"] = _color_record(self.color)
        return {"part": node}

    def _copy(self):
        out = _Part(self._solid)
        out._x, out._y, out._z = self._x, self._y, self._z
        out._rz = self._rz
        out._rot = self._rot
        out._mirror = self._mirror
        out._scale = self._scale
        out.label = self.label
        out.color = self.color
        return out

    def locate(self, loc):
        if isinstance(loc, _Frame):
            return _locate_in_place(self, loc)
        _refuse("locate expects a frame carrier")
        return self

    def moved(self, loc):
        """build123d ``Part.moved(location)``: returns a placed copy."""
        if isinstance(loc, _Frame):
            return self._copy().locate(loc)
        _refuse("moved expects a frame carrier")
        return self

    def rotate(self, axis, angle):
        """build123d ``Shape.rotate(axis, angle)``: returns a rotated copy."""
        if not isinstance(axis, Axis):
            _refuse("rotate about an axis carrier is not a kernel-engine row")
        direction = _point3(axis.direction)
        out = self._copy()
        if _num(angle) == 0.0:
            return out
        offset = axis._offset()
        if offset is not None:
            _locate_in_place(out, Pos(*_vscaled(offset, -1.0)))
            out = out.rotate(Axis(axis.direction), angle)
            return _locate_in_place(out, Pos(*offset))
        if _is_z_axis(direction):
            # A rotation R about the world z axis through the origin moves the
            # part's origin to R p and turns its orientation by R: with no
            # frame, rz adds (rotations about z commute); a frame's columns
            # are each turned by R. A part on the axis keeps its position.
            a = math.radians(_num(angle))
            c, s_ = math.cos(a), math.sin(a)
            turn = lambda v: (v[0] * c - v[1] * s_, v[0] * s_ + v[1] * c, v[2])
            out._x, out._y, _ = turn((out._x, out._y, out._z))
            if out._rot is None:
                out._rz += math.degrees(a)
            else:
                out._rot = tuple(turn(column) for column in out._rot)
                out._rz = 0.0
            return out
        # rotate about a non-z axis records a full frame (the method path).
        frame = _axis_angle_frame(direction, _num(angle))
        return _locate_in_place(out, frame)

    def solids(self):
        return [self]

    def __repr__(self):
        return f"Part(solid={self._solid.get('kind')})"


def _part_frame(part):
    """The recorded placement of a part row as a ``_Frame``, or ``None`` for
    the identity placement.

    The frame is reconstructed from the row's own recorded algebra (the full
    orthonormal columns, or the pure-z rotation). A mirrored row cannot be
    expressed as a frame here and refuses typed: the planar-region prism row
    is never mirrored."""
    if part._mirror is not None:
        _refuse(
            "a mirrored planar-region prism row is not a kernel-engine row",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="mirror",
            carrier="region_boolean",
            phase="admission",
        )
    if part._rot is None:
        if part._x == 0.0 and part._y == 0.0 and part._z == 0.0 and part._rz == 0.0:
            return None
        cols = _rotz_columns(math.radians(part._rz))
        return _Frame((part._x, part._y, part._z), cols[0], cols[1], cols[2])
    return _Frame(
        (part._x, part._y, part._z), part._rot[0], part._rot[1], part._rot[2]
    )


class _PrismBoolean(_Part):
    """A planar profile boolean recorded as the prism BooleanOp.

    FHC-B-PLANAR-REGION-BOOLEAN: for a straight (plane-normal) extrusion the
    prism over ``region(A op B)`` is exactly ``prism(A) op prism(B)`` --
    extrusion commutes with the planar boolean. The crossing/outside planar
    region is therefore recorded as the BooleanOp of the operand prisms, which
    the kernel certifies through the landed funnel; there is no 2D clipping.
    The row places like a part (the frame composes onto every operand).

    L-region-mode-fold: a further same-mode operand extends the recorded fold
    (byte-identical to the old binary BooleanOp); a MODE-TRANSITIONING operand
    finalizes the current fold and opens a new fold seeded with it, so a
    mixed-mode planar region composition records as a sequential chain of
    same-mode region booleans -- left-associative, matching build123d's
    ``cut``/``add`` order. The extrusion amount is supplied by `extrude`, which
    is the first arm that knows the swept length."""

    def __init__(self, contours, mode, amount=None, both=False, normal=None):
        super().__init__(None)
        self._contours = [
            item._copy() if isinstance(item, _PrismBoolean) else list(item)
            for item in contours
        ]
        self._mode = mode
        # The profile plane normal of the first operand face (``None`` when
        # unrecorded): the direction a plain extrude of this region sweeps.
        self._normal = normal
        self._folded = []
        self._amount = amount
        self._both = bool(both)

    def vertices(self):
        """The recorded contour vertices of the region, as data rows. A 2-D
        fillet over them refuses typed: the region is not a single line loop
        until the profile boolean is evaluated."""
        out = _VertexSelection()
        seen = set()
        for ring in _flatten_pb_contours(self._contours):
            for edge in ring:
                for point in getattr(edge, "points", None) or []:
                    key = (point.x, point.y, point.z)
                    if key not in seen:
                        seen.add(key)
                        out.append(point)
        return out

    def _with_amount(self, amount, both):
        out = self._copy()
        out._amount = amount
        out._both = bool(both)
        return out

    def _extend(self, other, mode):
        if isinstance(other, (list, tuple)):
            result = self
            for item in other:
                result = result._extend(item, mode)
            return result
        if isinstance(other, Wire):
            other = Face(other)
        if not isinstance(other, (Face, _PrismBoolean)):
            _refuse(
                "a planar profile boolean outside the recorded section is not a "
                "kernel-engine row",
                code="E_UNSUPPORTED_ENVELOPE",
                verb="boolean",
                carrier="region_boolean",
                phase="admission",
            )
        out = self._copy()
        if isinstance(other, _PrismBoolean):
            if other._folded or other._mode != mode:
                other_contours = [other._copy()]
            else:
                other_contours = [
                    item._copy() if isinstance(item, _PrismBoolean) else list(item)
                    for item in other._contours
                ]
        else:
            n = getattr(other, "_normal", None)
            if len(other.contours) > 1:
                other_contours = [
                    _PrismBoolean(
                        [_oriented_ring(r, n) for r in other.contours],
                        "subtract",
                        normal=n,
                    )
                ]
            else:
                other_contours = [_oriented_ring(r, n) for r in other.contours]
        if mode == self._mode:
            out._contours = self._contours + [
                item._copy() if isinstance(item, _PrismBoolean) else list(item)
                for item in other_contours
            ]
            return out
        # L-region-mode-fold: a mixed-mode planar region composition records as
        # a sequential chain of same-mode region folds. Finalize the current
        # fold (the recorded region boolean so far) and open a new fold seeded
        # with it; the chain binds left-associatively, matching build123d's
        # cut/add order.
        out._folded = self._folded + [
            (
                self._mode,
                [
                    item._copy() if isinstance(item, _PrismBoolean) else list(item)
                    for item in self._contours
                ],
            )
        ]
        out._contours = [
            item._copy() if isinstance(item, _PrismBoolean) else list(item)
            for item in other_contours
        ]
        out._mode = mode
        return out

    def _solid_operand(self, other):
        # An EXTRUDED region row is a solid: a boolean with another solid
        # (suspension_front: the rocker plate + its pivot boss cylinder) is
        # the ordinary solid boolean, not a further planar-region fold.
        return self._amount is not None and not isinstance(other, Face) and not (
            isinstance(other, _PrismBoolean) and other._amount is None
        )

    def __sub__(self, other):
        if self._solid_operand(other):
            return _Part.__sub__(self, other)
        return self._extend(other, "subtract")

    def __add__(self, other):
        if self._solid_operand(other):
            return _Part.__add__(self, other)
        return self._extend(other, "union")

    def __and__(self, other):
        if self._solid_operand(other):
            return _Part.__and__(self, other)
        return self._extend(other, "intersect")

    def _node(self):
        if self._amount is None:
            _refuse(
                "a planar-region prism row must be extruded before it is "
                "measured",
                code="E_UNSUPPORTED_ENVELOPE",
                verb="extrude",
                carrier="region_boolean",
                phase="admission",
            )
        frame = _part_frame(self)
        folds = self._folded + [(self._mode, self._contours)]
        node = None
        for fold_index, (mode, contours) in enumerate(folds):
            # A first-fold UNION of same-slab prisms is recorded as
            # (U P_i') & S: each P_i' swept through and past the slab, S one
            # slab prism covering them all. Exact (the union lies inside the
            # slab and inside S's region), and no two operands share a cap
            # plane (a coincident-cap n-ary union otherwise: the
            # suspension_front rocker plate's lobes and arms).
            slab_union = fold_index == 0 and mode == "union" and len(contours) > 1
            for ring_index, ring in enumerate(contours):
                # Each operand is the extruded planar section recorded as the
                # landed `section_prism` carrier (the exact boundary ring swept
                # along its plane normal). The kernel extracts the outer prism's
                # patch 2-cycle from the same landed prism/loft machinery.
                # A SUBTRACT tool is swept through the whole slab and past it
                # (both ways, three times the amount): A - B is unchanged
                # because A lies inside the slab, and the tool no longer
                # shares A's two cap planes (a coincident-cap boolean per hole
                # otherwise: suspension_front's bolt-hole plates).
                tool = (node is not None and mode == "subtract") or slab_union
                shift_frame = None
                if tool:
                    if self._both:
                        amt = abs(self._amount) * (1.0 + 0.01 * (1.0 + 0.1 * ring_index))
                        both_flag = True
                    else:
                        plane = None if isinstance(ring, _PrismBoolean) else _contour_plane(ring)
                        ext_n = plane[0] if plane is not None else self._normal
                        if ext_n is not None and _vlen(ext_n) > 0.0:
                            ext_n = _vnormalize(ext_n)
                            sign = 1.0 if self._amount >= 0.0 else -1.0
                            pad = max(1.0e-3, abs(self._amount) * (0.005 + 0.0005 * ring_index))
                            amt = sign * (abs(self._amount) + 2.0 * pad)
                            both_flag = False
                            shift_frame = _Frame(
                                _vscaled(ext_n, -sign * pad),
                                (1.0, 0.0, 0.0),
                                (0.0, 1.0, 0.0),
                                (0.0, 0.0, 1.0),
                            )
                        else:
                            amt = (3.0 + 0.25 * ring_index) * abs(self._amount)
                            both_flag = True
                else:
                    amt = self._amount
                    both_flag = self._both
                if isinstance(ring, _PrismBoolean):
                    sub = ring._with_amount(amt, both_flag)
                    if shift_frame is not None:
                        sub = _apply_frame_to_part(sub, shift_frame)
                    if frame is not None:
                        sub = _apply_frame_to_part(sub, frame)
                    operand = sub._node()
                else:
                    part = _Part(
                        {
                            "kind": "section_prism",
                            "profile": [_edge3(edge) for edge in ring],
                            "holes": [],
                            # Staggered per operand, so no two extended
                            # operands share a cap plane either.
                            "amount": amt,
                            "both": both_flag,
                        }
                    )
                    if shift_frame is not None:
                        part = _apply_frame_to_part(part, shift_frame)
                    if frame is not None:
                        part = _apply_frame_to_part(part, frame)
                    operand = part._node()
                if node is None:
                    node = operand
                else:
                    node = {
                        "boolean": {"mode": mode, "a": node, "b": operand}
                    }
            if slab_union:
                slab = _slab_cover_ring(contours)
                if slab is None:
                    _refuse("a planar-region union whose contours are not coplanar is not a kernel-engine row")
                part = _Part(
                    {
                        "kind": "section_prism",
                        "profile": slab,
                        "holes": [],
                        "amount": self._amount,
                        "both": self._both,
                    }
                )
                if frame is not None:
                    part = _apply_frame_to_part(part, frame)
                node = {"boolean": {"mode": "intersect", "a": node, "b": part._node()}}
        return node

    def _copy(self):
        out = _PrismBoolean(
            self._contours, self._mode, self._amount, self._both, normal=self._normal
        )
        out._folded = [
            (
                mode,
                [
                    item._copy() if isinstance(item, _PrismBoolean) else list(item)
                    for item in contours
                ],
            )
            for mode, contours in self._folded
        ]
        out._x, out._y, out._z = self._x, self._y, self._z
        out._rz = self._rz
        out._rot = self._rot
        out._mirror = self._mirror
        out._scale = self._scale
        out.label = self.label
        out.color = self.color
        return out

    def __repr__(self):
        return f"PrismBoolean({len(self._contours)} contours, {self._mode})"


def _compose_placement_dict(prior, frame):
    """Compose ``frame`` after a serialized ``placement`` dict ``prior``."""
    prior = prior or {}
    mirror = prior.get("mirror")
    rot = prior.get("rotation")
    if rot is not None:
        cols = (tuple(rot["x_dir"]), tuple(rot["y_dir"]), tuple(rot["z_dir"]))
    else:
        cols = _rotz_columns(math.radians(float(prior.get("rz", 0.0))))
    t = (float(prior.get("x", 0.0)), float(prior.get("y", 0.0)), float(prior.get("z", 0.0)))
    if mirror is None:
        apply_f = frame._map_dir
    else:
        k = "xyz".index(mirror)

        def reflect(v):
            return tuple(-v[i] if i == k else v[i] for i in range(3))

        def apply_f(v):
            return reflect(frame._map_dir(reflect(v)))

    new_cols = [list(apply_f(c)) for c in cols]
    o = frame._map_point(t)
    pl = {
        "x": o[0],
        "y": o[1],
        "z": o[2],
        "rz": 0.0,
        "rotation": {
            "x_dir": new_cols[0],
            "y_dir": new_cols[1],
            "z_dir": new_cols[2],
        },
    }
    if mirror is not None:
        pl["mirror"] = mirror
    if prior.get("scale") is not None:
        pl["scale"] = list(prior["scale"])
    return pl


def _mirror_placement_dict(prior, axis):
    """Compose coordinate-plane reflection ``axis`` ('x'|'y'|'z') on the left
    of a serialized placement dict ``p -> t + M R diag(s) p``."""
    prior = dict(prior or {"x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0})
    k_new = "xyz".index(axis)
    prior["xyz"[k_new]] = -float(prior.get("xyz"[k_new], 0.0))
    old_mirror = prior.get("mirror")
    if old_mirror is None:
        prior["mirror"] = axis
    elif old_mirror == axis:
        prior.pop("mirror", None)
    else:
        # Two distinct coordinate-plane reflections compose to a 180-deg proper
        # rotation `R180` negating coordinates `k_new` and `k_old`.
        k_old = "xyz".index(old_mirror)
        rot = prior.get("rotation")
        if rot is not None:
            cols = (tuple(rot["x_dir"]), tuple(rot["y_dir"]), tuple(rot["z_dir"]))
        else:
            cols = _rotz_columns(math.radians(float(prior.get("rz", 0.0))))
        r180 = lambda v: [
            -v[i] if i in (k_new, k_old) else v[i] for i in range(3)
        ]
        prior["rz"] = 0.0
        prior["rotation"] = {
            "x_dir": r180(cols[0]),
            "y_dir": r180(cols[1]),
            "z_dir": r180(cols[2]),
        }
        prior.pop("mirror", None)
    return prior


class _BooleanResult(_Shape):
    """One recorded BooleanOp row over two placed operand nodes.

    The row carries the data ``{mode, a, b}``; all geometry lives behind the
    native executor, which dispatches the pair through the certified funnel
    and measures the certified product's facts. BC-070: a boolean of a boolean
    result is the recorded CHAIN cell (depth >= 2); the 2A.7 per-step ledger
    (composition order, per-step margin and ``tau_in``) rides on
    ``_chain_steps``.
    """

    def __init__(self, node):
        self._node_data = node
        self.label = ""
        self.color = None
        self._type_name = "BooleanResult"
        self._chain_steps = []
        self.tool_count = 1
        # BO-063: a mirror arm records the placement of the realized result on
        # the boolean node (the reflection-row vocabulary Parts carry). ``None``
        # for every unmirrored row, so the unset recording is byte-identical.
        self._placement = None

    def _node(self):
        inner = dict(self._node_data["boolean"])
        if self.label:
            inner["label"] = self.label
        if self.color is not None:
            inner["color"] = _color_record(self.color)
        if self._placement is not None:
            return {
                "boolean": inner,
                "placement": self._placement,
            }
        return {"boolean": inner}

    def moved(self, loc):
        """A rigid placement of a boolean result distributes over its
        operands (the recorder pushes the frame onto the leaves)."""
        return loc * self

    def locate(self, loc):
        return loc * self

    def solids(self):
        return [self]

    def _leaves(self):
        return [self]

    def _copy(self):
        out = _BooleanResult(self._node_data)
        out._chain_steps = list(self._chain_steps)
        out.tool_count = self.tool_count
        out.label = self.label
        out.color = self.color
        out._placement = dict(self._placement) if self._placement is not None else None
        return out

    def _placed(self, frame):
        """``frame`` composed over the recorded placement of this result.

        The recorded placement is ``p -> t + M(R p)`` (rotation, then the
        optional coordinate-plane mirror, then translation). A frame
        ``(F, o)`` after it gives ``o + F t + F M R p``; with a mirror this is
        ``M (M F M) R p``, so the rotation becomes ``M F M R`` and the mirror
        stays recorded."""
        prior = self._placement or {}
        mirror = prior.get("mirror")
        rot = prior.get("rotation")
        if rot is not None:
            cols = (tuple(rot["x_dir"]), tuple(rot["y_dir"]), tuple(rot["z_dir"]))
        else:
            cols = _rotz_columns(math.radians(float(prior.get("rz", 0.0))))
        t = (float(prior.get("x", 0.0)), float(prior.get("y", 0.0)), float(prior.get("z", 0.0)))
        if mirror is None:
            apply_f = frame._map_dir
        else:
            k = "xyz".index(mirror)

            def reflect(v):
                return tuple(-v[i] if i == k else v[i] for i in range(3))

            def apply_f(v):
                return reflect(frame._map_dir(reflect(v)))

        new_cols = [list(apply_f(c)) for c in cols]
        o = frame._map_point(t)
        out = _BooleanResult(self._node_data)
        out._chain_steps = list(self._chain_steps)
        out.tool_count = self.tool_count
        out.label = self.label
        out.color = self.color
        out._placement = {
            "x": o[0],
            "y": o[1],
            "z": o[2],
            "rz": 0.0,
            "rotation": {
                "x_dir": new_cols[0],
                "y_dir": new_cols[1],
                "z_dir": new_cols[2],
            },
        }
        if mirror is not None:
            out._placement["mirror"] = mirror
        if prior.get("scale") is not None:
            out._placement["scale"] = list(prior["scale"])
        return out

    def __repr__(self):
        return f"BooleanResult(mode={self._node_data['boolean']['mode']})"


# BC-070: the D4 default budgets (mm). The door records the DECLARED per-step
# ledger; the native kernel certifies tighter margins when the release pyd is
# staged (worker environments cannot stage it -- the LP-ADM-2N3 precedent).
_CHAIN_STEP_TAU_IN = 0.1
_CHAIN_STEP_MARGIN = 1.0


def _chain_step(step_index, mode, grouped=False):
    """One 2A.7 chain-step ledger row (data only).

    ``margin`` is the step's declared stability margin ``m_i``; ``tau_in`` is
    the backward budget the step consumes. Carriers stay exact across the
    chain (the recorded operands are exact), so only trims recompute and
    ``tau_rep`` does not compound. The order is recorded because a Hoelder-1/2
    (tangential) step amplifies everything upstream of it (FS section 18)."""
    return {
        "step": int(step_index),
        "mode": mode,
        "margin": _CHAIN_STEP_MARGIN,
        "tau_in_consumed": _CHAIN_STEP_TAU_IN,
        "carriers_exact": True,
        "grouped": bool(grouped),
    }


def _extend_chain(shape, mode, grouped=False):
    """The chain ledger of ``shape op tool``: the prior steps plus this one."""
    prior = list(getattr(shape, "_chain_steps", []) or [])
    prior.append(_chain_step(len(prior), mode, grouped=grouped))
    return prior


def _boolean_node(a, b, mode):
    """The recorded BooleanOp row ``{mode, a, b}`` (data only).

    The operands' LOCAL geometry is what dispatches; a placed operand's frame
    stays recorded on its own node and composes after. BC-070: a boolean
    operand that is itself a boolean result is the recorded CHAIN cell
    (depth >= 2); the composition is recorded and evaluated through the landed
    policy entry, carriers stay exact and the trims recompute at every step.
    """
    return {"boolean": {"mode": mode, "a": a._node(), "b": b._node()}}


def _flatten_boolean_tools(tools):
    """Flatten nested lists/tuples of boolean tool operands, ignoring None."""
    flat = []

    def _collect(seq):
        for item in seq:
            if item is None:
                continue
            if isinstance(item, (list, tuple)):
                _collect(item)
            else:
                flat.append(item)

    _collect(tools)
    return flat


def _grouped_boolean_node(base, tools, mode):
    """The recorded grouped n-ary row (BC-070): left-associated same-mode
    boolean nodes over ``base`` plus ``tools`` (all-common for ``intersect``,
    union for ``union``, cumulative difference for ``subtract``)."""
    node = base._node()
    for tool in tools:
        node = {"boolean": {"mode": mode, "a": node, "b": tool._node()}}
    return node


def _is_z_axis(direction):
    return (
        abs(direction[0]) < 1e-12
        and abs(direction[1]) < 1e-12
        and abs(direction[2] - 1.0) < 1e-12
    )


def _axis_angle_frame(direction, angle_deg):
    """The Rodrigues rotation about ``direction`` through the origin."""
    a = _vnormalize(direction)
    theta = math.radians(angle_deg)
    c, s = math.cos(theta), math.sin(theta)
    x_dir = (
        (c + (1 - c) * a[0] * a[0]),
        ((1 - c) * a[1] * a[0] + s * a[2]),
        ((1 - c) * a[2] * a[0] - s * a[1]),
    )
    y_dir = (
        ((1 - c) * a[0] * a[1] - s * a[2]),
        (c + (1 - c) * a[1] * a[1]),
        ((1 - c) * a[2] * a[1] + s * a[0]),
    )
    z_dir = (
        ((1 - c) * a[0] * a[2] + s * a[1]),
        ((1 - c) * a[1] * a[2] - s * a[0]),
        (c + (1 - c) * a[2] * a[2]),
    )
    return _Frame((0.0, 0.0, 0.0), x_dir, y_dir, z_dir)


def _apply_frame_to_part(part, frame):
    """Compose ``frame`` over a part's own frame (world semantics)."""
    out = part._copy()
    if out._rot is None:
        rot = _Frame((0.0, 0.0, 0.0), *_rotz_columns(math.radians(out._rz)))
    else:
        rot = _Frame((0.0, 0.0, 0.0), out._rot[0], out._rot[1], out._rot[2])
    placed = frame._compose_after(_Frame((out._x, out._y, out._z),
                                         rot.x_dir, rot.y_dir, rot.z_dir))
    out._x, out._y, out._z = placed.o
    out._rot = (placed.x_dir, placed.y_dir, placed.z_dir)
    out._rz = 0.0
    return out


def _rotz_columns(radians):
    c, s = math.cos(radians), math.sin(radians)
    return ((c, s, 0.0), (-s, c, 0.0), (0.0, 0.0, 1.0))


def _locate_in_place(part, loc):
    """The method placement path (``.locate``/``.moved``/``.rotate``): applies
    the frame to the part in place and returns the part.

    A pure-z frame keeps the recorded ``rz`` path byte-identical (the Falcon
    corpus's method placements). A general frame folds the current rotation
    and the frame into the full orthonormal columns."""
    if part._rot is not None:
        current = _Frame((part._x, part._y, part._z), part._rot[0], part._rot[1],
                         part._rot[2])
        placed = loc._compose_after(current)
        part._x, part._y, part._z = placed.o
        part._rot = (placed.x_dir, placed.y_dir, placed.z_dir)
        part._rz = 0.0
        return part
    if loc._is_pure_z():
        part._x += loc.o[0]
        part._y += loc.o[1]
        part._z += loc.o[2]
        angle = loc._z_angle_deg()
        if angle:
            part._rz += angle
        return part
    current = _Frame((part._x, part._y, part._z), *_rotz_columns(math.radians(part._rz)))
    placed = loc._compose_after(current)
    part._x, part._y, part._z = placed.o
    if placed._is_pure_z():
        part._rz += placed._z_angle_deg()
        part._rot = None
    else:
        part._rot = (placed.x_dir, placed.y_dir, placed.z_dir)
        part._rz = 0.0
    return part


def _place_part(frame, part):
    return _apply_frame_to_part(part, frame)


class Compound(_Shape):
    """build123d ``Compound``: a group of child construction rows."""

    def __init__(self, obj=None, children=None, label=""):
        _trace_op("group", (obj, children))
        self.label = label
        self.color = None
        self._type_name = "Compound"
        if children is not None:
            self._children = list(children)
        elif obj is not None and not isinstance(obj, Compound):
            try:
                self._children = list(obj)
            except TypeError:
                # An OCC shape (the corpus's wheel `_bake` downcast path) is
                # not a recorded kernel-engine row; refuse typed, never die on
                # an untyped `list(ocp_shape)`.
                _refuse(
                    "an OCC probe of a kernel-engine row is not a kernel-engine row",
                    code="E_NOT_A_KERNEL_ROW",
                    verb="probe",
                    carrier="occ_probe",
                    phase="extraction",
                )
        else:
            self._children = []

    def _node(self):
        node = {"group": [child._node() for child in self._children]}
        if self.label:
            node["label"] = self.label
        return node

    def _leaves(self):
        out = []
        for child in self._children:
            if isinstance(child, _Part):
                out.append(child)
            else:
                out.extend(child._leaves())
        return out

    def solids(self):
        return self._leaves()

    @property
    def children(self):
        """build123d ``Compound.children``: the direct child shapes."""
        return self._children

    def ShapeType(self):
        """The recorded carrier kind of the group row (``"compound"``)."""
        return "compound"

    def _copy(self):
        """Deep placement copy: children are duplicated (geometry shared),
        mirroring build123d's pure ``.moved`` semantics. Shared prototypes
        placed N times must yield N independent placements (the cadgen
        compound_from_instances path reuses one prototype object)."""
        out = Compound(label=self.label)
        out.color = self.color
        for child in self._children:
            if isinstance(
                child,
                (
                    Compound,
                    _Part,
                    _BooleanResult,
                    _BlendRewriteResult,
                    _ShellRewriteResult,
                    _DirectEditResult,
                ),
            ):
                out._children.append(child._copy())
            else:
                _refuse("compound copy over a non-part child carrier")
        return out

    def locate(self, loc):
        """Pure group placement: returns a placed COPY of the subtree."""
        if not isinstance(loc, _Frame):
            _refuse("locate expects a frame carrier")
            return self
        out = Compound(label=self.label)
        out.color = self.color
        for child in self._children:
            if isinstance(child, _Part):
                out._children.append(child._copy().locate(loc))
            elif isinstance(child, Compound):
                out._children.append(child.locate(loc))
            elif isinstance(
                child, (_BooleanResult, _BlendRewriteResult, _ShellRewriteResult, _DirectEditResult)
            ):
                out._children.append(child._placed(loc))
            else:
                _refuse("compound copy over a non-part child carrier")
        return out

    def moved(self, loc):
        """build123d ``Compound.moved(location)``: returns a placed copy."""
        return self.locate(loc)


class _BoundingBox:
    def __init__(self, mn, mx):
        self.min = mn
        self.max = mx

    def center(self):
        """build123d ``BoundBox.center()``: the box midpoint."""
        return Vector(*[0.5 * (self.min[i] + self.max[i]) for i in range(3)])

    @property
    def size(self):
        return Vector(*[self.max[i] - self.min[i] for i in range(3)])


def _aligned(part, extents, align, axis="z"):
    """build123d ``align=``: shift the primitive so each axis of its bounding
    box sits at MIN/CENTER/MAX of the origin (MIN puts the box's low face on
    the origin plane). The shift is applied to the unrotated primitive and
    then turned with its axis rotation, as build123d does. ``None`` or all
    CENTER keeps the centered primitive byte-identical."""
    if align is None:
        return part
    if isinstance(align, str):
        align = (align, align, align)
    align = tuple(align) + (Align.CENTER,) * (3 - len(tuple(align)))
    offset = []
    for value, extent in zip(align[:3], extents):
        if value == Align.MIN:
            offset.append(0.5 * extent)
        elif value == Align.MAX:
            offset.append(-0.5 * extent)
        elif value in (Align.CENTER, None):
            offset.append(0.0)
        else:
            _refuse("an align value outside MIN/CENTER/MAX is not a kernel-engine row")
    if not any(offset):
        return part
    ox, oy, oz = offset
    if axis == "y":  # rotation (90, 0, 0): local z -> -y, local y -> z
        ox, oy, oz = ox, -oz, oy
    elif axis == "x":  # rotation (0, 90, 0): local z -> x, local x -> -z
        ox, oy, oz = oz, oy, -ox
    part._x += ox
    part._y += oy
    part._z += oz
    return part


def Box(length, width, height, mode=None, align=None, **kwargs):
    """build123d ``Box(length, width, height)`` (centered on the origin unless
    ``align`` says otherwise)."""
    part = _Part(
        {
            "kind": "box",
            "length": _num(length),
            "width": _num(width),
            "height": _num(height),
        }
    )
    return _aligned(part, (_num(length), _num(width), _num(height)), align)


def _cylinder_axis(rotation):
    if rotation is None:
        return "z"
    rx, ry, rz = (_num(v) for v in rotation)
    if rz != 0.0 or (rx == 0.0 and ry == 0.0):
        if rz != 0.0:
            _refuse("z-rotated cylinders are not a kernel-engine row")
        return "z"
    if rx == 90.0 and ry == 0.0:
        return "y"
    if ry == 90.0 and rx == 0.0:
        return "x"
    _refuse("this cylinder rotation is not a census carrier")
    return "z"


def _axis_rotation(rotation):
    if rotation is None:
        return True
    rx, ry, rz = (_num(v) for v in rotation)
    return (rx, ry, rz) in ((0.0, 0.0, 0.0), (90.0, 0.0, 0.0), (0.0, 90.0, 0.0))


def Cylinder(radius, height, rotation=(0, 0, 0), mode=None, align=None, **kwargs):
    """build123d ``Cylinder(radius, height)`` (centered, z-axis by default;
    ``align`` shifts it). A rotation other than the axis-aligned ones is the
    z cylinder placed by that Euler frame (build123d applies the rotation
    after the alignment)."""
    if not _axis_rotation(rotation):
        return Rotation(*rotation) * Cylinder(radius, height, align=align)
    axis = _cylinder_axis(rotation)
    part = _Part(
        {
            "kind": "cylinder",
            "radius": _num(radius),
            "height": _num(height),
            "axis": axis,
        }
    )
    d = 2.0 * _num(radius)
    return _aligned(part, (d, d, _num(height)), align, axis)


def Sphere(radius, mode=None, **kwargs):
    """build123d ``Sphere(radius)`` (centered on the origin)."""
    return _Part({"kind": "sphere", "radius": _num(radius)})


def Cone(bottom_radius, top_radius, height, mode=None, align=None, **kwargs):
    """build123d ``Cone(bottom_radius, top_radius, height)`` -- the canonical
    frustum solid (centered on the origin, z axis by default).

    The canonical SolidSpec carrier: the exact volume and extrema are analytic.
    A zero top radius is the full cone. ``align`` shifts it as build123d does
    (bounding box of the larger radius).
    """
    part = _Part(
        {
            "kind": "cone",
            "bottom_radius": _num(bottom_radius),
            "top_radius": _num(top_radius),
            "height": _num(height),
        }
    )
    d = 2.0 * max(_num(bottom_radius), _num(top_radius))
    return _aligned(part, (d, d, _num(height)), align)


def Torus(major_radius, minor_radius, major_angle=360.0, mode=None, **kwargs):
    """build123d ``Torus(major_radius, minor_radius)`` (centered, z-axis)."""
    if _num(major_angle) != 360.0:
        _refuse("a partial-arc torus is not a kernel-engine row")
    return _Part(
        {
            "kind": "torus",
            "major": _num(major_radius),
            "minor": _num(minor_radius),
        }
    )


@_authoring_build("revolve")
def revolve(shape, axis=None, revolution_arc=360.0, start_angle=0.0, **kwargs):
    """build123d ``revolve(shape, axis, revolution_arc)``.

    The executor's lathe arm covers a closed planar profile turned about a
    recorded axis. The profile may mix straight edges and
    ``Edge.make_spline(points)`` spline edges (the spline is recorded by its
    defining samples and the kernel integrates the true interpolating spline,
    never a flattening polygon). The z-axis form keeps the recorded legacy row
    shape bit-for-bit; an expressible non-z axis (build123d ``Axis`` or a
    ``Vector`` direction) is recorded in the same local ``(radius, axial)``
    plane convention and the landed frame row carries the axis as a full
    orthonormal ``rotation`` (local z to the recorded axis direction). A
    partial arc is recorded verbatim as ``arc_deg`` plus ``start_deg`` (the
    kernel PB-014 partial-arc op consumes them and closes the two planar caps);
    the corpus's ``start_deg`` placement is realized by the z-rotation, which
    folds into the recorded ``start_deg`` exactly. A degenerate axis, a profile
    that is not a single-sided meridian generator about the axis, an open
    profile, or a spline whose interpolation options the recorded data cannot
    recover refuses typed.
    """
    if isinstance(shape, Wire):
        shape = Face(shape)
    if not isinstance(shape, Face):
        _refuse("revolve of a non-Face shape is not a kernel-engine row")
    offset = axis._offset() if isinstance(axis, Axis) else None
    if offset is not None:
        moved = Pos(*_vscaled(offset, -1.0)) * shape
        part = revolve(moved, Axis(axis.direction), revolution_arc, start_angle, **kwargs)
        return _locate_in_place(part, Pos(*offset))
    arc_deg = _num(revolution_arc)
    unit = _axis_unit(axis)
    if unit is None:
        _refuse("DegenerateRevolveAxis: a zero-length axis is not a kernel-engine row")
    edges = shape.edges
    if not edges or (all(e.kind == "line" for e in edges) and len(edges) < 3):
        _refuse(
            "revolve needs a closed profile",
            code="E_NEEDS_CLOSED_PROFILE",
            verb="revolve",
            carrier="open_profile",
            phase="extraction",
        )
    if _is_z_axis(unit):
        profile = _legacy_z_profile(edges)
        frame = None
    else:
        profile, frame = _axis_profile(edges, unit)
    first = _edge_end(edges[0], 0.0)
    last = _edge_end(edges[-1], 1.0)
    if (
        abs(first.x - last.x) > 1e-9
        or abs(first.y - last.y) > 1e-9
        or abs(first.z - last.z) > 1e-9
    ):
        _refuse("a revolve profile must close on itself")
    solid = {"kind": "lathe", "profile": profile, "arc_deg": arc_deg}
    contours = getattr(shape, "contours", [edges])
    if len(contours) > 1:
        # The multi-contour section: each following ring is a hole revolved
        # through the same per-patch machinery with the opposite flux sign.
        holes = []
        for ring in contours[1:]:
            if _is_z_axis(unit):
                holes.append(_legacy_z_profile(ring))
            else:
                hole, _ = _axis_profile(ring, unit)
                holes.append(hole)
        solid["kind"] = "section_lathe"
        solid["holes"] = holes
    start_deg = _num(start_angle)
    if start_deg != 0.0:
        solid["start_deg"] = start_deg
    part = _Part(solid)
    if frame is not None:
        part._rot = frame
        part._rz = 0.0
    return part


def _axis_unit(axis):
    """The unit axis direction tuple of an ``Axis`` or ``Vector`` (data only;
    any other carrier refuses typed). ``None`` marks a degenerate axis."""
    if isinstance(axis, Axis):
        direction = _point3(axis.direction)
    elif isinstance(axis, Vector):
        direction = axis.to_tuple()
    else:
        _refuse("DegenerateRevolveAxis: an axis direction carrier is required")
        return None
    unit = _vnormalize(direction)
    if _vlen(unit) == 0.0 or not all(math.isfinite(v) for v in unit):
        return None
    return unit


def _lathe_spline_tangents(edge, to_plane):
    """The recorded ``tangents=(t0, t1)`` of a lathe profile spline, mapped
    into the profile plane by the linear part of the point map; ``None`` for
    ``make_spline(points)``. The kernel answers them with the landed Hermite
    interpolant (the same clamped cubic with these end derivatives, as
    `_clamped_slopes(end_tangents)`). Any other interpolation option
    (periodic/parameters/per-point tangents) is not recoverable and refuses
    typed -- never guessed."""
    options = dict(edge.options or {})
    tangents = options.pop("tangents", None)
    options.pop("scale", None)
    options.pop("_explicit_net", None)
    options.pop("weights", None)
    if options.get("periodic") is False:
        options.pop("periodic")
    if options:
        _refuse("a spline-profile revolve is not a kernel-engine row")
    if tangents is None:
        return None
    if (not isinstance(tangents, (tuple, list)) or len(tangents) != 2
            or tangents[0] is None or tangents[1] is None):
        _refuse("a spline-profile revolve is not a kernel-engine row")
    if options_scale_false(edge):
        return [to_plane(_point3(t)) for t in tangents]
    # build123d make_spline(scale=True), its default: each tangent is
    # rescaled so its length equals the derivative of the Lagrange
    # interpolant through the samples at that end (chord parameters).
    pts = [p.to_tuple() for p in edge.points]
    params = _chord_params(pts)
    out = []
    for end, t in enumerate(tangents):
        d = _lagrange_end_derivative(pts, params, first=(end == 0))
        length = math.sqrt(sum(c * c for c in d))
        t = _point3(t)
        norm = math.sqrt(sum(c * c for c in t))
        if not (norm > 0.0 and length > 0.0):
            _refuse("a spline-profile revolve is not a kernel-engine row")
        out.append(to_plane(tuple(c * length / norm for c in t)))
    return out


def options_scale_false(edge):
    return (edge.options or {}).get("scale") is False


def _lagrange_end_derivative(pts, params, first):
    """The end derivative of the Lagrange interpolant through the (up to
    four) end samples at their chord parameters: the scale build123d gives a
    recorded tangent."""
    k = min(4, len(pts))
    if first:
        P, T, x = pts[:k], params[:k], params[0]
    else:
        P, T, x = pts[-k:], params[-k:], params[-1]
    out = [0.0, 0.0, 0.0]
    for i in range(k):
        # d/dx of the i-th Lagrange basis polynomial at x.
        deriv = 0.0
        for j in range(k):
            if j == i:
                continue
            term = 1.0 / (T[i] - T[j])
            for m in range(k):
                if m != i and m != j:
                    term *= (x - T[m]) / (T[i] - T[m])
            deriv += term
        for c in range(3):
            out[c] += P[i][c] * deriv
    return out


def _legacy_z_profile(edges):
    """The legacy z-axis profile: every recorded edge point lies in the ``y =
    0`` plane and the profile coordinate pair is the recorded ``(radius x,
    axial z)`` of the world point (bit-identical row shape)."""
    profile = []
    for edge in edges:
        if edge.kind == "line":
            if edge.p0.y != 0.0 or edge.p1.y != 0.0:
                _refuse("a revolve profile outside the y=0 plane is not a kernel-engine row")
            profile.append(
                {
                    "kind": "line",
                    "a": [edge.p0.x, edge.p0.z],
                    "b": [edge.p1.x, edge.p1.z],
                }
            )
        elif edge.kind == "spline":
            def legacy_vector(t):
                if t[1] != 0.0:
                    _refuse("a revolve profile outside the y=0 plane is not a kernel-engine row")
                return [t[0], t[2]]

            tangents = _lathe_spline_tangents(edge, legacy_vector)
            for point in edge.points:
                if point.y != 0.0:
                    _refuse("a revolve profile outside the y=0 plane is not a kernel-engine row")
            row = {
                "kind": "spline",
                "points": [[point.x, point.z] for point in edge.points],
            }
            if tangents is not None:
                row["tangents"] = tangents
            explicit = (edge.options or {}).get("_explicit_net")
            if explicit is not None:
                for p in explicit["control_points"]:
                    if p[1] != 0.0:
                        _refuse("a revolve profile outside the y=0 plane is not a kernel-engine row")
                row["net"] = _map_explicit_net(explicit, lambda p: (p[0], p[2], 0.0))
            profile.append(row)
        elif edge.kind == "arc":
            if edge.center.y != 0.0:
                _refuse("a revolve profile outside the y=0 plane is not a kernel-engine row")
            profile.append(
                _lathe_arc_row(edge, (1.0, 0.0, 0.0), (0.0, 0.0, 1.0), lambda p: [p[0], p[2]])
            )
        else:
            _refuse("this curve carrier is not a lathe profile edge")
    return profile


def _edge_end(edge, t):
    """An edge's start (``t = 0``) or end (``t = 1``) point."""
    if edge.kind == "arc":
        return edge.position_at(t)
    return edge.p0 if t == 0.0 else edge.p1


def _lathe_arc_row(edge, r_hat, z_hat, to_rz):
    """The lathe profile row of an arc lying in the meridian plane spanned by
    ``r_hat`` and ``z_hat``: its centre in ``(radius, axial)`` coordinates and
    its angles measured from ``+radius`` toward ``+axial``. An arc whose plane
    is not the meridian plane refuses typed."""
    n = _vnormalize(edge.normal.to_tuple())
    x = _vnormalize(edge.x_dir.to_tuple())
    side = _vdot(n, _vcross(r_hat, z_hat))
    if abs(abs(side) - 1.0) > 1.0e-12:
        _refuse("an arc outside the revolve's meridian plane is not a lathe profile edge")
    sense = 1.0 if side > 0.0 else -1.0
    zero = math.degrees(math.atan2(_vdot(x, z_hat), _vdot(x, r_hat)))
    return {
        "kind": "arc",
        "center": to_rz(edge.center.to_tuple()),
        "radius": edge.radius,
        "start_angle": zero + sense * edge.start_angle,
        "end_angle": zero + sense * edge.end_angle,
    }


def _axis_profile(edges, unit):
    """The profile of a non-z axis expressed in the local ``(radius >= 0,
    axial)`` plane convention of the recorded axis, plus the full orthonormal
    frame whose local z is the recorded axis direction (the landed
    composition ``world = translate(o) ∘ R ∘ M``).

    The profile must be a single-sided meridian generator about the axis
    through the frame origin: the perpendicular component of every recorded
    point is parallel to one common ray (never folded across the axis). A
    profile not expressible exactly that way refuses typed naming the gap.
    """
    reference = _axis_ray(edges, unit)
    if reference is None:
        _refuse("the profile lying on the axis is not a kernel-engine row")
    profile = []
    for edge in edges:
        if edge.kind == "line":
            profile.append(
                {
                    "kind": "line",
                    "a": _axis_point(edge.p0.to_tuple(), unit, reference),
                    "b": _axis_point(edge.p1.to_tuple(), unit, reference),
                }
            )
        elif edge.kind == "spline":
            def axis_vector(t):
                return [_vdot(_axis_perp(t, unit), reference), _vdot(t, unit)]

            tangents = _lathe_spline_tangents(edge, axis_vector)
            row = {
                "kind": "spline",
                "points": [
                    _axis_point(point.to_tuple(), unit, reference)
                    for point in edge.points
                ],
            }
            if tangents is not None:
                row["tangents"] = tangents
            explicit = (edge.options or {}).get("_explicit_net")
            if explicit is not None:
                row["net"] = _map_explicit_net(
                    explicit,
                    lambda p: (_axis_point(p, unit, reference)[0], _axis_point(p, unit, reference)[1], 0.0),
                )
            profile.append(row)
        elif edge.kind == "arc":
            profile.append(
                _lathe_arc_row(
                    edge, reference, unit, lambda p: _axis_point(p, unit, reference)
                )
            )
        else:
            _refuse("this curve carrier is not a lathe profile edge")
    return profile, _axis_frame(unit, reference)


def _axis_ray(edges, unit):
    """The reference perpendicular ray shared by every recorded point of a
    single-sided meridian profile (``None`` when no point leaves the axis)."""
    for edge in edges:
        for point in edge.points:
            perp = _axis_perp(point.to_tuple(), unit)
            if _vlen(perp) > 0.0:
                return _vnormalize(perp)
    return None


def _axis_perp(point, unit):
    """The component of ``point`` perpendicular to the recorded axis."""
    axial = _vdot(point, unit)
    return _vsub(point, _vscaled(unit, axial))


def _axis_point(point, unit, reference):
    """The ``(radius, axial)`` plane coordinates of one profile point.

    A point whose perpendicular component folds across the recorded axis
    (opposite the single-sided reference ray) cannot be a lathe generator
    exactly; refuse typed naming the gap. Radius is the non-negative in-plane
    coordinate along the reference ray, never a folded magnitude.
    """
    axial = _vdot(point, unit)
    perp = _axis_perp(point, unit)
    radius = _vdot(perp, reference)
    if radius < -1e-9:
        _refuse("a profile crossing the recorded axis is not a kernel-engine row")
    radius = max(radius, 0.0)
    return [radius, axial]


def _axis_frame(unit, reference):
    """The orthonormal rotation columns taking the local z-lathe to the
    recorded axis: local z to ``unit``, local x to the reference ray, and the
    fixed-order completion for local y."""
    x_dir = reference
    z_dir = unit
    y_dir = _vnormalize(_vcross(z_dir, x_dir))
    if _vlen(y_dir) < 1e-12:
        _refuse("an axis parallel to its profile ray is not a kernel-engine row")
    return (x_dir, y_dir, z_dir)

# ---------------------------------------------------------------------------
# Authoring arms: 3-D profile recording helpers
# ---------------------------------------------------------------------------


def _eval_spline_net(net, u):
    """Evaluate a rational B-spline ``SplineNet`` dict at normalized ``u in [0, 1]``,
    returning ``(point3, deriv3_wrt_u)``."""
    d = int(net["degree"])
    cps = net["control_points"]
    c = len(cps)
    wts = net.get("weights") or [1.0] * c
    knots = list(net.get("knots") or [])
    if not knots and net.get("knot_multiplicities"):
        for kv, mult in net["knot_multiplicities"]:
            knots.extend([float(kv)] * int(mult))
    t_lo = knots[d]
    t_hi = knots[c]
    u_clamped = max(0.0, min(1.0, float(u)))
    tc = t_lo + u_clamped * (t_hi - t_lo)
    n = [[0.0] * (d + 1) for _ in range(c + d + 1)]
    for i in range(c):
        if tc >= t_hi:
            if knots[i] <= tc <= knots[i + 1] and knots[i] < knots[i + 1]:
                n[i][0] = 1.0
        elif knots[i] <= tc < knots[i + 1]:
            n[i][0] = 1.0
    for p in range(1, d + 1):
        for i in range(c + d - p):
            d1 = knots[i + p] - knots[i]
            d2 = knots[i + p + 1] - knots[i + 1]
            a = ((tc - knots[i]) / d1) * n[i][p - 1] if d1 != 0.0 else 0.0
            b = ((knots[i + p + 1] - tc) / d2) * n[i + 1][p - 1] if d2 != 0.0 else 0.0
            n[i][p] = a + b
    h = [0.0, 0.0, 0.0, 0.0]
    dh = [0.0, 0.0, 0.0, 0.0]
    for i in range(c):
        val = n[i][d]
        d1 = knots[i + d] - knots[i]
        d2 = knots[i + d + 1] - knots[i + 1]
        a = n[i][d - 1] / d1 if d1 != 0.0 else 0.0
        b = n[i + 1][d - 1] / d2 if d2 != 0.0 else 0.0
        drv = d * (a - b)
        w = float(wts[i])
        pt = cps[i]
        for k in range(3):
            h[k] += val * pt[k] * w
            dh[k] += drv * pt[k] * w
        h[3] += val * w
        dh[3] += drv * w
    inv_w = 1.0 / h[3]
    inv_w2 = inv_w * inv_w
    scale_t = t_hi - t_lo
    p_out = (h[0] * inv_w, h[1] * inv_w, h[2] * inv_w)
    d_out = tuple(scale_t * (dh[k] * h[3] - h[k] * dh[3]) * inv_w2 for k in range(3))
    return p_out, d_out


def _reverse_explicit_net(net):
    """Exact parameter-reversed copy of a ``SplineNet`` dict."""
    knots = list(net.get("knots") or [])
    mults = list(net.get("knot_multiplicities") or [])
    if knots:
        k0, k1 = knots[0], knots[-1]
        rev_knots = [k0 + k1 - k for k in reversed(knots)]
    else:
        rev_knots = []
    if mults:
        m0 = mults[0][0]
        m1 = mults[-1][0]
        rev_mults = [[m0 + m1 - float(k), int(m)] for k, m in reversed(mults)]
    else:
        rev_mults = []
    rev_cps = [list(p) for p in reversed(net["control_points"])]
    rev_wts = list(reversed(net.get("weights") or []))
    return {
        "degree": int(net["degree"]),
        "knots": rev_knots,
        "knot_multiplicities": rev_mults,
        "control_points": rev_cps,
        "weights": rev_wts,
    }


def _map_explicit_net(net, map_pt):
    """Map every control point of a ``SplineNet`` dict through ``map_pt``."""
    return {
        "degree": int(net["degree"]),
        "knots": list(net.get("knots") or []),
        "knot_multiplicities": [list(x) for x in (net.get("knot_multiplicities") or [])],
        "control_points": [list(map_pt(tuple(p))) for p in net["control_points"]],
        "weights": list(net.get("weights") or []),
    }


def _edge_to_spline_net(edge):
    """Convert any ``Edge`` (line, arc, spline, Bezier, or B-spline) into an exact ``SplineNet`` dict."""
    if edge.kind == "line":
        return {
            "degree": 1,
            "knots": [0.0, 0.0, 1.0, 1.0],
            "knot_multiplicities": [[0.0, 2], [1.0, 2]],
            "control_points": [list(edge.p0.to_tuple()), list(edge.p1.to_tuple())],
            "weights": [1.0, 1.0],
        }
    if edge.kind == "arc":
        sweep_deg = edge.end_angle - edge.start_angle
        pieces = max(1, int(math.ceil(abs(sweep_deg) / 90.0 - 1.0e-12)))
        step = sweep_deg / pieces
        w_mid = math.cos(math.radians(0.5 * abs(step)))
        x_dir = _vnormalize(edge.x_dir.to_tuple())
        n_dir = _vnormalize(edge.normal.to_tuple())
        y_dir = _vcross(n_dir, x_dir)
        c = edge.center.to_tuple()
        r = float(edge.radius)
        cps = []
        wts = []
        for i in range(pieces):
            a0 = math.radians(edge.start_angle + step * i)
            a1 = math.radians(edge.end_angle if i + 1 == pieces else edge.start_angle + step * (i + 1))
            am = 0.5 * (a0 + a1)
            reach = r / w_mid
            if i == 0:
                p0 = _vadd(c, _vadd(_vscaled(x_dir, r * math.cos(a0)), _vscaled(y_dir, r * math.sin(a0))))
                cps.append(list(p0))
                wts.append(1.0)
            pm = _vadd(c, _vadd(_vscaled(x_dir, reach * math.cos(am)), _vscaled(y_dir, reach * math.sin(am))))
            p1 = _vadd(c, _vadd(_vscaled(x_dir, r * math.cos(a1)), _vscaled(y_dir, r * math.sin(a1))))
            cps.append(list(pm))
            wts.append(w_mid)
            cps.append(list(p1))
            wts.append(1.0)
        knots = [0.0, 0.0, 0.0]
        for i in range(1, pieces):
            u = i / pieces
            knots.extend([u, u])
        knots.extend([1.0, 1.0, 1.0])
        return {
            "degree": 2,
            "knots": knots,
            "knot_multiplicities": [],
            "control_points": cps,
            "weights": wts,
        }
    if edge.kind == "spline":
        explicit = (edge.options or {}).get("_explicit_net")
        if explicit is not None:
            return {
                "degree": int(explicit["degree"]),
                "knots": list(explicit.get("knots") or []),
                "knot_multiplicities": [list(x) for x in (explicit.get("knot_multiplicities") or [])],
                "control_points": [list(p) for p in explicit["control_points"]],
                "weights": list(explicit.get("weights") or []),
            }
        points, tangents = _spline_interpolation(edge)
        occ_net = _spline_rational_net(points, tangents == _PERIODIC, None if tangents == _PERIODIC else tangents)
        if occ_net is not None:
            return occ_net
        spans, params = _path_spans(points, tangents)
        total = params[-1] - params[0]
        knots = [0.0, 0.0, 0.0, 0.0]
        cps = []
        for idx, span in enumerate(spans):
            b0 = [span[k][0] for k in range(3)]
            b1 = [span[k][0] + span[k][1] / 3.0 for k in range(3)]
            b2 = [span[k][0] + 2.0 * span[k][1] / 3.0 + span[k][2] / 3.0 for k in range(3)]
            b3 = [span[k][0] + span[k][1] + span[k][2] + span[k][3] for k in range(3)]
            if idx == 0:
                cps.append(b0)
            cps.extend([b1, b2, b3])
            if idx + 1 < len(spans):
                u = (params[idx + 1] - params[0]) / total if total > 0.0 else (idx + 1) / len(spans)
                knots.extend([u, u, u])
        knots.extend([1.0, 1.0, 1.0, 1.0])
        return {
            "degree": 3,
            "knots": knots,
            "knot_multiplicities": [],
            "control_points": cps,
            "weights": [1.0] * len(cps),
        }
    _refuse("unsupported edge kind for B-spline net conversion")


def _orient_coons_four_edges(edges, tol=1.0e-6):
    """Order 4 boundary edges into Coons ``(c0, c1, d0, d1)`` ``SplineNet`` dicts
    so corners coincide: ``c0(0)==d0(0), c0(1)==d1(0), c1(0)==d0(1), c1(1)==d1(1)``."""
    nets = [_edge_to_spline_net(e) for e in edges]
    pts = [(_eval_spline_net(n, 0.0)[0], _eval_spline_net(n, 1.0)[0]) for n in nets]
    scale = max([abs(c) for pair in pts for p in pair for c in p] + [1.0e-30])
    mtol = max(float(tol), 1.0e-9 * scale)
    used = [False] * 4
    ring_nets = [nets[0]]
    ring_ends = [pts[0]]
    used[0] = True
    for _ in range(3):
        cur_end = ring_ends[-1][1]
        best = None
        for idx in range(4):
            if used[idx]:
                continue
            d_fwd = math.dist(cur_end, pts[idx][0])
            d_rev = math.dist(cur_end, pts[idx][1])
            if best is None or min(d_fwd, d_rev) < best[0]:
                best = (min(d_fwd, d_rev), idx, d_rev < d_fwd)
        if best is None or best[0] > mtol * 100.0:
            _refuse("Coons patch boundary edges do not form a closed 4-sided loop")
        _, idx, rev = best
        used[idx] = True
        if rev:
            ring_nets.append(_reverse_explicit_net(nets[idx]))
            ring_ends.append((pts[idx][1], pts[idx][0]))
        else:
            ring_nets.append(nets[idx])
            ring_ends.append(pts[idx])
    if math.dist(ring_ends[-1][1], ring_ends[0][0]) > mtol * 100.0:
        _refuse("Coons patch 4-edge loop does not close")
    c0 = ring_nets[0]
    d1 = ring_nets[1]
    c1 = _reverse_explicit_net(ring_nets[2])
    d0 = _reverse_explicit_net(ring_nets[3])
    return c0, c1, d0, d1


def _spline_rational_net(points, periodic=False, tangents=None):
    """The rational control net OCC authors for a spline through ``points``.

    The recorded sample list is the spline's defining data; OCC's authoring
    call turns it into the actual B-spline curve. Reading that curve back
    records its degree, control points, weights and knot vector (both expanded
    and with multiplicities) WITHOUT changing the samples or deriving any
    geometry. The order is OCC's canonical knot/pole order, so repeated
    recordings are byte-identical. Returns ``None`` when the installed OCC
    build cannot expose the curve; the caller then records samples only (the
    landed behaviour), never a guessed net.

    A periodic OCC curve has one extra wrap span (last sample back to the
    first) and an unclamped knot vector. The recorded edge is the open chain
    through its samples; the executor closes that ring with the authored
    chord, so the net is recorded for the same open chain: the exact clamped
    subcurve from the first sample parameter to the last (OCC's own chord
    parameterization). The full periodic curve differs only by the wrap span,
    which is not part of the recorded sample chain; no sample changes and no
    curve point on the recorded chain is re-derived.
    """
    try:
        from OCP.GeomAPI import GeomAPI_Interpolate
        from OCP.TColgp import TColgp_HArray1OfPnt
        from OCP.gp import gp_Pnt, gp_Vec

        npts = len(points)
        if periodic and npts >= 2 and math.dist(points[0], points[-1]) <= 1.0e-12:
            npts -= 1
        arr = TColgp_HArray1OfPnt(1, npts)
        for i in range(npts):
            p = points[i]
            arr.SetValue(i + 1, gp_Pnt(float(p[0]), float(p[1]), float(p[2])))
        interp = GeomAPI_Interpolate(arr, bool(periodic), 1.0e-6)
        if tangents is not None and os.environ.get("DOOR_TANGENT_NET") and len(tangents) >= 2:
            t0 = _point3(tangents[0])
            t1 = _point3(tangents[-1])
            interp.Load(gp_Vec(float(t0[0]), float(t0[1]), float(t0[2])),
                        gp_Vec(float(t1[0]), float(t1[1]), float(t1[2])))
        interp.Perform()
        if not interp.IsDone():
            return None
        curve = interp.Curve()
        if curve.IsPeriodic() and len(points) >= 2:
            first = float(curve.FirstParameter())
            last = float(curve.LastParameter())
            chord = sum(
                math.dist(a, b) for a, b in zip(points, points[1:])
            )
            end = first + chord
            if first < end < last:
                curve = curve.Copy()
                curve.Segment(first, end)
        distinct = [
            (
                float(curve.Knot(index + 1)),
                int(curve.Multiplicity(index + 1)),
            )
            for index in range(curve.NbKnots())
        ]
        expanded = []
        for value, multiplicity in distinct:
            expanded.extend([value] * multiplicity)
        return {
            "degree": int(curve.Degree()),
            "control_points": [
                [float(coordinate) for coordinate in curve.Pole(index + 1).Coord()]
                for index in range(curve.NbPoles())
            ],
            "weights": [
                float(curve.Weight(index + 1))
                for index in range(curve.NbPoles())
            ],
            "knots": expanded,
            "knot_multiplicities": [
                [value, multiplicity] for value, multiplicity in distinct
            ],
        }
    except Exception:  # noqa: BLE001 - sampling-only recording is the fallback
        return None


def _edge3(edge):
    """Record one 3-D profile edge carrier: a line records its endpoints, a
    spline its defining samples (never a flattening polygon) plus the
    rational control net OCC authors for those samples (when available)."""
    if edge.kind == "line":
        return {
            "kind": "line",
            "a": edge.p0.to_tuple(),
            "b": edge.p1.to_tuple(),
        }
    if edge.kind == "circle":
        return {
            "kind": "circle",
            "center": edge.center.to_tuple(),
            "radius": edge.radius,
            "normal": edge.normal.to_tuple(),
        }
    if edge.kind == "ellipse":
        return {
            "kind": "ellipse",
            "center": edge.center.to_tuple(),
            "x_radius": edge.x_radius,
            "y_radius": edge.y_radius,
            "normal": edge.normal.to_tuple(),
            "x_dir": edge.x_dir.to_tuple(),
        }
    if edge.kind == "arc":
        return {
            "kind": "arc",
            "center": edge.center.to_tuple(),
            "radius": edge.radius,
            "normal": edge.normal.to_tuple(),
            "x_dir": edge.x_dir.to_tuple(),
            "start_angle": edge.start_angle,
            "end_angle": edge.end_angle,
        }
    record = {"kind": "spline", "points": [p.to_tuple() for p in edge.points]}
    explicit = (edge.options or {}).get("_explicit_net")
    if explicit is not None:
        record["net"] = explicit
    else:
        net = _spline_rational_net(
            [p.to_tuple() for p in edge.points],
            bool(edge.options.get("periodic")),
            edge.options.get("tangents"),
        )
        if net is not None:
            record["net"] = net
    return record


def _wire_profile_edges(shape):
    """The recorded boundary edges of a Face carrier, as 3-D profile data.

    The kernel certifies exact facts only for closed line-loops; a spline-
    trimmed section (including a single periodic spline outline) is recorded
    and refuses typed at the facts arm -- never approximated here.
    """
    edges = shape.edges
    if not edges:
        _refuse("a profile needs a boundary with at least one edge")
    # A section built as a half plus its mirror lists both halves the same
    # way (hypercar chassis tub: the facts volume came out 36% high); the
    # rows are chained into one ring (points and nets reversed exactly).
    if os.environ.get("DOOR_NO_LOFT_RING"):
        return [_edge3(edge) for edge in edges]
    return _ring_order([_edge3(edge) for edge in edges])


# ---------------------------------------------------------------------------
# Exact path reconstruction and station-frame transport: a recorded line or
# spline path is answered by the SAME fixed-order interpolation the kernel
# volume arms reconstruct (chord-length parameters, clamped cubic, endpoint
# slopes from the degree-3 Lagrange interpolant of the first/last four
# samples). Pure data arithmetic -- never an approximation.
# ---------------------------------------------------------------------------


def _chord_params(pts):
    """The chord-length parameters of the recorded station points."""
    params = [0.0]
    for i in range(1, len(pts)):
        dx = pts[i][0] - pts[i - 1][0]
        dy = pts[i][1] - pts[i - 1][1]
        dz = pts[i][2] - pts[i - 1][2]
        params.append(params[-1] + math.sqrt(dx * dx + dy * dy + dz * dz))
    return params


def _hermite_power(y0, y1, d0, d1):
    """The power-basis cubic Hermite coefficients over the span parameter."""
    return [
        y0,
        d0,
        -3.0 * y0 - 2.0 * d0 + 3.0 * y1 - d1,
        2.0 * y0 + d0 - 2.0 * y1 + d1,
    ]


def _lagrange_end_slope(pts, params, first):
    """The derivative at the first (or last) node of the degree-3 Lagrange
    interpolant through the four given samples at their chord parameters."""
    p = params
    if first:
        factors = [
            1.0 / (p[0] - p[1]) + 1.0 / (p[0] - p[2]) + 1.0 / (p[0] - p[3]),
            1.0 / (p[1] - p[0]) * ((p[0] - p[2]) / (p[1] - p[2]))
            * ((p[0] - p[3]) / (p[1] - p[3])),
            1.0 / (p[2] - p[0]) * ((p[0] - p[1]) / (p[2] - p[1]))
            * ((p[0] - p[3]) / (p[2] - p[3])),
            1.0 / (p[3] - p[0]) * ((p[0] - p[1]) / (p[3] - p[1]))
            * ((p[0] - p[2]) / (p[3] - p[2])),
        ]
    else:
        factors = [
            1.0 / (p[0] - p[3]) * ((p[3] - p[1]) / (p[0] - p[1]))
            * ((p[3] - p[2]) / (p[0] - p[2])),
            1.0 / (p[1] - p[3]) * ((p[3] - p[0]) / (p[1] - p[0]))
            * ((p[3] - p[2]) / (p[1] - p[2])),
            1.0 / (p[2] - p[3]) * ((p[3] - p[0]) / (p[2] - p[0]))
            * ((p[3] - p[1]) / (p[2] - p[1])),
            1.0 / (p[3] - p[0]) + 1.0 / (p[3] - p[1]) + 1.0 / (p[3] - p[2]),
        ]
    out = []
    for component in range(3):
        acc = 0.0
        for i in range(4):
            acc += pts[i][component] * factors[i]
        out.append(acc)
    return out


_PERIODIC = "periodic"


def _cyclic_slopes(pts, params):
    """The slopes of the PERIODIC C2 cubic through the samples (``pts`` closed:
    last == first; chord-length parameters including the wrap chord): the
    cyclic tridiagonal C2 system, solved by Gaussian elimination with partial
    pivoting per component (one dense m x m system, m = sample count)."""
    m = len(pts) - 1
    if m < 3:
        _refuse("DegenerateSweepPath: a periodic path needs at least three samples")
    h = [params[i + 1] - params[i] for i in range(m)]
    delta = [[(pts[i + 1][c] - pts[i][c]) / h[i] for c in range(3)] for i in range(m)]
    rows = []
    for i in range(m):
        hp, hi = h[(i - 1) % m], h[i]
        row = [0.0] * m
        row[(i - 1) % m] += hi
        row[i] += 2.0 * (hp + hi)
        row[(i + 1) % m] += hp
        rhs = [3.0 * (hi * delta[(i - 1) % m][c] + hp * delta[i][c]) for c in range(3)]
        rows.append(row + rhs)
    for col in range(m):
        pivot = max(range(col, m), key=lambda r: abs(rows[r][col]))
        if rows[pivot][col] == 0.0:
            _refuse("DegenerateSweepPath: the periodic interpolation system is singular")
        rows[col], rows[pivot] = rows[pivot], rows[col]
        for r in range(col + 1, m):
            f = rows[r][col] / rows[col][col]
            if f != 0.0:
                for k in range(col, m + 3):
                    rows[r][k] -= f * rows[col][k]
    x = [[0.0, 0.0, 0.0] for _ in range(m)]
    for r in range(m - 1, -1, -1):
        for c in range(3):
            acc = rows[r][m + c]
            for k in range(r + 1, m):
                acc -= rows[r][k] * x[k][c]
            x[r][c] = acc / rows[r][r]
    return x + [list(x[0])]


def _clamped_slopes(pts, params, end_tangents=None):
    """The clamped cubic slopes at every station: the interior slopes solve
    the C2 tridiagonal system, the end slopes are the Lagrange end slopes (the
    landed Lagrange interpolant) or the recorded end tangents (the landed
    Hermite interpolant)."""
    if end_tangents == _PERIODIC:
        return _cyclic_slopes(pts, params)
    n = len(pts)
    slopes = [[0.0, 0.0, 0.0] for _ in range(n)]
    if end_tangents is None:
        slopes[0] = _lagrange_end_slope(pts[0:4], params[0:4], True)
        slopes[n - 1] = _lagrange_end_slope(pts[n - 4:n], params[n - 4:n], False)
    else:
        slopes[0] = list(end_tangents[0])
        slopes[n - 1] = list(end_tangents[1])
    nk = n - 2
    h = [params[i + 1] - params[i] for i in range(n - 1)]
    delta = [
        [(pts[i + 1][c] - pts[i][c]) / h[i] for c in range(3)]
        for i in range(n - 1)
    ]
    a = [0.0] * nk
    b = [0.0] * nk
    c = [0.0] * nk
    rhs = [[0.0, 0.0, 0.0] for _ in range(nk)]
    for row in range(nk):
        i = row + 1
        a[row] = h[i]
        b[row] = 2.0 * (h[i - 1] + h[i])
        c[row] = h[i - 1]
        for component in range(3):
            value = 3.0 * (h[i] * delta[i - 1][component]
                           + h[i - 1] * delta[i][component])
            if i == 1:
                value -= h[i] * slopes[0][component]
            if i == n - 2:
                value -= h[i - 1] * slopes[n - 1][component]
            rhs[row][component] = value
    cp = [0.0] * nk
    dp = [[0.0, 0.0, 0.0] for _ in range(nk)]
    b0 = b[0]
    if b0 == 0.0:
        _refuse("DegenerateSweepPath: a repeated path station has no direction")
    cp[0] = c[0] / b0
    dp[0] = [rhs[0][component] / b0 for component in range(3)]
    for row in range(1, nk):
        denom = b[row] - a[row] * cp[row - 1]
        if denom == 0.0:
            _refuse("DegenerateSweepPath: a repeated path station has no direction")
        if row < nk - 1:
            cp[row] = c[row] / denom
        for component in range(3):
            dp[row][component] = (
                rhs[row][component] - a[row] * dp[row - 1][component]
            ) / denom
    x = [[0.0, 0.0, 0.0] for _ in range(nk)]
    x[nk - 1] = dp[nk - 1]
    for row in range(nk - 2, -1, -1):
        for component in range(3):
            x[row][component] = dp[row][component] - cp[row] * x[row + 1][component]
    for row in range(nk):
        slopes[row + 1] = x[row]
    return slopes


def _path_spans(pts, end_tangents=None):
    """The reconstructed spans of the recorded station interpolant plus the
    chord parameters; one span per consecutive station pair.

    With no recorded end tangents the landed Lagrange interpolant is used (the
    fixed-order clamped cubic whose end slopes are the degree-3 Lagrange
    slopes); with recorded end tangents the landed Hermite interpolant is used
    (the same clamped cubic with the recorded end derivatives)."""
    n = len(pts)
    if n < 2:
        _refuse("DegenerateSweepPath: a path needs at least two recorded stations")
    params = _chord_params(pts)
    for i in range(1, n):
        if not (params[i] > params[i - 1]):
            _refuse("DegenerateSweepPath: a repeated path station has no direction")
    if n == 2 and end_tangents != _PERIODIC:
        if end_tangents is not None:
            h = params[1] - params[0]
            span = [
                _hermite_power(
                    pts[0][c], pts[1][c],
                    h * end_tangents[0][c], h * end_tangents[1][c],
                )
                for c in range(3)
            ]
            return [span], params
        return [[[pts[0][c], pts[1][c] - pts[0][c], 0.0, 0.0] for c in range(3)]], params
    if n == 3 and end_tangents is None:
        u1 = (params[1] - params[0]) / (params[2] - params[0])
        denom = 2.0 * u1 * (1.0 - u1)
        if denom == 0.0:
            _refuse("DegenerateSweepPath: a repeated path station has no direction")
        span = []
        for c in range(3):
            p0, p1, p2 = pts[0][c], pts[1][c], pts[2][c]
            q1 = (p1 - (1.0 - u1) * (1.0 - u1) * p0 - u1 * u1 * p2) / denom
            span.append([p0, 2.0 * (q1 - p0), p0 - 2.0 * q1 + p2, 0.0])
        return [span], params
    slopes = _clamped_slopes(pts, params, end_tangents)
    spans = []
    for i in range(n - 1):
        h = params[i + 1] - params[i]
        spans.append([
            _hermite_power(pts[i][c], pts[i + 1][c], h * slopes[i][c],
                           h * slopes[i + 1][c])
            for c in range(3)
        ])
    return spans, params


def _span_value(span, u):
    """The value of one reconstructed span at the span parameter ``u``."""
    return [
        coeff[0] + u * (coeff[1] + u * (coeff[2] + u * coeff[3]))
        for coeff in span
    ]


def _span_slope(span, u):
    """The derivative of one reconstructed span at the span parameter ``u``."""
    return [
        coeff[1] + u * (2.0 * coeff[2] + u * 3.0 * coeff[3])
        for coeff in span
    ]


def _path_span_at(pts, t, end_tangents=None):
    """The span index and span parameter of the normalized parameter ``t``,
    plus the spans and chord parameters."""
    spans, params = _path_spans(pts, end_tangents)
    total = params[-1]
    if len(spans) == 1:
        # One span covers the whole path (two samples, or the three-sample
        # quadratic); report it with whole-path parameters.
        u = min(1.0, max(0.0, t))
        return spans, [params[0], params[-1]], 0, u, total
    if t <= 0.0:
        return spans, params, 0, 0.0, total
    if t >= 1.0:
        return spans, params, len(pts) - 2, 1.0, total
    s = t * total
    j = 0
    while j + 1 < len(pts) - 1 and s > params[j + 1]:
        j += 1
    h = params[j + 1] - params[j]
    return spans, params, j, (s - params[j]) / h, total


def _path_point(pts, t, end_tangents=None):
    """The exact interpolated point at the normalized parameter ``t``."""
    spans, _params, j, u, _total = _path_span_at(pts, t, end_tangents)
    if t <= 0.0:
        return list(pts[0])
    if t >= 1.0:
        return list(pts[-1])
    return _span_value(spans[j], u)


def _path_derivative(pts, t, end_tangents=None):
    """The exact interpolated derivative (with respect to the normalized
    parameter) at ``t``."""
    spans, params, j, u, total = _path_span_at(pts, t, end_tangents)
    h = params[j + 1] - params[j]
    slope = _span_slope(spans[j], u)
    return [slope[c] * total / h for c in range(3)]


def _path_directions(pts, end_tangents=None):
    """The exact interpolated derivative at every recorded station."""
    n = len(pts)
    spans, params = _path_spans(pts, end_tangents)
    total = params[-1]
    if n == 2 and end_tangents != _PERIODIC:
        return [_span_slope(spans[0], 0.0)] * 2
    if n == 3 and end_tangents is None:
        return [_span_slope(spans[0], params[i] / total) for i in range(n)]
    slopes = _clamped_slopes(pts, params, end_tangents)
    return [[slopes[i][c] * total for c in range(3)] for i in range(n)]


def _spline_interpolation(edge):
    """The recorded samples of a path spline edge plus its landed
    interpolation choice.

    The default (`make_spline(points)`) is the landed Lagrange interpolant
    (clamped cubic with degree-3 Lagrange end slopes). A recorded
    ``tangents=(t0, t1)`` pair selects the landed Hermite interpolant (the
    same clamped cubic with the recorded end derivatives). Any other
    interpolation option -- a parameter list, a per-point tangent list, a
    periodic path -- is a semantics no landed interpolant reproduces exactly,
    so it refuses TYPED naming the option; the corpus convention is never
    approximated.
    """
    options = dict(edge.options or {})
    tangents = None
    for key in sorted(options):
        value = options[key]
        if key in ("scale", "_explicit_net", "weights"):
            continue
        if key == "tangents":
            if value is None:
                continue
            if (
                not isinstance(value, (tuple, list))
                or len(value) != 2
                or value[0] is None
                or value[1] is None
            ):
                _refuse(
                    "a spline interpolation option is not answered exactly by "
                    "a landed interpolant: tangents",
                    code="E_UNSUPPORTED_ENVELOPE",
                    verb="spline",
                    carrier="path_spline",
                    phase="authoring",
                )
            tangents = (_point3(value[0]), _point3(value[1]))
            continue
        if key == "periodic" and not value:
            continue
        if key == "periodic" and value:
            # The periodic interpolant (OCC GeomAPI_Interpolate periodic):
            # the cyclic C2 cubic with chord-length parameters including
            # the wrap chord. The samples are closed by repeating the
            # first; every span, the wrap span included, is exact.
            if tangents is not None or len(options) > 1:
                _refuse(
                    "a spline interpolation option is not answered exactly by "
                    "a landed interpolant: periodic with tangents",
                    code="E_UNSUPPORTED_ENVELOPE",
                    verb="spline",
                    carrier="path_spline",
                    phase="authoring",
                )
            points = [point.to_tuple() for point in edge.points]
            if points[0] != points[-1]:
                points.append(points[0])
            return points, _PERIODIC
        _refuse(
            "a spline interpolation option is not answered exactly by a "
            "landed interpolant: " + key,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="spline",
            carrier="path_spline",
            phase="authoring",
        )
    return [point.to_tuple() for point in edge.points], tangents


def _path_points(edge):
    """The recorded samples of a recoverable spline path edge (the landed
    interpolation is validated and dispatched by the callers)."""
    points, _tangents = _spline_interpolation(edge)
    return points


def _path_edge(path):
    """The recorded line/spline edge carrier of a path (a one-edge Wire is the
    same carrier); anything else refuses typed naming the open carrier."""
    if isinstance(path, Edge):
        return path
    if isinstance(path, Wire) and len(path.edges) == 1:
        return path.edges[0]
    _refuse("a path outside the recorded line/spline edge carrier is not a kernel-engine row")
    return None


def _section_loop(section):
    """The recorded closed line-loop boundary of a section: every edge must be
    a recorded straight edge (the landed loft-section vocabulary); a
    spline-trimmed or non-Face section refuses typed naming the open carrier."""
    if not isinstance(section, Face):
        _refuse("a section outside the recorded Face carrier is not a kernel-engine row")
    loop = list(section.edges)
    # A single exact circle or ellipse edge is a whole section (the PB-014
    # carrier; the ellipse is the same exact-conic treatment).
    if len(loop) == 1 and loop[0].kind in ("circle", "ellipse"):
        return loop
    for edge in loop:
        if edge.kind not in ("line", "arc"):
            _refuse("a spline-trimmed section boundary is not a kernel-engine row")
    if len(loop) < 3:
        _refuse("a section needs a closed boundary with at least three edges")
    return loop


# The angular spacing of sweep stations on an arc path edge: the angular
# density of the kernel's 32-step revolution ring, so a swept bend is faceted
# exactly as the revolve of its section would be.
_ARC_STATION_DEG = 360.0 / 32.0


def _arc_station_data(edge):
    """Stations on an arc path edge at no more than ``_ARC_STATION_DEG`` apart,
    with the exact arc tangents (the direction of travel)."""
    sweep = edge.end_angle - edge.start_angle
    if sweep == 0.0 or edge.radius <= 0.0:
        _refuse("DegenerateSweepPath: a zero-length arc path edge")
    steps = max(1, int(math.ceil(abs(sweep) / _ARC_STATION_DEG)))
    n = _vnormalize(edge.normal.to_tuple())
    c = edge.center.to_tuple()
    sign = 1.0 if sweep > 0.0 else -1.0
    pts, directions = [], []
    for i in range(steps + 1):
        p = edge._arc_point(i / steps).to_tuple()
        pts.append(p)
        directions.append(_vscaled(_vcross(n, _vsub(p, c)), sign))
    return pts, directions


def _path_stations(path):
    """The stations and exact directions of a sweep path: one edge, or a
    wire of consecutive line, arc and spline edges joined with a common
    tangent (G1). A sharp (G0) joint is a corner a transition would have to
    resolve; it refuses typed."""
    if isinstance(path, Edge):
        edges = [path]
    elif isinstance(path, Wire) and path.edges:
        edges = list(path.edges)
    else:
        _refuse("a path outside the recorded line/arc/spline edge carrier is not a kernel-engine row")
    pts, directions = [], []
    for edge in edges:
        if edge.kind == "arc":
            edge_pts, edge_dirs = _arc_station_data(edge)
        elif edge.kind in ("line", "spline"):
            edge_pts, edge_dirs = _station_data(edge)
        else:
            _refuse("a path outside the recorded line/arc/spline edge carrier is not a kernel-engine row")
        if pts:
            gap = _vlen(_vsub(edge_pts[0], pts[-1]))
            scale = max(1.0, _vlen(pts[-1]))
            if gap > 1.0e-9 * scale:
                _refuse("a sweep path whose edges do not meet end to start is not a kernel-engine row")
            incoming = _vnormalize(directions[-1])
            outgoing = _vnormalize(edge_dirs[0])
            if _vdot(incoming, outgoing) < 1.0 - 1.0e-9:
                _refuse(
                    "a sweep path corner (a G0 joint) needs a transition that is not a kernel-engine row yet",
                    code="E_UNSUPPORTED_ENVELOPE",
                    verb="sweep",
                    carrier="sweep_transition",
                    phase="authoring",
                )
            edge_pts = edge_pts[1:]
            edge_dirs = edge_dirs[1:]
        pts.extend(edge_pts)
        directions.extend(edge_dirs)
    return pts, directions, edges


class _VertexSelection(list):
    """A face's vertex selection: the points, plus the face they came from
    (``fillet(face.vertices(), r)`` rounds that face's corners)."""

    _face = None


def _corner_tangent(prev, cur, nxt, radius):
    """The distance from a corner to its fillet's tangent points."""
    a, b = _vsub(cur, prev), _vsub(nxt, cur)
    u, w = _vnormalize(a), _vnormalize(b)
    turn = math.atan2(_vlen(_vcross(u, w)), _vdot(u, w))
    return radius * math.tan(0.5 * turn)


def _fillet_face_vertices(face, points, radius):
    """build123d ``fillet(face.vertices(), r)`` on a single line loop: each
    selected corner is replaced by the exact tangent arc of radius ``r`` in the
    face's plane. Two fillets on one side must fit that side (the sum of their
    tangent lengths at most its length); otherwise this raises, as OCC's 2-D
    fillet does. Any other face refuses typed."""
    r = _num(radius)
    if r <= 0.0:
        raise ValueError("fillet radius must be positive")
    contours = getattr(face, "contours", [face.edges])
    if len(contours) != 1 or any(edge.kind != "line" for edge in contours[0]):
        _refuse(
            "a 2-D vertex fillet outside a single line loop is not a kernel-engine row",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="fillet",
            carrier="vertex_fillet",
            phase="authoring",
        )
    loop = contours[0]
    pts = [edge.p0.to_tuple() for edge in loop]
    n = len(pts)
    for i in range(n):
        if loop[i].p1.to_tuple() != pts[(i + 1) % n]:
            _refuse("a 2-D vertex fillet needs a chained closed loop")
    chosen = {(p.x, p.y, p.z) for p in points}
    tangents = [0.0] * n
    for i in range(n):
        if pts[i] in chosen:
            tangents[i] = _corner_tangent(pts[i - 1], pts[i], pts[(i + 1) % n], r)
    for i in range(n):
        side = _vlen(_vsub(pts[(i + 1) % n], pts[i]))
        if tangents[i] + tangents[(i + 1) % n] > side:
            raise ValueError("fillet: the radius exceeds a side of the face")
    arcs = {}
    for i in range(n):
        if pts[i] in chosen:
            arcs[i] = _fillet_arc_3d(pts[i - 1], pts[i], pts[(i + 1) % n], r, span_check=False)
    edges = []
    for i in range(n):
        previous = arcs.get((i - 1) % n)
        current = arcs.get(i)
        start = previous["out"] if previous else pts[(i - 1) % n]
        end = current["in"] if current else pts[i]
        if start != end:
            edges.append(Edge.make_line(start, end))
        if current:
            edges.append(current["arc"])
    out = Face(Wire(edges))
    out.label, out.color = face.label, face.color
    if getattr(face, "_normal", None) is not None:
        out._normal = face._normal
    return out


def scale(objects, by, **kwargs):
    """build123d ``scale(part, by)``: scale about the world origin by one
    factor or per axis ``(sx, sy, sz)``. Recorded on the part as a local
    scale (the realize path applies the affine map exactly). Exact when the
    part is not yet rotated or mirrored, or the factor is uniform (then the
    scale commutes with them); translations scale with it. Other carriers,
    zero or negative factors, and a non-uniform scale of a rotated part
    refuse typed."""
    def refuse(reason):
        _refuse(
            "a scale that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="scale",
            carrier="scale",
            phase="authoring",
        )
    if kwargs:
        refuse(sorted(kwargs)[0])
    if isinstance(by, (int, float)):
        factors = (float(by),) * 3
    else:
        factors = tuple(_num(f) for f in by)
        if len(factors) != 3:
            refuse("the factors are not one value or three")
    if any(not math.isfinite(f) or f <= 0.0 for f in factors):
        refuse("a zero, negative or non-finite factor")
    part = objects
    uniform = factors[0] == factors[1] == factors[2]
    if uniform and type(part) is Compound:
        out = Compound(children=[scale(c, factors[0]) for c in part.children])
        out.label = getattr(part, "label", "")
        out.color = getattr(part, "color", None)
        return out
    if uniform and isinstance(
        part, (_BooleanResult, _BlendRewriteResult, _ShellRewriteResult, _DirectEditResult)
    ):
        s = factors[0]
        def _scale_pl_translation(pl):
            if not isinstance(pl, dict):
                return pl
            out_pl = dict(pl)
            for k in ("x", "y", "z"):
                if k in out_pl:
                    out_pl[k] = float(out_pl[k]) * s
            return out_pl
        def _scale_pl_full(pl):
            out_pl = dict(pl) if isinstance(pl, dict) else {"x": 0.0, "y": 0.0, "z": 0.0, "rz": 0.0}
            for k in ("x", "y", "z"):
                out_pl[k] = float(out_pl.get(k, 0.0)) * s
            old_sc = out_pl.get("scale") or [1.0, 1.0, 1.0]
            out_pl["scale"] = [float(old_sc[0]) * s, float(old_sc[1]) * s, float(old_sc[2]) * s]
            return out_pl
        def _scale_node(node):
            if not isinstance(node, dict):
                return node
            if "part" in node:
                p = dict(node["part"])
                for k in ("x", "y", "z"):
                    if k in p:
                        p[k] = float(p[k]) * s
                old_sc = p.get("scale") or [1.0, 1.0, 1.0]
                p["scale"] = [float(old_sc[0]) * s, float(old_sc[1]) * s, float(old_sc[2]) * s]
                return {"part": p}
            if "boolean" in node:
                b = dict(node["boolean"])
                b["a"] = _scale_node(b["a"])
                b["b"] = _scale_node(b["b"])
                res = {"boolean": b}
                if "placement" in node:
                    res["placement"] = _scale_pl_translation(node["placement"])
                return res
            if "blend_rewrite" in node:
                # Keep `base`, `size`, and manifest `handles` intact so the
                # rewrite resolves against its original ResultTable, and apply
                # the uniform world-origin scale through `placement`.
                br = dict(node["blend_rewrite"])
                br["placement"] = _scale_pl_full(br.get("placement"))
                return {"blend_rewrite": br}
            if "shell_rewrite" in node:
                # Keep `base`, `thickness`, and `opening_faces` intact so the
                # shell rewrite resolves against its original ResultTable, and
                # apply the uniform world-origin scale through `placement`.
                sr = dict(node["shell_rewrite"])
                sr["placement"] = _scale_pl_full(sr.get("placement"))
                return {"shell_rewrite": sr}
            if "direct_edit" in node:
                de = dict(node["direct_edit"])
                de["placement"] = _scale_pl_full(de.get("placement"))
                return {"direct_edit": de}
            if "group" in node:
                g = dict(node["group"])
                g["children"] = [_scale_node(c) for c in g.get("children", ())]
                return {"group": g}
            return node
        scaled_node = _scale_node(part._node())
        if type(part) is _BooleanResult:
            out = _BooleanResult(scaled_node)
            out.tool_count = part.tool_count
            out._placement = scaled_node.get("placement")
        elif type(part) is _BlendRewriteResult:
            out = _BlendRewriteResult(scaled_node)
        elif type(part) is _DirectEditResult:
            out = _DirectEditResult(scaled_node)
        else:
            out = _ShellRewriteResult(scaled_node)
        out.label = getattr(part, "label", "")
        out.color = getattr(part, "color", None)
        return out
    if type(part) is not _Part:
        refuse("only a placed part")
    identity = ((1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
    rotated = part._rot is not None and tuple(
        tuple(_point3(axis)) for axis in part._rot
    ) != identity
    if not uniform and (rotated or part._rz != 0.0 or part._mirror is not None):
        refuse("a non-uniform scale of a rotated or mirrored part")
    out = part._copy()
    old = out._scale or (1.0, 1.0, 1.0)
    out._scale = tuple(old[i] * factors[i] for i in range(3))
    if out._scale == (1.0, 1.0, 1.0):
        out._scale = None
    out._x, out._y, out._z = part._x * factors[0], part._y * factors[1], part._z * factors[2]
    return out


def ThreePointArc(*points, **kwargs):
    """build123d ``ThreePointArc(p1, p2, p3)``: the circular arc from ``p1``
    through ``p2`` to ``p3``, recorded as the exact arc carrier."""
    if kwargs or len(points) != 3:
        _refuse("a ThreePointArc form outside three points is not a kernel-engine row")
    a, b, c = (_point3(p) for p in points)
    ab, ac = _vsub(b, a), _vsub(c, a)
    n = _vcross(ab, ac)
    nn = _vdot(n, n)
    if nn == 0.0:
        raise ValueError("ThreePointArc: the three points are collinear")
    # The circumcentre of the triangle (a, b, c).
    term = _vadd(
        _vscaled(_vcross(n, ab), _vdot(ac, ac)),
        _vscaled(_vcross(ac, n), _vdot(ab, ab)),
    )
    center = _vadd(a, _vscaled(term, 0.5 / nn))
    radius = _vlen(_vsub(a, center))
    normal = _vnormalize(n)
    x_dir = _vnormalize(_vsub(a, center))
    y_dir = _vcross(normal, x_dir)
    def angle(p):
        d = _vsub(p, center)
        return math.degrees(math.atan2(_vdot(d, y_dir), _vdot(d, x_dir))) % 360.0
    through, end = angle(b), angle(c)
    if through > end:
        # The arc through b runs the other way about this normal.
        normal = _vscaled(normal, -1.0)
        y_dir = _vcross(normal, x_dir)
        end = angle(c)
    return Edge.make_arc(center, radius, normal, x_dir, 0.0, end)


def CenterArc(center, radius, start_angle, arc_size, **kwargs):
    """build123d ``CenterArc(center, radius, start_angle, arc_size)`` in the
    XY plane: counter-clockwise for a positive ``arc_size``."""
    if kwargs:
        _refuse("a CenterArc option is not answered exactly by a kernel-engine row")
    c = _point3(center)
    start, size = _num(start_angle), _num(arc_size)
    if size >= 0.0:
        return Edge.make_arc(c, radius, (0.0, 0.0, 1.0), (1.0, 0.0, 0.0), start, start + size)
    return Edge.make_arc(c, radius, (0.0, 0.0, -1.0), (1.0, 0.0, 0.0), -start, -start - size)


def _sharp_line_path(path):
    """A wire of two or more line edges with at least one sharp joint."""
    if not isinstance(path, Wire) or len(path.edges) < 2:
        return False
    if any(edge.kind != "line" for edge in path.edges):
        return False
    for a, b in zip(path.edges, path.edges[1:]):
        t1 = _vnormalize(_vsub(a.p1.to_tuple(), a.p0.to_tuple()))
        t2 = _vnormalize(_vsub(b.p1.to_tuple(), b.p0.to_tuple()))
        if _vdot(t1, t2) < 1.0 - 1.0e-9:
            return True
    return False


def _rotate_about(v, axis, cos_a, sin_a):
    """Rodrigues rotation of ``v`` about the unit ``axis``."""
    return _vadd(
        _vadd(_vscaled(v, cos_a), _vscaled(_vcross(axis, v), sin_a)),
        _vscaled(axis, _vdot(axis, v) * (1.0 - cos_a)),
    )


def _mitered_polyline_sweep(loop, edges):
    """build123d ``sweep(section, polyline, transition=Transition.RIGHT)``:
    each straight run is the section translated along it, and the runs meet
    in the miter plane through each corner (normal along t1 + t2). Recorded
    as one ruled loft through: the section at the start, at every corner the
    section projected along the incoming direction onto the miter plane, and
    the section at the end, with the frame carried across each corner by the
    minimal rotation about t1 x t2. Every band is the exact ruled surface
    between a section and its translate or projection. Sections must be line
    loops (a projected circle is an ellipse whose axes the corner fixes, so
    its seam cannot follow the frame); a reversing corner refuses typed."""
    if any(edge.kind != "line" for edge in loop):
        _refuse(
            "a mitered sweep of a non-polygon section is not a kernel-engine row",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="sweep",
            carrier="sweep_transition",
            phase="authoring",
        )
    for a, b in zip(edges, edges[1:]):
        if _vlen(_vsub(a.p1.to_tuple(), b.p0.to_tuple())) > 1.0e-9 * max(1.0, _vlen(a.p1.to_tuple())):
            _refuse("a sweep path whose edges do not meet end to start is not a kernel-engine row")
    pts = [edges[0].p0.to_tuple()] + [edge.p1.to_tuple() for edge in edges]
    dirs = [_vnormalize(_vsub(pts[i + 1], pts[i])) for i in range(len(pts) - 1)]
    reference = _section_reference(loop, dirs[0])
    first = _transport_frames([pts[0]], [dirs[0]], reference)[0]
    sections = [_place_loop(loop, first, first)]
    x_axis, y_axis = first[1], first[2]
    for k in range(1, len(pts) - 1):
        t1, t2 = dirs[k - 1], dirs[k]
        corner = pts[k]
        placed = _place_loop(loop, first, (corner, x_axis, y_axis, t1))
        bisector = _vadd(t1, t2)
        if _vlen(bisector) < 1.0e-9:
            _refuse("a sweep path that reverses at a corner is not a kernel-engine row")
        m = _vnormalize(bisector)
        def project(p):
            s_along = -_vdot(_vsub(p, corner), m) / _vdot(t1, m)
            return list(_vadd(p, _vscaled(t1, s_along)))
        sections.append(
            [{"kind": "line", "a": project(row["a"]), "b": project(row["b"])} for row in placed]
        )
        cross = _vcross(t1, t2)
        sin_a = _vlen(cross)
        if sin_a > 0.0:
            axis = _vscaled(cross, 1.0 / sin_a)
            cos_a = _vdot(t1, t2)
            x_axis = _rotate_about(x_axis, axis, cos_a, sin_a)
            y_axis = _rotate_about(y_axis, axis, cos_a, sin_a)
    sections.append(_place_loop(loop, first, (pts[-1], x_axis, y_axis, dirs[-1])))
    return _loft_row(sections, False)


_SPLINE_TURN_SAMPLES = 64


def _turn_between(a, b):
    """The angle in degrees between two nonzero directions."""
    la, lb = _vlen(a), _vlen(b)
    if la == 0.0 or lb == 0.0:
        return 0.0
    c = max(-1.0, min(1.0, _vdot(a, b) / (la * lb)))
    return math.degrees(math.acos(c))


def _dense_spline_stations(pts, end_tangents=None):
    """Stations on a spline path about ``_ARC_STATION_DEG`` of tangent turn
    apart, the density arc paths use. Every station is a point of the
    recorded interpolant itself (its exact cubic span evaluated at a span
    parameter) with the interpolant's exact derivative there, so the stations
    stay on the user's curve; only the ruled bands between them approximate
    it. Per span, the turn is accumulated over ``_SPLINE_TURN_SAMPLES``
    fixed parameter samples (an S-shaped span counts both bends), the span
    gets ceil(turn / _ARC_STATION_DEG) pieces, and the interior stations sit
    at equal steps of accumulated turn (linear in u between samples). The
    recorded samples remain stations, except the middle sample of a
    three-sample spline, whose interpolant is one quadratic span."""
    spans, params = _path_spans(pts, end_tangents)
    total = params[-1]
    single = len(spans) == 1
    out_pts = [list(pts[0])]
    out_dirs = []
    for j, span in enumerate(spans):
        h = total if single else params[j + 1] - params[j]
        end = pts[-1] if single else pts[j + 1]
        scale = total / h

        def slope(u, span=span, scale=scale):
            return [component * scale for component in _span_slope(span, u)]

        cumulative = [0.0]
        previous = slope(0.0)
        for s in range(1, _SPLINE_TURN_SAMPLES + 1):
            current = slope(s / _SPLINE_TURN_SAMPLES)
            cumulative.append(cumulative[-1] + _turn_between(previous, current))
            previous = current
        turn = cumulative[-1]
        pieces = max(1, int(math.ceil(turn / _ARC_STATION_DEG - 1.0e-9)))
        if j == 0:
            out_dirs.append(slope(0.0))
        k = 0
        for q in range(1, pieces):
            target = turn * q / pieces
            while cumulative[k + 1] < target:
                k += 1
            step = cumulative[k + 1] - cumulative[k]
            frac = (target - cumulative[k]) / step if step > 0.0 else 0.0
            u = (k + frac) / _SPLINE_TURN_SAMPLES
            out_pts.append(_span_value(span, u))
            out_dirs.append(slope(u))
        out_pts.append(list(end))
        out_dirs.append(slope(1.0))
    return out_pts, out_dirs


def _station_data(edge):
    """The recorded station points of a path and their exact path directions."""
    pts = [point.to_tuple() for point in edge.points]
    if edge.kind == "line":
        direction = _vsub(pts[1], pts[0])
        if _vlen(direction) == 0.0:
            _refuse("DegenerateSweepPath: a station direction is zero")
        return pts, [direction, list(direction)]
    if edge.kind == "spline":
        pts, tangents = _spline_interpolation(edge)
        if not os.environ.get("LOOK_NO_SPLINE_DENSIFY"):
            pts, directions = _dense_spline_stations(pts, tangents)
            for direction in directions:
                if _vlen(direction) == 0.0:
                    _refuse("DegenerateSweepPath: a station direction is zero")
            return pts, directions
        directions = _path_directions(pts, tangents)
        for direction in directions:
            if _vlen(direction) == 0.0:
                _refuse("DegenerateSweepPath: a station direction is zero")
        return pts, directions
    _refuse("a path outside the recorded line/spline edge carrier is not a kernel-engine row")
    return [], []


def _section_reference(loop, z_axis):
    """A deterministic in-plane reference axis for a section (the first
    recorded edge direction projected into the section plane)."""
    if loop and loop[0].kind in ("circle", "ellipse"):
        # A circle is rotationally symmetric (any deterministic in-plane axis
        # serves); an ellipse records its own major-axis direction.
        if loop[0].kind == "ellipse":
            return _vnormalize(loop[0].x_dir.to_tuple())
        return _perp_any(z_axis)
    if loop:
        direction = _vsub(loop[0].p1.to_tuple(), loop[0].p0.to_tuple())
        projected = _vsub(direction, _vscaled(z_axis, _vdot(direction, z_axis)))
        if _vlen(projected) > 0.0:
            return _vnormalize(projected)
    return _perp_any(z_axis)


def _transport_frames(stations, directions, reference):
    """The parallel-transport station frames, computed by the fixed-order
    double-reflection discipline. Routes through M4's Rust ``bd_compute_rmf``
    (Theorem 3.2) when staged unless ``LOOK_NO_RUST_RMF=1``. Each frame is
    (origin, x_dir, y_dir, z_dir): z is the unit station direction, x the
    transported reference, y = z cross x. A zero station direction refuses
    (``DegenerateSweepPath``)."""
    if (
        _T123D is not None
        and hasattr(_T123D, "bd_compute_rmf")
        and not os.environ.get("LOOK_NO_RUST_RMF")
        and len(stations) >= 2
    ):
        try:
            payload = {
                "points": [list(p) for p in stations],
                "tangents": [list(d) for d in directions],
                "initial_u": list(reference),
                "policy": "open",
            }
            res = json.loads(_T123D.bd_compute_rmf(json.dumps(payload)))
            return [
                (
                    tuple(f["origin"]),
                    tuple(f["x_dir"]),
                    tuple(f["y_dir"]),
                    tuple(f["z_dir"]),
                )
                for f in res["frames"]
            ]
        except ValueError as exc:
            _refuse("DegenerateSweepPath: " + str(exc))
    z_axes = []
    for direction in directions:
        length = _vlen(direction)
        if length == 0.0:
            _refuse("DegenerateSweepPath: a station direction is zero")
        z_axes.append(_vscaled(direction, 1.0 / length))
    frames = []
    ref = reference
    previous_z = z_axes[0]
    x_axis = _vsub(ref, _vscaled(z_axes[0], _vdot(ref, z_axes[0])))
    if _vlen(x_axis) == 0.0:
        x_axis = _perp_any(z_axes[0])
    x_axis = _vnormalize(x_axis)
    y_axis = _vnormalize(_vcross(z_axes[0], x_axis))
    frames.append((stations[0], x_axis, y_axis, z_axes[0]))
    for i in range(1, len(stations)):
        chord = _vsub(stations[i], stations[i - 1])
        chord_len = _vdot(chord, chord)
        if chord_len > 0.0:
            reflected_ref = _vsub(
                ref, _vscaled(chord, 2.0 * _vdot(chord, ref) / chord_len)
            )
            reflected_z = _vsub(
                previous_z,
                _vscaled(chord, 2.0 * _vdot(chord, previous_z) / chord_len),
            )
            axis = _vsub(z_axes[i], reflected_z)
            axis_len = _vdot(axis, axis)
            if axis_len > 0.0:
                ref = _vsub(
                    reflected_ref,
                    _vscaled(axis, 2.0 * _vdot(axis, reflected_ref) / axis_len),
                )
        x_axis = _vsub(ref, _vscaled(z_axes[i], _vdot(ref, z_axes[i])))
        if _vlen(x_axis) == 0.0:
            x_axis = _perp_any(z_axes[i])
        x_axis = _vnormalize(x_axis)
        y_axis = _vnormalize(_vcross(z_axes[i], x_axis))
        frames.append((stations[i], x_axis, y_axis, z_axes[i]))
        ref = x_axis
        previous_z = z_axes[i]
    return frames


def _frame_local(frame, point):
    """The frame-local coordinates of one world point."""
    origin, x_axis, y_axis, z_axis = frame
    rel = _vsub(point, origin)
    return (_vdot(rel, x_axis), _vdot(rel, y_axis), _vdot(rel, z_axis))


def _frame_local_dir(frame, vector):
    """The frame-local coordinates of one world direction (rotation only)."""
    _, x_axis, y_axis, z_axis = frame
    return (_vdot(vector, x_axis), _vdot(vector, y_axis), _vdot(vector, z_axis))


def _frame_world_dir(frame, local):
    """The world direction of one frame-local coordinate triple."""
    _, x_axis, y_axis, z_axis = frame
    return (
        local[0] * x_axis[0] + local[1] * y_axis[0] + local[2] * z_axis[0],
        local[0] * x_axis[1] + local[1] * y_axis[1] + local[2] * z_axis[1],
        local[0] * x_axis[2] + local[1] * y_axis[2] + local[2] * z_axis[2],
    )


def _frame_world(frame, local):
    """The world point of one frame-local coordinate triple."""
    origin, x_axis, y_axis, z_axis = frame
    return (
        origin[0] + local[0] * x_axis[0] + local[1] * y_axis[0] + local[2] * z_axis[0],
        origin[1] + local[0] * x_axis[1] + local[1] * y_axis[1] + local[2] * z_axis[1],
        origin[2] + local[0] * x_axis[2] + local[1] * y_axis[2] + local[2] * z_axis[2],
    )


def _place_loop(loop, base_frame, frame):
    """The section boundary placed by ``frame`` (its recorded station-0
    coordinates are read through ``base_frame``)."""
    placed = []
    for edge in loop:
        if edge.kind == "circle":
            local_center = _frame_local(base_frame, edge.center.to_tuple())
            local_normal = _frame_local_dir(base_frame, edge.normal.to_tuple())
            placed.append({
                "kind": "circle",
                "center": list(_frame_world(frame, local_center)),
                "radius": edge.radius,
                "normal": list(_frame_world_dir(frame, local_normal)),
            })
            continue
        if edge.kind == "ellipse":
            local_center = _frame_local(base_frame, edge.center.to_tuple())
            local_normal = _frame_local_dir(base_frame, edge.normal.to_tuple())
            local_x = _frame_local_dir(base_frame, edge.x_dir.to_tuple())
            placed.append({
                "kind": "ellipse",
                "center": list(_frame_world(frame, local_center)),
                "x_radius": edge.x_radius,
                "y_radius": edge.y_radius,
                "normal": list(_frame_world_dir(frame, local_normal)),
                "x_dir": list(_frame_world_dir(frame, local_x)),
            })
            continue
        if edge.kind == "arc":
            local_center = _frame_local(base_frame, edge.center.to_tuple())
            local_normal = _frame_local_dir(base_frame, edge.normal.to_tuple())
            local_x = _frame_local_dir(base_frame, edge.x_dir.to_tuple())
            placed.append({
                "kind": "arc",
                "center": list(_frame_world(frame, local_center)),
                "radius": edge.radius,
                "normal": list(_frame_world_dir(frame, local_normal)),
                "x_dir": list(_frame_world_dir(frame, local_x)),
                "start_angle": edge.start_angle,
                "end_angle": edge.end_angle,
            })
            continue
        a = _frame_local(base_frame, edge.p0.to_tuple())
        b = _frame_local(base_frame, edge.p1.to_tuple())
        placed.append({
            "kind": "line",
            "a": list(_frame_world(frame, a)),
            "b": list(_frame_world(frame, b)),
        })
    return placed


def _extrude_multi_contour(contours, amount, both):
    """Record an extruded multi-contour section (the annular extrude idiom).

    The outer contour and each hole ring are recorded exactly (never
    flattened); the kernel's planar cap is the matched quad strip between
    corresponding rings. A contour outside the recorded line/conic vocabulary
    refuses typed.

    A NON-nested section (a crossing cut or a tool ring outside the outer
    boundary, admitted by the widened `_profile_boolean`) is recorded as the
    prism BooleanOp: the planar region `outer \\ (holes)` extrudes to
    `prism(outer) - prism(hole_1) - ...`, which the kernel certifies through
    the landed funnel. No 2D clipping happens here."""

    # Two or more holes also take the prism BooleanOp: the R1 section prism
    # authors at most one hole (the matched cap strip), and the boolean of
    # the operand prisms is the same solid exactly (suspension_front's
    # four-bolt plates).
    # A single hole keeps the landed annulus section only when its ring
    # matches the outer ring's structure (the R1 cap strip pairs the rings
    # point for point: circle in circle, or the same edge kinds in order);
    # any other one-hole section (suspension_front's 18-gon knurl minus a
    # circle) takes the same exact prism BooleanOp.
    def matched(outer, hole):
        return [e.kind for e in outer] == [e.kind for e in hole]

    if len(contours) > 2 or (len(contours) >= 2 and (not all(
        _contour_encloses(contours[0], ring) for ring in contours[1:]
    ) or not matched(contours[0], contours[1]))):
        part = _PrismBoolean(
            [list(ring) for ring in contours], "subtract", _num(amount), both
        )
        if _T123D is not None and not _dry_trace_active():
            _kernel_facts(
                part._node(),
                verb="extrude",
                carrier="region_boolean",
                phase="admission",
                via="extrude",
            )
        return part

    def record_ring(ring):
        out = []
        for edge in ring:
            if edge.kind in ("line", "circle", "ellipse", "arc"):
                out.append(_edge3(edge))
            else:
                _refuse("this profile edge carrier is not a kernel-engine row")
        if not out:
            _refuse("Face extrusion is not yet a kernel-engine row")
        return out

    profile = record_ring(contours[0])
    single_conic = len(profile) == 1 and profile[0].get("kind") in ("circle", "ellipse")
    if len(profile) < 3 and not single_conic:
        _refuse("Face extrusion is not yet a kernel-engine row")
    holes = [record_ring(ring) for ring in contours[1:]]
    part = _Part(
        {
            "kind": "section_prism",
            "profile": profile,
            "holes": holes,
            "amount": _num(amount),
            "both": bool(both),
        }
    )
    if _T123D is not None and not _dry_trace_active():
        _kernel_facts(
            part._node(),
            verb="extrude",
            carrier="prism",
            phase="admission",
            via="extrude",
        )
    return part


@_authoring_build("extrude")
def _extrude_option_refusal(option):
    _refuse(
        "an extrude option is not answered exactly by a kernel-engine row: " + option,
        code="E_UNSUPPORTED_ENVELOPE",
        verb="extrude",
        carrier="prism",
        phase="authoring",
    )


def _extrude_options(shape, amount, options):
    """The swept amount after the build123d ``extrude`` keyword options."""
    for option in sorted(options):
        if option in ("dir", "clean"):
            continue
        if option == "taper":
            continue
        if options[option] is not None:
            _extrude_option_refusal(option)
    direction = options.get("dir")
    if direction is None:
        return amount
    normal = getattr(shape, "_normal", None)
    if normal is None and isinstance(shape, Face):
        normal = _face_normal(shape)
        if _vlen(normal) == 0.0:
            normal = None
    if normal is None:
        _extrude_option_refusal("dir")
    d = _vnormalize(_point3(direction))
    n = _vnormalize(tuple(normal))
    if max(abs(d[i] - n[i]) for i in range(3)) <= 1.0e-9:
        return amount
    if max(abs(d[i] + n[i]) for i in range(3)) <= 1.0e-9:
        return -_num(amount)
    _extrude_option_refusal("dir")
    return amount


def _tapered_extrude(shape, amount, taper, both):
    """build123d ``extrude(face, amount, taper=deg)``: records exact ruled
    frustum ``loft`` rows when non-collapsing, and dispatches collapsing/closed
    tapers to ``taper_truncate`` when realizing."""
    def refuse(reason):
        _refuse(
            "a tapered extrude that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="extrude",
            carrier="tapered_prism",
            phase="authoring",
        )
    if both:
        refuse("both=True")
    if not isinstance(shape, Face) or isinstance(shape, _PrismBoolean):
        refuse("only a single planar face")
    contours = getattr(shape, "contours", [shape.edges])
    normal = getattr(shape, "_normal", None)
    if len(contours) != 1 or normal is None:
        refuse("a face with holes or no recorded plane")
    if amount == 0.0:
        refuse("zero extrusion amount")
    n = _vnormalize(tuple(normal))
    ring = _oriented_ring(list(contours[0]), normal)
    collapse_reason = None
    if amount > 0.0 and len(ring) == 1 and ring[0].kind == "circle":
        c = ring[0]
        d = amount * math.tan(math.radians(taper))
        top_r = c.radius - d
        if top_r > 0.0:
            center = c.center.to_tuple()
            shift = _vscaled(n, amount)
            circle = lambda ctr, r: {"kind": "circle", "center": list(ctr), "radius": r, "normal": list(n)}
            return _loft_row([[circle(center, c.radius)], [circle(_vadd(center, shift), top_r)]], False)
        collapse_reason = "the taper empties the circle"
    elif amount > 0.0 and len(ring) >= 3 and all(edge.kind == "line" for edge in ring):
        d = amount * math.tan(math.radians(taper))
        shift = _vscaled(n, amount)
        pts = [edge.p0.to_tuple() for edge in ring]
        m = len(pts)
        inward = []
        for i in range(m):
            e = _vnormalize(_vsub(pts[(i + 1) % m], pts[i]))
            inward.append(_vcross(n, e))
        top = []
        for i in range(m):
            m1, m2 = inward[i - 1], inward[i]
            denom = 1.0 + _vdot(m1, m2)
            if not denom > 1.0e-12:
                collapse_reason = "a profile corner that folds back"
                break
            q = _vadd(pts[i], _vscaled(_vadd(m1, m2), d / denom))
            top.append(_vadd(q, shift))
        if collapse_reason is None:
            for i in range(m):
                before = _vsub(pts[(i + 1) % m], pts[i])
                after = _vsub(top[(i + 1) % m], top[i])
                if not _vdot(before, after) > 0.0:
                    collapse_reason = "the taper reverses or collapses an edge"
                    break
        if collapse_reason is None:
            section = lambda ring_pts: [
                {"kind": "line", "a": list(ring_pts[i]), "b": list(ring_pts[(i + 1) % m])}
                for i in range(m)
            ]
            return _loft_row([section(pts), section(top)], False)
    if not _REALIZE or _T123D is None or not hasattr(_T123D, "bd_realize_facts"):
        refuse(collapse_reason or "a profile edge other than a line or circle")
    if amount < 0.0:
        n = _vscaled(n, -1.0)
        eff_amount = -float(amount)
    else:
        eff_amount = float(amount)
    if len(ring) == 1 and ring[0].kind == "circle":
        c = ring[0]
        profile = [
            {
                "kind": "circle",
                "center": list(c.center.to_tuple()),
                "radius": float(c.radius),
                "normal": list(n),
            }
        ]
    elif len(ring) >= 3 and all(edge.kind == "line" for edge in ring):
        pts = [edge.p0.to_tuple() for edge in ring]
        m = len(pts)
        profile = [
            {"kind": "line", "a": list(pts[i]), "b": list(pts[(i + 1) % m])}
            for i in range(m)
        ]
    else:
        refuse("a profile edge other than a line or circle")
    node = {
        "shell_rewrite": {
            "base": {
                "part": {
                    "solid": {
                        "kind": "prism",
                        "profile": profile,
                        "amount": eff_amount,
                        "both": False,
                    },
                    "x": 0.0,
                    "y": 0.0,
                    "z": 0.0,
                    "rz": 0.0,
                }
            },
            "thickness": float(taper),
            "opening_faces": [],
            "mode": "taper_truncate",
        }
    }
    if not _dry_trace_active():
        _kernel_realize_facts(
            node,
            verb="extrude",
            carrier="tapered_prism",
            phase="admission",
            via="_tapered_extrude",
        )
    return _ShellRewriteResult(node)


def extrude(shape, amount, both=False, mode=None, **kwargs):
    """build123d ``extrude(face, amount, both)``: the recording arm for a
    closed planar profile swept along its own plane normal.

    An all-line boundary records the exact prism row (the volume is the profile
    area times the swept length, `2 * amount` when `both`). A boundary carrying
    a recorded spline edge is the spline-trimmed extrude constructor row
    (`trim_prism`): the line edges are the base profile and the recorded spline
    samples are the closed spline carrier the binding's constructor classifies.
    The row is dispatched through the native facts entry at record time, so a
    spline class the composition cannot close surfaces its typed refusal here --
    never a silent fallback.

    ``dir`` along the profile normal is the same prism; ``dir`` against it is
    the prism of ``-amount``; an oblique ``dir`` refuses typed. A nonzero
    ``taper`` and ``until``/``target`` refuse typed. ``clean`` is a no-op.
    """
    amount = _extrude_options(shape, amount, kwargs)
    taper = _num(kwargs.get("taper", 0.0) or 0.0)
    if taper != 0.0:
        return _tapered_extrude(shape, _num(amount), taper, both)
    if isinstance(shape, _PrismBoolean):
        # The planar-region prism row: the swept length is supplied here, the
        # first arm that knows it. The recorded BooleanOp is dispatched at
        # record time exactly like any other boolean row.
        part = shape._with_amount(_num(amount), both)
        if _T123D is not None and not _dry_trace_active():
            _kernel_facts(
                part._node(),
                verb="extrude",
                carrier="region_boolean",
                phase="admission",
                via="extrude",
            )
        return part
    if not isinstance(shape, Face):
        _refuse("Face extrusion is not yet a kernel-engine row")
    coons = getattr(shape, "_coons_curves", None)
    if coons is not None:
        c0, c1, d0, d1, tol = coons
        corners = [
            _eval_spline_net(c0, 0.0)[0],
            _eval_spline_net(c0, 1.0)[0],
            _eval_spline_net(c1, 1.0)[0],
            _eval_spline_net(c1, 0.0)[0],
        ]
        n = getattr(shape, "_normal", None)
        if n is None:
            nx = sum((corners[k][1] - corners[(k + 1) % 4][1]) * (corners[k][2] + corners[(k + 1) % 4][2]) for k in range(4))
            ny = sum((corners[k][2] - corners[(k + 1) % 4][2]) * (corners[k][0] + corners[(k + 1) % 4][0]) for k in range(4))
            nz = sum((corners[k][0] - corners[(k + 1) % 4][0]) * (corners[k][1] + corners[(k + 1) % 4][1]) for k in range(4))
            n = _vnormalize((nx, ny, nz))
        if _vlen(n) == 0.0:
            _refuse("Coons face extrusion has degenerate normal")
        amt = _num(amount)
        lo_s = -amt if both else 0.0
        hi_s = amt
        delta_lo = _vscaled(n, lo_s)
        delta_hi = _vscaled(n, hi_s)
        shift = lambda net, d: _map_explicit_net(net, lambda p: _vadd(p, d))
        line_net = lambda a, b: {
            "degree": 1,
            "knots": [0.0, 0.0, 1.0, 1.0],
            "knot_multiplicities": [[0.0, 2], [1.0, 2]],
            "control_points": [list(a), list(b)],
            "weights": [1.0, 1.0],
        }
        b_c0, b_c1, b_d0, b_d1 = shift(c0, delta_lo), shift(c1, delta_lo), shift(d0, delta_lo), shift(d1, delta_lo)
        t_c0, t_c1, t_d0, t_d1 = shift(c0, delta_hi), shift(c1, delta_hi), shift(d0, delta_hi), shift(d1, delta_hi)
        p00b, p10b = _eval_spline_net(b_c0, 0.0)[0], _eval_spline_net(b_c0, 1.0)[0]
        p01b, p11b = _eval_spline_net(b_c1, 0.0)[0], _eval_spline_net(b_c1, 1.0)[0]
        p00t, p10t = _eval_spline_net(t_c0, 0.0)[0], _eval_spline_net(t_c0, 1.0)[0]
        p01t, p11t = _eval_spline_net(t_c1, 0.0)[0], _eval_spline_net(t_c1, 1.0)[0]
        coons_faces = [
            {"c0": b_d0, "c1": b_d1, "d0": b_c0, "d1": b_c1, "tol": tol},
            {"c0": t_c0, "c1": t_c1, "d0": t_d0, "d1": t_d1, "tol": tol},
            {"c0": b_c0, "c1": t_c0, "d0": line_net(p00b, p00t), "d1": line_net(p10b, p10t), "tol": tol},
            {"c0": b_d1, "c1": t_d1, "d0": line_net(p10b, p10t), "d1": line_net(p11b, p11t), "tol": tol},
            {"c0": _reverse_explicit_net(b_c1), "c1": _reverse_explicit_net(t_c1), "d0": line_net(p11b, p11t), "d1": line_net(p01b, p01t), "tol": tol},
            {"c0": _reverse_explicit_net(b_d0), "c1": _reverse_explicit_net(t_d0), "d0": line_net(p01b, p01t), "d1": line_net(p00b, p00t), "tol": tol},
        ]
        return _Part({"kind": "guided_loft", "guided": {"mode": "coons_shell", "faces": coons_faces}})
    contours = getattr(shape, "contours", [shape.edges])
    normal = None if os.environ.get("DOOR_NO_FACE_NORMAL") else getattr(shape, "_normal", None)
    if normal is not None:
        oriented = [_oriented_ring(ring, normal) for ring in contours]
        if oriented != [list(ring) for ring in contours]:
            shape = Face.__new__(Face)
            shape.label, shape.color, shape._occ, shape._coons_curves = "", None, None, None
            shape.edges = oriented[0]
            shape.wire = Wire(shape.edges)
            shape.contours = oriented
            shape._normal = normal
            contours = oriented
    if len(contours) > 1:
        return _extrude_multi_contour(contours, amount, both)
    has_explicit_spline = any(
        edge.kind == "spline" and (edge.options or {}).get("_explicit_net") is not None
        for edge in shape.edges
    )
    has_plain_spline = any(
        edge.kind == "spline" and (edge.options or {}).get("_explicit_net") is None
        for edge in shape.edges
    )
    if (
        sum(1 for edge in shape.edges if edge.kind == "spline") > 1
        or (has_explicit_spline and not has_plain_spline)
    ):
        if not all(edge.kind in ("line", "spline") for edge in shape.edges):
            _refuse("this profile edge carrier is not a kernel-engine row")
        rec_edges = [_edge3(edge) for edge in shape.edges]
        if len(rec_edges) > 1:
            rec_edges = _ring_order(rec_edges)
        return _Part(
            {
                "kind": "prism",
                "profile": rec_edges,
                "amount": _num(amount),
                "both": bool(both),
            }
        )
    profile = []
    lines = []
    spline_points = []
    for edge in shape.edges:
        if edge.kind == "line":
            record = _edge3(edge)
            lines.append(record)
            profile.append(record)
        elif edge.kind == "spline":
            if edge.options.get("tangents") is not None:
                _refuse(
                    "a profile spline with end tangents in a trimmed extrude is not a kernel-engine row",
                    code="E_UNSUPPORTED_ENVELOPE",
                    verb="extrude",
                    carrier="trim_prism",
                    phase="authoring",
                )
            spline_points.extend(point.to_tuple() for point in edge.points)
        elif edge.kind in ("circle", "ellipse", "arc"):
            # The exact analytic profile carriers (circle/ellipse/arc) record
            # their defining data, never a flattening polygon.
            profile.append(_edge3(edge))
        else:
            _refuse("this profile edge carrier is not a kernel-engine row")
    if not profile and not spline_points:
        _refuse("Face extrusion is not yet a kernel-engine row")
    if not spline_points:
        # A single exact conic edge is a whole closed section; any other
        # profile needs at least three boundary edges.
        single_conic = (
            len(profile) == 1 and profile[0].get("kind") in ("circle", "ellipse")
        )
        if len(profile) < 3 and not single_conic:
            _refuse("Face extrusion is not yet a kernel-engine row")
        return _Part(
            {
                "kind": "prism",
                "profile": profile,
                "amount": _num(amount),
                "both": bool(both),
            }
        )
    curve = list(spline_points)
    if curve[0] != curve[-1]:
        curve.append(curve[0])
    part = _Part(
        {
            "kind": "trim_prism",
            "profile": lines,
            "amount": _num(amount),
            "both": bool(both),
            "trim_curve": curve,
            "trim_net": [],
            "tolerance": 1.0e-3,
        }
    )
    if _T123D is not None and not _dry_trace_active():
        _kernel_facts(
            part._node(),
            verb="extrude",
            carrier="trim_prism",
            phase="admission",
            via="extrude",
        )
    return part


@_authoring_build("sweep")
def _is_circle_section(section):
    faces = section if isinstance(section, (list, tuple)) else [section]
    return all(
        isinstance(face, Face) and len(face.edges) == 1 and face.edges[0].kind == "circle"
        for face in faces
    )


def _sweep_frame_options(section, options):
    """The frame options of a non-helix sweep. The recorded stations carry the
    parallel-transport frame; a Frenet frame differs from it only by a rotation
    about the path tangent, which leaves a circular section's swept solid
    unchanged, so ``is_frenet=True`` is answered exactly for circles and
    refuses typed otherwise. A fixed ``normal``/``binormal`` frame refuses. The
    path is a single edge (``_path_edge``), so ``transition`` has no corner to
    act on."""
    def refuse(option):
        _refuse(
            "a sweep option is not answered exactly by a kernel-engine row: " + option,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="sweep",
            carrier="sweep",
            phase="authoring",
        )
    if options.get("is_frenet") and not _is_circle_section(section):
        refuse("is_frenet")
    for option in ("normal", "binormal"):
        if options.get(option) is not None:
            refuse(option)


def sweep(section=None, path=None, mode=None, closed=False, **kwargs):
    """build123d ``sweep(section, path)``: the sweep recording arm.

    A sweep records a loft chain between the recorded stations. A line path
    records the landed two-station straight-sweep chain; a spline path
    records the chain over its recorded samples. Each station places the
    section through the fixed-order double-reflection frames (parallel
    transport, never Frenet). A section outside the recorded line-loop
    vocabulary, or a sweep path outside the recorded edge vocabulary,
    refuses typed naming the open carrier; a zero-direction station refuses
    (``DegenerateSweepPath``). The tangent queries answer through the same
    exact interpolant the volume arms reconstruct.

    ``closed=True`` records the halo loop-closure request; it is answered only
    when the recorded station chain returns exactly to its first section (the
    kernel certifies the seam identity), and a chain that does not close
    refuses typed naming the seam."""
    if isinstance(path, _HelixPath):
        return _screw_sweep_row(section, path, kwargs)
    _sweep_frame_options(section, kwargs)
    if isinstance(section, (list, tuple)):
        return _multisection_circle_sweep(section, _path_edge(path), kwargs)
    rmf_opt = bool(kwargs.pop("rmf", False) or kwargs.pop("guided", False) or kwargs.get("frame_mode") == "rmf")
    rmf_stations = int(kwargs.pop("stations", 64))
    loop = _section_loop(section)
    transition = kwargs.get("transition")
    transition_name = str(getattr(transition, "name", transition)).upper()
    if transition_name == "RIGHT" and _sharp_line_path(path):
        return _mitered_polyline_sweep(loop, path.edges)
    try_single_edge = _path_edge(path) if isinstance(path, (Edge, Wire)) and (isinstance(path, Edge) or len(path.edges) == 1) else None
    if (
        try_single_edge is not None
        and try_single_edge.kind == "spline"
        and not os.environ.get("LOOK_NO_ARC_PIECES")
        and not os.environ.get("LOOK_NO_SPLINE_DENSIFY")
        and (rmf_opt or (try_single_edge.options or {}).get("_explicit_net") is not None)
    ):
        return _rmf_guided_sweep(loop, try_single_edge, closed=closed, stations=rmf_stations)
    if not closed:
        pieces = _arc_piece_sweep(loop, path)
        if pieces is not None:
            return pieces
    stations, directions, edges = _path_stations(path)
    reference = _section_reference(loop, _vnormalize(directions[0]))
    frames = _transport_frames(stations, directions, reference)
    sections = [_place_loop(loop, frames[0], frame) for frame in frames]
    single_line = len(edges) == 1 and edges[0].kind == "line"
    if not single_line and len(stations) > 2 and stations[0] == stations[-1]:
        # A periodic path: parallel transport around the closed curve must
        # return to its first frame (zero holonomy, e.g. a planar rim);
        # then the last section IS the first (exact seam identity) and the
        # row is the loop-closing loft chain (the R1 loft drops the repeated
        # station and adds the wrap band). A twisted return refuses typed.
        (_o0, x0, _y0, z0), (_o1, x1, _y1, z1) = frames[0], frames[-1]
        if _vlen(_vsub(x0, x1)) > 1.0e-9 or _vlen(_vsub(z0, z1)) > 1.0e-9:
            _refuse("a closed sweep whose transported frame does not return is not a kernel-engine row")
        sections[-1] = sections[0]
        closed = True
    return _loft_row(sections, closed)


def _multisection_circle_sweep(sections, edge, options):
    """build123d ``sweep([circle faces...], path, multisection=True)`` with
    CIRCULAR sections centred on the path (suspension_rear anti-roll bar):
    a tube whose radius varies along the path. A circle is frame-free, so
    the tube is recorded as the loft of circles at dense stations of the
    exact path interpolant (8 per authored path span, plus every authored
    section), each normal to the path tangent, with the radius piecewise
    linear between the authored sections by path parameter. FloatDecided:
    OCC blends the sections by its own law between them. Any non-circle
    section refuses typed."""
    if not options.get("multisection"):
        _refuse("a sweep over a section list needs multisection=True")
    if edge.kind != "spline" and edge.kind != "line":
        _refuse("a path outside the recorded line/spline edge carrier is not a kernel-engine row")
    circles = []
    for face in sections:
        if not isinstance(face, Face) or len(face.edges) != 1 or face.edges[0].kind != "circle":
            _refuse("a multisection sweep of non-circular sections is not a kernel-engine row")
        circles.append(face.edges[0])
    if edge.kind == "line":
        pts = [edge.p0.to_tuple(), edge.p1.to_tuple()]
        tangents = None
    else:
        pts, tangents = _spline_interpolation(edge)
    dense = 8 * max(1, len(pts) - 1)
    params = sorted(set([i / dense for i in range(dense + 1)]))
    def at(t):
        return edge.position_at(t).to_tuple()
    def tangent(t):
        return _vnormalize(edge.tangent_at(t).to_tuple())
    keyed = []
    for c in circles:
        center = c.center.to_tuple()
        best = min(range(4 * dense + 1), key=lambda k: _vlen(_vsub(at(k / (4.0 * dense)), center)))
        t = best / (4.0 * dense)
        if _vlen(_vsub(at(t), center)) > 1e-3 * (1.0 + _num(c.radius)) and t not in (0.0, 1.0):
            # refine by golden search on the bracket
            lo, hi = max(0.0, t - 1.0 / (4 * dense)), min(1.0, t + 1.0 / (4 * dense))
            for _ in range(60):
                m1, m2 = lo + (hi - lo) * 0.382, lo + (hi - lo) * 0.618
                if _vlen(_vsub(at(m1), center)) < _vlen(_vsub(at(m2), center)):
                    hi = m2
                else:
                    lo = m1
            t = 0.5 * (lo + hi)
        keyed.append((t, _num(c.radius)))
    keyed.sort()
    params = sorted(set(params + [t for t, _ in keyed]))
    def radius(t):
        if t <= keyed[0][0]:
            return keyed[0][1]
        for (t0, r0), (t1, r1) in zip(keyed, keyed[1:]):
            if t <= t1:
                return r0 if t1 == t0 else r0 + (r1 - r0) * (t - t0) / (t1 - t0)
        return keyed[-1][1]
    rows = []
    for t in params:
        rows.append([{
            "kind": "circle",
            "center": list(at(t)),
            "radius": radius(t),
            "normal": list(tangent(t)),
        }])
    return _loft_row(rows, False)


def _rmf_guided_sweep(loop, path_edge, closed=False, stations=64):
    """Build a ``SolidSpec::GuidedLoft`` RMF sweep (``RmfCircle`` or ``RmfProfile``)
    along a single spline ``Edge``."""
    spine = _edge_to_spline_net(path_edge)
    p0, d0 = _eval_spline_net(spine, 0.0)
    p1, _ = _eval_spline_net(spine, 1.0)
    if _vlen(d0) == 0.0:
        _refuse("DegenerateSweepPath: RMF spine has zero start tangent")
    t0 = _vnormalize(d0)
    holonomy = {"policy": "open"}
    if bool(closed) or math.dist(p0, p1) <= 1.0e-12 * max([abs(c) for p in spine["control_points"] for c in p] + [1.0e-30]):
        closed_spine = True
        holonomy = {"policy": "refuse_non_zero_holonomy", "tol": 1.0e-6}
    else:
        closed_spine = False
    if len(loop) == 1 and loop[0].kind == "circle":
        return _Part(
            {
                "kind": "guided_loft",
                "guided": {
                    "mode": "rmf_circle",
                    "spine": spine,
                    "radius": float(loop[0].radius),
                    "initial_u": None,
                    "closed_spine": closed_spine,
                    "holonomy": holonomy,
                },
            }
        )
    if not all(e.kind == "line" for e in loop):
        _refuse("RMF guided sweep requires a circle or polygon profile")
    ref = _section_reference(loop, t0)
    x_ax = _vnormalize(_vsub(ref, _vscaled(t0, _vdot(ref, t0))))
    y_ax = _vcross(t0, x_ax)
    pts2 = []
    for e in loop:
        v = _vsub(e.p0.to_tuple(), p0)
        pts2.append([_vdot(v, x_ax), _vdot(v, y_ax)])
    return _Part(
        {
            "kind": "guided_loft",
            "guided": {
                "mode": "rmf_profile",
                "spine": spine,
                "profile_2d": pts2,
                "initial_u": list(x_ax),
                "closed_spine": closed_spine,
                "stations": max(16, int(stations)),
                "holonomy": holonomy,
            },
        }
    )


def _guided_gordon_loft(faces, recorded, rails, crossing_tol=None):
    """Build a ``SolidSpec::GuidedLoft::Gordon`` solid over >= 2 sections and
    ``m >= 3`` curve guides (``Edge`` or 1-edge ``Wire``)."""
    guide_nets = []
    for r in rails:
        if isinstance(r, Wire):
            if len(r.edges) != 1:
                _refuse("guided Gordon loft expects single-edge guide curves")
            guide_nets.append(_edge_to_spline_net(r.edges[0]))
        elif isinstance(r, Edge):
            guide_nets.append(_edge_to_spline_net(r))
        else:
            _refuse("guided Gordon loft rails must be Edge or Wire")
    m = len(guide_nets)
    if m < 3 or len(faces) < 2:
        _refuse("guided Gordon loft requires >= 2 sections and >= 3 guide curves")
    g_starts = [_eval_spline_net(g, 0.0)[0] for g in guide_nets]
    g_ends = [_eval_spline_net(g, 1.0)[0] for g in guide_nets]
    scale = max([abs(c) for p in g_starts + g_ends for c in p] + [1.0e-30])
    tol = float(crossing_tol) if crossing_tol is not None else 1.0e-6 * scale
    sec_nets_per_side = [[] for _ in range(m)]
    for fi, face in enumerate(faces):
        if isinstance(face, Vertex):
            p = face.to_tuple()
            deg_net = {
                "degree": 1,
                "knots": [0.0, 0.0, 1.0, 1.0],
                "knot_multiplicities": [[0.0, 2], [1.0, 2]],
                "control_points": [list(p), list(p)],
                "weights": [1.0, 1.0],
            }
            for i in range(m):
                sec_nets_per_side[i].append(deg_net)
            continue
        edges = list(face.edges)
        if len(edges) != m:
            _refuse("each section in a guided Gordon loft must have m == len(rails) edges")
        side_nets = [_edge_to_spline_net(e) for e in edges]
        # Match section edges to consecutive guide slots (g_i .. g_{i+1}).
        t_v = fi / (len(faces) - 1)
        targets = [_eval_spline_net(g, t_v)[0] for g in guide_nets]
        used = [False] * m
        for i in range(m):
            a_t, b_t = targets[i], targets[(i + 1) % m]
            best = None
            for ej, enet in enumerate(side_nets):
                if used[ej]:
                    continue
                s0, s1 = _eval_spline_net(enet, 0.0)[0], _eval_spline_net(enet, 1.0)[0]
                err_f = math.dist(s0, a_t) + math.dist(s1, b_t)
                err_r = math.dist(s1, a_t) + math.dist(s0, b_t)
                if best is None or min(err_f, err_r) < best[0]:
                    best = (min(err_f, err_r), ej, err_r < err_f)
            if best is None:
                _refuse("failed to align section edge with guide rails")
            _, ej, rev = best
            used[ej] = True
            sec_nets_per_side[i].append(_reverse_explicit_net(side_nets[ej]) if rev else side_nets[ej])
    panels = []
    for i in range(m):
        j = (i + 1) % m
        panels.append(
            {
                "profiles": sec_nets_per_side[i],
                "guides": [guide_nets[i], guide_nets[j]],
                "stations_u": [0.0, 1.0],
                "stations_v": [k / (len(faces) - 1) for k in range(len(faces))],
                "crossing": {"policy": "preserve_profiles", "tol": tol},
            }
        )
    return _Part({"kind": "guided_loft", "guided": {"mode": "gordon", "panels": panels}})


def _guided_rings(profiles, rails, centerline):
    """Match polygon sections to ordered polyline guides at common stations."""
    guides = [[_point3(p) for p in rail] for rail in rails] if rails is not None else []
    spine = [_point3(p) for p in centerline] if centerline is not None else []
    n = len(spine) if spine else (len(guides[0]) if guides else 0)
    if n < 2 or not profiles or any(len(g) != n for g in guides):
        raise ValueError("guided loft needs at least two common guide stations")
    m = len(profiles[0])
    if m < 3 or any(len(p) != m for p in profiles) or (guides and len(guides) != m):
        raise ValueError("guided loft needs a matching polygon vertex for every rail")
    if len(profiles) not in (1, 2, n):
        raise ValueError(
            "provide one profile, the two end profiles, or one per station"
        )
    frames = None
    if spine:
        if any(a == b for a, b in zip(spine, spine[1:])):
            raise ValueError("consecutive centerline stations must be distinct")
        directions = [
            _vsub(spine[min(i + 1, n - 1)], spine[max(0, i - 1)]) for i in range(n)
        ]
        tangents = [_vnormalize(d) for d in directions]
        reference = (1.0, 0.0, 0.0) if abs(tangents[0][0]) < 0.9 else (0.0, 1.0, 0.0)
        frames = _transport_frames(spine, tangents, reference)
    rings = []
    for i in range(n):
        t = i / (n - 1)
        if len(profiles) == 2:
            polygon = [
                tuple(a + t * (b - a) for a, b in zip(p, q))
                for p, q in zip(profiles[0], profiles[1])
            ]
        else:
            polygon = profiles[i if len(profiles) == n else 0]
        if frames:
            if any(abs(p[2]) > 1e-10 for p in polygon):
                raise ValueError("centerline sections must lie in local XY")
            polygon = [_frame_world(frames[i], p) for p in polygon]
        if guides:
            vertices = [g[i] for g in guides]
            if frames and any(
                abs(_frame_local(frames[i], p)[2]) > 1e-8 for p in vertices
            ):
                raise ValueError(
                    f"guide leaves the centerline section plane at station {i}"
                )
            if i in (0, n - 1) or len(profiles) == n:
                if any(math.dist(p, q) > 1e-8 for p, q in zip(vertices, polygon)):
                    raise ValueError(f"guide misses a profile vertex at station {i}")
            polygon = vertices
        rings.append(polygon)
    return rings


@_authoring_build("loft")
def loft(*sections, ruled=False, mode=None, closed=False, rails=None, centerline=None, **kwargs):
    """build123d ``loft(sections, ruled=...)``: the recording arm.

    Records the ordered section profiles (each a Face carrier's boundary, in
    the part's local frame) plus the cross interpolation as one ``Loft`` row.
    The kernel certifies the ruled matched-vertex chain with exact facts for
    all-line sections; a spline-section loft's smooth-surface volume is an
    open carrier the executor refuses typed at the facts arm -- never
    approximated, never flattened.

    ``closed=True`` records the halo loop-closure request (the station list
    returns exactly to its first section); a chain that does not close is
    handed to the kernel's own seam handling, which refuses typed, and
    ``closed=False`` behavior is unchanged."""
    faces = []
    for item in sections:
        if isinstance(item, (list, tuple)):
            faces.extend(item)
        else:
            faces.append(item)
    if not faces:
        _refuse(
            _LOFT_REFUSAL,
            code="E_NOT_A_KERNEL_ROW",
            verb="loft",
            carrier="spline_loft",
            phase="extraction",
        )
    has_curve_rails = rails is not None and any(isinstance(r, (Edge, Wire)) for r in rails)
    recorded = []
    for index, face in enumerate(faces):
        if isinstance(face, Vertex):
            # A point section at either end is the loft's apex (recorded as
            # one zero-length line); realize closes that end with the exact
            # cone over the neighbouring ring.
            if (not os.environ.get("LOOK_LOFT_APEX") and not has_curve_rails) or index not in (0, len(faces) - 1) or closed:
                _refuse(
                    _LOFT_REFUSAL + ": a point section (apex)",
                    code="E_NOT_A_KERNEL_ROW",
                    verb="loft",
                    carrier="spline_loft",
                    phase="extraction",
                )
            p = face.to_tuple()
            recorded.append([{"kind": "line", "a": p, "b": p}])
            continue
        if not isinstance(face, Face):
            _refuse(
                _LOFT_REFUSAL,
                code="E_NOT_A_KERNEL_ROW",
                verb="loft",
                carrier="spline_loft",
                phase="extraction",
            )
        recorded.append(_wire_profile_edges(face))
    if rails is not None or centerline is not None:
        if isinstance(centerline, (Edge, Wire)):
            cl_edge = centerline.edges[0] if isinstance(centerline, Wire) else centerline
            if len(faces) != 1 or not isinstance(faces[0], Face):
                _refuse("centerline Edge loft requires a single planar section Face")
            return _rmf_guided_sweep(_section_loop(faces[0]), cl_edge, closed=closed)
        if rails is not None and any(isinstance(r, (Edge, Wire)) for r in rails):
            return _guided_gordon_loft(faces, recorded, list(rails))
        if (
            closed
            or any(not isinstance(f, Face) or len(f.contours) > 1 for f in faces)
            or any(e["kind"] != "line" for ring in recorded for e in ring)
        ):
            _refuse("guided loft requires open station chains and polygon sections")
        profiles = [[e["a"] for e in ring] for ring in recorded]
        rings = _guided_rings(profiles, rails, centerline)
        loops = [
            [dict(kind="line", a=a, b=b) for a, b in zip(ring, ring[1:] + ring[:1])]
            for ring in rings
        ]
        return _Part(dict(kind="loft", sections=loops, closed=False, reconcile=False))
    return _loft_row(recorded, closed)


class Vertex:
    """build123d ``Vertex(x, y, z)`` (or ``Vertex(point)``): a point. Only a
    loft's first or last section is a kernel row for it (the apex)."""

    def __init__(self, x=0.0, y=0.0, z=0.0):
        if not isinstance(x, (int, float)):
            x, y, z = _point3(x)
        self.X, self.Y, self.Z = float(x), float(y), float(z)

    def to_tuple(self):
        return (self.X, self.Y, self.Z)

    def center(self, *args, **kwargs):
        return Vector(self.X, self.Y, self.Z)

    def __repr__(self):
        return "Vertex({}, {}, {})".format(self.X, self.Y, self.Z)


def _loft_row(sections, closed):
    """One ``Loft`` row honoring the closed-loop request.

    A ``closed=True`` chain whose recorded first and last sections differ is no
    longer pre-refused at the door: the recorded row is handed to the native
    facts path (the landed loft-row machinery) and the kernel's own seam
    handling decides, so ITS typed refusal (if any) is the row's answer, never
    a silently open row. ``closed=False`` and a loop-closing chain are
    recorded unchanged."""
    if closed and len(sections) < 2:
        _refuse("a closed loft chain needs at least two recorded sections")
    part = _Part({"kind": "loft", "closed": bool(closed), "sections": sections})
    if closed and _T123D is not None and not _dry_trace_active() and sections[0] != sections[-1]:
        _kernel_facts(
            part._node(),
            verb="loft",
            carrier="spline_loft",
            phase="admission",
            via="loft",
        )
    return part


class _FilletResult(_Shape):
    """One recorded Fillet row over a base part node.

    The row carries ``{base, radius, edges}``; all geometry lives behind the
    native executor, which resolves each recorded edge selector against the
    base's recorded edge vocabulary, certifies the blend through the landed
    blend profile machinery, and measures the base's facts. A base outside
    the depth-1 rule (a group or another op node) refuses typed naming the
    carrier."""

    def __init__(self, node, base=None, edges=()):
        self._node_data = node
        self._base = base
        self._edges = list(edges)
        self.label = ""
        self.color = None
        self._type_name = "FilletResult"

    def _node(self):
        return self._node_data

    def solids(self):
        return [self]

    def _leaves(self):
        return [self]

    def _copy(self):
        out = _FilletResult(dict(self._node_data), base=self._base, edges=self._edges)
        out.label = self.label
        out.color = self.color
        return out

    def moved(self, loc):
        return loc * self

    def locate(self, loc):
        return loc * self

    def _placed(self, frame):
        if not isinstance(self._base, _Part):
            _refuse("placing a fillet over a non-part base is not a kernel-engine row")
        placed_base = _apply_frame_to_part(self._base, frame)
        fillet_data = dict(self._node_data["fillet"])
        fillet_data["base"] = placed_base._node()
        out = _FilletResult({"fillet": fillet_data}, base=placed_base, edges=self._edges)
        out.label = self.label
        out.color = self.color
        return out

    def _mirrored(self, axis):
        if not isinstance(self._base, _Part):
            _refuse("mirroring a fillet over a non-part base is not a kernel-engine row")
        mirrored_base = _mirror_row(self._base, axis)
        fillet_data = dict(self._node_data["fillet"])
        fillet_data["base"] = mirrored_base._node()
        out = _FilletResult({"fillet": fillet_data}, base=mirrored_base, edges=self._edges)
        out.label = self.label
        out.color = self.color
        return out

    def __repr__(self):
        return "FilletResult(radius={})".format(self._node_data["fillet"]["radius"])


def _rewrite_facts(shape, verb, carrier, via):
    """Shared facts path for realized boundary rewrites (blend / shell)."""
    if _dry_trace_active():
        return _declared_shape_facts(shape)
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts"):
        raw = _kernel_realize_facts(
            shape._node_data,
            verb=verb,
            carrier=carrier,
            phase="facts",
            via=via,
        )
        vol = float(raw["volume"])
        return {
            "volume": vol,
            "volume_bracket": [vol, vol],
            "area": float(raw["area"]),
            "bbox": raw["bbox"],
            "solid_count": int(raw.get("member_count", 1)),
            "faces": int(raw.get("faces", 0)),
            "edges": int(raw.get("edges", 0)),
            "valid": bool(raw.get("valid", True)),
        }
    return _Shape._facts(shape)


class _BlendRewriteResult(_Shape):
    """Step 3 analytic boundary-rewrite result (fillet or chamfer over any
    realized solid). Carries manifest-backed handles and answers facts, edges,
    faces and GLB emission directly from the authoritative ResultTable."""

    def __init__(self, node):
        self._node_data = node
        self.label = ""
        self.color = None
        self._type_name = "BlendRewriteResult"

    def _node(self):
        inner = dict(self._node_data["blend_rewrite"])
        if self.label:
            inner["label"] = self.label
        if self.color is not None:
            inner["color"] = _color_record(self.color)
        return {"blend_rewrite": inner}

    def _facts(self):
        return _rewrite_facts(self, "fillet", "blend_rewrite", "_BlendRewriteResult._facts")

    def solids(self):
        return [self]

    def _leaves(self):
        return [self]

    def _copy(self):
        out = _BlendRewriteResult(dict(self._node_data))
        out.label = self.label
        out.color = self.color
        return out

    def moved(self, loc):
        return loc * self

    def locate(self, loc):
        return loc * self

    def _placed(self, frame):
        br = dict(self._node_data["blend_rewrite"])
        prior = br.get("placement") or {}
        br["placement"] = _compose_placement_dict(prior, frame)
        out = _BlendRewriteResult({"blend_rewrite": br})
        out.label = self.label
        out.color = self.color
        return out

    def _mirrored(self, axis):
        br = dict(self._node_data["blend_rewrite"])
        br["placement"] = _mirror_placement_dict(br.get("placement"), axis)
        out = _BlendRewriteResult({"blend_rewrite": br})
        out.label = self.label
        out.color = self.color
        return out

    def __repr__(self):
        br = self._node_data["blend_rewrite"]
        return "BlendRewriteResult(kind={}, size={})".format(br["kind"], br["size"])


class _ShellRewriteResult(_Shape):
    """M5/M7 analytic shelling rewrite result (``offset(solid, thickness, openings=...)``)."""

    def __init__(self, node):
        self._node_data = node
        self.label = ""
        self.color = None
        self._type_name = "ShellRewriteResult"

    def _node(self):
        inner = dict(self._node_data["shell_rewrite"])
        if self.label:
            inner["label"] = self.label
        if self.color is not None:
            inner["color"] = _color_record(self.color)
        return {"shell_rewrite": inner}

    def _facts(self):
        return _rewrite_facts(self, "offset", "shell_rewrite", "_ShellRewriteResult._facts")

    def solids(self):
        return [self]

    def _leaves(self):
        return [self]

    def _copy(self):
        out = _ShellRewriteResult(dict(self._node_data))
        out.label = self.label
        out.color = self.color
        return out

    def moved(self, loc):
        return loc * self

    def locate(self, loc):
        return loc * self

    def _placed(self, frame):
        sr = dict(self._node_data["shell_rewrite"])
        prior = sr.get("placement") or {}
        sr["placement"] = _compose_placement_dict(prior, frame)
        out = _ShellRewriteResult({"shell_rewrite": sr})
        out.label = self.label
        out.color = self.color
        return out

    def _mirrored(self, axis):
        sr = dict(self._node_data["shell_rewrite"])
        sr["placement"] = _mirror_placement_dict(sr.get("placement"), axis)
        out = _ShellRewriteResult({"shell_rewrite": sr})
        out.label = self.label
        out.color = self.color
        return out

    def __repr__(self):
        sr = self._node_data["shell_rewrite"]
        return "ShellRewriteResult(thickness={})".format(sr["thickness"])


class _DirectEditResult(_Shape):
    """Clean-room direct B-rep editing result (``move_faces``, ``offset_faces``,
    ``replace_faces`` over any realized solid)."""

    def __init__(self, node):
        self._node_data = node
        self.label = ""
        self.color = None
        self._type_name = "DirectEditResult"

    def _node(self):
        inner = dict(self._node_data["direct_edit"])
        if self.label:
            inner["label"] = self.label
        if self.color is not None:
            inner["color"] = _color_record(self.color)
        return {"direct_edit": inner}

    def _facts(self):
        op = self._node_data["direct_edit"]["op"]
        return _rewrite_facts(self, op, "direct_edit", "_DirectEditResult._facts")

    def solids(self):
        return [self]

    def _leaves(self):
        return [self]

    def _copy(self):
        out = _DirectEditResult(dict(self._node_data))
        out.label = self.label
        out.color = self.color
        return out

    def moved(self, loc):
        return loc * self

    def locate(self, loc):
        return loc * self

    def _placed(self, frame):
        de = dict(self._node_data["direct_edit"])
        prior = de.get("placement") or {}
        de["placement"] = _compose_placement_dict(prior, frame)
        out = _DirectEditResult({"direct_edit": de})
        out.label = self.label
        out.color = self.color
        return out

    def _mirrored(self, axis):
        de = dict(self._node_data["direct_edit"])
        de["placement"] = _mirror_placement_dict(de.get("placement"), axis)
        out = _DirectEditResult({"direct_edit": de})
        out.label = self.label
        out.color = self.color
        return out

    def __repr__(self):
        de = self._node_data["direct_edit"]
        return "DirectEditResult(op={}, faces={})".format(de["op"], len(de.get("faces", ())))


def _extract_direct_edit_faces(solid_or_faces, faces_arg=None, *, verb="direct_edit"):
    def refuse(reason):
        _refuse(
            f"a {verb} that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb=verb,
            carrier="direct_edit",
            phase="authoring",
        )
    if isinstance(solid_or_faces, _Shape):
        solid = solid_or_faces
        raw_faces = faces_arg
    else:
        raw_faces = solid_or_faces
        face_list_tmp = [raw_faces] if isinstance(raw_faces, _FaceRef) else list(raw_faces or [])
        if not face_list_tmp or not isinstance(face_list_tmp[0], _FaceRef):
            refuse("expected a realized solid or face selection")
        solid = face_list_tmp[0]._owner
    if not isinstance(solid, _Shape):
        refuse("only a realized solid shape")
    face_list = [raw_faces] if isinstance(raw_faces, _FaceRef) else list(raw_faces or [])
    if not face_list:
        refuse("empty face selection")
    face_ids = []
    for f in face_list:
        if not isinstance(f, _FaceRef) or f._owner is not solid or not isinstance(f.key, int):
            refuse("a target face without a realized FaceId on this solid")
        face_ids.append(int(f.key))
    return solid, face_ids


def move_faces(solid_or_faces, faces_or_delta=None, delta=None, carry_blends=False, **kwargs):
    """Direct B-rep ``move_faces(solid, faces, delta, carry_blends=False)``."""
    if kwargs:
        _refuse(
            "a move_faces option is not a kernel-engine row: " + sorted(kwargs)[0],
            code="E_UNSUPPORTED_ENVELOPE",
            verb="move_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    if isinstance(solid_or_faces, _Shape):
        solid, face_ids = _extract_direct_edit_faces(solid_or_faces, faces_or_delta, verb="move_faces")
        d_raw = delta
    else:
        solid, face_ids = _extract_direct_edit_faces(solid_or_faces, verb="move_faces")
        d_raw = delta if delta is not None else faces_or_delta
    if d_raw is None:
        _refuse(
            "move_faces requires a translation delta",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="move_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    d = _point3(d_raw)
    node = {
        "direct_edit": {
            "base": solid._node(),
            "op": "move_faces",
            "faces": face_ids,
            "delta": [float(d[0]), float(d[1]), float(d[2])],
            "carry_blends": bool(carry_blends),
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts") and not _dry_trace_active():
        _kernel_realize_facts(
            node,
            verb="move_faces",
            carrier="direct_edit",
            phase="admission",
            via="move_faces",
        )
    return _DirectEditResult(node)


def offset_faces(solid_or_faces, faces_or_offset=None, offset=None, **kwargs):
    """Direct B-rep ``offset_faces(solid, faces, offset)`` along outward face normals."""
    if kwargs:
        _refuse(
            "an offset_faces option is not a kernel-engine row: " + sorted(kwargs)[0],
            code="E_UNSUPPORTED_ENVELOPE",
            verb="offset_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    if isinstance(solid_or_faces, _Shape):
        solid, face_ids = _extract_direct_edit_faces(solid_or_faces, faces_or_offset, verb="offset_faces")
        off_raw = offset
    else:
        solid, face_ids = _extract_direct_edit_faces(solid_or_faces, verb="offset_faces")
        off_raw = offset if offset is not None else faces_or_offset
    if off_raw is None:
        _refuse(
            "offset_faces requires an offset distance",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="offset_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    off = float(_num(off_raw))
    node = {
        "direct_edit": {
            "base": solid._node(),
            "op": "offset_faces",
            "faces": face_ids,
            "offset": off,
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts") and not _dry_trace_active():
        _kernel_realize_facts(
            node,
            verb="offset_faces",
            carrier="direct_edit",
            phase="admission",
            via="offset_faces",
        )
    return _DirectEditResult(node)


def replace_faces(solid, faces, replacements=None, **kwargs):
    """Direct B-rep ``replace_faces(solid, faces, replacements)``."""
    if kwargs:
        _refuse(
            "a replace_faces option is not a kernel-engine row: " + sorted(kwargs)[0],
            code="E_UNSUPPORTED_ENVELOPE",
            verb="replace_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    if replacements is None:
        pairs = list(faces or [])
        face_items = [p[0] for p in pairs]
        spec_items = [dict(p[1]) for p in pairs]
    else:
        face_items = [faces] if isinstance(faces, _FaceRef) else list(faces or [])
        spec_items = [dict(replacements)] if isinstance(replacements, Mapping) else [dict(r) for r in list(replacements or [])]
    solid, face_ids = _extract_direct_edit_faces(solid, face_items, verb="replace_faces")
    if len(spec_items) != len(face_ids):
        _refuse(
            "replace_faces requires one replacement carrier per face",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="replace_faces",
            carrier="direct_edit",
            phase="authoring",
        )
    node = {
        "direct_edit": {
            "base": solid._node(),
            "op": "replace_faces",
            "faces": face_ids,
            "replacements": spec_items,
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts") and not _dry_trace_active():
        _kernel_realize_facts(
            node,
            verb="replace_faces",
            carrier="direct_edit",
            phase="admission",
            via="replace_faces",
        )
    return _DirectEditResult(node)


def _auto_realize_edge_refs(base, edge_list):
    """Maps any non-realized ``_EdgeRef`` entries on ``base`` to realized
    ``_RealizedEdgeRef`` handles via ``bd_realize_edges``."""
    if not isinstance(base, _Shape) or not edge_list:
        return edge_list
    if all(isinstance(e, _RealizedEdgeRef) for e in edge_list):
        return edge_list
    if not _REALIZE or _T123D is None or not hasattr(_T123D, "bd_realize_edges"):
        return edge_list
    realized = _realized_edges(base)
    if not realized:
        return edge_list
    used = set()
    out = []
    for e in edge_list:
        if isinstance(e, _RealizedEdgeRef):
            out.append(e)
            used.add(e._id)
            continue
        if not isinstance(e, _EdgeRef):
            return edge_list
        match = None
        if e._kind == "circle":
            ec = e.center().to_tuple()
            er = float(e.radius or 0.0)
            tol = 1.0e-6 * max(er, _vlen(ec), 1.0e-12)
            for re in realized:
                if re._id in used or re.geom_type != "CIRCLE":
                    continue
                rr = float(re.radius or 0.0)
                if abs(rr - er) <= tol and _vlen(_vsub(re.center().to_tuple(), ec)) <= tol:
                    match = re
                    break
        else:
            wa = e._world(e.a)
            wb = e._world(e.b)
            span = max(_vlen(_vsub(wb, wa)), _vlen(wa), _vlen(wb), 1.0e-12)
            tol = 1.0e-6 * span
            for re in realized:
                if re._id in used or re.geom_type != "LINE":
                    continue
                ra, rb = tuple(re.a), tuple(re.b)
                if (
                    (_vlen(_vsub(ra, wa)) <= tol and _vlen(_vsub(rb, wb)) <= tol)
                    or (_vlen(_vsub(ra, wb)) <= tol and _vlen(_vsub(rb, wa)) <= tol)
                ):
                    match = re
                    break
        if match is None:
            return edge_list
        used.add(match._id)
        out.append(match)
    return out


def _auto_realize_face_ref(base, face_ref):
    """Maps a non-realized ``_FaceRef`` on ``base`` to its realized integer ``FaceId``."""
    if not isinstance(face_ref, _FaceRef):
        return face_ref
    if face_ref._owner is base and isinstance(face_ref.key, int) and not isinstance(face_ref.key, bool):
        return face_ref
    if not isinstance(base, _Shape) or not _REALIZE or _T123D is None or not hasattr(_T123D, "bd_realize_faces"):
        return face_ref
    realized = _realized_faces(base)
    if not realized:
        return face_ref
    fc = tuple(float(c) for c in face_ref.center)
    fn = _vnormalize(tuple(face_ref.normal)) if face_ref.normal is not None else None
    tol = 1.0e-6 * max(_vlen(fc), 1.0e-12)
    best = None
    best_dist = float("inf")
    for rf in realized:
        if fn is not None and rf.normal is not None:
            rn = _vnormalize(tuple(rf.normal))
            if _vdot(fn, rn) < 1.0 - 1.0e-6:
                continue
        d = _vlen(_vsub(rf.center, fc))
        if d < best_dist:
            best_dist = d
            best = rf
    if best is not None and best_dist <= max(tol, 1.0e-4 * max(best.area ** 0.5, 1.0e-12)):
        return best
    return face_ref


def _submit_blend_rewrite(base, edge_list, kind, size):
    """Constructs and validates a Step 3 ``blend_rewrite`` node over realized
    ``_RealizedEdgeRef`` handles."""
    handles = [dict(e._handle) for e in edge_list]
    node = {
        "blend_rewrite": {
            "base": base._node(),
            "kind": str(kind),
            "size": float(size),
            "handles": handles,
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts"):
        verb = "chamfer" if str(kind).startswith("chamfer") else str(kind)
        _kernel_realize_facts(
            node,
            verb=verb,
            carrier="blend_rewrite",
            phase="admission",
            via="_submit_blend_rewrite",
        )
    return _BlendRewriteResult(node)


def fillet(edges, radius, radius2=None, end_radius=None, law="linear", elliptic=False, continuity=None, **kwargs):
    """build123d ``fillet(edges, radius)``: constant, variable-radius, elliptic, or G2 fillet."""
    _trace_op("fillet", (edges,))
    if _dry_trace_active():
        return _SkipMarker("fillet")
    g2_flag = bool(kwargs.pop("g2", False))
    section = kwargs.pop("section", None)
    if kwargs:
        _blend_refuse("fillet", sorted(kwargs)[0])
    if isinstance(edges, _VertexSelection) and edges._face is not None:
        return _fillet_face_vertices(edges._face, list(edges), radius)
    if isinstance(edges, (_EdgeRef, _RealizedEdgeRef)):
        edges = [edges]
    edge_list = list(edges)
    if edge_list and hasattr(edge_list[0], "_base"):
        base = edge_list[0]._base
    else:
        base = getattr(edges, "_owner", None)
    if not isinstance(base, _Shape):
        _refuse("a fillet edge selection outside the recorded base carrier is not a kernel-engine row")
    is_g2 = g2_flag or (continuity is not None and str(continuity).upper() == "G2")
    is_elliptic = bool(elliptic) or (section is not None and str(section).lower() == "elliptic")
    r_pair = None
    if isinstance(radius, (list, tuple)) and len(radius) == 2:
        r_pair = (_num(radius[0]), _num(radius[1]))
    elif radius2 is not None or end_radius is not None:
        r_pair = (_num(radius), _num(radius2 if radius2 is not None else end_radius))
    if is_g2 or is_elliptic or r_pair is not None:
        edge_list = _auto_realize_edge_refs(base, edge_list)
        if not edge_list or not all(isinstance(e, _RealizedEdgeRef) for e in edge_list):
            _blend_refuse("fillet", "variable/elliptic/G2 fillet requires realized edges")
        if is_g2:
            return _submit_blend_rewrite(base, edge_list, "g2_fillet", _num(radius))
        if is_elliptic:
            if r_pair is None:
                _blend_refuse("fillet", "elliptic fillet requires two semi-axes (r_a, r_b)")
            return _submit_blend_rewrite(
                base, edge_list, "elliptic_fillet:" + repr(float(r_pair[1])), r_pair[0]
            )
        law_name = str(law or "linear").lower()
        if law_name not in ("linear", "symmetric_ease"):
            _blend_refuse("fillet", "unsupported variable fillet radius law: " + law_name)
        return _submit_blend_rewrite(
            base,
            edge_list,
            "variable_fillet:" + repr(float(r_pair[1])) + ";law=" + law_name,
            r_pair[0],
        )
    if edge_list and all(isinstance(e, _RealizedEdgeRef) for e in edge_list):
        return _submit_blend_rewrite(base, edge_list, "fillet", _num(radius))
    lowered = _blend_by_cutters(base, edge_list, "fillet", _num(radius))
    if lowered is not None:
        return lowered
    edge_list = _auto_realize_edge_refs(base, edge_list)
    if edge_list and all(isinstance(e, _RealizedEdgeRef) for e in edge_list):
        return _submit_blend_rewrite(base, edge_list, "fillet", _num(radius))
    recorded = [edge._selector() for edge in edge_list]
    node = {
        "fillet": {
            "base": base._node(),
            "radius": _num(radius),
            "edges": recorded,
        }
    }
    if _T123D is not None:
        _kernel_facts(
            node,
            verb="fillet",
            carrier="fillet_blend",
            phase="admission",
            via="fillet",
        )
    return _FilletResult(node, base=base, edges=edge_list)


def _resolve_chamfer_reference_faces(base, edge_list, reference):
    """Resolves ``reference`` (Face, FaceSelection/iterable of Faces, or Edge)
    to sorted logical FaceIds for ``BlendRewriteNode``."""
    def _face_id(face):
        face = _auto_realize_face_ref(base, face)
        if not isinstance(face, _FaceRef):
            _blend_refuse("chamfer", "unsupported chamfer reference element")
        if face._owner is not base or not isinstance(face.key, int) or isinstance(face.key, bool):
            _blend_refuse("chamfer", "chamfer reference face is not a realized face of base")
        return int(face.key)

    if reference is None:
        return []
    if isinstance(reference, _FaceRef):
        return [_face_id(reference)]
    if isinstance(reference, _EdgeRef):
        realized_refs = _auto_realize_edge_refs(base, [reference])
        if realized_refs and isinstance(realized_refs[0], _RealizedEdgeRef):
            reference = realized_refs[0]
        else:
            _blend_refuse("chamfer", "reference edge on non-realized base")
    if isinstance(reference, _RealizedEdgeRef):
        selected_ids = {int(e._id) for e in edge_list if isinstance(e, _RealizedEdgeRef)}
        matched = []
        for f in base.faces():
            f_edges = set(f._edge_ids or ())
            if int(reference._id) in f_edges and (f_edges & selected_ids):
                matched.append(_face_id(f))
        if len(matched) != 1:
            _blend_refuse("chamfer", "reference edge does not uniquely identify a support face")
        return matched
    try:
        items = list(reference)
    except TypeError:
        _blend_refuse("chamfer", "unsupported chamfer reference")
    ids = [_face_id(item) for item in items]
    if not ids:
        _blend_refuse("chamfer", "empty chamfer reference selection")
    return sorted(set(ids))


def chamfer(
    edges,
    length,
    length2=None,
    angle=None,
    reference=None,
    end_length=None,
    variable=False,
    **kwargs,
):
    """build123d ``chamfer(edges, length, length2=None, angle=None, reference=None)``:
    equal-distance, asymmetric two-distance, distance-angle, or variable-distance chamfer."""
    _trace_op("chamfer", (edges,))
    if _dry_trace_active():
        return _SkipMarker("chamfer")
    if kwargs:
        _blend_refuse("chamfer", sorted(kwargs)[0])
    if length2 is not None and angle is not None:
        _blend_refuse("chamfer", "both length2 and angle")
    if isinstance(edges, (_EdgeRef, _RealizedEdgeRef)):
        edges = [edges]
    edge_list = list(edges)
    if edge_list and hasattr(edge_list[0], "_base"):
        base = edge_list[0]._base
    else:
        base = getattr(edges, "_owner", None)
    has_asym_var = (
        (isinstance(length, (list, tuple)) and len(length) == 2 and length2 is not None)
        or (end_length is not None and length2 is not None)
        or (isinstance(length2, (list, tuple)) and len(length2) == 2)
    )
    if has_asym_var:
        if angle is not None:
            _blend_refuse("chamfer", "variable chamfer does not accept angle")
        d1_pair = (
            (_num(length[0]), _num(length[1]))
            if isinstance(length, (list, tuple)) and len(length) == 2
            else (
                (_num(length), _num(end_length))
                if end_length is not None
                else (_num(length), _num(length))
            )
        )
        d2_pair = (
            (_num(length2[0]), _num(length2[1]))
            if isinstance(length2, (list, tuple)) and len(length2) == 2
            else (_num(length2), _num(length2))
        )
        edge_list = _auto_realize_edge_refs(base, edge_list)
        if not isinstance(base, _Shape) or not edge_list or not all(
            isinstance(e, _RealizedEdgeRef) for e in edge_list
        ):
            _blend_refuse("chamfer", "variable chamfer requires realized edges")
        ref_faces = _resolve_chamfer_reference_faces(base, edge_list, reference)
        ref_suffix = (";ref=" + ",".join(str(x) for x in ref_faces)) if ref_faces else ""
        kind = (
            "variable_chamfer_asymmetric:"
            + repr(float(d1_pair[1]))
            + ","
            + repr(float(d2_pair[0]))
            + ","
            + repr(float(d2_pair[1]))
            + ref_suffix
        )
        return _submit_blend_rewrite(base, edge_list, kind, d1_pair[0])
    var_pair = None
    if isinstance(length, (list, tuple)) and len(length) == 2:
        var_pair = (_num(length[0]), _num(length[1]))
    elif end_length is not None:
        var_pair = (_num(length), _num(end_length))
    elif variable and length2 is not None:
        var_pair = (_num(length), _num(length2))
    if var_pair is not None:
        if angle is not None or reference is not None:
            _blend_refuse("chamfer", "variable chamfer does not accept angle or reference")
        edge_list = _auto_realize_edge_refs(base, edge_list)
        if not isinstance(base, _Shape) or not edge_list or not all(
            isinstance(e, _RealizedEdgeRef) for e in edge_list
        ):
            _blend_refuse("chamfer", "variable chamfer requires realized edges")
        return _submit_blend_rewrite(
            base, edge_list, "variable_chamfer:" + repr(float(var_pair[1])), var_pair[0]
        )
    d1 = _num(length)
    if isinstance(base, _Shape) and edge_list:
        edge_list = _auto_realize_edge_refs(base, edge_list)
    if isinstance(base, _Shape) and edge_list and all(isinstance(e, _RealizedEdgeRef) for e in edge_list):
        ref_faces = _resolve_chamfer_reference_faces(base, edge_list, reference)
        ref_suffix = (";ref=" + ",".join(str(x) for x in ref_faces)) if ref_faces else ""
        if length2 is not None:
            d2 = _num(length2)
            if d2 == d1 and not ref_faces:
                kind = "chamfer"
            else:
                kind = "chamfer_two_distance:" + repr(float(d2)) + ref_suffix
        elif angle is not None:
            ang = _num(angle)
            kind = "chamfer_distance_angle:" + repr(float(ang)) + ref_suffix
        else:
            kind = "chamfer"
        return _submit_blend_rewrite(base, edge_list, kind, d1)
    if reference is not None:
        _blend_refuse("chamfer", "a reference chamfer on non-realized edges")
    d2 = _num(length2) if length2 is not None else (d1 * math.tan(math.radians(_num(angle))) if angle is not None else d1)
    if angle is not None and not (0.0 < _num(angle) < 90.0):
        _blend_refuse("chamfer", "chamfer angle outside (0, 90) degrees")
    out = _blend_by_cutters(base, edge_list, "chamfer", d1, size2=d2, force=True) if isinstance(base, _Shape) else None
    if out is None:
        _refuse("chamfer is not a kernel-engine row")
    return out


def _reflect_point(axis, point):
    """The exact coordinate-plane reflection of one recorded control point.

    ``axis`` is the normal coordinate of the mirror plane: ``"x"`` for
    ``Plane.YZ`` (x -> -x), ``"y"`` for ``Plane.XZ`` (y -> -y) and ``"z"``
    for ``Plane.XY`` (z -> -z). The reflection is exact arithmetic on the
    recorded numbers -- no re-interpolation, no resampling.
    """
    x, y, z = _point3(point)
    if axis == "x":
        return (-x, y, z)
    if axis == "y":
        return (x, -y, z)
    return (x, y, -z)


def _mirror_edge(edge, axis):
    """The exact reflection of one recorded edge carrier.

    The recorded edge vocabulary maps to itself under a coordinate-plane
    reflection: a line reflects its endpoints, a spline its defining control
    samples and a circle its centre and normal (the radius is invariant). The
    reflected carrier is recorded as data -- never re-interpolated, never
    resampled. An edge outside the recorded vocabulary refuses typed naming
    the open carrier.
    """
    if edge.kind == "circle":
        return Edge.make_circle(
            _reflect_point(axis, edge.center.to_tuple()),
            edge.radius,
            _reflect_point(axis, edge.normal.to_tuple()),
        )
    if edge.kind == "ellipse":
        return Edge.make_ellipse(
            _reflect_point(axis, edge.center.to_tuple()),
            edge.x_radius,
            edge.y_radius,
            _reflect_point(axis, edge.normal.to_tuple()),
            _reflect_point(axis, edge.x_dir.to_tuple()),
        )
    if edge.kind == "arc":
        # A reflection reverses the arc's traversal, so the reflected carrier
        # is the same circle swept from `-end` to `-start`.
        return Edge.make_arc(
            _reflect_point(axis, edge.center.to_tuple()),
            edge.radius,
            _reflect_point(axis, edge.normal.to_tuple()),
            _reflect_point(axis, edge.x_dir.to_tuple()),
            -edge.end_angle,
            -edge.start_angle,
        )
    if edge.kind in ("line", "spline"):
        points = [_reflect_point(axis, p.to_tuple()) for p in edge.points]
        options = edge.options
        if options and options.get("tangents") is not None:
            # Tangents are directions: they reflect with the points (they were
            # copied unreflected, so a mirrored half kept the original half's
            # end slopes: hypercar aero/chassis sections once tangents shaped
            # the recorded nets).
            options = dict(options)
            options["tangents"] = tuple(
                _reflect_point(axis, _point3(t)) for t in options["tangents"]
            )
        return Edge(edge.kind, points, options=options)
    _refuse(f"a mirror of a {edge.kind} edge carrier is not a kernel-engine row")
    return None


def _mirror_wire(wire, axis):
    """The exact reflection of one recorded wire as reflected control data.

    Every edge's recorded vocabulary is reflected in place (the edge order is
    preserved), so the mirrored wire feeds the existing ``loft``/``make_face``
    section paths unchanged.
    """
    return Wire([_mirror_edge(edge, axis) for edge in wire.edges])


def _mirror_row(part, axis):
    """The placed-carrier mirror of one part row.

    ``mirror(shape, about)`` reflects the shape about the coordinate plane
    through the world origin. The row keeps the same solid and records a
    mirror reflection of the local geometry, a reflected frame translation and
    a conjugated orientation so the world reflection composes exactly with the
    recorded frame (`world = translate(o) ∘ R ∘ M`).
    """
    scale = getattr(part, "_scale", None)
    if scale is not None and not (scale[0] == scale[1] == scale[2]):
        _refuse("a mirror of a non-uniformly scaled part is not a kernel-engine row")
    out = _Part(part._solid)
    out._x, out._y, out._z = part._x, part._y, part._z
    out._rz = part._rz
    out._rot = part._rot
    out._scale = scale
    if axis == "x":
        out._x = -out._x
    elif axis == "z":
        out._z = -out._z
    else:
        out._y = -out._y
    out._mirror = None if part._mirror == axis else axis
    if part._mirror is not None and part._mirror != axis:
        # A reflection followed by a second, different reflection is not a
        # single coordinate-plane mirror; refuse typed rather than record a
        # transform the placed-carrier model does not carry.
        _refuse("a double mirror over two planes is not a kernel-engine row")
    out.label = part.label
    out.color = part.color
    return out


def _mirror_boolean_row(result, axis):
    """The reflection of one recorded boolean result (BO-063).

    ``_BooleanResult`` is not a Part, so the mirror cannot ride a placed frame.
    Post-BO-060 the boolean node has a realizable result (the emit leg meshes
    it), so the mirror records the reflection-row vocabulary ON the boolean node
    (``{"boolean": {...}, "placement": {...}}``); the kernel reflects the
    REALIZED result's triangles and transforms the measured facts with it.
    A second mirror over the same plane cancels (the row returns to its unplaced
    form); a second mirror over a different plane is not a single
    coordinate-plane reflection and refuses typed (the Part precedent).
    """
    out = _BooleanResult(result._node_data)
    out._chain_steps = list(getattr(result, "_chain_steps", []) or [])
    out.tool_count = getattr(result, "tool_count", 1)
    out.label = result.label
    out.color = result.color
    prior = getattr(result, "_placement", None)
    out._placement = _mirror_placement_dict(prior, axis)
    return out


@_authoring_build("mirror")
def mirror(shape, about=None, mode=None, **kwargs):
    """build123d ``mirror(shape, about)``: the recording arm.

    A mirror about a coordinate plane records a placed-carrier transform over
    the mirrored census row (the landed placed/processor rule): the solid
    carrier is untouched and the facts transform with the placement -- no
    geometry is recomputed. A wire/edge carrier records the exact reflection of
    its control data (line endpoints, spline samples, circle centre/normal);
    the mirrored wire feeds the existing loft/make_face section paths
    unchanged. A mirror about any non-coordinate carrier refuses typed.
    """
    axis = None
    if isinstance(shape, _SkipMarker):
        # BC-SHIM-2A: a mirrored skip marker stays a marker; the composition is
        # an authoring-layer fact and no kernel row is touched.
        return _SkipMarker("mirror")
    if isinstance(about, Plane):
        axis = {"xz": "y", "yz": "x", "xy": "z"}.get(getattr(about, "name", None))
    if axis is None:
        _refuse("mirror is not a kernel-engine row")
    # A coordinate plane moved along its normal (``Plane.YZ.offset(d)``):
    # the reflection about it is the reflection about the coordinate plane
    # through the origin followed by a shift of twice the offset.
    k = "xyz".index(axis)
    shift = 2.0 * float(about.o[k]) if getattr(about, "o", None) is not None else 0.0
    if shift != 0.0:
        if isinstance(shape, (Wire, Edge)):
            _refuse("a mirror of a wire or edge about an offset plane is not a kernel-engine row")
        if isinstance(shape, (list, tuple)):
            return [mirror(child, about=about) for child in shape]
        reflected = mirror(shape, about=Plane(marker=getattr(about, "name", None)))
        move = [0.0, 0.0, 0.0]
        move[k] = shift
        return reflected.moved(Location(tuple(move)))
    if isinstance(shape, _Part):
        return _mirror_row(shape, axis)
    if isinstance(shape, _BooleanResult):
        return _mirror_boolean_row(shape, axis)
    if isinstance(
        shape, (_BlendRewriteResult, _ShellRewriteResult, _DirectEditResult, _FilletResult)
    ):
        return shape._mirrored(axis)
    if isinstance(shape, Compound):
        return Compound(children=[mirror(child, about=about) for child in shape._children])
    if isinstance(shape, Wire):
        return _mirror_wire(shape, axis)
    if isinstance(shape, Edge):
        return _mirror_edge(shape, axis)
    if isinstance(shape, (list, tuple)):
        return [mirror(child, about=about) for child in shape]
    _refuse(
        f"a mirror of a {type(shape).__name__} carrier is not a kernel-engine row"
    )
    return None


def _close(direction, target):
    return (
        abs(_num(direction.x) - target[0]) < 1e-12
        and abs(_num(direction.y) - target[1]) < 1e-12
        and abs(_num(direction.z) - target[2]) < 1e-12
    )


def export_stl(part, path, tolerance=None, angular_tolerance=None, **kwargs):
    """build123d ``export_stl(shape, path)``: the kernel executor writes the
    deterministic triangle soup of the submitted construction tree."""
    if _REALIZE:
        _kernel_realize(part._node())
    result = json.loads(_T123D.bd_stl(json.dumps(_kernel_node(part._node())), str(path)))
    return result["triangles"]


# The census vocabulary this drop-in answers name-for-name (spec 8). Every
# name is answered (signatures never improved); names whose carrier form the
# landed executor cannot answer refuse with the mapped typed exception.
_TRUCK_NAMES = [
    "Vertex",
    "Vector",
    "Color",
    "Location",
    "Axis",
    "Edge",
    "Wire",
    "Face",
    "Compound",
    "Shape",
    "Part",
    "Solid",
    "Box",
    "Cylinder",
    "Sphere",
    "Torus",
    "revolve",
    "extrude",
    "sweep",
    "sweep_solid",
    "cnc_sweep",
    "cnc_5axis",
    "loft",
    "fillet",
    "chamfer",
    "mirror",
    "Polygon",
    "Polyline",
    "Spline",
    "Circle",
    "Ellipse",
    "Line",
    "Rot",
    "make_face",
    "export_stl",
    "Plane",
    "Pos",
    "Rotation",
    "Align",
    "Cone",
    "RegularPolygon",
    "RectangleRounded",
    "Rectangle",
    "Helix",
    "FilletPolyline",
    "ThreePointArc",
    "offset",
    "morph_open",
    "morph_close",
    "draft",
    "delete_faces",
    "Kind",
    "Transition",
    "thicken",
    "scale",
    "CenterArc",
    "make_hull",
]


class Shape:
    """build123d ``Shape``: the base anchor of the drop-in's construction rows.

    A kernel-engine row carries no OCC geometry, so ``Shape.cast`` of an OCC
    shape refuses TYPED naming the probe carrier; a recorded row is its own
    anchor and casts to itself."""

    @staticmethod
    def cast(obj):
        if isinstance(obj, _Shape):
            return obj
        _refuse(
            "Shape.cast is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="cast",
            carrier="occ_probe",
            phase="authoring",
        )
        return None


class Part:
    """build123d ``Part``: the placed-solid constructor/anchor row.

    ``Part(obj)`` anchors a recorded kernel-engine row (returns it unchanged);
    an OCC shape is not a kernel-engine row and refuses TYPED."""

    def __new__(cls, obj=None, *args, **kwargs):
        if isinstance(obj, _Shape):
            return obj
        _refuse(
            "a Part over an OCC shape is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="Part",
            carrier="occ_probe",
            phase="authoring",
        )
        return None


class Shell:
    """build123d ``Shell(faces)``: a closed boundary shell of planar or Coons
    patch ``Face``s."""

    def __init__(self, faces):
        self.faces = list(faces)

    def solids(self):
        return [Solid(self)]


def fill(obj, tol=1.0e-6):
    """Coons surface fill / closed Coons shell constructor:
    - 4 boundary edges or a 4-edge ``Wire`` -> Coons ``Face``
    - a ``Shell`` or list of ``Face``s -> closed ``CoonsShell`` solid."""
    if isinstance(obj, Shell):
        return Solid(obj)
    if isinstance(obj, Wire):
        return Face.make_surface_patch(obj, tol=tol)
    items = list(obj)
    if items and all(isinstance(x, Edge) for x in items):
        return Face.make_surface_patch(items, tol=tol)
    if items and all(isinstance(x, Face) for x in items):
        return Solid(Shell(items))
    _refuse("fill requires 4 boundary edges or a closed shell of faces")


class Solid:
    """build123d ``Solid``: the solid constructor/anchor namespace.

    ``Solid.make_loft`` / ``make_cylinder`` / ``make_sphere`` / ``make_solid``
    are the landed constructor arms; ``Solid(Shell)`` builds a closed
    ``CoonsShell`` when all faces are 4-sided Coons/planar quads."""

    def __new__(cls, obj=None, *args, **kwargs):
        if isinstance(obj, _Shape):
            return obj
        if isinstance(obj, Shell):
            return cls.make_solid(obj)
        _refuse(
            "a Solid over an OCC shape is not a kernel-engine row",
            code="E_NOT_A_KERNEL_ROW",
            verb="Solid",
            carrier="occ_probe",
            phase="authoring",
        )
        return None

    @classmethod
    def make_solid(cls, shell):
        """Construct a closed ``SolidSpec::GuidedLoft::CoonsShell`` from a
        ``Shell`` or sequence of 4-sided ``Face``s."""
        faces = shell.faces if isinstance(shell, Shell) else list(shell)
        if len(faces) < 4:
            _refuse("CoonsShell requires at least 4 faces")
        coons_faces = []
        for f in faces:
            if not isinstance(f, Face):
                _refuse("Solid.make_solid expects Face elements")
            coons = getattr(f, "_coons_curves", None)
            if coons is not None:
                c0, c1, d0, d1, tol = coons
            else:
                if len(f.edges) != 4:
                    _refuse("CoonsShell faces must have 4 boundary edges")
                c0, c1, d0, d1 = _orient_coons_four_edges(f.edges)
                tol = 1.0e-6
            coons_faces.append({"c0": c0, "c1": c1, "d0": d0, "d1": d1, "tol": tol})
        return _Part({"kind": "guided_loft", "guided": {"mode": "coons_shell", "faces": coons_faces}})

    @classmethod
    def make_loft(cls, sections, ruled=False, **kwargs):
        """build123d ``Solid.make_loft(wires, ruled=...)`` -- the landed
        N-station loft (MONO-2-NSTATION-LOFT).

        The corpus's structural members (`_strut`, `_hull_plate`,
        `_upright_shell`) build a loft from placed section Wires. Each
        recorded Wire is wrapped as its planar Face and routed to the same
        ``loft`` arm the ``bd.loft`` name answers: a line section stack
        certifies through the exact ruled carrier, a periodic spline
        section stack through the certified canonical N-station arm. A
        section outside the recorded wire/face carrier refuses typed naming
        the open carrier.
        """
        if kwargs:
            option = sorted(kwargs)[0]
            _refuse(
                "a make_loft option is not a kernel-engine row: " + option
            )
        faces = []
        for section in sections:
            if isinstance(section, Face):
                faces.append(section)
            elif isinstance(section, Wire):
                faces.append(make_face(section))
            else:
                _refuse(
                    "a make_loft section outside the recorded wire/face "
                    "carrier is not a kernel-engine row",
                    code="E_UNSUPPORTED_ENVELOPE",
                    verb="make_loft",
                    carrier="loft_section",
                    phase="authoring",
                )
        return loft(*faces, ruled=ruled)

    @classmethod
    def make_cylinder(cls, radius, height, plane=None, **kwargs):
        if plane is not None and isinstance(plane, Plane):
            return plane * Cylinder(radius, height)
        return Cylinder(radius, height)

    @classmethod
    def make_sphere(cls, radius, plane=None, **kwargs):
        if plane is not None and isinstance(plane, Plane):
            return plane * Sphere(radius)
        return Sphere(radius)


# ---------------------------------------------------------------------------
# Long-tail authoring: edge vocabulary on prisms and cylinders, fillet and
# chamfer by exact cutters, planar split, slots, Bezier edges, and sweeps
# built from exact pieces (lines, arcs, and biarc chains for splines).
# ---------------------------------------------------------------------------


class GeomType:
    """build123d ``GeomType``: the curve and surface kinds a selector names."""

    LINE = "LINE"
    CIRCLE = "CIRCLE"
    ELLIPSE = "ELLIPSE"
    BSPLINE = "BSPLINE"
    BEZIER = "BEZIER"
    PLANE = "PLANE"
    CYLINDER = "CYLINDER"
    CONE = "CONE"
    SPHERE = "SPHERE"
    TORUS = "TORUS"


class SortBy:
    """build123d ``SortBy``: geometric measurement sort keys."""

    LENGTH = "LENGTH"
    RADIUS = "RADIUS"
    AREA = "AREA"
    VOLUME = "VOLUME"
    DISTANCE = "DISTANCE"


class Keep:
    """build123d ``Keep``: which side of a split survives."""

    TOP = "TOP"
    BOTTOM = "BOTTOM"
    BOTH = "BOTH"
    INSIDE = "INSIDE"
    OUTSIDE = "OUTSIDE"
    ALL = "ALL"


def _placed_frame(part):
    """The placement of a part as ``(origin, x, y, z)`` tuples, or ``None``
    for a mirrored or scaled row (whose edges this vocabulary does not
    place)."""
    if not isinstance(part, _Part) or part._mirror is not None or part._scale is not None:
        return None
    origin = (float(part._x), float(part._y), float(part._z))
    if part._rot is None:
        x, y, z = _rotz_columns(math.radians(part._rz))
    else:
        x, y, z = (tuple(_point3(column)) for column in part._rot)
    return (origin, tuple(x), tuple(y), tuple(z))


def _fw(frame, p):
    """A local point mapped through a placement frame."""
    o, x, y, z = frame
    return tuple(o[i] + p[0] * x[i] + p[1] * y[i] + p[2] * z[i] for i in range(3))


def _fwd(frame, d):
    """A local direction mapped through a placement frame."""
    _o, x, y, z = frame
    return tuple(d[0] * x[i] + d[1] * y[i] + d[2] * z[i] for i in range(3))


def _cyl_axis_local(axis, v):
    """A cylinder's canonical z-axis coordinates turned onto its recorded axis
    (the same turn ``Cylinder(rotation=...)`` records)."""
    x, y, z = v
    if axis == "y":
        return (x, -z, y)
    if axis == "x":
        return (z, y, -x)
    return (x, y, z)


def _newell(points):
    n = [0.0, 0.0, 0.0]
    m = len(points)
    for i in range(m):
        a = points[i]
        b = points[(i + 1) % m]
        n[0] += (a[1] - b[1]) * (a[2] + b[2])
        n[1] += (a[2] - b[2]) * (a[0] + b[0])
        n[2] += (a[0] - b[0]) * (a[1] + b[1])
    return tuple(n)


def _prism_geometry(solid):
    """The ring, unit extrusion normal and slab offsets of a line-loop prism
    row, or ``None`` for any other prism (arcs, splines, holes)."""
    profile = solid.get("profile")
    if not isinstance(profile, list) or len(profile) < 3:
        return None
    if any(not isinstance(row, dict) or row.get("kind") != "line" for row in profile):
        return None
    ring = [tuple(float(c) for c in row["a"]) for row in profile]
    for i, row in enumerate(profile):
        if tuple(float(c) for c in row["b"]) != ring[(i + 1) % len(ring)]:
            return None
    n = _vnormalize(_newell(ring))
    if _vlen(n) == 0.0:
        return None
    amount = float(solid.get("amount", 0.0))
    if solid.get("both"):
        off0, off1 = -abs(amount), abs(amount)
    elif amount > 0.0:
        off0, off1 = 0.0, amount
    else:
        off0, off1 = amount, 0.0
    return ring, n, off0, off1


def _prism_edge_refs(shape, solid):
    geometry = _prism_geometry(solid)
    if geometry is None:
        return []
    ring, n, off0, off1 = geometry
    m = len(ring)
    bottom = [_vadd(p, _vscaled(n, off0)) for p in ring]
    top = [_vadd(p, _vscaled(n, off1)) for p in ring]
    edges = []
    for i in range(m):
        j = (i + 1) % m
        edges.append(_EdgeRef(shape, bottom[i], bottom[j], data={"role": "bottom", "i": i}))
    for i in range(m):
        j = (i + 1) % m
        edges.append(_EdgeRef(shape, top[i], top[j], data={"role": "top", "i": i}))
    for i in range(m):
        edges.append(_EdgeRef(shape, bottom[i], top[i], data={"role": "vertical", "i": i}))
    return edges


def _cylinder_edge_refs(shape, solid):
    radius = float(solid.get("radius", 0.0))
    height = float(solid.get("height", 0.0))
    axis = solid.get("axis", "z")
    edges = []
    for sign in (-1.0, 1.0):
        z = 0.5 * height * sign
        center = _cyl_axis_local(axis, (0.0, 0.0, z))
        point = _cyl_axis_local(axis, (radius, 0.0, z))
        edges.append(
            _EdgeRef(
                shape,
                point,
                point,
                kind="circle",
                data={"center": center, "radius": radius, "sign": sign},
            )
        )
    return edges


def _shape_fillet(self, radius, edge_list):
    """build123d ``Shape.fillet(radius, edge_list)``."""
    return fillet(edge_list, radius)


def _shape_chamfer(self, length, length2, edge_list, angle=None, reference=None):
    """build123d ``Shape.chamfer(length, length2, edge_list)``."""
    return chamfer(edge_list, length, length2, angle=angle, reference=reference)


def _shape_split(self, tool, keep=Keep.TOP):
    """build123d ``Shape.split(plane, keep)``."""
    return split(self, bisect_by=tool, keep=keep)


def _shape_center(self, *args, **kwargs):
    """build123d ``Shape.center()`` for a placed primitive whose centre of
    mass is its local origin by symmetry (sphere, box, cylinder, torus, an
    unrotated or scaled one included). Any other row refuses typed rather
    than answer a bounding-box centre for a centre of mass."""
    solid = getattr(self, "_solid", None)
    if (
        isinstance(self, _Part)
        and self._mirror is None
        and isinstance(solid, dict)
        and solid.get("kind") in ("sphere", "box", "cylinder", "torus")
    ):
        return Vector(self._x, self._y, self._z)
    _refuse(
        "the centre of a row without a symmetric primitive carrier is not a kernel-engine row",
        code="E_UNSUPPORTED_ENVELOPE",
        verb="center",
        carrier="center",
        phase="authoring",
    )
    return None


_Shape.center = _shape_center
_Shape.fillet = _shape_fillet
_Shape.chamfer = _shape_chamfer
_Shape.split = _shape_split


def _blend_refuse(verb, reason):
    _refuse(
        "a " + verb + " that is not a kernel-engine row: " + reason,
        code="E_UNSUPPORTED_ENVELOPE",
        verb=verb,
        carrier="edge_blend",
        phase="authoring",
    )


def _interior_angle(prev, cur, nxt, n):
    """The interior angle of a ring vertex (counter-clockwise about ``n``)
    and whether it is convex."""
    a = _vnormalize(_vsub(prev, cur))
    b = _vnormalize(_vsub(nxt, cur))
    cosang = max(-1.0, min(1.0, _vdot(a, b)))
    angle = math.acos(cosang)
    turn = _vdot(_vcross(_vsub(cur, prev), _vsub(nxt, cur)), n)
    return angle, turn > 0.0


def _end_extension(width, theta):
    """How far the blend zone of an edge reaches past a convex end vertex
    whose interior angle in the adjacent cap is ``theta``: a zone of width
    ``width`` against the edge meets the next side only past the vertex when
    the angle is obtuse."""
    if theta <= 0.5 * math.pi + 1.0e-12:
        return 0.0
    return width / math.tan(math.pi - theta)


def _planar_edge_specs(base, solid, edge_list, verb, size):
    """Per selected edge of a box or line-loop prism: the local start point,
    unit direction, length, the two unit inward face directions and the end
    extensions; plus the sizes each face allows."""
    kind = solid.get("kind")
    specs = []
    if kind == "box":
        half = (
            0.5 * float(solid["length"]),
            0.5 * float(solid["width"]),
            0.5 * float(solid["height"]),
        )
        for edge in edge_list:
            a, b = edge.a, edge.b
            differs = [k for k in range(3) if a[k] != b[k]]
            if len(differs) != 1:
                _blend_refuse(verb, "an edge that is not a box edge")
            k = differs[0]
            i, j = (k + 1) % 3, (k + 2) % 3
            s1 = [0.0, 0.0, 0.0]
            s2 = [0.0, 0.0, 0.0]
            s1[i] = -math.copysign(1.0, a[i])
            s2[j] = -math.copysign(1.0, a[j])
            start = a if a[k] < b[k] else b
            end = b if a[k] < b[k] else a
            # Authored ids: a box corner is its sign triple, a face its
            # (axis, sign); s1 lies in the face normal to axis j, s2 in the
            # face normal to axis i.
            specs.append({
                "start": tuple(start),
                "dir": _vnormalize(_vsub(end, start)),
                "length": abs(b[k] - a[k]),
                "s1": tuple(s1),
                "s2": tuple(s2),
                "limit1": half[i],
                "limit2": half[j],
                "ext0": 0.0,
                "ext1": 0.0,
                "v0": ("box",) + tuple(1 if c > 0 else -1 for c in start),
                "v1": ("box",) + tuple(1 if c > 0 else -1 for c in end),
                "f1": ("box", j, 1 if a[j] > 0 else -1),
                "f2": ("box", i, 1 if a[i] > 0 else -1),
            })
        return specs
    geometry = _prism_geometry(solid)
    if geometry is None:
        _blend_refuse(verb, "a prism whose profile is not one line loop")
    ring, n, off0, off1 = geometry
    m = len(ring)
    height = off1 - off0
    sides = [_vlen(_vsub(ring[(i + 1) % m], ring[i])) for i in range(m)]
    angles = [
        _interior_angle(ring[i - 1], ring[i], ring[(i + 1) % m], n) for i in range(m)
    ]
    for edge in edge_list:
        data = edge._data or {}
        role = data.get("role")
        i = data.get("i")
        if role is None or i is None:
            _blend_refuse(verb, "an edge outside the prism's recorded edges")
        if role in ("bottom", "top"):
            j = (i + 1) % m
            for v in (i, j):
                if not angles[v][1]:
                    _blend_refuse(verb, "an edge ending at a concave corner")
            along = _vnormalize(_vsub(ring[j], ring[i]))
            inward = _vnormalize(_vcross(n, along))
            up = n if role == "bottom" else _vscaled(n, -1.0)
            # Authored ids: a ring vertex (level, index), the cap face, and
            # side face i (s1 lies in the cap, s2 in side i).
            specs.append({
                "start": tuple(edge.a),
                "dir": along,
                "length": sides[i],
                "s1": inward,
                "s2": tuple(up),
                "limit1": 0.5 * min(sides),
                "limit2": 0.5 * height,
                "theta0": angles[i][0],
                "theta1": angles[j][0],
                "v0": ("prism", role, i),
                "v1": ("prism", role, j),
                "f1": ("prism", role),
                "f2": ("prism", "side", i),
            })
        else:
            if not angles[i][1]:
                _blend_refuse(verb, "a concave vertical edge (that blend adds material)")
            prev = ring[i - 1]
            nxt = ring[(i + 1) % m]
            # Authored ids: bottom and top ring vertex i; s1 lies in side
            # i - 1, s2 in side i.
            specs.append({
                "start": tuple(edge.a),
                "dir": tuple(n),
                "length": height,
                "s1": _vnormalize(_vsub(prev, ring[i])),
                "s2": _vnormalize(_vsub(nxt, ring[i])),
                "limit1": 0.5 * sides[i - 1],
                "limit2": 0.5 * sides[i],
                "ext0": 0.0,
                "ext1": 0.0,
                "v0": ("prism", "bottom", i),
                "v1": ("prism", "top", i),
                "f1": ("prism", "side", (i - 1) % m),
                "f2": ("prism", "side", i),
            })
    return specs


def _cutter_profile(spec, verb, size, size2=None):
    """The local cross-section of the material a blend removes along one edge,
    as an ordered ring of line/arc pieces in the plane through the cutter's
    start point, plus the cutter's start point and length."""
    s1, s2 = spec["s1"], spec["s2"]
    cosphi = max(-1.0, min(1.0, _vdot(s1, s2)))
    phi = math.acos(cosphi)
    if not (1.0e-6 < phi < math.pi - 1.0e-6):
        _blend_refuse(verb, "a flat or degenerate edge")
    if verb == "fillet":
        w1 = size / math.tan(0.5 * phi)
        w2 = w1
    else:
        w1 = size
        w2 = size if size2 is None else size2
    if w1 > spec["limit1"] + 1.0e-12 or w2 > spec["limit2"] + 1.0e-12:
        raise ValueError(verb + ": the size exceeds an adjacent face")
    ext0 = spec.get("ext0")
    ext1 = spec.get("ext1")
    if ext0 is None:
        w_max = max(w1, w2)
        ext0 = _end_extension(w_max, spec["theta0"])
        ext1 = _end_extension(w_max, spec["theta1"])
    e = spec["dir"]
    p = _vsub(spec["start"], _vscaled(e, ext0))
    length = spec["length"] + ext0 + ext1
    t1 = _vadd(p, _vscaled(s1, w1))
    t2 = _vadd(p, _vscaled(s2, w2))
    if _vdot(_vcross(_vsub(t1, p), _vsub(t2, p)), e) < 0.0:
        t1, t2 = t2, t1
    pieces = [("line", p, t1)]
    if verb == "fillet":
        bis = _vnormalize(_vadd(s1, s2))
        center = _vadd(p, _vscaled(bis, size / math.sin(0.5 * phi)))
        pieces.append(("arc", t1, t2, center, size, math.pi - phi))
    else:
        pieces.append(("line", t1, t2))
    pieces.append(("line", t2, p))
    return pieces, length


def _cutter_part(frame, pieces, length):
    """One prism row (identity placement, world coordinates) over a cutter
    cross-section mapped through the base's frame."""
    profile = []
    for piece in pieces:
        if piece[0] == "line":
            profile.append({
                "kind": "line",
                "a": list(_fw(frame, piece[1])),
                "b": list(_fw(frame, piece[2])),
            })
        else:
            _kind, start, end, center, radius, sweep_rad = piece
            c = _fw(frame, center)
            u = _fw(frame, start)
            w = _fw(frame, end)
            normal = _vnormalize(_vcross(_vsub(u, c), _vsub(w, c)))
            profile.append({
                "kind": "arc",
                "center": list(c),
                "radius": float(radius),
                "normal": list(normal),
                "x_dir": list(_vnormalize(_vsub(u, c))),
                "start_angle": 0.0,
                "end_angle": math.degrees(sweep_rad),
            })
    return _Part({"kind": "prism", "profile": profile, "amount": float(length), "both": False})


def _rim_cutter(base, frame, edge, verb, size, size2=None):
    """The lathe ring a fillet or chamfer of one cylinder rim removes."""
    solid = base._solid
    radius = float(solid["radius"])
    height = float(solid["height"])
    d_plane = size
    d_cyl = size if size2 is None else size2
    if d_plane >= radius or 2.0 * d_cyl > height + 1.0e-12:
        raise ValueError(verb + ": the size exceeds the cylinder")
    sign = edge._data["sign"]
    zr = 0.5 * height * sign
    za = zr - d_cyl * sign
    rows = [{"kind": "line", "a": [radius, zr], "b": [radius, za]}]
    if verb == "fillet":
        rows.append({
            "kind": "arc",
            "center": [radius - size, za],
            "radius": float(size),
            "start_angle": 0.0,
            "end_angle": 90.0 * sign,
        })
    else:
        rows.append({"kind": "line", "a": [radius, za], "b": [radius - d_plane, zr]})
    rows.append({"kind": "line", "a": [radius - d_plane, zr], "b": [radius, zr]})
    axis = solid.get("axis", "z")
    z_dir = _vnormalize(_fwd(frame, _cyl_axis_local(axis, (0.0, 0.0, 1.0))))
    x_dir = _vnormalize(_fwd(frame, _cyl_axis_local(axis, (1.0, 0.0, 0.0))))
    y_dir = _vcross(z_dir, x_dir)
    part = _Part({"kind": "lathe", "profile": rows, "arc_deg": 360.0})
    part._x, part._y, part._z = _fw(frame, (0.0, 0.0, 0.0))
    part._rot = (x_dir, y_dir, z_dir)
    part._rz = 0.0
    return part


# ---------------------------------------------------------------------------
# Composite blend cutters: edge cells, miters and rolling-ball corner cells
# authored into one closed polyhedron.
#
# Fillet zones that meet at a corner are partitioned into cells with disjoint
# interiors. An edge cell is the prism over the edge's removal section,
# bounded at each end by a plane. Two edges sharing a corner meet on the
# bisector plane of their two unshared faces: the zones are {u <= f(w)} and
# {v <= f(w)} with one removal function f, so their union splits along
# u = v. Three edges at a corner meet a corner cell: the kite prism through
# the rolling ball's centre minus the ball's sector, whose faces on the trim
# planes are exactly the adjoining edge cells' sections. Every interface
# vertex is created once under a construction key and named by both cells;
# the interface faces are left out of both, and the remaining faces are
# audited as a closed 2-manifold before the cutter is recorded.
# ---------------------------------------------------------------------------

_BLEND_ARC_STEP = math.pi / 16.0


def _blend_arc_count(sweep):
    """Chord count of a blend arc: steps of at most pi/16."""
    return max(1, int(math.ceil(sweep / _BLEND_ARC_STEP - 1.0e-9)))


class _CellMismatch(Exception):
    """Cells that do not close into one 2-manifold."""


class _CellComplex:
    """Cells authored into one topology: vertices are created once per
    construction key; faces are oriented by a known outward direction."""

    def __init__(self, scale):
        self.ids = {}
        self.points = []
        self.faces = []
        self.tol = 1.0e-9 * max(1.0, scale)

    def vertex(self, key, point):
        idx = self.ids.get(key)
        if idx is None:
            self.ids[key] = len(self.points)
            self.points.append(tuple(float(c) for c in point))
            return len(self.points) - 1
        if _vlen(_vsub(self.points[idx], point)) > self.tol:
            raise _CellMismatch("two cells place " + repr(key) + " differently")
        return idx

    def face(self, ids, outward):
        loop = []
        for i in ids:
            if not loop or loop[-1] != i:
                loop.append(i)
        while len(loop) > 1 and loop[0] == loop[-1]:
            loop.pop()
        if len(set(loop)) < 3:
            return
        n = _newell([self.points[i] for i in loop])
        if _vdot(n, outward) < 0.0:
            loop.reverse()
        self.faces.append(loop)

    def assemble(self):
        """Cancels faces authored twice with opposite orientation and audits
        the rest: every directed edge once and its reverse once, every vertex
        link one cycle. Returns ``(points, faces, euler)``."""
        def canon(loop):
            k = loop.index(min(loop))
            return tuple(loop[k:] + loop[:k])

        counts = {}
        for f in self.faces:
            key = canon(f)
            counts[key] = counts.get(key, 0) + 1
        kept = []
        for f in self.faces:
            key = canon(f)
            rev = canon(list(reversed(f)))
            if counts.get(rev, 0) > 0:
                continue
            kept.append(f)
        directed = {}
        corners = {}
        for f in kept:
            m = len(f)
            for k in range(m):
                a, b = f[k], f[(k + 1) % m]
                directed[(a, b)] = directed.get((a, b), 0) + 1
                corners.setdefault(a, []).append((f[k - 1], b))
        for (a, b), count in directed.items():
            if count != 1 or directed.get((b, a)) != 1:
                raise _CellMismatch("edge {}-{} is not used once each way".format(a, b))
        for v, pairs in corners.items():
            nxt = {n: p for p, n in pairs}
            if len(nxt) != len(pairs):
                raise _CellMismatch("vertex {} link repeats".format(v))
            start = pairs[0][1]
            at, steps = start, 0
            while True:
                if at not in nxt:
                    raise _CellMismatch("vertex {} link is open".format(v))
                at = nxt[at]
                steps += 1
                if at == start or steps > len(pairs):
                    break
            if at != start or steps != len(pairs):
                raise _CellMismatch("vertex {} link is not one cycle".format(v))
        used = sorted({i for f in kept for i in f})
        remap = {old: new for new, old in enumerate(used)}
        points = [self.points[i] for i in used]
        faces = [[remap[i] for i in f] for f in kept]
        euler = len(points) - len(directed) // 2 + len(faces)
        return points, faces, euler


def _newell(pts):
    n = [0.0, 0.0, 0.0]
    m = len(pts)
    for k in range(m):
        a, b = pts[k], pts[(k + 1) % m]
        n[0] += (a[1] - b[1]) * (a[2] + b[2])
        n[1] += (a[2] - b[2]) * (a[0] + b[0])
        n[2] += (a[0] - b[0]) * (a[1] + b[1])
    return tuple(n)


def _face_inward(d, s, other):
    """The inward unit normal of the face spanned by the edge direction ``d``
    and the in-face direction ``s`` (on the side ``other`` points to)."""
    n = _vnormalize(_vcross(d, s))
    return n if _vdot(n, other) > 0.0 else _vscaled(n, -1.0)


def _det3(m):
    (a, b, c), (d, e, f), (g, h, i) = m
    return a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)


def _solve3(rows, rhs):
    """Cramer's rule for a 3x3 system; ``None`` if singular."""
    det = _det3(rows)
    if abs(det) < 1.0e-12:
        return None
    x = []
    for k in range(3):
        m = [list(r) for r in rows]
        for j in range(3):
            m[j][k] = rhs[j]
        x.append(_det3(m) / det)
    return tuple(x)


class _EdgeCell:
    """The removal section of one filleted edge at the edge's start point:
    the edge point ``p``, the two tangent points and the chorded arc."""

    def __init__(self, idx, spec, r):
        self.idx = idx
        self.spec = spec
        self.r = r
        d = tuple(spec["dir"])
        s1, s2 = tuple(spec["s1"]), tuple(spec["s2"])
        phi = math.acos(max(-1.0, min(1.0, _vdot(s1, s2))))
        if not (1.0e-6 < phi < math.pi - 1.0e-6):
            _blend_refuse("fillet", "a flat or degenerate edge")
        self.phi = phi
        self.width = r / math.tan(0.5 * phi)
        self.d = d
        self.n1 = _face_inward(d, s1, s2)
        self.n2 = _face_inward(d, s2, s1)
        # Identity comes from the base's authored vertex and face ids, never
        # from coordinates.
        self.f1 = spec["f1"]
        self.f2 = spec["f2"]
        self.v0 = spec["v0"]
        self.v1 = spec["v1"]
        p = tuple(spec["start"])
        self.start = p
        self.end = _vadd(p, _vscaled(d, spec["length"]))
        t1 = _vadd(p, _vscaled(s1, self.width))
        t2 = _vadd(p, _vscaled(s2, self.width))
        bis = _vnormalize(_vadd(s1, s2))
        c = _vadd(p, _vscaled(bis, r / math.sin(0.5 * phi)))
        self.center = c
        beta = math.pi - phi
        self.n_arc = _blend_arc_count(beta)
        a0 = _vsub(t1, c)
        a1 = _vsub(t2, c)
        b = _vsub(a1, _vscaled(a0, _vdot(a0, a1) / (r * r)))
        b = _vscaled(_vnormalize(b), r)
        roles = [("p",), ("t", self.f1)]
        pts = [p, t1]
        for k in range(1, self.n_arc):
            ang = beta * k / self.n_arc
            roles.append(("arc", self.f1, k))
            pts.append(_vadd(c, _vadd(_vscaled(a0, math.cos(ang)), _vscaled(b, math.sin(ang)))))
        roles.append(("t", self.f2))
        pts.append(t2)
        self.roles = roles
        self.section = pts

    def other_face(self, face):
        return self.f2 if face == self.f1 else self.f1

    def normal_of(self, face):
        return self.n1 if face == self.f1 else self.n2

    def arc_index_from(self, role, face):
        """The arc station index of ``role`` counted from ``face``'s tangent."""
        _tag, f, k = role
        return k if f == face else self.n_arc - k


def _fillet_composites(base, frame, edge_list, size):
    """The composite cutters of the fillet edges that meet other selected
    edges at a corner, and the indices of the edges left on their own.
    Corners outside the authored construction refuse typed."""
    solid = base._solid
    specs = _planar_edge_specs(base, solid, edge_list, "fillet", size)
    cells = [_EdgeCell(i, spec, size) for i, spec in enumerate(specs)]
    for cell in cells:
        if cell.width > cell.spec["limit1"] + 1.0e-12 or cell.width > cell.spec["limit2"] + 1.0e-12:
            raise ValueError("fillet: the size exceeds an adjacent face")
    at = {}
    for cell in cells:
        for end, vid in ((0, cell.v0), (1, cell.v1)):
            at.setdefault(vid, []).append((cell, end))
    parent = list(range(len(cells)))

    def find(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for users in at.values():
        if len(users) > 3:
            _blend_refuse("fillet", "more than three filleted edges at one corner")
        for cell, _end in users[1:]:
            parent[find(cell.idx)] = find(users[0][0].idx)
    groups = {}
    for cell in cells:
        groups.setdefault(find(cell.idx), []).append(cell)
    singles = []
    composites = []
    scale = max(1.0, max(_vlen(c.start) + c.spec["length"] for c in cells))
    for root in sorted(groups):
        members = groups[root]
        if len(members) == 1:
            singles.append(members[0].idx)
            continue
        cx = _CellComplex(scale)
        try:
            _author_group(cx, members, at, size)
            points, faces, _euler = cx.assemble()
        except _CellMismatch as exc:
            _blend_refuse("fillet", "the blend cells do not close ({})".format(exc))
        world = [list(_fw(frame, p)) for p in points]
        composites.append(_Part({"kind": "polyhedron", "vertices": world, "faces": faces}))
    return composites, sorted(singles)


def _author_group(cx, members, at, r):
    """Authors one connected group of edge cells and their junctions."""
    junctions = {}
    for key in sorted(at, key=repr):
        users = [(c, e) for c, e in at[key] if c in members]
        if len(users) == 2:
            junctions[key] = _miter_junction(key, users)
        elif len(users) == 3:
            junctions[key] = _corner_junction(cx, key, users, r)
    for cell in members:
        _author_cell(cx, cell, junctions)


def _miter_junction(key, users):
    """Two edge cells meeting on the bisector plane of their unshared faces
    (valid when both dihedral angles are equal and the shared face is
    perpendicular to that plane, so one removal function covers both)."""
    (ce, ee), (cf, _ef) = users
    shared = {ce.f1, ce.f2} & {cf.f1, cf.f2}
    if len(shared) != 1:
        _blend_refuse("fillet", "two filleted edges at a corner that share no face")
    face_f = shared.pop()
    ge = ce.other_face(face_f)
    gf = cf.other_face(face_f)
    if abs(ce.phi - cf.phi) > 1.0e-9:
        _blend_refuse("fillet", "two filleted edges of different dihedral angles at one corner")
    m = _vsub(ce.normal_of(ge), cf.normal_of(gf))
    if _vlen(m) < 1.0e-9:
        _blend_refuse("fillet", "a degenerate corner")
    m = _vnormalize(m)
    if abs(_vdot(ce.normal_of(face_f), m)) > 1.0e-9:
        _blend_refuse("fillet", "a corner whose shared face is not perpendicular to the miter plane")
    vertex = ce.start if ee == 0 else ce.end
    return {"kind": "miter", "key": key, "V": vertex, "m": m, "F": face_f}


def _corner_junction(cx, key, users, r):
    """Three edge cells meeting a rolling-ball corner cell. The corner needs
    one face T perpendicular to the other two (G1, G2): the ball centre C
    solves the three inward offset planes; the cell is the kite prism
    V, P1, C, P2 between T and depth r, minus the ball's sector over the
    azimuth between -n(G1) and -n(G2) (angle pi - theta)."""
    cells = [c for c, _e in users]
    faces = {}
    for c in cells:
        faces[c.f1] = c.n1
        faces[c.f2] = c.n2
    if len(faces) != 3:
        _blend_refuse("fillet", "three filleted edges at a corner that is not a trihedral vertex")
    candidates = []
    for fk, n in faces.items():
        others = [faces[o] for o in faces if o != fk]
        if all(abs(_vdot(n, o)) <= 1.0e-9 for o in others):
            candidates.append((-abs(n[2]), fk))
    if not candidates:
        _blend_refuse("fillet", "a vertex blend whose corner has no face perpendicular to the other two")
    top = min(candidates)[1]
    rims = [c for c in cells if top in (c.f1, c.f2)]
    verticals = [c for c in cells if top not in (c.f1, c.f2)]
    if len(rims) != 2 or len(verticals) != 1:
        _blend_refuse("fillet", "a vertex blend outside the authored corner")
    ev = verticals[0]
    g1 = rims[0].other_face(top)
    g2 = rims[1].other_face(top)
    if {g1, g2} != {ev.f1, ev.f2}:
        _blend_refuse("fillet", "a vertex blend outside the authored corner")
    n_t, n_g1, n_g2 = faces[top], faces[g1], faces[g2]
    vertex = ev.start if ev.v0 == key else ev.end
    c = _solve3(
        [n_t, n_g1, n_g2],
        [_vdot(n_t, vertex) + r, _vdot(n_g1, vertex) + r, _vdot(n_g2, vertex) + r],
    )
    if c is None:
        _blend_refuse("fillet", "a degenerate corner")
    n_phi = rims[0].n_arc
    if rims[1].n_arc != n_phi:
        _blend_refuse("fillet", "a vertex blend outside the authored corner")
    n_lam = ev.n_arc
    a0 = _vscaled(n_g1, -1.0)
    a1 = _vscaled(n_g2, -1.0)
    alpha = math.acos(max(-1.0, min(1.0, _vdot(a0, a1))))
    b = _vnormalize(_vsub(a1, _vscaled(a0, _vdot(a0, a1))))
    up = _vscaled(n_t, -1.0)

    def sph_key(i, j):
        return ("sph", key, "pole") if i == n_phi else ("sph", key, i, j)

    def sph(i, j):
        ph = 0.5 * math.pi * i / n_phi
        la = alpha * j / n_lam
        direction = _vadd(_vscaled(a0, math.cos(la)), _vscaled(b, math.sin(la)))
        radial = _vadd(_vscaled(direction, math.cos(ph)), _vscaled(up, math.sin(ph)))
        return cx.vertex(sph_key(i, j), _vadd(c, _vscaled(radial, r)))

    def on_edge(cell):
        return _vadd(vertex, _vscaled(cell.d, _vdot(_vsub(c, vertex), cell.d)))

    v_id = cx.vertex(("vtx", key), vertex)
    p10 = cx.vertex(("corner", key, "P0", 1), on_edge(rims[0]))
    p20 = cx.vertex(("corner", key, "P0", 2), on_edge(rims[1]))
    o_r = cx.vertex(("corner", key, "Or"), on_edge(ev))
    pole = sph(n_phi, 0)
    cx.face([v_id, p10, pole, p20], _vscaled(n_t, -1.0))
    cx.face([v_id, p10, sph(0, 0), o_r], _vscaled(n_g1, -1.0))
    cx.face([v_id, o_r, sph(0, n_lam), p20], _vscaled(n_g2, -1.0))
    for i in range(n_phi):
        for j in range(n_lam):
            ids = [sph(i, j), sph(i, j + 1), sph(i + 1, j + 1), sph(i + 1, j)]
            pts = [cx.points[k] for k in ids]
            mid = tuple(sum(p[q] for p in pts) / 4.0 for q in range(3))
            cx.face(ids, _vsub(c, mid))
    return {
        "kind": "corner", "key": key, "V": vertex, "C": c, "top": top,
        "rims": (rims[0], rims[1]), "ev": ev, "g1": g1,
        "n_phi": n_phi, "n_lam": n_lam, "sph_key": sph_key,
    }


def _junction_role_key(junction, cell, role):
    """The construction key of a cell's section role at a junction end."""
    key = junction["key"]
    if junction["kind"] == "miter":
        face_f = junction["F"]
        if role[0] == "p":
            return ("vtx", key)
        if role[0] == "t":
            return ("miter", key, "tF" if role[1] == face_f else "tG")
        return ("miter", key, "arc", cell.arc_index_from(role, face_f))
    sph_key = junction["sph_key"]
    n_phi, n_lam = junction["n_phi"], junction["n_lam"]
    top = junction["top"]
    rims = junction["rims"]
    if cell is junction["ev"]:
        g1 = junction["g1"]
        if role[0] == "p":
            return ("corner", key, "Or")
        if role[0] == "t":
            return sph_key(0, 0 if role[1] == g1 else n_lam)
        return sph_key(0, cell.arc_index_from(role, g1))
    which = 1 if cell is rims[0] else 2
    j = 0 if which == 1 else n_lam
    if role[0] == "p":
        return ("corner", key, "P0", which)
    if role[0] == "t":
        return sph_key(n_phi, j) if role[1] == top else sph_key(0, j)
    return sph_key(n_phi - cell.arc_index_from(role, top), j)


def _author_cell(cx, cell, junctions):
    """One edge cell: its section swept between its two end planes. A free
    end is a perpendicular cap (extended past an obtuse corner); a junction
    end is open (the neighbouring cell closes it)."""
    d = cell.d
    spec = cell.spec
    ends = []
    for end, vid in ((0, cell.v0), (1, cell.v1)):
        junction = junctions.get(vid)
        if junction is None:
            ext = spec.get("ext0" if end == 0 else "ext1")
            if ext is None:
                ext = _end_extension(cell.width, spec["theta0" if end == 0 else "theta1"])
            x = -ext if end == 0 else spec["length"] + ext
            pts = [_vadd(q, _vscaled(d, x)) for q in cell.section]
            keys = [("cell", cell.idx, end, role) for role in cell.roles]
        else:
            if junction["kind"] == "miter":
                v, m = junction["V"], junction["m"]
                dm = _vdot(d, m)
                if abs(dm) < 1.0e-9:
                    _blend_refuse("fillet", "a degenerate miter")
                pts = [_vadd(q, _vscaled(d, _vdot(_vsub(v, q), m) / dm)) for q in cell.section]
            else:
                x = _vdot(_vsub(junction["C"], cell.start), d)
                pts = [_vadd(q, _vscaled(d, x)) for q in cell.section]
            keys = [_junction_role_key(junction, cell, role) for role in cell.roles]
        ids = [cx.vertex(k, p) for k, p in zip(keys, pts)]
        ends.append((ids, pts, junction is None))
    (s_ids, s_pts, s_free), (e_ids, e_pts, e_free) = ends
    for q0, q1 in zip(s_pts, e_pts):
        if _vdot(_vsub(q1, q0), d) <= 1.0e-9:
            _blend_refuse("fillet", "a radius too large for the length of a filleted edge")
    m = len(cell.roles)
    for k in range(m):
        k2 = (k + 1) % m
        ids = [s_ids[k], s_ids[k2], e_ids[k2], e_ids[k]]
        ra, rb = cell.roles[k], cell.roles[k2]
        if ra == ("p",) and rb[0] == "t":
            outward = _vscaled(cell.normal_of(rb[1]), -1.0)
        elif rb == ("p",) and ra[0] == "t":
            outward = _vscaled(cell.normal_of(ra[1]), -1.0)
        else:
            pts = [s_pts[k], s_pts[k2], e_pts[k2], e_pts[k]]
            mid = tuple(sum(p[q] for p in pts) / 4.0 for q in range(3))
            axis_pt = _vadd(cell.center, _vscaled(d, _vdot(_vsub(mid, cell.center), d)))
            outward = _vsub(axis_pt, mid)
        cx.face(ids, outward)
    if s_free:
        for k in range(1, m - 1):
            cx.face([s_ids[0], s_ids[k], s_ids[k + 1]], _vscaled(d, -1.0))
    if e_free:
        for k in range(1, m - 1):
            cx.face([e_ids[0], e_ids[k], e_ids[k + 1]], d)


def _blend_by_cutters(base, edge_list, verb, size, size2=None, force=False):
    """A fillet or chamfer of a box, a line-loop prism or a cylinder, lowered
    to the base minus one exact cutter per selected edge: a prism over the
    edge's cross-section (a triangle for a chamfer; for a fillet the region
    between the edge and the tangent arc) or, for a cylinder rim, the lathe
    of that region. On a convex corner where at most two selected edges meet
    this is the intersection of the individually blended solids, OCC's
    answer for a sharp third edge. Filleted edges that meet at a corner are
    cut by one composite cutter (``_fillet_composites``): two edges are
    mitred on the bisector plane of their unshared faces, three meet a
    rolling-ball corner cell. ``None`` leaves the
    request to the recorded fillet row (box sets that row already
    answers)."""
    if os.environ.get("LOOK_NO_CUTTER_BLENDS"):
        return None
    if not isinstance(base, _Part) or not edge_list:
        return None
    solid = base._solid if isinstance(base._solid, dict) else {}
    kind = solid.get("kind")
    if kind not in ("box", "prism", "cylinder"):
        return None
    if any(edge._base is not base for edge in edge_list):
        _blend_refuse(verb, "edges selected from different solids")
    if kind == "box" and not force:
        endpoints = [tuple(p) for edge in edge_list for p in (edge.a, edge.b)]
        if len(edge_list) == 12 or len(set(endpoints)) == len(endpoints):
            return None
    d2 = size if size2 is None else size2
    if not (size > 0.0 and math.isfinite(size) and d2 > 0.0 and math.isfinite(d2)):
        raise ValueError(verb + ": the size must be positive")
    frame = _placed_frame(base)
    if frame is None:
        _blend_refuse(verb, "a mirrored or scaled base")
    cutters = []
    if kind == "cylinder":
        for edge in edge_list:
            if edge._kind != "circle":
                _blend_refuse(verb, "an edge outside the cylinder's rims")
            cutters.append(_rim_cutter(base, frame, edge, verb, size, size2=d2))
    else:
        if verb == "fillet":
            # Edges that meet at a corner become one composite cutter (cells
            # authored into one closed polyhedron); the rest keep their own
            # prism cutter.
            composites, singles = _fillet_composites(base, frame, edge_list, size)
            cutters.extend(composites)
            edge_list = [edge_list[i] for i in singles]
        if edge_list:
            for spec in _planar_edge_specs(base, solid, edge_list, verb, size):
                pieces, length = _cutter_profile(spec, verb, size, size2=d2)
                cutters.append(_cutter_part(frame, pieces, length))
    out = base
    for cutter in cutters:
        out = out - cutter
    out.label = getattr(base, "label", "")
    out.color = getattr(base, "color", None)
    if verb == "fillet":
        # The fillet surface is chorded (steps of at most pi/16): the removed
        # region exceeds the exact blend by at most the arc sagitta.
        out._intent_fidelity = {
            "kind": "chorded_blend",
            "arc_step_rad": _BLEND_ARC_STEP,
            "max_surface_deviation": size * (1.0 - math.cos(0.5 * _BLEND_ARC_STEP)),
            "bound": "closed_form",
            "grade": "FloatDecided",
        }
    return out


def split(objects=None, bisect_by=None, keep=Keep.TOP, mode=None, **kwargs):
    """build123d ``split(part, bisect_by=plane, keep=...)``: the part
    intersected with the half-space on the kept side of the plane, recorded
    as an intersection with a box whose face lies on the plane and which
    contains the part's side (sized from the part's bounding box).
    ``Keep.BOTH`` returns both halves as a compound; other keeps and
    non-planar tools refuse typed."""
    def refuse(reason):
        _refuse(
            "a split that is not a kernel-engine row: " + reason,
            code="E_UNSUPPORTED_ENVELOPE",
            verb="split",
            carrier="split",
            phase="authoring",
        )
    if kwargs:
        refuse(sorted(kwargs)[0])
    if bisect_by is None:
        bisect_by = Plane.XZ
    if not isinstance(objects, _Shape):
        refuse("the object is not a recorded solid")
    if not isinstance(bisect_by, _Frame):
        refuse("the tool is not a plane")
    keep_name = str(getattr(keep, "name", keep)).upper().split(".")[-1]
    if keep_name not in ("TOP", "BOTTOM", "BOTH"):
        refuse("keep=" + keep_name)
    o = bisect_by.o
    z = _vnormalize(_point3(bisect_by.z_dir))
    x = _vnormalize(_point3(bisect_by.x_dir))
    y = _vcross(z, x)
    box = objects.bounding_box()
    lo = _point3(box.min)
    hi = _point3(box.max)
    center = tuple(0.5 * (lo[i] + hi[i]) for i in range(3))
    diag = _vlen(_vsub(hi, lo))
    dist = _vdot(_vsub(center, o), z)
    side = 4.0 * (diag + abs(dist)) + 1.0
    foot = _vsub(center, _vscaled(z, dist))

    def half(sign):
        cube = _Part({"kind": "box", "length": side, "width": side, "height": side})
        c = _vadd(foot, _vscaled(z, sign * 0.5 * side))
        cube._x, cube._y, cube._z = c
        cube._rot = (x, y, z)
        cube._rz = 0.0
        return cube

    def kept(sign):
        out = objects & half(sign)
        out.label = getattr(objects, "label", "")
        out.color = getattr(objects, "color", None)
        return out

    if keep_name == "TOP":
        return kept(1.0)
    if keep_name == "BOTTOM":
        return kept(-1.0)
    return Compound(children=[kept(1.0), kept(-1.0)], label=getattr(objects, "label", ""))


def _slot_face(separation, height, rotation):
    sep = _num(separation)
    h = _num(height)
    if not (math.isfinite(sep) and math.isfinite(h)) or h <= 0.0 or sep < 0.0:
        _refuse("a slot outside the recorded exact vocabulary is not a kernel-engine row")
    r = 0.5 * h
    if sep == 0.0:
        face = Circle(r)
    else:
        hs = 0.5 * sep
        z = (0.0, 0.0, 1.0)
        x = (1.0, 0.0, 0.0)
        edges = [
            Edge.make_line((-hs, -r, 0.0), (hs, -r, 0.0)),
            Edge.make_arc((hs, 0.0, 0.0), r, z, x, -90.0, 90.0),
            Edge.make_line((hs, r, 0.0), (-hs, r, 0.0)),
            Edge.make_arc((-hs, 0.0, 0.0), r, z, x, 90.0, 270.0),
        ]
        face = Face(Wire(edges))
    if _num(rotation) != 0.0:
        return Rotation(0.0, 0.0, _num(rotation)) * face
    return face


def _slot_align(kwargs):
    align = kwargs.pop("align", None)
    kwargs.pop("mode", None)
    if kwargs:
        _refuse("a slot option is not a kernel-engine row: " + sorted(kwargs)[0])
    if align is None:
        return
    values = (align,) if isinstance(align, str) else tuple(align)
    if any(value not in (Align.CENTER, None) for value in values):
        _refuse("a slot aligned off centre is not a kernel-engine row")


def SlotCenterToCenter(center_separation, height, rotation=0.0, **kwargs):
    """build123d ``SlotCenterToCenter``: two half-discs ``center_separation``
    apart joined by straight sides, exact lines and arcs."""
    _slot_align(dict(kwargs))
    return _slot_face(center_separation, height, rotation)


def SlotOverall(width, height, rotation=0.0, **kwargs):
    """build123d ``SlotOverall``: a slot ``width`` long overall."""
    _slot_align(dict(kwargs))
    return _slot_face(_num(width) - _num(height), height, rotation)


def SlotCenterPoint(center, point, height, rotation=0.0, **kwargs):
    """build123d ``SlotCenterPoint``: a slot centred at ``center`` with one
    arc centre at ``point``."""
    _slot_align(dict(kwargs))
    c = _point3(center)
    p = _point3(point)
    d = _vsub(p, c)
    if abs(d[2]) > 0.0:
        _refuse("a slot whose points leave its plane is not a kernel-engine row")
    angle = math.degrees(math.atan2(d[1], d[0])) + _num(rotation)
    face = _slot_face(2.0 * _vlen(d), height, angle)
    if any(c):
        return Pos(*c) * face
    return face


def SlotArc(*args, **kwargs):
    _refuse(
        "SlotArc is not a kernel-engine row",
        code="E_UNSUPPORTED_ENVELOPE",
        verb="SlotArc",
        carrier="slot",
        phase="authoring",
    )


def Bezier(*cntl_pnts, weights=None, mode=None, **kwargs):
    """build123d ``Bezier(*points, weights=None)``: an exact Bezier curve.

    Non-rational curves of degree <= 3 pass ``scale=False`` to
    ``Edge.make_spline`` so Hermite tangent lengths remain exact (and carry an
    exact cubic ``_explicit_net``). Rational curves with non-uniform positive
    ``weights`` carry their exact rational NURBS ``_explicit_net``."""
    if kwargs:
        _refuse("a Bezier option is not a kernel-engine row: " + sorted(kwargs)[0])
    if len(cntl_pnts) == 1 and isinstance(cntl_pnts[0], (list, tuple)) and cntl_pnts[0] \
            and isinstance(cntl_pnts[0][0], (list, tuple, Vector)):
        cntl_pnts = tuple(cntl_pnts[0])
    pts = [_point3(p) for p in cntl_pnts]
    if weights is not None:
        ws = [_num(w) for w in weights]
        if len(ws) != len(pts) or any(w <= 0.0 for w in ws):
            _refuse("Bezier weights must match control points and be > 0")
        if any(w != ws[0] for w in ws):
            d = len(pts) - 1
            if d < 1:
                _refuse("rational Bezier needs at least 2 control points")
            knots = [0.0] * (d + 1) + [1.0] * (d + 1)
            net = {
                "degree": d,
                "knots": knots,
                "knot_multiplicities": [[0.0, d + 1], [1.0, d + 1]],
                "control_points": [list(p) for p in pts],
                "weights": ws,
            }
            p0, t0_u = _eval_spline_net(net, 0.0)
            p1, t1_u = _eval_spline_net(net, 1.0)
            return Edge(
                "spline",
                [p0, p1],
                options={
                    "tangents": (t0_u, t1_u),
                    "scale": False,
                    "weights": ws,
                    "_explicit_net": net,
                },
            )
    if len(pts) == 2:
        return Edge.make_line(pts[0], pts[1])
    if len(pts) == 3:
        q0, q1, q2 = pts
        pts = [
            q0,
            _vadd(q0, _vscaled(_vsub(q1, q0), 2.0 / 3.0)),
            _vadd(q2, _vscaled(_vsub(q1, q2), 2.0 / 3.0)),
            q2,
        ]
    if len(pts) != 4:
        _refuse("a Bezier of degree above three is not a kernel-engine row")
    p0, p1, p2, p3 = pts
    h = _vlen(_vsub(p3, p0))
    if h == 0.0:
        _refuse("a closed Bezier is not a kernel-engine row")
    t0 = tuple(_vscaled(_vsub(p1, p0), 3.0 / h))
    t1 = tuple(_vscaled(_vsub(p3, p2), 3.0 / h))
    return Edge.make_spline(
        [p0, p3],
        tangents=(t0, t1),
        scale=False,
        _explicit_net={
            "degree": 3,
            "knots": [0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            "knot_multiplicities": [[0.0, 4], [1.0, 4]],
            "control_points": [list(p0), list(p1), list(p2), list(p3)],
            "weights": [1.0, 1.0, 1.0, 1.0],
        },
    )


Edge.make_bezier = staticmethod(lambda *points, weights=None: Bezier(*points, weights=weights))


Plane.ZX = Plane(origin=(0.0, 0.0, 0.0), x_dir=(0.0, 0.0, 1.0), z_dir=(0.0, 1.0, 0.0))


def _solid_make_box(length, width, height, plane=None, **kwargs):
    """build123d ``Solid.make_box(length, width, height, plane)``: the corner
    sits at the plane origin and the box extends along +x, +y, +z."""
    if kwargs:
        _refuse("a Solid.make_box option is not a kernel-engine row: " + sorted(kwargs)[0])
    part = Box(length, width, height, align=(Align.MIN, Align.MIN, Align.MIN))
    if plane is not None and isinstance(plane, Plane):
        return plane * part
    return part


def _solid_make_cylinder(radius, height, plane=None, angle=360.0, **kwargs):
    """build123d ``Solid.make_cylinder(radius, height, plane)``: the base disc
    sits on the plane origin and the cylinder runs along +z of the plane."""
    if _num(angle) != 360.0:
        _refuse("a partial cylinder is not a kernel-engine row")
    if os.environ.get("LOOK_LEGACY_MAKE_CYLINDER"):
        part = Cylinder(radius, height)
    else:
        part = Cylinder(radius, height, align=(Align.CENTER, Align.CENTER, Align.MIN))
    if plane is not None and isinstance(plane, Plane):
        return plane * part
    return part


def _solid_make_cone(base_radius, top_radius, height, plane=None, angle=360.0, **kwargs):
    """build123d ``Solid.make_cone(base_radius, top_radius, height, plane)``:
    the base disc sits on the plane origin."""
    if _num(angle) != 360.0:
        _refuse("a partial cone is not a kernel-engine row")
    part = Cone(base_radius, top_radius, height, align=(Align.CENTER, Align.CENTER, Align.MIN))
    if plane is not None and isinstance(plane, Plane):
        return plane * part
    return part


def _face_normal(face):
    normal = getattr(face, "_normal", None)
    if normal is not None:
        return _vnormalize(_point3(normal))
    points = []
    for edge in getattr(face, "edges", []):
        points.append(_edge_end(edge, 0.0).to_tuple())
    return _vnormalize(_newell(points)) if len(points) >= 3 else (0.0, 0.0, 0.0)


def _solid_extrude(face, direction, **kwargs):
    """build123d ``Solid.extrude(face, direction)``: an extrusion along a
    vector. Along the face normal it is ``extrude(face, |v|)`` (against it,
    the negative amount); an oblique vector refuses typed."""
    if kwargs:
        _refuse("a Solid.extrude option is not a kernel-engine row: " + sorted(kwargs)[0])
    d = _point3(direction)
    n = _face_normal(face)
    length = _vlen(d)
    if _vlen(n) == 0.0 or length == 0.0:
        _refuse("a degenerate Solid.extrude is not a kernel-engine row")
    along = _vdot(d, n)
    if abs(abs(along) - length) > 1.0e-9 * max(1.0, length):
        _refuse(
            "an oblique Solid.extrude is not a kernel-engine row",
            code="E_UNSUPPORTED_ENVELOPE",
            verb="extrude",
            carrier="oblique_extrude",
            phase="authoring",
        )
    return extrude(face, along)


def _solid_revolve(section, angle, axis, **kwargs):
    """build123d ``Solid.revolve(section, angle, axis)``."""
    return revolve(section, axis=axis, revolution_arc=angle, **kwargs)


Solid.make_box = staticmethod(_solid_make_box)
Solid.make_cylinder = staticmethod(_solid_make_cylinder)
Solid.make_cone = staticmethod(_solid_make_cone)
Solid.extrude = staticmethod(_solid_extrude)
Solid.revolve = staticmethod(_solid_revolve)


# --- sweeps from exact pieces ------------------------------------------------

# A swept solid's surface may leave the requested one by at most this
# fraction of the section's size (centreline deviation plus the section size
# times the tangent deviation).
_BIARC_TOL_REL = 1.0e-2
_BIARC_MAX_DEPTH = 12
_BIARC_SAMPLES = 8
_SWEEP_MAX_PIECES = 400


def _biarc_arc(pa, ta, pb):
    """The arc leaving ``pa`` along the unit tangent ``ta`` and ending at
    ``pb`` (a line when ``pb`` is straight ahead), as a sweep piece."""
    chord = _vsub(pb, pa)
    length = _vlen(chord)
    if length == 0.0:
        return None
    w = _vcross(ta, chord)
    sw = _vlen(w)
    if sw <= 1.0e-12 * length:
        if _vdot(ta, chord) > 0.0:
            return ("line", tuple(pa), tuple(pb))
        return None
    n = _vscaled(w, 1.0 / sw)
    u = _vcross(n, ta)
    denom = 2.0 * _vdot(chord, u)
    if denom <= 0.0:
        return None
    rho = length * length / denom
    center = _vadd(pa, _vscaled(u, rho))
    x0 = _vnormalize(_vsub(pa, center))
    y0 = _vcross(n, x0)
    vb = _vsub(pb, center)
    ang = math.atan2(_vdot(vb, y0), _vdot(vb, x0))
    if ang <= 0.0:
        ang += 2.0 * math.pi
    return ("arc", tuple(center), tuple(n), tuple(x0), rho, ang)


def _biarc(p0, t0, p1, t1):
    """The equal-distance biarc from ``(p0, t0)`` to ``(p1, t1)`` (unit
    tangents): Q0 = p0 + d t0, Q1 = p1 - d t1 with |Q1 - Q0| = 2d, which is
    one quadratic in d; the joint is the midpoint of Q0 Q1 with tangent
    along Q1 - Q0. ``None`` when no positive d exists."""
    v = _vsub(p1, p0)
    k = _vdot(v, v)
    if k == 0.0:
        return None
    a = 2.0 * (1.0 - max(-1.0, min(1.0, _vdot(t0, t1))))
    b = _vdot(v, _vadd(t0, t1))
    if a <= 1.0e-14:
        if abs(_vdot(_vnormalize(v), t0) - 1.0) <= 1.0e-12:
            return [("line", tuple(p0), tuple(p1))]
        if b <= 0.0:
            return None
        d = k / (2.0 * b)
    else:
        disc = b * b + a * k
        if disc < 0.0:
            return None
        d = (-b + math.sqrt(disc)) / a
    if not (d > 0.0 and math.isfinite(d)):
        return None
    q0 = _vadd(p0, _vscaled(t0, d))
    q1 = _vsub(p1, _vscaled(t1, d))
    joint = _vscaled(_vadd(q0, q1), 0.5)
    tm = _vnormalize(_vsub(q1, q0))
    if _vlen(tm) == 0.0:
        return None
    first = _biarc_arc(p0, t0, joint)
    second = _biarc_arc(joint, tm, p1)
    pieces = [piece for piece in (first, second) if piece is not None]
    if first is None and _vlen(_vsub(joint, p0)) > 0.0:
        return None
    if second is None and _vlen(_vsub(p1, joint)) > 0.0:
        return None
    return pieces


def _piece_closest(piece, q):
    """Distance from ``q`` to a sweep piece and the piece's unit tangent at
    the closest point."""
    if piece[0] == "line":
        a, b = piece[1], piece[2]
        ab = _vsub(b, a)
        ll = _vdot(ab, ab)
        t = 0.0 if ll == 0.0 else max(0.0, min(1.0, _vdot(_vsub(q, a), ab) / ll))
        foot = _vadd(a, _vscaled(ab, t))
        return _vlen(_vsub(q, foot)), _vnormalize(ab)
    _kind, c, n, x0, rho, ang = piece
    y0 = _vcross(n, x0)
    v = _vsub(q, c)
    vn = _vdot(v, n)
    vin = _vsub(v, _vscaled(n, vn))
    radial = _vlen(vin)
    theta = math.atan2(_vdot(vin, y0), _vdot(vin, x0)) % (2.0 * math.pi)
    if radial > 0.0 and theta <= ang:
        return math.hypot(radial - rho, vn), _vnormalize(_vcross(n, vin))
    best = None
    for t in (0.0, ang):
        p = _vadd(c, _vadd(_vscaled(x0, rho * math.cos(t)), _vscaled(y0, rho * math.sin(t))))
        tan = _vadd(_vscaled(x0, -math.sin(t)), _vscaled(y0, math.cos(t)))
        dist = _vlen(_vsub(q, p))
        if best is None or dist < best[0]:
            best = (dist, tan)
    return best


def _spline_biarcs(edge, tol, extent, min_radius, record):
    """A spline path edge as a chain of biarcs, each span bisected until the
    swept surface stays within ``tol`` of the spline's (centreline deviation
    plus ``extent`` times the tangent deviation, sampled) and every arc
    radius exceeds ``min_radius``. ``None`` when that needs more than the
    depth budget."""
    pts, tangents = _spline_interpolation(edge)
    if tangents == _PERIODIC:
        return None
    _spans, params = _path_spans(pts, tangents)
    total = params[-1]
    if not total > 0.0:
        return None

    def point(t):
        return tuple(_path_point(pts, t, tangents))

    def direction(t):
        return _vnormalize(_path_derivative(pts, t, tangents))

    out = []

    def fit(ta, tb, depth):
        p0, p1 = point(ta), point(tb)
        d0, d1 = direction(ta), direction(tb)
        candidate = _biarc(p0, d0, p1, d1)
        ok = candidate is not None and all(
            piece[0] == "line" or piece[4] > min_radius for piece in candidate
        )
        worst = 0.0
        worst_turn = 0.0
        if ok:
            for k in range(1, _BIARC_SAMPLES):
                t = ta + (tb - ta) * k / _BIARC_SAMPLES
                q = point(t)
                dq = direction(t)
                dist, tan = min((_piece_closest(piece, q) for piece in candidate), key=lambda r: r[0])
                turn = math.acos(max(-1.0, min(1.0, _vdot(dq, tan))))
                worst = max(worst, dist)
                worst_turn = max(worst_turn, turn)
            ok = worst + extent * math.sin(worst_turn) <= tol
        if ok:
            out.extend(candidate)
            record["max_centreline_deviation"] = max(record["max_centreline_deviation"], worst)
            record["max_tangent_deviation_deg"] = max(
                record["max_tangent_deviation_deg"], math.degrees(worst_turn)
            )
            return True
        if depth >= _BIARC_MAX_DEPTH or len(out) > _SWEEP_MAX_PIECES:
            return False
        tm = 0.5 * (ta + tb)
        return fit(ta, tm, depth + 1) and fit(tm, tb, depth + 1)

    knots = [p / total for p in params]
    if len(_spans) == 1:
        knots = [0.0, 1.0]
    for ta, tb in zip(knots, knots[1:]):
        if not fit(ta, tb, 0):
            return None
    return out


def _path_pieces(path, tol, extent, min_radius, record):
    """A sweep path as exact line and arc pieces (splines as biarcs), or
    ``None`` when a piece cannot be built (the station loft then answers)."""
    if isinstance(path, Edge):
        edges = [path]
    elif isinstance(path, Wire) and path.edges:
        edges = list(path.edges)
    else:
        return None
    out = []
    for edge in edges:
        if edge.kind == "line":
            out.append(("line", edge.p0.to_tuple(), edge.p1.to_tuple()))
        elif edge.kind == "arc":
            sweep_deg = edge.end_angle - edge.start_angle
            if sweep_deg == 0.0 or abs(sweep_deg) >= 360.0 or edge.radius <= min_radius:
                return None
            n = _vnormalize(edge.normal.to_tuple())
            if sweep_deg < 0.0:
                n = _vscaled(n, -1.0)
            c = edge.center.to_tuple()
            start = edge._arc_point(0.0).to_tuple()
            out.append(("arc", c, tuple(n), _vnormalize(_vsub(start, c)), edge.radius,
                        math.radians(abs(sweep_deg))))
        elif edge.kind == "spline":
            pieces = _spline_biarcs(edge, tol, extent, min_radius, record)
            if pieces is None:
                return None
            out.extend(pieces)
        else:
            return None
    return out


def _piece_ends(piece):
    """Start point, start tangent, end point, end tangent of a piece."""
    if piece[0] == "line":
        d = _vnormalize(_vsub(piece[2], piece[1]))
        return piece[1], d, piece[2], d
    _kind, c, n, x0, rho, ang = piece
    y0 = _vcross(n, x0)
    p0 = _vadd(c, _vscaled(x0, rho))
    p1 = _vadd(c, _vadd(_vscaled(x0, rho * math.cos(ang)), _vscaled(y0, rho * math.sin(ang))))
    t1 = _vadd(_vscaled(x0, -math.sin(ang)), _vscaled(y0, math.cos(ang)))
    return p0, y0, p1, t1


def _lathe_piece(placed, piece):
    """The partial revolve of a placed section about an arc piece's axis."""
    _kind, c, n, x0, rho, ang = piece
    x_dir, z_dir = x0, n
    y_dir = _vcross(z_dir, x_dir)
    scale = max(1.0, rho)

    def to_rz(p):
        v = _vsub(p, c)
        if abs(_vdot(v, y_dir)) > 1.0e-7 * scale:
            return None
        return [_vdot(v, x_dir), _vdot(v, z_dir)]

    rows = []
    for edge in placed:
        if edge["kind"] == "circle":
            center = to_rz(edge["center"])
            if center is None or center[0] - edge["radius"] <= 0.0:
                return None
            for k in range(4):
                rows.append({
                    "kind": "arc",
                    "center": center,
                    "radius": float(edge["radius"]),
                    "start_angle": 90.0 * k,
                    "end_angle": 90.0 * (k + 1),
                })
        elif edge["kind"] == "line":
            a = to_rz(edge["a"])
            b = to_rz(edge["b"])
            if a is None or b is None or a[0] <= 0.0 or b[0] <= 0.0:
                return None
            rows.append({"kind": "line", "a": a, "b": b})
        else:
            return None
    part = _Part({"kind": "lathe", "profile": rows, "arc_deg": math.degrees(ang)})
    part._x, part._y, part._z = c
    part._rot = (tuple(x_dir), tuple(y_dir), tuple(z_dir))
    part._rz = 0.0
    return part


class _SweptPieces(Compound):
    """A swept solid recorded as its exact pieces (one solid; the pieces only
    touch at their shared sections). A colour set on the sweep paints every
    piece; ``_intent_fidelity`` records how far a biarc path may leave the
    requested spline."""

    def __init__(self, children, fidelity=None):
        self._piece_color = None
        Compound.__init__(self, children=children)
        self._type_name = "Part"
        self._intent_fidelity = fidelity

    @property
    def color(self):
        return self._piece_color

    @color.setter
    def color(self, value):
        self._piece_color = value
        for child in getattr(self, "_children", []):
            child.color = value

    def ShapeType(self):
        return "solid"


def _section_extent(loop, origin):
    extent = 0.0
    for edge in loop:
        if edge.kind in ("circle", "arc", "ellipse"):
            r = edge.radius if edge.radius is not None else max(edge.x_radius, edge.y_radius)
            extent = max(extent, _vlen(_vsub(edge.center.to_tuple(), origin)) + r)
        else:
            extent = max(extent, _vlen(_vsub(edge.p0.to_tuple(), origin)),
                         _vlen(_vsub(edge.p1.to_tuple(), origin)))
    return extent


def _arc_piece_sweep(loop, path):
    """A sweep along a path with curved edges, recorded as exact pieces: each
    line run is the two-section ruled loft of the section, each arc the
    partial revolve of the section about the arc's axis (a torus piece for a
    circle), and each spline is first replaced by a biarc chain within
    ``_BIARC_TOL_REL`` of the section size (the error is kept on the result).
    The section frame is carried exactly (rotated about each arc axis).
    ``None`` lets the station loft answer: straight paths, closed paths,
    sections other than circles and line loops, or a bend tighter than the
    section."""
    # Circular sections can produce one boundary. The explicit opt-in also
    # permits separate touching pieces when a single tube cannot be authored.
    allow_separate_pieces = bool(os.environ.get("LOOK_ARC_PIECES"))
    circular_section = len(loop) == 1 and loop[0].kind == "circle"
    if os.environ.get("LOOK_NO_ARC_PIECES") or not (circular_section or allow_separate_pieces):
        return None
    edges = [path] if isinstance(path, Edge) else list(getattr(path, "edges", []) or [])
    if not edges or all(edge.kind == "line" for edge in edges):
        return None
    if not all(edge.kind in ("circle", "line") for edge in loop):
        return None
    if len(loop) == 1 and loop[0].kind != "circle":
        return None
    first_edge, last_edge = edges[0], edges[-1]
    start = _edge_end(first_edge, 0.0).to_tuple()
    finish = _edge_end(last_edge, 1.0).to_tuple()
    if _vlen(_vsub(start, finish)) <= 1.0e-9 * max(1.0, _vlen(start)):
        return None
    extent = _section_extent(loop, start)
    if not extent > 0.0:
        return None
    tol = _BIARC_TOL_REL * extent
    record = {
        "kind": "biarc_path",
        "tolerance": tol,
        "max_centreline_deviation": 0.0,
        "max_tangent_deviation_deg": 0.0,
        "grade": "FloatDecided",
    }
    pieces = _path_pieces(path, tol, extent, extent * (1.0 + 1.0e-9), record)
    if not pieces or len(pieces) > _SWEEP_MAX_PIECES:
        return None
    for before, after in zip(pieces, pieces[1:]):
        _p0, _t0, end, t_end = _piece_ends(before)
        nxt, t_next, _p1, _t1 = _piece_ends(after)
        if _vlen(_vsub(end, nxt)) > 1.0e-7 * max(1.0, _vlen(end)) or _vdot(t_end, t_next) < 1.0 - 1.0e-9:
            return None
    p0, d0, _e, _t = _piece_ends(pieces[0])
    reference = _section_reference(loop, d0)
    first = _transport_frames([p0], [d0], reference)[0]
    has_spline = any(edge.kind == "spline" for edge in edges)
    tube = _tube_part(loop, pieces, first, extent)
    if tube is not None:
        return _SweptPieces([tube], record) if has_spline else tube
    if not allow_separate_pieces:
        return None
    frame = first
    children = []
    for piece in pieces:
        if piece[0] == "line":
            o, x, y, z = frame
            end = (tuple(piece[2]), x, y, z)
            children.append(_loft_row([_place_loop(loop, first, frame), _place_loop(loop, first, end)], False))
            frame = end
            continue
        _kind, c, n, x0, rho, ang = piece
        part = _lathe_piece(_place_loop(loop, first, frame), piece)
        if part is None:
            return None
        children.append(part)
        cos_a, sin_a = math.cos(ang), math.sin(ang)
        o, x, y, z = frame
        o2 = _vadd(c, _rotate_about(_vsub(o, c), n, cos_a, sin_a))
        frame = (
            tuple(o2),
            tuple(_rotate_about(x, n, cos_a, sin_a)),
            tuple(_rotate_about(y, n, cos_a, sin_a)),
            tuple(_rotate_about(z, n, cos_a, sin_a)),
        )
    return _SweptPieces(children, record if has_spline else None)


def _tube_part(loop, pieces, first, extent):
    """A circular section centred on the path start, swept along line and arc
    pieces: one ``tube`` row whose pieces share their joint circles in one
    boundary. The circle keeps its own plane (a section tilted off the start
    tangent is carried rigidly, as the sweep carries it); ``None`` for any
    other section or a tilt above 60 degrees."""
    if len(loop) != 1 or loop[0].kind != "circle":
        return None
    circle = loop[0]
    origin, x_dir, _y, z_dir = first
    scale = max(1.0, _vlen(origin), extent)
    if _vlen(_vsub(circle.center.to_tuple(), origin)) > 1.0e-9 * scale:
        return None
    normal = _vnormalize(circle.normal.to_tuple())
    cos_tilt = abs(_vdot(normal, z_dir))
    if cos_tilt < 0.5:
        return None
    y_dir = None
    if cos_tilt < 1.0 - 1.0e-12:
        x_dir = _vnormalize(_vsub(x_dir, _vscaled(normal, _vdot(x_dir, normal))))
        y_dir = _vnormalize(_vcross(normal, x_dir))
    rows = []
    for piece in pieces:
        if piece[0] == "line":
            rows.append({"kind": "line", "a": list(piece[1]), "b": list(piece[2])})
            continue
        _kind, c, n, x0, rho, ang = piece
        if not (rho > circle.radius and 0.0 < ang < 2.0 * math.pi):
            return None
        rows.append({
            "kind": "arc",
            "center": list(c),
            "normal": list(_vnormalize(n)),
            "x0": list(_vnormalize(x0)),
            "rho": float(rho),
            "angle": float(ang),
        })
    solid = {"kind": "tube", "radius": float(circle.radius), "x_dir": list(x_dir), "pieces": rows}
    if y_dir is not None:
        solid["y_dir"] = list(y_dir)
    return _Part(solid)


_TRUCK_NAMES.extend([
    "GeomType",
    "SortBy",
    "Keep",
    "split",
    "SlotOverall",
    "SlotCenterToCenter",
    "SlotCenterPoint",
    "SlotArc",
    "Bezier",
])


# ---------------------------------------------------------------------------
# build123d builder mode (`with BuildPart() as p:`), recorded as the same
# algebra rows: each object made inside a builder is placed at the active
# locations and combined into the builder's part with its mode. Only the
# outermost call of a wrapped verb takes part; verbs the door calls internally
# never reach the builder.


class Mode:
    """build123d ``Mode``: how an object made in a builder combines with it."""

    ADD = "union"
    SUBTRACT = "subtract"
    INTERSECT = "intersect"
    REPLACE = "replace"
    PRIVATE = "private"


_BUILDERS = []
_LOC_STACK = []
_BUILDER_DEPTH = [0]


def _identity_frame():
    return _Frame((0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))


def _as_location(value):
    if isinstance(value, _Frame):
        return value
    return Location(_point3(value))


def _current_locations():
    return _LOC_STACK[-1] if _LOC_STACK else [_identity_frame()]


def _place_at(loc, obj):
    if _Frame.IsIdentity(loc):
        return obj
    return loc * obj


def _combine(base, objs, mode):
    objs = [o for o in objs if o is not None]
    if not objs or mode == Mode.PRIVATE:
        return base
    if mode == Mode.REPLACE or (base is None and mode == Mode.ADD):
        base, objs = objs[0], objs[1:]
        return base.fuse(*objs) if objs else base
    if base is None:
        _refuse("a %s in an empty builder is not a kernel-engine row" % mode)
    if mode == Mode.ADD:
        return base.fuse(*objs)
    if mode == Mode.SUBTRACT:
        return base.cut(*objs)
    if mode == Mode.INTERSECT:
        return base.intersect(*objs)
    _refuse("builder mode %r is not a kernel-engine row" % (mode,))
    return base


class _Locations(list):
    """build123d ``Locations``/``GridLocations``/``PolarLocations``: a list of
    frames, also a context that composes them over the active locations."""

    def __enter__(self):
        outer = _current_locations()
        _LOC_STACK.append([o._compose_after(i) for o in outer for i in self])
        return self

    def __exit__(self, *exc):
        _LOC_STACK.pop()
        return False

    def __mul__(self, other):
        return [loc * other for loc in self]

    @property
    def locations(self):
        return list(self)

    @property
    def local_locations(self):
        return list(self)


def Locations(*pts):
    """build123d ``Locations(*points_or_frames)``."""
    flat = []
    for p in pts:
        if isinstance(p, (list, _Locations)) and p and not isinstance(p[0], (int, float)):
            flat.extend(_as_location(q) for q in p)
        else:
            flat.append(_as_location(p))
    return _Locations(flat)


def PolarLocations(radius, count, start_angle=0.0, angular_range=360.0, rotate=True,
                   endpoint=False):
    """build123d ``PolarLocations``: ``count`` frames on a circle in the XY
    plane, each turned to face outward when ``rotate``."""
    radius = _num(radius)
    count = int(count)
    if count < 1:
        raise ValueError("PolarLocations needs at least one location")
    span = count - 1 if (endpoint and count > 1) else count
    step = _num(angular_range) / span
    out = []
    for i in range(count):
        a = _num(start_angle) + i * step
        r = math.radians(a)
        pos = (radius * math.cos(r), radius * math.sin(r), 0.0)
        if rotate:
            out.append(Location(pos, (0.0, 0.0, a)))
        else:
            out.append(Location(pos))
    return _Locations(out)


def GridLocations(x_spacing, y_spacing, x_count, y_count, align=None):
    """build123d ``GridLocations`` (centered)."""
    if align is not None:
        aligns = align if isinstance(align, (tuple, list)) else (align, align)
        if any(a not in (None, Align.CENTER) for a in aligns):
            _refuse("a non-centered GridLocations is not a kernel-engine row")
    xs, ys = _num(x_spacing), _num(y_spacing)
    nx, ny = int(x_count), int(y_count)
    out = []
    for i in range(nx):
        for j in range(ny):
            out.append(Location(((i - (nx - 1) / 2.0) * xs, (j - (ny - 1) / 2.0) * ys, 0.0)))
    return _Locations(out)


class _Sketch:
    """The faces of a ``BuildSketch`` in creation order, each with its mode.

    A sketch extrudes as the same ordered boolean of the face prisms (a
    straight prism commutes with the planar boolean)."""

    def __init__(self, items=None):
        self.items = list(items or [])

    def _placed(self, loc):
        return _Sketch([(m, _place_at(loc, f)) for m, f in self.items])

    def faces(self):
        return [f for m, f in self.items if m == Mode.ADD]

    def __iter__(self):
        return iter(self.faces())

    def __len__(self):
        return len(self.items)


def _as_face(obj):
    if isinstance(obj, Wire):
        return Face(obj)
    return obj


class _Builder:
    def __init__(self, *workplanes, mode=Mode.ADD):
        self.mode = mode
        self.workplanes = [w for w in workplanes if w is not None] or [_identity_frame()]
        self.parent = None
        self._outer = [_identity_frame()]
        self._python_frame = None

    def __enter__(self):
        frame = sys._getframe(1)
        self._python_frame = frame
        active = _BUILDERS[-1] if _BUILDERS else None
        same_scope = active is not None and active._python_frame is frame
        self.parent = active if same_scope else None
        self._outer = _current_locations() if same_scope else [_identity_frame()]
        _BUILDERS.append(self)
        _LOC_STACK.append(self._base_locations())
        return self

    def __exit__(self, exc_type, *exc):
        _LOC_STACK.pop()
        _BUILDERS.pop()
        if exc_type is None:
            self._finish()
        return False


class BuildPart(_Builder):
    """build123d ``BuildPart``: a part built by objects made inside it."""

    def __init__(self, *workplanes, mode=Mode.ADD):
        super().__init__(*workplanes, mode=mode)
        self.part = None
        self.pending = []

    def _base_locations(self):
        return [o._compose_after(w) for o in self._outer for w in self.workplanes]

    def _take(self, obj, mode):
        placed = [_place_at(loc, obj) for loc in _current_locations()]
        self.part = _combine(self.part, placed, mode)

    def _finish(self):
        if isinstance(self.parent, BuildPart) and self.part is not None:
            self.parent.part = _combine(self.parent.part, [self.part], self.mode)

    def edges(self, *args):
        return self.part.edges(*args) if self.part is not None else []

    def faces(self, *args):
        return self.part.faces(*args) if self.part is not None else []

    def vertices(self, *args):
        return self.part.vertices(*args) if self.part is not None else []

    def solids(self, *args):
        return self.part.solids(*args) if self.part is not None else []


class BuildSketch(_Builder):
    """build123d ``BuildSketch``: planar faces in the sketch's local frame,
    placed on its planes (over the enclosing builder's locations)."""

    def __init__(self, *workplanes, mode=Mode.ADD):
        super().__init__(*workplanes, mode=mode)
        self.local = _Sketch()

    def _base_locations(self):
        return [_identity_frame()]

    def _take(self, obj, mode):
        face = _as_face(obj)
        for loc in _current_locations():
            self.local.items.append((mode, _place_at(loc, face)))

    @property
    def sketch_local(self):
        return self.local

    @property
    def sketch(self):
        planes = self.workplanes
        if isinstance(self.parent, BuildPart):
            planes = [o._compose_after(w) for o in self._outer for w in planes]
        out = _Sketch()
        for plane in planes:
            out.items.extend(self.local._placed(plane).items)
        return out

    def faces(self):
        return self.sketch.faces()

    def _finish(self):
        if isinstance(self.parent, BuildPart) and self.mode != Mode.PRIVATE:
            self.parent.pending.append(self.sketch)


def _active_builder():
    if _BUILDERS and _BUILDER_DEPTH[0] == 0:
        return _BUILDERS[-1]
    return None


def _builder_object(raw, kind):
    """Wrap a constructor so that, made directly inside a builder of ``kind``,
    the object joins that builder at the active locations."""

    def made(*args, mode=Mode.ADD, **kwargs):
        builder = _active_builder()
        _BUILDER_DEPTH[0] += 1
        try:
            obj = raw(*args, **kwargs)
        finally:
            _BUILDER_DEPTH[0] -= 1
        if isinstance(builder, kind):
            builder._take(obj, mode)
        return obj

    made.__name__ = raw.__name__
    made.__doc__ = raw.__doc__
    return made


def _extrude_sketch(sketch, amount, both, kwargs):
    part = None
    for m, face in sketch.items:
        prism = _raw_extrude(face, amount, both=both, **kwargs)
        part = _combine(part, [prism], m)
    if part is None:
        _refuse("an empty sketch extrusion is not a kernel-engine row")
    return part


def _builder_extrude(to_extrude=None, amount=None, both=False, mode=Mode.ADD, **kwargs):
    builder = _active_builder()
    _BUILDER_DEPTH[0] += 1
    try:
        if to_extrude is None:
            if not isinstance(builder, BuildPart) or not builder.pending:
                _refuse("extrude without a pending sketch is not a kernel-engine row")
            sketches, builder.pending = builder.pending, []
            parts = [_extrude_sketch(sk, amount, both, kwargs) for sk in sketches]
            result = _combine(None, parts, Mode.ADD)
        elif isinstance(to_extrude, BuildSketch):
            result = _extrude_sketch(to_extrude.sketch, amount, both, kwargs)
        elif isinstance(to_extrude, _Sketch):
            result = _extrude_sketch(to_extrude, amount, both, kwargs)
        elif isinstance(to_extrude, (list, tuple)):
            # Several faces (an offset whose neck split): their prisms as
            # one group of separate solids, as build123d returns them.
            prisms = [_raw_extrude(_as_face(f), amount, both=both, **kwargs) for f in to_extrude]
            result = prisms[0] if len(prisms) == 1 else Compound(children=prisms)
        else:
            # A closed Wire is build123d's polygon sketch: its planar face.
            result = _raw_extrude(_as_face(to_extrude), amount, both=both, **kwargs)
    finally:
        _BUILDER_DEPTH[0] -= 1
    if isinstance(builder, BuildPart):
        builder.part = _combine(builder.part, [result], mode)
    return result


def _builder_replacing(raw):
    """Wrap a verb that, inside a ``BuildPart``, replaces the builder's part
    with its result (``fillet``/``chamfer`` on the builder's own edges)."""

    def verb(*args, **kwargs):
        builder = _active_builder()
        _BUILDER_DEPTH[0] += 1
        try:
            result = raw(*args, **kwargs)
        finally:
            _BUILDER_DEPTH[0] -= 1
        if isinstance(builder, BuildPart) and builder.part is not None:
            builder.part = result
        return result

    verb.__name__ = raw.__name__
    verb.__doc__ = raw.__doc__
    return verb


def add(objects, rotation=None, clean=True, mode=Mode.ADD):
    """build123d ``add``: objects join the active builder at its locations."""
    builder = _active_builder()
    if builder is None:
        _refuse("add outside a builder is not a kernel-engine row")
    items = objects if isinstance(objects, (list, tuple)) else [objects]
    for obj in items:
        if isinstance(obj, BuildPart):
            obj = obj.part
        if isinstance(obj, BuildSketch):
            for m, face in obj.sketch.items:
                builder._take(face, m if mode == Mode.ADD else mode)
            continue
        builder._take(obj, mode)
    return objects


_raw_extrude = extrude
extrude = _builder_extrude
for _name in ("Box", "Cylinder", "Sphere", "Cone", "Torus"):
    globals()[_name] = _builder_object(globals()[_name], BuildPart)
for _name in (
    "Rectangle",
    "RectangleRounded",
    "Circle",
    "Ellipse",
    "Polygon",
    "RegularPolygon",
    "SlotOverall",
    "SlotCenterToCenter",
    "SlotCenterPoint",
    "SlotArc",
):
    if _name in globals():
        globals()[_name] = _builder_object(globals()[_name], BuildSketch)
fillet = _builder_replacing(fillet)
chamfer = _builder_replacing(chamfer)
del _name

def _move_shape_in_place(shape, delta):
    """Apply rigid motion ``delta`` to ``shape`` in place (joint mating)."""
    if shape is None or delta._is_identity():
        return shape
    if isinstance(shape, _Part):
        _locate_in_place(shape, delta)
    elif isinstance(shape, Compound):
        for leaf in shape._leaves():
            _move_shape_in_place(leaf, delta)
    elif isinstance(shape, _BooleanResult):
        placed = shape._placed(delta)
        shape._placement = placed._placement
    elif isinstance(shape, (_BlendRewriteResult, _ShellRewriteResult, _DirectEditResult)):
        placed = shape._placed(delta)
        shape._node_data = placed._node_data
    prev = getattr(shape, "_joint_delta", None)
    shape._joint_delta = delta if prev is None else delta._compose_after(prev)
    return shape


class RigidJoint:
    """build123d ``RigidJoint(label, to_part, joint_location)``."""

    def __init__(self, label, to_part=None, joint_location=None):
        self.label = label
        self.parent = to_part
        loc = joint_location if isinstance(joint_location, _Frame) else Location()
        d = getattr(to_part, "_joint_delta", None) if to_part is not None else None
        self.relative_location = d._inverse()._compose_after(loc) if d is not None else loc
        if to_part is not None:
            to_part.joints[label] = self

    @property
    def location(self):
        d = getattr(self.parent, "_joint_delta", None) if self.parent is not None else None
        if d is not None:
            return d._compose_after(self.relative_location)
        return self.relative_location

    def connect_to(self, other, **kwargs):
        target = self.location
        delta = target._compose_after(other.location._inverse())
        _move_shape_in_place(other.parent, delta)


class RevoluteJoint(RigidJoint):
    """build123d ``RevoluteJoint(label, to_part, axis=..., angular_range=...)``."""

    def __init__(
        self,
        label,
        to_part=None,
        axis=None,
        angular_range=None,
        joint_location=None,
    ):
        d = getattr(to_part, "_joint_delta", None) if to_part is not None else None
        if axis is not None:
            if isinstance(axis, Axis):
                ax_world = axis
            elif isinstance(axis, _Frame):
                ax_world = Axis(axis.o, axis.z_dir)
            else:
                ax_world = Axis(axis[0], axis[1])
            if d is not None:
                inv = d._inverse()
                rel_ax = Axis(
                    inv._map_point(ax_world.position.to_tuple()),
                    inv._map_dir(ax_world.direction.to_tuple()),
                )
            else:
                rel_ax = ax_world
            self.relative_axis = rel_ax
            loc = d._compose_after(rel_ax.location) if d is not None else rel_ax.location
        else:
            loc = joint_location if isinstance(joint_location, _Frame) else Location()
            rel_loc = d._inverse()._compose_after(loc) if d is not None else loc
            self.relative_axis = Axis(rel_loc.o, rel_loc.z_dir)
        self.axis = axis
        self.angular_range = angular_range
        super().__init__(label, to_part=to_part, joint_location=loc)

    def connect_to(self, other, angle=None, **kwargs):
        target = self.location
        if angle is not None and _num(angle) != 0.0:
            rot = _Frame(
                (0.0, 0.0, 0.0), *_rotz_columns(math.radians(_num(angle)))
            )
            target = target._compose_after(rot)
        delta = target._compose_after(other.location._inverse())
        _move_shape_in_place(other.parent, delta)


class LinearJoint(RigidJoint):
    """build123d ``LinearJoint(label, to_part, axis=..., linear_range=...)``."""

    def __init__(
        self,
        label,
        to_part=None,
        axis=None,
        linear_range=None,
        joint_location=None,
    ):
        d = getattr(to_part, "_joint_delta", None) if to_part is not None else None
        if axis is not None:
            if isinstance(axis, Axis):
                ax_world = axis
            elif isinstance(axis, _Frame):
                ax_world = Axis(axis.o, axis.z_dir)
            else:
                ax_world = Axis(axis[0], axis[1])
            if d is not None:
                inv = d._inverse()
                rel_ax = Axis(
                    inv._map_point(ax_world.position.to_tuple()),
                    inv._map_dir(ax_world.direction.to_tuple()),
                )
            else:
                rel_ax = ax_world
            self.relative_axis = rel_ax
            loc = d._compose_after(rel_ax.location) if d is not None else rel_ax.location
        else:
            loc = joint_location if isinstance(joint_location, _Frame) else Location()
            rel_loc = d._inverse()._compose_after(loc) if d is not None else loc
            self.relative_axis = Axis(rel_loc.o, rel_loc.z_dir)
        self.axis = axis
        self.linear_range = linear_range
        super().__init__(label, to_part=to_part, joint_location=loc)

    def connect_to(self, other, position=None, **kwargs):
        target = self.location
        if position is not None and _num(position) != 0.0:
            shift = _Frame(
                (0.0, 0.0, float(_num(position))),
                (1.0, 0.0, 0.0),
                (0.0, 1.0, 0.0),
                (0.0, 0.0, 1.0),
            )
            target = target._compose_after(shift)
        delta = target._compose_after(other.location._inverse())
        _move_shape_in_place(other.parent, delta)


def _submit_morph_rewrite(part, radius, mode):
    """C5 declarative morphological operator (``morph_open`` / ``morph_close``)
    over any realized solid, returning a ``_ShellRewriteResult`` that supports
    facts, GLB export, and downstream R2–R6 Boolean re-entry."""
    r = _num(radius)
    if not (isinstance(part, _Shape) and r > 0.0):
        _refuse(
            f"{mode} requires a realized solid and positive radius",
            code="E_UNSUPPORTED_ENVELOPE",
            verb=mode,
            carrier="morphology",
            phase="authoring",
        )
    node = {
        "shell_rewrite": {
            "base": part._node(),
            "thickness": float(r),
            "opening_faces": [],
            "mode": mode,
        }
    }
    if _T123D is not None and hasattr(_T123D, "bd_realize_facts"):
        _kernel_realize_facts(
            node,
            verb=mode,
            carrier="morphology",
            phase="admission",
            via="_submit_morph_rewrite",
        )
    return _ShellRewriteResult(node)


def variable_fillet(
    left, right, *, signs, fixed_idx, stations, seed, radius, corner=None
):
    """Build C3 canal sections on two parametric supports.

    Radius coefficients are in ascending powers of the fixed UV coordinate.
    Each section carries both support contacts and its characteristic circle.
    """
    request = dict(
        left=left,
        right=right,
        signs=signs,
        fixed_idx=fixed_idx,
        stations=stations,
        seed=seed,
        radius=radius,
        corner=corner,
    )
    return json.loads(_T123D.bd_variable_fillet(json.dumps(request, allow_nan=False)))


def faceted_solid(vertices, faces, nets=None, face_nets=None):
    """Realize a closed indexed boundary of outward-oriented faces, optionally
    carrying exact rational B-spline surface carriers on curved faces."""
    spec = dict(kind="polyhedron", vertices=vertices, faces=faces)
    if nets:
        spec["nets"] = nets
    if face_nets:
        spec["face_nets"] = face_nets
    return _Part(spec)


def brep_solid(vertices, faces, nets, face_nets):
    """Realize a closed B-rep solid with explicit rational B-spline surface
    carriers on curved faces."""
    return faceted_solid(vertices, faces, nets=nets, face_nets=face_nets)


def realize_accuracy(obj, surface_tol=0.01):
    """Evaluate adaptive curved-surface tessellation and return the end-to-end
    accuracy report (`fit`, `construction`, `tessellation`, `total_error`,
    `within_budget`, `grade`)."""
    tree = json.dumps(_kernel_node(obj._node()))
    return json.loads(_T123D.bd_realize_accuracy(tree, float(surface_tol)))


def morph_open(part, radius):
    """C5 declarative morphological opening: ``Open_r(M) = (M ⊖ B_r) ⊕ B_r``."""
    return _submit_morph_rewrite(part, radius, "morph_open")


def morph_close(part, radius):
    """C5 declarative morphological closing: ``Close_r(M) = (M ⊕ B_r) ⊖ B_r``."""
    return _submit_morph_rewrite(part, radius, "morph_close")


def _sweep_part_frame(part):
    """Extract `(origin, x_dir, y_dir, z_dir)` world frame of a placed `_Part`."""
    node = part._node()
    origin = [float(node.get("x", 0.0)), float(node.get("y", 0.0)), float(node.get("z", 0.0))]
    rot = node.get("rotation")
    if rot is not None:
        xd = [float(v) for v in rot["x_dir"]]
        yd = [float(v) for v in rot["y_dir"]]
    else:
        rz = math.radians(float(node.get("rz", 0.0)))
        c, s = math.cos(rz), math.sin(rz)
        xd = [c, s, 0.0]
        yd = [-s, c, 0.0]
    zd = [
        xd[1] * yd[2] - xd[2] * yd[1],
        xd[2] * yd[0] - xd[0] * yd[2],
        xd[0] * yd[1] - xd[1] * yd[0],
    ]
    return origin, xd, yd, zd


def _sweep_tool_from_part(tool):
    """Convert a `dict` or primitive `_Part` into a `SweepToolSpec` dictionary."""
    if isinstance(tool, Mapping):
        return dict(tool)
    if not isinstance(tool, _Part):
        raise TypeError(f"sweep_solid tool must be a Part or SweepToolSpec dict, got {type(tool)!r}")
    node = tool._node()
    solid = node.get("solid")
    if not isinstance(solid, Mapping):
        raise ValueError("sweep_solid tool has no solid specification")
    origin, xd, yd, zd = _sweep_part_frame(tool)
    kind = solid.get("kind")
    if kind == "sphere":
        return {"kind": "sphere", "center": origin, "radius": float(solid["radius"])}
    if kind == "box":
        return {
            "kind": "box",
            "center": origin,
            "half_extents": [
                0.5 * float(solid["length"]),
                0.5 * float(solid["width"]),
                0.5 * float(solid["height"]),
            ],
            "x_dir": xd,
            "y_dir": yd,
            "z_dir": zd,
        }
    if kind == "cylinder":
        ax_name = solid.get("axis", "z")
        ax = xd if ax_name == "x" else (yd if ax_name == "y" else zd)
        h = float(solid["height"])
        base = [origin[i] - 0.5 * h * ax[i] for i in range(3)]
        return {
            "kind": "cylinder",
            "origin": base,
            "axis": ax,
            "radius": float(solid["radius"]),
            "height": h,
        }
    if kind == "cone":
        h = float(solid["height"])
        base = [origin[i] - 0.5 * h * zd[i] for i in range(3)]
        return {
            "kind": "cone",
            "origin": base,
            "axis": zd,
            "r0": float(solid["bottom_radius"]),
            "r1": float(solid["top_radius"]),
            "height": h,
        }
    if kind == "torus":
        return {
            "kind": "torus",
            "center": origin,
            "axis": zd,
            "major_radius": float(solid["major"]),
            "minor_radius": float(solid["minor"]),
        }
    raise ValueError(f"sweep_solid does not support converting Part kind {kind!r}; pass SweepToolSpec dict")


def sweep_solid(tool, motion):
    """Exact grazing-envelope solid-swept volume (`SolidSpec::SolidSweep` Motion)."""
    tool_spec = _sweep_tool_from_part(tool)
    if not isinstance(motion, Mapping):
        raise TypeError("sweep_solid motion must be a SweepMotionSpec dict")
    return _Part(
        {
            "kind": "solid_sweep",
            "sweep": {
                "mode": "motion",
                "tool": tool_spec,
                "motion": dict(motion),
            },
        }
    )


def cnc_sweep(cutter, moves):
    """Exact 3-axis CNC cutter swept volume (`SolidSpec::SolidSweep` Cnc3Axis)."""
    if not isinstance(cutter, Mapping):
        raise TypeError("cnc_sweep cutter must be a CncCutterSpec dict")
    return _Part(
        {
            "kind": "solid_sweep",
            "sweep": {
                "mode": "cnc_3_axis",
                "cutter": dict(cutter),
                "moves": [dict(m) for m in moves],
            },
        }
    )


def cnc_5axis(passes):
    """Exact 5-axis CNC cutter swept volume (`SolidSpec::SolidSweep` Cnc5Axis)."""
    norm_passes = []
    for p in passes:
        if not isinstance(p, Mapping):
            raise TypeError("cnc_5axis pass must be a Cnc5AxisPassSpec dict")
        norm_passes.append(
            {
                "cutter": dict(p["cutter"]),
                "tip": [float(v) for v in p["tip"]],
                "tool_axis": [float(v) for v in p["tool_axis"]],
                "motion": dict(p["motion"]),
            }
        )
    return _Part(
        {
            "kind": "solid_sweep",
            "sweep": {
                "mode": "cnc_5_axis",
                "passes": norm_passes,
            },
        }
    )


def draft(profile, height, angle=0.0, both=False):
    """C5 ruled draft ergonomics: extrudes ``profile`` along its normal with
    taper/draft ``angle`` (degrees)."""
    return extrude(profile, amount=_num(height), both=both, taper=_num(angle))


_TRUCK_NAMES.extend([
    "variable_fillet",
    "faceted_solid",
    "brep_solid",
    "realize_accuracy",
    "move_faces",
    "offset_faces",
    "replace_faces",
    "Shell",
    "fill",
    "Mode",
    "BuildPart",
    "BuildSketch",
    "Locations",
    "PolarLocations",
    "GridLocations",
    "add",
    "RigidJoint",
    "RevoluteJoint",
    "LinearJoint",
])


def _build_truck_module():
    bd = types.ModuleType("bd")
    bd._IS_TRUCK_DOOR = True
    for name in _TRUCK_NAMES:
        value = globals()[name]
        setattr(bd, name, value)
    bd.Mode = Mode
    bd.__dict__["Box"] = Box

    def _unmapped_name(name):
        """PEP 562 module-level catch-all: a name the vocabulary table does
        not answer refuses TYPED (FHC-G7 metadata: E_UNMAPPED_NAME,
        phase authoring) instead of an untyped AttributeError -- the last
        untyped name axis, closed. The code table in marshal.rs and
        docs/REFUSALS.md is the registration point."""
        exc = _T123D.Refused(
            "'" + name + "' is not in the drop-in vocabulary - "
            "unknown-name typed refusal"
        )
        exc.payload = {"case": "unsupported_envelope", "envelope": "non_canonical_carrier"}
        exc.refusal_code = "E_UNMAPPED_NAME"
        exc.typed = True
        _augment_refusal(exc, verb=name, carrier="unmapped_name", phase="authoring")
        raise exc

    bd.__getattr__ = _unmapped_name
    bd.Edge.make_line = Edge.make_line
    bd.Edge.make_spline = Edge.make_spline
    return bd


def install_cadgen_alias() -> None:
    """Answer the corpus imports ``cadgen.build123d`` (and the placement helper
    ``cadgen.compound_from_instances``) with the genuine build123d package."""
    import build123d as real

    cadgen = types.ModuleType("cadgen")

    def occ_fillet(*args, **kwargs):
        from occ_variable_fillet import variable_fillet

        return variable_fillet(*args, **kwargs)

    def occ_loft(*sections, rails=None, centerline=None, **kwargs):
        if rails is None and centerline is None:
            return real.loft(*sections, **kwargs)
        if kwargs.get("closed"):
            raise ValueError("guided loft requires an open station chain")
        faces = [
            f for s in sections for f in (s if isinstance(s, (tuple, list)) else [s])
        ]
        profiles = []
        for face in faces:
            edges = face.outer_wire().order_edges()
            if face.inner_wires() or any(
                e.geom_type != real.GeomType.LINE for e in edges
            ):
                raise ValueError("guided loft requires polygon sections")
            profiles.append([tuple(e.position_at(0)) for e in edges])
        rings = _guided_rings(profiles, rails, centerline)
        return real.Solid.make_loft(
            [real.Wire.make_polygon(ring) for ring in rings], ruled=True
        )

    # Keep project extensions local to the corpus alias.
    facade = types.ModuleType("cadgen.build123d")
    facade.__dict__.update(vars(real))
    facade.variable_fillet = occ_fillet

    def occ_faceted_solid(vertices, faces, nets=None, face_nets=None):
        from OCP.BRep import BRep_Builder
        from OCP.BRepBuilderAPI import (
            BRepBuilderAPI_MakeShapeOnMesh,
            BRepBuilderAPI_MakeSolid,
        )
        from OCP.Poly import Poly_Triangle, Poly_Triangulation
        from OCP.TopAbs import TopAbs_FACE
        from OCP.TopExp import TopExp_Explorer
        from OCP.TopoDS import TopoDS_Shell
        from OCP.gp import gp_Pnt

        curved_uv = {b["face"]: b["loop_uv"] for b in (face_nets or ())}

        def _ear_clip_2d(poly, loop_ids):
            n = len(poly)
            if n <= 3:
                return [tuple(loop_ids)] if n == 3 else []
            area = sum(
                poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1]
                for i in range(n)
            )
            sign = 1.0 if area >= 0.0 else -1.0
            rem = list(range(n))
            tris = []
            guard = n * n
            while len(rem) > 3 and guard > 0:
                guard -= 1
                m = len(rem)
                clipped = False
                for k in range(m):
                    ia, ib, ic = rem[(k - 1) % m], rem[k], rem[(k + 1) % m]
                    a, b, c = poly[ia], poly[ib], poly[ic]
                    cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
                    if cross * sign <= 1e-14:
                        continue
                    inside = False
                    for j in rem:
                        if j in (ia, ib, ic):
                            continue
                        p = poly[j]
                        c1 = ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])) * sign
                        c2 = ((c[0] - b[0]) * (p[1] - b[1]) - (c[1] - b[1]) * (p[0] - b[0])) * sign
                        c3 = ((a[0] - c[0]) * (p[1] - c[1]) - (a[1] - c[1]) * (p[0] - c[0])) * sign
                        if c1 >= -1e-12 and c2 >= -1e-12 and c3 >= -1e-12:
                            inside = True
                            break
                    if not inside:
                        tris.append((loop_ids[ia], loop_ids[ib], loop_ids[ic]))
                        rem.pop(k)
                        clipped = True
                        break
                if not clipped:
                    break
            if len(rem) == 3:
                tris.append((loop_ids[rem[0]], loop_ids[rem[1]], loop_ids[rem[2]]))
            else:
                for k in range(1, len(rem) - 1):
                    tris.append((loop_ids[rem[0]], loop_ids[rem[k]], loop_ids[rem[k + 1]]))
            return tris

        all_tris = []
        for fi, face in enumerate(faces):
            if fi in curved_uv:
                all_tris.extend(_ear_clip_2d(curved_uv[fi], face))
            else:
                for b, c in zip(face[1:], face[2:]):
                    all_tris.append((face[0], b, c))

        mesh = Poly_Triangulation(len(vertices), len(all_tris), False)
        for i, point in enumerate(vertices, 1):
            mesh.SetNode(i, gp_Pnt(*point))
        for i, (a, b, c) in enumerate(all_tris, 1):
            mesh.SetTriangle(i, Poly_Triangle(a + 1, b + 1, c + 1))
        builder = BRepBuilderAPI_MakeShapeOnMesh(mesh)
        builder.Build()
        shell = TopoDS_Shell()
        topology = BRep_Builder()
        topology.MakeShell(shell)
        explorer = TopExp_Explorer(builder.Shape(), TopAbs_FACE)
        while explorer.More():
            topology.Add(shell, explorer.Current())
            explorer.Next()
        return real.Solid(BRepBuilderAPI_MakeSolid(shell).Solid())

    facade.faceted_solid = occ_faceted_solid
    facade.brep_solid = occ_faceted_solid
    facade.loft = occ_loft
    cadgen.build123d = facade
    cadgen.__path__ = []
    sys.modules["cadgen"] = cadgen

    def _compound_from_instances(name, instances):
        objs = []
        for prototype, location, instance_name in instances:
            placed = prototype.moved(location)
            placed.label = instance_name
            objs.append(placed)
        return real.Compound(obj=objs, children=objs, label=name)

    cadgen.compound_from_instances = _compound_from_instances


def _install_client_guard(tree_src: str) -> None:
    """Bind ``ClientGuardError`` into every loaded module under the tree root.

    The door defines the typed client-guard exception; the vendored row
    scripts raise it by name without importing the harness. A row module
    resolves the name at call time from its module globals, and the tree
    modules import their siblings at import time, so binding it on every
    module imported from ``tree_src`` before the entry runs is enough."""
    root = os.path.abspath(tree_src)
    for module in list(sys.modules.values()):
        path = getattr(module, "__file__", None)
        if not path:
            continue
        try:
            if os.path.commonpath([root, os.path.abspath(path)]) != root:
                continue
        except ValueError:
            continue
        module.ClientGuardError = ClientGuardError


def run_entry(tree_src: str, module: str, entry: str, args: list) -> object:
    """Import the corpus module and call its geometry entry, fresh per process."""
    sys.path.insert(0, tree_src)
    if ENGINE == "truck":
        # The kernel-engine regime: the alias installs the truck drop-in
        # module (bd_bridge over truck123d) instead of build123d.
        truck_bd = install_truck_alias()
    else:
        install_cadgen_alias()
    mod = importlib.import_module(module)
    _install_client_guard(tree_src)
    fn = getattr(mod, entry)
    result = fn(*args) if args else fn()
    if isinstance(result, list):
        # A corpus entry may return the model's parts as a list of groups (the
        # top-level Falcon wrapper wraps them in one Compound); wrap here so the
        # door always exports one shape.
        if ENGINE == "truck":
            result = truck_bd.Compound(obj=result, children=result, label=entry)
        else:
            import build123d as bd

            result = bd.Compound(obj=result, children=result, label=entry)
    return result


def _occ_leaf_volume(shape):
    """One representable OCC leaf's volume.

    The recorded reference oracle is build123d's default ``BRepGProp``
    non-adaptive Gauss measurement, which carries a deterministic relative
    bias on spline surfaces of revolution. Setting
    ``LOOK_REFERENCE_CONVERGED`` selects the adaptive ``Eps`` overload, whose
    converged value is the exact surface integral (the reference-hygiene
    re-record path; unset keeps every existing leaf byte-identical)."""
    if not os.environ.get("LOOK_REFERENCE_CONVERGED"):
        return shape.volume
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps

    props = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape.wrapped, props, 1.0e-10, False, False)
    return float(props.Mass())


def _occ_measure(obj):
    """The OCC-regime volume of a recorded construction tree, plus the count
    of leaves the OCC engine could not represent.

    A COMPOSITE row is a recorded tree of group/union operations (the Falcon
    Heavy assemblies are compounds of nested compound groups and parts). Its
    OCC oracle is evaluated OVER THE TREE as the sum of the per-leaf OCC
    volumes -- the recorded group semantics compose as union and a union of
    solids measures as the sum of the leaves. A nested
    ``build123d.Compound.volume`` measures only DIRECT solid children and so
    answers 0 for the nested groups these rows use; that is the absent-oracle
    defect this path closes. A leaf the OCC engine cannot measure is refused
    typed and skipped, and the caller records the partial volume -- never a
    silent zero. A single-solid row keeps the byte-identical ``obj.volume``.
    """
    if ENGINE == "truck":
        return obj.volume, 0
    try:
        leaves = list(obj.solids())
    except Exception:  # noqa: BLE001 - a shape with no solid selection
        leaves = []
    if not leaves or (len(leaves) == 1 and type(obj).__name__ != "Compound"):
        return _occ_leaf_volume(obj), 0
    total = 0.0
    refused = 0
    for leaf in leaves:
        try:
            total += _occ_leaf_volume(leaf)
        except Exception:  # noqa: BLE001 - a refused leaf is skipped typed
            refused += 1
    return total, refused


def _occ_volume(obj):
    """The OCC-regime volume of ``obj`` (the composite path's scalar form)."""
    return _occ_measure(obj)[0]


def geometry_facts(obj) -> dict:
    facts = {}
    timings = {}
    t0 = time.perf_counter()
    try:
        facts["solid_count"] = len(obj.solids())
    except Exception as exc:  # noqa: BLE001 - door reports, never crashes
        facts["solid_count"] = f"err:{type(exc).__name__}"
    timings["solids_ms"] = round((time.perf_counter() - t0) * 1000.0, 3)
    t0 = time.perf_counter()
    try:
        volume, refused = _occ_measure(obj)
        facts["volume"] = volume
        if refused:
            # The composite oracle's partial: the row records how many leaves
            # the OCC engine refused rather than a silent zero (Done-when 1).
            facts["volume_partial"] = refused
    except Exception as exc:  # noqa: BLE001
        facts["volume"] = f"err:{type(exc).__name__}"
    timings["volume_ms"] = round((time.perf_counter() - t0) * 1000.0, 3)
    t0 = time.perf_counter()
    try:
        bb = obj.bounding_box()
        mn = tuple(bb.min.to_tuple())
        mx = tuple(bb.max.to_tuple())
        facts["bbox"] = [list(mn), list(mx)]
        facts["diag"] = math.sqrt(sum((mx[i] - mn[i]) ** 2 for i in range(3)))
    except Exception as exc:  # noqa: BLE001
        facts["bbox"] = f"err:{type(exc).__name__}"
    timings["bbox_ms"] = round((time.perf_counter() - t0) * 1000.0, 3)
    facts["timings"] = timings
    return facts


def triangle_count(stl_path: str) -> int:
    with open(stl_path, "rb") as fh:
        header = fh.read(80)
        count = fh.read(4)
    if len(header) < 80 or len(count) < 4:
        return -1
    return struct.unpack("<I", count)[0]


# ---------------------------------------------------------------------------
# BC-SHIM-2 Part B: the real-task fixture dump tooling.
#
# Env-gated by `LOOK_DUMP_FIXTURES=<dir>`. A successful build writes into
# <dir>: `operands/` (one STL per top-level operand of the row's FIRST
# boolean op), `result.stl`, and `fixture.json` (schema bc_fixture_row.v1).
# The consumer contract reads ONLY fixture.json - never directory listings.
# The hook lives here (the shared export-path helper) so both engines call it;
# it is a pure additive path, so the flag-unset export stays byte-identical.
# ---------------------------------------------------------------------------


def _pyd_module_file():
    """The truck123d module the door process actually imported (post-import)."""
    module = sys.modules.get("truck123d")
    return getattr(module, "__file__", None) if module is not None else None


def _file_sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _pyd_sha256():
    module_file = _pyd_module_file()
    if module_file and os.path.isfile(module_file):
        return _file_sha256(module_file)
    return None


def _count_booleans(node):
    """BO-070 harness: the number of `{mode, a, b}` boolean ops in a recorded
    node tree. The census's verdict semantics key on it: a zero-boolean row's
    mesh is determined entirely by its constructive operators, so its result
    hash needs no operand comparison to be trusted."""
    sink = []
    try:
        _collect_booleans(node, sink)
    except Exception:  # noqa: BLE001 - a count must never fail the row
        pass
    return len(sink)


def _find_first_boolean(node):
    """The first `{mode, a, b}` boolean op in a recorded node tree (or None)."""
    if isinstance(node, dict):
        boolean = node.get("boolean")
        if isinstance(boolean, dict):
            return boolean
        group = node.get("group")
        if isinstance(group, list):
            for child in group:
                found = _find_first_boolean(child)
                if found is not None:
                    return found
    elif isinstance(node, list):
        for child in node:
            found = _find_first_boolean(child)
            if found is not None:
                return found
    return None


def _operand_name(node, index):
    part = node.get("part") if isinstance(node, dict) else None
    if isinstance(part, dict) and part.get("label"):
        return str(part["label"])
    return f"operand_{index}"


def _collect_booleans(node, sink):
    """BO-010: append EVERY `{mode, a, b}` boolean op in a recorded node tree to
    `sink`, in pre-order, descending into each operand so a boolean nested as an
    operand is covered too. The fixture dump must see every boolean, not just the
    first (`_find_first_boolean`'s shape, kept for the single-boolean callers)."""
    if isinstance(node, dict):
        boolean = node.get("boolean")
        if isinstance(boolean, dict):
            sink.append(boolean)
            _collect_booleans(boolean.get("a"), sink)
            _collect_booleans(boolean.get("b"), sink)
            return
        group = node.get("group")
        if isinstance(group, list):
            for child in group:
                _collect_booleans(child, sink)
    elif isinstance(node, list):
        for child in node:
            _collect_booleans(child, sink)


def _dump_fixture_row(obj, stl_path, deflection=None):
    """Write the fixture dir for one successful row when LOOK_DUMP_FIXTURES is
    set; return the recorded operand rows (or None when the flag is unset).

    BO-010: every boolean node contributes both operands, named `bool<i>_a` /
    `bool<i>_b` by their pre-order index, so the census record carries the
    operand hashes `not_built_check` compares for a multi-boolean row."""
    dump_dir = os.environ.get("LOOK_DUMP_FIXTURES")
    if not dump_dir:
        return None
    dump = Path(dump_dir)
    (dump / "operands").mkdir(parents=True, exist_ok=True)
    result_path = dump / "result.stl"
    shutil.copyfile(stl_path, result_path)
    result_sha = _file_sha256(result_path)
    operands = []
    booleans = []
    if ENGINE == "truck":
        _collect_booleans(obj._node(), booleans)
    for index, boolean in enumerate(booleans):
        for suffix in ("a", "b"):
            operand_node = boolean.get(suffix)
            name = f"bool{index}_{suffix}"
            file_name = f"{name}.stl"
            op_path = dump / "operands" / file_name
            try:
                _T123D.bd_stl(json.dumps(_kernel_node(operand_node)), str(op_path), deflection)
                operands.append({
                    "name": name,
                    "file": f"operands/{file_name}",
                    "sha256": _file_sha256(op_path),
                    "triangles": triangle_count(str(op_path)),
                })
            except Exception as exc:  # noqa: BLE001 - report, never fail the row
                operands.append({
                    "name": name,
                    "file": None,
                    "sha256": None,
                    "error": type(exc).__name__,
                })
    fixture = {
        "schema": "bc_fixture_row.v1",
        "row": os.environ.get("LOOK_FIXTURE_ROW"),
        "head": os.environ.get("LOOK_FIXTURE_HEAD"),
        "pyd_sha256": os.environ.get("LOOK_FIXTURE_PYD_SHA256") or _pyd_sha256(),
        "operands": operands,
        "result": {"file": "result.stl", "sha256": result_sha},
    }
    with open(dump / "fixture.json", "w", encoding="utf-8") as fh:
        json.dump(fixture, fh, indent=2)
    return fixture


# The `VolumeRow` serde form (numerator grid, weight grid, orientation sign);
# the real `bc_fixture.v1` patch dump needs the kernel-side hook, which is not
# landed, so the door emits the control points it can reach via the alias layer.
def _collect_control_points(node, sink):
    if isinstance(node, list):
        for item in node:
            _collect_control_points(item, sink)
        return
    if not isinstance(node, dict):
        return
    part = node.get("part")
    if isinstance(part, dict) and isinstance(part.get("solid"), dict):
        solid = part["solid"]
        if solid.get("kind") in ("section_prism", "loft", "lathe"):
            sink.append({"kind": solid.get("kind"), "solid": solid})
    group = node.get("group")
    if isinstance(group, list):
        for child in group:
            _collect_control_points(child, sink)
    boolean = node.get("boolean")
    if isinstance(boolean, dict):
        _collect_control_points(boolean.get("a"), sink)
        _collect_control_points(boolean.get("b"), sink)


def _patch_width(patch):
    points = []
    solid = patch.get("solid") or {}
    for edge in solid.get("profile") or []:
        if isinstance(edge, dict):
            points.extend(edge.get("points") or [])
    for section in solid.get("sections") or []:
        if isinstance(section, dict):
            points.extend(section.get("points") or [])
    xs = [p[0] for p in points if isinstance(p, (list, tuple)) and len(p) == 3]
    ys = [p[1] for p in points if isinstance(p, (list, tuple)) and len(p) == 3]
    if not xs:
        return 0.0
    return max(max(xs) - min(xs), max(ys) - min(ys))


def _dump_fixture_patches(obj, path):
    """Emit the `bc_fixture.v1` patch data reachable without kernel changes.

    Widest mirror-pair patches first. The kernel's granular VolumeRow dump hook
    is absent, so the fallback records the recorded sections' control points.
    """
    sink = []
    try:
        _collect_control_points(obj._node(), sink)
    except Exception:  # noqa: BLE001 - a dump must never fail the run
        sink = []
    sink.sort(key=_patch_width, reverse=True)
    payload = {
        "schema": "bc_fixture.v1",
        "engine": ENGINE,
        "format": "control_points_fallback",
        "note": ("kernel VolumeRow patch dump hook absent; recording the "
                 "sections' control points via the alias layer"),
        "patches": sink,
    }
    with open(path, "w", encoding="utf-8") as fh:
        json.dump(payload, fh, indent=2)
    return payload


def _finalize_record(record):
    """BC-SHIM-2: attach the optional never-refuse trace and the pyd assertion.

    Both are opt-in, so the unset record is byte-identical to the landed one."""
    if _never_refuse_active():
        record["op_trace"] = list(_OP_TRACE)
    if os.environ.get("LOOK_RECORD_PYD"):
        record["pyd_module_file"] = _pyd_module_file()
    return record



def _truck_export_stl(obj, stl_path: str, deflection=None) -> None:
    """Export one construction tree as a binary STL through the native
    executor (the truck regime's deterministic tessellation). `deflection`
    of None keeps the landed fixed-resolution deterministic fingerprint
    mesh bit-for-bit; a float requests chord-deflection-driven density."""
    if _REALIZE:
        _kernel_realize(obj._node())
    _T123D.bd_stl(json.dumps(_kernel_node(obj._node())), str(stl_path), deflection)


def _truck_export_glb(obj, glb_path: str, deflection=None, surface_tol=None) -> dict | None:
    """Export a colored GLB using the native review settings, --deflection, or
    an end-to-end surface_tol budget."""
    tree = json.dumps(_kernel_node(obj._node()))
    if _REALIZE:
        options = {}
        if deflection is not None:
            options["deflection"] = deflection
        if surface_tol is not None:
            options["surface_tol"] = surface_tol
        try:
            raw = _T123D.bd_realize_glb(tree, str(glb_path), **options)
            return json.loads(raw) if raw else None
        except BaseException as exc:
            if _is_kernel_refusal_exc(exc):
                _augment_refusal(exc, verb="export_glb")
            raise
    else:
        _T123D.bd_glb(tree, str(glb_path), 0.4 if deflection is None else deflection)
        return None


def _error_record(exc, module=None, entry=None):
    """Builds the ``ttc_door_run.v2`` error block for one refused/failed run.

    v1 consumers keep parsing: ``kind``, ``message`` and ``payload`` keep their
    exact shapes and literals; the v2 fields (``refusal_code``, ``typed``,
    ``verb``, ``carrier``, ``phase``, ``client_site``, ``known_gap``) are
    additive siblings. An untyped die-off class emits ``typed: false`` and no
    ``refusal_code`` (a register gap by definition).

    FHC-G5: when the failing exception is an untyped ``RuntimeError`` wrapper
    and a door-side probe recorded a swallowed typed refusal, the typed refusal
    is surfaced (the corpus builder's `is_valid_shape` swallow cannot hide it)
    and the wrapper is preserved verbatim under ``swallowed_wrapper``.

    C6-FIX-TYPED-DOOR: a client guard's ``ClientGuardError`` is marshaled with
    ``kind="ClientGuard"``, ``typed=true`` and its ``guard``/``payload`` fields
    preserved -- the client-side complement of the kernel's
    ``refusal_to_pyerr`` typing. Other exception types keep today's behavior.
    """
    is_client_guard = isinstance(exc, ClientGuardError)
    if is_client_guard:
        kind = "ClientGuard"
    elif _is_refused_exc(exc):
        kind = "Refused"
    elif _is_unresolved_exc(exc):
        kind = "Unresolved"
    else:
        kind = type(exc).__name__
    typed = kind in ("Refused", "Unresolved", "ClientGuard")
    swallowed_wrapper = None
    if not typed and kind == "RuntimeError" and _SWALLOWED_REFUSAL is not None:
        swallowed_wrapper = {"kind": kind, "message": str(exc)}
        exc = _SWALLOWED_REFUSAL
        is_client_guard = isinstance(exc, ClientGuardError)
        if is_client_guard:
            kind = "ClientGuard"
        elif _is_refused_exc(exc):
            kind = "Refused"
        elif _is_unresolved_exc(exc):
            kind = "Unresolved"
        else:
            kind = type(exc).__name__
        typed = kind in ("Refused", "Unresolved", "ClientGuard")
    payload = getattr(exc, "payload", None)
    error = {"kind": kind}
    if is_client_guard:
        error["typed"] = True
        guard = getattr(exc, "guard", None)
        if guard is not None:
            error["guard"] = guard
        if isinstance(payload, dict):
            error["payload"] = payload
        verb = _client_meta(exc, "verb")
        carrier = _client_meta(exc, "carrier")
        phase = _client_meta(exc, "phase") or "client_guard"
        if verb is not None:
            error["verb"] = verb
        if carrier is not None:
            error["carrier"] = carrier
        error["phase"] = phase
    elif typed:
        code = getattr(exc, "refusal_code", None)
        if code is None and isinstance(payload, dict):
            code = REFUSAL_CODES.get(payload.get("case"))
        error["refusal_code"] = code or REFUSAL_CODES["unsupported_envelope"]
        error["typed"] = True
        verb = _client_meta(exc, "verb")
        carrier = _client_meta(exc, "carrier")
        phase = _client_meta(exc, "phase")
        if phase is None and isinstance(payload, dict):
            phase = REFUSAL_PHASES.get(payload.get("case"))
        if verb is not None:
            error["verb"] = verb
        if carrier is not None:
            error["carrier"] = carrier
        if phase is not None:
            error["phase"] = phase
    else:
        error["typed"] = False
    if swallowed_wrapper is not None:
        error["swallowed_wrapper"] = swallowed_wrapper
    via = _client_meta(exc, "call_site", "client_site_via")
    site = {}
    if module is not None:
        site["module"] = module
    if via is not None:
        site["via"] = via
    elif entry is not None:
        site["via"] = entry
    if site:
        error["client_site"] = site
    error["message"] = str(exc)
    if not is_client_guard and payload is not None:
        error["payload"] = payload
    if typed and not is_client_guard:
        gap = _known_gap(error.get("refusal_code"), error.get("verb"),
                         error.get("carrier"))
        if gap is not None:
            error["known_gap"] = gap
    return error


def main() -> int:
    argv = list(sys.argv[1:])
    global ENGINE
    # Owner directive 2026-09-14: 120 s is the acceptable performance ceiling
    # for one corpus row; anything above it is a CEILING verdict booking a
    # faster solver, and the timeout must leave a call-stack dump behind so
    # the slow path is diagnosable instead of silent. Set
    # LOOK_DOOR_STACKDUMP=<path> to enable (the census driver sets it).
    stackdump = os.environ.get("LOOK_DOOR_STACKDUMP")
    ceiling_s = float(os.environ.get("LOOK_DOOR_TIMEOUT", "120"))
    if stackdump:
        fh_dump = open(stackdump, "w", encoding="utf-8")
        faulthandler.dump_traceback_later(ceiling_s, exit=True, file=fh_dump)
    if len(argv) >= 2 and argv[0] == "--engine":
        ENGINE = argv[1]
        argv = argv[2:]
    if len(argv) < 5:
        record = {
            "schema": "ttc_door_run.v2",
            "door_version": DOOR_VERSION,
            "ok": False,
            "error": {
                "kind": "UsageError",
                "typed": False,
                "message": "need tree module entry args stl",
            },
        }
        json.dump(_finalize_record(record), sys.stdout, indent=2)
        return 1
    tree_src = argv[0]
    module = argv[1]
    entry = argv[2]
    args = json.loads(argv[3])
    stl_path = argv[4]
    glb_path = None
    deflection = None
    if "--glb" in argv:
        i = argv.index("--glb")
        glb_path = argv[i + 1]
        del argv[i : i + 2]
    if "--deflection" in argv:
        i = argv.index("--deflection")
        deflection = float(argv[i + 1])
        del argv[i : i + 2]
    patches_path = None
    if "--dump-fixture-patches" in argv:
        i = argv.index("--dump-fixture-patches")
        patches_path = argv[i + 1]
        del argv[i : i + 2]
    door_version = TRUCK_DOOR_VERSION if ENGINE == "truck" else DOOR_VERSION

    t0 = time.time()
    try:
        obj = run_entry(tree_src, module, entry, args)
    except Exception as exc:  # noqa: BLE001 - the door reports typed failure
        record = {
            "schema": "ttc_door_run.v2",
            "door_version": door_version,
            "engine": ENGINE,
            "ok": False,
            "entry": entry,
            "module": module,
            "error": _error_record(exc, module=module, entry=entry),
        }
        json.dump(_finalize_record(record), sys.stdout, indent=2)
        return 1

    built = time.time() - t0
    facts = geometry_facts(obj)
    diag = float(facts.get("diag") or 1.0)
    tolerance = max(diag * 2.0e-4, 0.01)
    try:
        if ENGINE == "truck":
            _truck_export_stl(obj, stl_path, deflection)
            if glb_path:
                _truck_export_glb(obj, glb_path, deflection)
            # BO-070 fixture path (LOOK_DUMP_NODES=<path>): the returned
            # object's recorded node JSON, for real-geometry cargo
            # fixtures (rule 7). Additive, truck engine only, env-gated.
            dump_nodes = os.environ.get("LOOK_DUMP_NODES")
            if dump_nodes:
                with open(dump_nodes, "w", encoding="utf-8") as fh:
                    json.dump(obj._node(), fh, indent=1)
        else:
            import build123d as bd

            bd.export_stl(obj, stl_path, tolerance=tolerance, angular_tolerance=0.5)
    except Exception as exc:  # noqa: BLE001 - a refused export is a typed verdict
        record = {
            "schema": "ttc_door_run.v2",
            "door_version": door_version,
            "engine": ENGINE,
            "ok": False,
            "entry": entry,
            "module": module,
            "error": _error_record(exc, module=module, entry=entry),
        }
        json.dump(_finalize_record(record), sys.stdout, indent=2)
        return 1

    # BC-SHIM-2 Part B: the fixture dump rides the shared export path, after a
    # successful build, and is entirely env-gated (no-op when unset).
    fixture = _dump_fixture_row(obj, stl_path, deflection)
    if patches_path:
        try:
            _dump_fixture_patches(obj, patches_path)
        except Exception as exc:  # noqa: BLE001 - a dump must never fail the row
            pass

    record = {
        "schema": "ttc_door_run.v2",
        "door_version": door_version,
        "engine": ENGINE,
        "ok": True,
        "entry": entry,
        "module": module,
        "type": type(obj).__name__,
        "build_seconds": round(built, 3),
        # The OCC regime has no recorded node tree; its row is constructed
        # directly by OCC, so there is no door-side boolean node to count.
        "boolean_count": (
            _count_booleans(obj._node()) if ENGINE == "truck" else 0
        ),
        "facts": facts,
        "stl": {
            "path": os.path.basename(stl_path),
            "triangles": triangle_count(stl_path),
        },
    }
    if fixture is not None:
        record["fixture"] = fixture
        record["operands"] = fixture["operands"]
        record["stl_sha256"] = fixture["result"]["sha256"]
    if stackdump:
        try:
            faulthandler.cancel_dump_traceback_later()
        except Exception:  # noqa: BLE001 - watchdog already fired or absent
            pass
    json.dump(_finalize_record(record), sys.stdout, indent=2)
    return 0


if __name__ == "__main__":
    sys.exit(main())
