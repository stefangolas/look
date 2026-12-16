"""Clean-room BRepBench builders for the ``integration`` category (8 cases)."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]

DEFAULT_INTEGRATION_SPECS_DIR = Path("/tmp/brep-bench-specs/cases/integration")

STEP_FIXTURE_FILES: dict[str, str] = {
    "integration/benchy": "benchy.step.gz",
    "integration/ctc-03-metric-enclosure": "ctc-03-metric-enclosure.step.gz",
    "integration/nist-ctc-01": "nist-ctc-01.step.gz",
    "integration/nist-ctc-02": "nist-ctc-02.step.gz",
    "integration/nist-ctc-03": "nist-ctc-03.step.gz",
    "integration/nist-ctc-04": "nist-ctc-04.step.gz",
    "integration/nist-ctc-05": "nist-ctc-05.step.gz",
}


class StepFixture:
    """External STEP-fixture reference shape executed via ``truck123d.bd_import_step``."""

    def __init__(self, case_id: str, step_gz_path: Path) -> None:
        self.case_id = case_id
        self.step_gz_path = Path(step_gz_path)

    def _node(self) -> dict[str, Any]:
        return {
            "kind": "step_fixture",
            "case_id": self.case_id,
            "step_gz_path": str(self.step_gz_path),
        }


def resolve_step_fixture_path(
    case_id: str,
    *,
    env: Mapping[str, str] | None = None,
) -> Path | None:
    """Resolve ``<name>.step.gz`` under ``BREP_BENCH_SPECS_DIR`` or the default specs dir."""
    filename = STEP_FIXTURE_FILES.get(case_id)
    if filename is None:
        return None
    source_env = os.environ if env is None else env
    specs_raw = source_env.get("BREP_BENCH_SPECS_DIR", "").strip()
    if specs_raw:
        base = Path(specs_raw)
        candidates = (
            base / "cases" / "integration" / filename,
            base / "integration" / filename,
            base / filename,
        )
    else:
        candidates = (DEFAULT_INTEGRATION_SPECS_DIR / filename,)
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    return None


def _refuse_integration(taxon: str, case_id: str, detail: str) -> BuilderFn:
    def _builder(_bd: Any, _p: Mapping[str, float]) -> Any:
        raise NotImplementedError(f"{taxon} (refused_by_design): {case_id} ({detail})")

    return _builder


def _make_step_fixture_builder(case_id: str) -> BuilderFn:
    filename = STEP_FIXTURE_FILES[case_id]

    def _builder(_bd: Any, _p: Mapping[str, float]) -> StepFixture:
        path = resolve_step_fixture_path(case_id)
        if path is None:
            raise NotImplementedError(
                f"reference_step_only (refused_by_design): {case_id} "
                f"({filename} not found in BREP_BENCH_SPECS_DIR or {DEFAULT_INTEGRATION_SPECS_DIR})"
            )
        return StepFixture(case_id=case_id, step_gz_path=path)

    return _builder


BUILDERS: dict[str, BuilderFn] = {
    "integration/benchy": _make_step_fixture_builder("integration/benchy"),
    "integration/ctc-03-metric-enclosure": _make_step_fixture_builder("integration/ctc-03-metric-enclosure"),
    "integration/nist-ctc-01": _make_step_fixture_builder("integration/nist-ctc-01"),
    "integration/nist-ctc-02": _make_step_fixture_builder("integration/nist-ctc-02"),
    "integration/nist-ctc-03": _make_step_fixture_builder("integration/nist-ctc-03"),
    "integration/nist-ctc-04": _make_step_fixture_builder("integration/nist-ctc-04"),
    "integration/nist-ctc-05": _make_step_fixture_builder("integration/nist-ctc-05"),
    "integration/utah-teapot": _refuse_integration(
        "unsupported_bezier_patch_brep",
        "integration/utah-teapot",
        "4-solid union of 32 bicubic Bezier patches with curved caps, coplanar contact, and point contact is unverified",
    ),
}
