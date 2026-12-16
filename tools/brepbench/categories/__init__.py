"""Dynamic category shard registry and lazy builder dispatch for 612 BRepBench cases.

Category implementation modules live at ``tools/brepbench/categories/<category>.py``
and may expose builders in any of these clean-room forms:

1. Module-level ``BUILDERS: Mapping[str, Callable[[Any, Mapping[str, float]], Any]]``
   mapping ``"<category>/<slug>"`` (or ``"<slug>"``) to a builder function.
2. Module-level ``CASES: Sequence[BRepBenchCase]`` (each item having ``case_id``
   and ``builder`` attributes).
3. Module-level ``get_builders() -> Mapping[str, Callable]`` function.
4. Decorating builder functions with ``@case_builder("<category>/<slug>")``.

``W6-BB3``..``W6-BB5`` can populate category modules independently without
editing ``tools/brepbench/cases.py``, ``catalog_612.json``, or ``run.py``.
"""

from __future__ import annotations

import importlib
import importlib.util
import json
from pathlib import Path
from types import ModuleType
from typing import Any, Callable, Mapping, Sequence

CATALOG_612_PATH = Path(__file__).resolve().parents[1] / "catalog_612.json"

ALL_CATEGORIES: tuple[str, ...] = (
    "boolean",
    "chamfer",
    "cnc",
    "draft",
    "edit",
    "feature",
    "fill",
    "fillet",
    "geometry",
    "integration",
    "loft",
    "nurbs",
    "offset",
    "parts",
    "primitives",
    "scale",
    "shell",
    "singular",
    "spline",
    "sweep",
    "swept",
    "tangent",
    "thicken",
)

BuilderFn = Callable[[Any, Mapping[str, float]], Any]

_CATALOG_CACHE: dict[Path, dict[str, Any]] = {}
_CATALOG_BY_ID_CACHE: dict[Path, dict[str, dict[str, Any]]] = {}
_CATEGORY_MODULE_CACHE: dict[str, ModuleType | None] = {}
_CATEGORY_BUILDERS_CACHE: dict[str, dict[str, BuilderFn]] = {}
_REGISTERED_BUILDERS: dict[str, dict[str, BuilderFn]] = {}


def clear_registry_caches() -> None:
    """Clear cached catalog and category module/builder lookups."""
    _CATALOG_CACHE.clear()
    _CATALOG_BY_ID_CACHE.clear()
    _CATEGORY_MODULE_CACHE.clear()
    _CATEGORY_BUILDERS_CACHE.clear()


def load_catalog(path: Path | None = None) -> dict[str, Any]:
    """Load ``catalog_612.json`` (cached by resolved path)."""
    target = (path or CATALOG_612_PATH).resolve()
    if target not in _CATALOG_CACHE:
        data = json.loads(target.read_text(encoding="utf-8"))
        _CATALOG_CACHE[target] = data
        _CATALOG_BY_ID_CACHE[target] = {row["case_id"]: row for row in data.get("cases", ())}
    return _CATALOG_CACHE[target]


def catalog_entries_by_id(path: Path | None = None) -> dict[str, dict[str, Any]]:
    """Return ``{case_id: metadata_entry}`` from ``catalog_612.json``."""
    target = (path or CATALOG_612_PATH).resolve()
    load_catalog(target)
    return _CATALOG_BY_ID_CACHE[target]


def get_catalog_entry(case_id: str, path: Path | None = None) -> dict[str, Any] | None:
    """Return a single catalog metadata dict or ``None`` if not present."""
    return catalog_entries_by_id(path).get(case_id)


def iter_catalog_entries(
    *,
    category: str | None = None,
    classification: str | None = None,
    path: Path | None = None,
) -> list[dict[str, Any]]:
    """Return catalog entries filtered optionally by ``category`` and/or ``classification``."""
    cases = load_catalog(path).get("cases", ())
    out: list[dict[str, Any]] = []
    for row in cases:
        if category is not None and row.get("category") != category:
            continue
        if classification is not None and row.get("classification") != classification:
            continue
        out.append(row)
    return out


def _normalize_case_key(category: str, key: str) -> str:
    return key if "/" in key else f"{category}/{key}"


def register_category_builders(category: str, builders: Mapping[str, BuilderFn]) -> None:
    """Explicitly register builders for ``category``."""
    bucket = _REGISTERED_BUILDERS.setdefault(category, {})
    for key, fn in builders.items():
        bucket[_normalize_case_key(category, key)] = fn
    _CATEGORY_BUILDERS_CACHE.pop(category, None)


def case_builder(case_id: str) -> Callable[[BuilderFn], BuilderFn]:
    """Decorator registering a builder function under ``case_id`` (``<category>/<slug>``)."""
    if "/" not in case_id:
        raise ValueError(f"case_builder expects '<category>/<slug>', got {case_id!r}")
    category = case_id.split("/", 1)[0]

    def _decorator(fn: BuilderFn) -> BuilderFn:
        register_category_builders(category, {case_id: fn})
        return fn

    return _decorator


def list_authored_categories() -> list[str]:
    """Return sorted category names that have an authored ``<category>.py`` file."""
    here = Path(__file__).resolve().parent
    return sorted(
        p.stem
        for p in here.glob("*.py")
        if p.stem != "__init__" and not p.stem.startswith("_")
    )


def load_category_module(category: str) -> ModuleType | None:
    """Lazily import ``tools.brepbench.categories.<category>`` if authored, else ``None``."""
    if category in _CATEGORY_MODULE_CACHE:
        return _CATEGORY_MODULE_CACHE[category]

    mod_name = f"{__name__}.{category}"
    spec = importlib.util.find_spec(mod_name)
    if spec is None:
        _CATEGORY_MODULE_CACHE[category] = None
        return None
    mod = importlib.import_module(mod_name)
    _CATEGORY_MODULE_CACHE[category] = mod
    return mod


def _extract_builders_from_module(category: str, mod: ModuleType) -> dict[str, BuilderFn]:
    found: dict[str, BuilderFn] = {}

    raw_builders = getattr(mod, "BUILDERS", None)
    if isinstance(raw_builders, Mapping):
        for key, fn in raw_builders.items():
            if callable(fn):
                found[_normalize_case_key(category, str(key))] = fn

    get_fn = getattr(mod, "get_builders", None)
    if callable(get_fn):
        dynamic = get_fn()
        if isinstance(dynamic, Mapping):
            for key, fn in dynamic.items():
                if callable(fn):
                    found[_normalize_case_key(category, str(key))] = fn

    raw_cases = getattr(mod, "CASES", None)
    if isinstance(raw_cases, Sequence) and not isinstance(raw_cases, (str, bytes)):
        for item in raw_cases:
            cid = getattr(item, "case_id", None)
            fn = getattr(item, "builder", None)
            if isinstance(cid, str) and callable(fn):
                found[_normalize_case_key(category, cid)] = fn

    return found


def get_category_builders(category: str) -> dict[str, BuilderFn]:
    """Return ``{case_id: builder_fn}`` for ``category`` from module + explicit registrations."""
    if category in _CATEGORY_BUILDERS_CACHE:
        return dict(_CATEGORY_BUILDERS_CACHE[category])

    merged: dict[str, BuilderFn] = {}
    mod = load_category_module(category)
    if mod is not None:
        merged.update(_extract_builders_from_module(category, mod))
    if category in _REGISTERED_BUILDERS:
        merged.update(_REGISTERED_BUILDERS[category])

    _CATEGORY_BUILDERS_CACHE[category] = merged
    return dict(merged)


def get_case_builder(case_id: str) -> BuilderFn | None:
    """Lazily resolve a builder callable for ``case_id`` from its category module."""
    if "/" not in case_id:
        return None
    category = case_id.split("/", 1)[0]
    return get_category_builders(category).get(case_id)


def _classification_to_outcome(classification: str) -> str:
    if classification == "analytic_surpass":
        return "analytic_only"
    if classification == "refused_r6":
        return "refused_r6"
    if classification in ("refused_by_design", "pending_authoring"):
        return "refused_by_design"
    return "ok"


def _make_pending_builder(case_id: str, category: str, classification: str, reason: str) -> BuilderFn:
    def _stub(_bd: Any, _params: Mapping[str, float]) -> Any:
        raise NotImplementedError(
            f"{case_id} ({classification}: {reason}) has no builder registered in "
            f"tools.brepbench.categories.{category}"
        )

    return _stub


def resolve_catalog_case(case_id: str, *, path: Path | None = None) -> Any:
    """Construct a ``BRepBenchCase`` for any ``case_id`` in ``catalog_612.json``.

    Lazily dispatches to ``tools.brepbench.categories.<category>`` when authored;
    otherwise supplies a clean ``NotImplementedError`` stub so runners emit a typed
    ``RefusalUnsupported``.
    """
    from tools.brepbench.cases import BRepBenchCase, ParamSpec

    entry = get_catalog_entry(case_id, path=path)
    if entry is None:
        raise KeyError(f"Unknown BRepBench catalog case_id: {case_id!r}")

    category = str(entry["category"])
    classification = str(entry["classification"])
    cls_reason = str(entry.get("classification_reason") or classification)
    builder = get_case_builder(case_id)
    if builder is None:
        builder = _make_pending_builder(case_id, category, classification, cls_reason)

    raw_specs = entry.get("param_specs") or {}
    param_specs = {
        pname: ParamSpec(
            default=float(raw_specs[pname]["default"]),
            min_val=float(raw_specs[pname]["min_at_default"]),
            max_val=float(raw_specs[pname]["max_at_default"]),
        )
        for pname in entry.get("param_order", ())
        if pname in raw_specs
    }

    stratum = entry.get("stratum") or entry["category_stratum"]
    return BRepBenchCase(
        case_id=case_id,
        stratum=str(stratum),
        builder=builder,
        description=str(entry.get("title") or entry.get("prose_summary") or case_id),
        param_specs=param_specs,
        expected_outcome=_classification_to_outcome(classification),
        topology_exact=False,
        is_solid_grow_shrink=False,
    )
