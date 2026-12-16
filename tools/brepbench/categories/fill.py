"""Clean-room BRepBench builders for the ``fill`` category (2 cases)."""

from __future__ import annotations

from typing import Any, Callable, Mapping

BuilderFn = Callable[[Any, Mapping[str, float]], Any]


def _build_coons_block(
    bd: Any,
    top_edges: tuple[Any, Any, Any, Any],
    heights: tuple[float, float, float, float],
) -> Any:
    e_y0, e_x10, e_y10, e_x0 = top_edges
    h00, h10, h11, h01 = heights
    b_y0 = bd.Edge.make_line((0.0, 0.0, 0.0), (10.0, 0.0, 0.0))
    b_x10 = bd.Edge.make_line((10.0, 0.0, 0.0), (10.0, 10.0, 0.0))
    b_y10 = bd.Edge.make_line((10.0, 10.0, 0.0), (0.0, 10.0, 0.0))
    b_x0 = bd.Edge.make_line((0.0, 10.0, 0.0), (0.0, 0.0, 0.0))
    v_00 = bd.Edge.make_line((0.0, 0.0, 0.0), (0.0, 0.0, h00))
    v_10 = bd.Edge.make_line((10.0, 0.0, 0.0), (10.0, 0.0, h10))
    v_11 = bd.Edge.make_line((10.0, 10.0, 0.0), (10.0, 10.0, h11))
    v_01 = bd.Edge.make_line((0.0, 10.0, 0.0), (0.0, 10.0, h01))

    faces = [
        bd.Face.make_surface_patch([b_y0, b_x10, b_y10, b_x0]),
        bd.Face.make_surface_patch([b_y0, v_10, e_y0, v_00]),
        bd.Face.make_surface_patch([b_x10, v_11, e_x10, v_10]),
        bd.Face.make_surface_patch([b_y10, v_01, e_y10, v_11]),
        bd.Face.make_surface_patch([b_x0, v_00, e_x0, v_01]),
        bd.Face.make_surface_patch([e_y0, e_x10, e_y10, e_x0]),
    ]
    return bd.Solid(bd.Shell(faces))


def _build_coons_patch_of_four_lines(bd: Any, _p: Mapping[str, float]) -> Any:
    top_edges = (
        bd.Edge.make_line((0.0, 0.0, 5.0), (10.0, 0.0, 5.0)),
        bd.Edge.make_line((10.0, 0.0, 5.0), (10.0, 10.0, 15.0)),
        bd.Edge.make_line((10.0, 10.0, 15.0), (0.0, 10.0, 5.0)),
        bd.Edge.make_line((0.0, 10.0, 5.0), (0.0, 0.0, 5.0)),
    )
    return _build_coons_block(bd, top_edges, (5.0, 5.0, 15.0, 5.0))


def _build_coons_patch_of_four_parabolas(bd: Any, _p: Mapping[str, float]) -> Any:
    top_edges = (
        bd.Bezier((0.0, 0.0, 10.0), (5.0, 0.0, 14.0), (10.0, 0.0, 10.0)),
        bd.Bezier((10.0, 0.0, 10.0), (10.0, 5.0, 6.0), (10.0, 10.0, 10.0)),
        bd.Bezier((10.0, 10.0, 10.0), (5.0, 10.0, 6.0), (0.0, 10.0, 10.0)),
        bd.Bezier((0.0, 10.0, 10.0), (0.0, 5.0, 14.0), (0.0, 0.0, 10.0)),
    )
    return _build_coons_block(bd, top_edges, (10.0, 10.0, 10.0, 10.0))


BUILDERS: dict[str, BuilderFn] = {
    "fill/coons-patch-of-four-lines": _build_coons_patch_of_four_lines,
    "fill/coons-patch-of-four-parabolas": _build_coons_patch_of_four_parabolas,
}
