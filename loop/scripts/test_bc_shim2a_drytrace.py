"""BC-SHIM-2A unit smoke: the authoring-layer dry trace.

Plain ``unittest``. Run directly::

    python loop/scripts/test_bc_shim2a_drytrace.py

The trace is an AUTHORING-LAYER fact: with ``LOOK_DRY_TRACE=1`` the alias
records every op at its call site and short-circuits the boolean verbs to a
typed skip marker, so a row whose first boolean would hang the kernel funnel
still enumerates its ops. This smoke proves:

(i)   a mini-script through the alias records every op, including booleans
      downstream of markers;
(ii)  the trace survives ``mirror`` and ``group`` composition;
(iii) ``is_valid_shape(marker)`` is True and recorded;
(iv)  with the env unset the behavior is unchanged (no trace, the normal
      boolean construction row, never a skip marker).
"""

from __future__ import annotations

import importlib.util
import os
import sys
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DOOR_PATH = REPO / "corpus" / "ttc" / "door.py"


def load_door(name):
    """Load ``door.py`` as a standalone module (it has no relative imports)."""
    spec = importlib.util.spec_from_file_location(name, str(DOOR_PATH))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


door = load_door("door_bc_shim2a")


class DryTraceTest(unittest.TestCase):
    def setUp(self):
        # The env is read at call time; start each case from a clean trace.
        door._OP_TRACE.clear()
        door._T123D = None
        self.addCleanup(door._OP_TRACE.clear)
        self.addCleanup(os.environ.pop, "LOOK_DRY_TRACE", None)

    def _arm(self):
        os.environ["LOOK_DRY_TRACE"] = "1"

    def test_i_records_every_op_including_marker_booleans(self):
        self._arm()
        bd = door._build_truck_module()
        a = bd.Box(1.0, 1.0, 1.0)
        b = bd.Box(2.0, 2.0, 2.0)

        cut = a - b
        self.assertEqual(type(cut).__name__, "_SkipMarker")
        self.assertEqual(cut.verb, "cut")

        # A second boolean consumes the marker: it is still recorded, and the
        # marker appears in the declared arg types.
        downstream = cut - b
        self.assertEqual(type(downstream).__name__, "_SkipMarker")

        verbs = [entry["verb"] for entry in door._OP_TRACE]
        self.assertIn("cut", verbs)

        first_cut = next(
            entry for entry in door._OP_TRACE
            if entry["verb"] == "cut"
            and entry["arg_types"] == ["_Part(box)", "_Part(box)"]
        )
        self.assertEqual(first_cut["call_site_module"], __name__)
        self.assertGreaterEqual(first_cut["call_depth"], 1)

        marker_ops = [
            entry for entry in door._OP_TRACE
            if entry["arg_types"] and entry["arg_types"][0] == "skip_marker"
        ]
        self.assertTrue(marker_ops, "no op recorded the marker in arg_types")
        self.assertIn(
            "skip_marker",
            next(e for e in door._OP_TRACE
                 if e["verb"] == "cut" and e["arg_types"][0] == "skip_marker")["arg_types"],
        )
        self.assertGreaterEqual(len(verbs), 2)

    def test_ii_trace_survives_mirror_and_group(self):
        self._arm()
        bd = door._build_truck_module()
        shape = bd.Box(1.0, 1.0, 1.0)

        mirrored = bd.mirror(shape, about=bd.Plane.XZ)
        self.assertEqual(type(mirrored).__name__, "_Part")
        grouped = bd.Compound(children=[shape, mirrored])
        self.assertEqual(type(grouped).__name__, "Compound")

        verbs = [entry["verb"] for entry in door._OP_TRACE]
        self.assertIn("mirror", verbs)
        self.assertIn("group", verbs)
        mirror_entry = next(e for e in door._OP_TRACE if e["verb"] == "mirror")
        self.assertEqual(mirror_entry["arg_types"], ["_Part(box)"])
        group_entry = next(e for e in door._OP_TRACE if e["verb"] == "group")
        self.assertTrue(group_entry["arg_types"][1].startswith("["))

    def test_iii_is_valid_shape_of_marker_true_and_recorded(self):
        self._arm()
        bd = door._build_truck_module()
        marker = bd.Box(1.0, 1.0, 1.0) - bd.Box(2.0, 2.0, 2.0)
        self.assertEqual(type(marker).__name__, "_SkipMarker")

        self.assertTrue(door.is_valid_shape(marker))
        # The corpus's own rule reads the marker's declared positive volume, so
        # the tub's `is_valid_shape(cut)` gate does not abort the trace.
        self.assertTrue(marker.is_valid)
        self.assertGreater(marker.volume, 0.0)
        self.assertTrue(any(
            entry["verb"] == "is_valid_shape" for entry in door._OP_TRACE
        ))

    def test_iv_env_unset_is_untraced_and_dispatches_real(self):
        os.environ.pop("LOOK_DRY_TRACE", None)
        door._OP_TRACE.clear()
        self.assertFalse(door._dry_trace_active())

        # A real kernel dispatch needs the native bridge; when the staged (or
        # stdlib) truck123d is importable the boolean is measured by the kernel
        # and returns the normal construction row. Otherwise this case stays
        # hermetic: the alias-free boolean row proves no marker and no trace.
        try:
            door.install_truck_alias()
        except Exception as exc:  # noqa: BLE001 - no native module: stay hermetic
            self.skipTest("truck123d not importable: %s" % exc)

        bd = door._build_truck_module()
        a = bd.Box(1.0, 1.0, 1.0)
        b = bd.Box(0.5, 0.5, 0.5)
        result = a - b

        # The normal measured boolean row, never a skip marker; and no
        # authoring-layer trace is produced.
        self.assertEqual(type(result).__name__, "_BooleanResult")
        self.assertEqual(door._OP_TRACE, [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
