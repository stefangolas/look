"""BC-105 unit smoke: the swallowed-refusal skip-marker instrument.

Plain ``unittest``. Run from the repository root::

    python -m unittest loop.scripts.test_bc105_instrument -v

The never-refuse dry trace answers a boolean with a typed ``_SkipMarker``
instead of the kernel construct it would otherwise dispatch. Before BC-105 the
marker was mute: the construct refusal a door-side probe already swallowed (the
FHC-G5 ``_SWALLOWED_REFUSAL`` slot) was discarded, and a later placement of the
marker TypeErrored naming only the marker's own type. This smoke proves the
instrument:

(i)   a marker built with a swallowed refusal carries
      ``{verb, refusal_code, refusal_message, client_site}``;
(ii)  the op_trace entry for the marker-producing op carries the same payload;
(iii) placing that marker raises a TypeError whose message quotes the refusal;
(iv)  with no refusal swallowed the marker and message are unchanged.
"""

from __future__ import annotations

import importlib.util
import os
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


door = load_door("door_bc105_instrument")


class Refused(Exception):
    """A stand-in for ``truck123d.Refused`` (hermetic: no native module).

    The class NAME is load-bearing: the door's FHC-G5 slot records a refusal by
    ``type(exc).__name__ in ("Refused", "Unresolved")``.
    """

    def __init__(self, message):
        super().__init__(message)
        self.payload = None
        self.refusal_code = None
        self.typed = True


class _StubTruck:
    Refused = Refused


class MarkerInstrumentTest(unittest.TestCase):
    REFUSAL_MESSAGE = "BC-105 forced construct refusal"

    def setUp(self):
        door._OP_TRACE.clear()
        door._SWALLOWED_REFUSAL = None
        door._T123D = None
        self.addCleanup(door._OP_TRACE.clear)
        self.addCleanup(os.environ.pop, "LOOK_DRY_TRACE", None)
        self.addCleanup(setattr, door, "_SWALLOWED_REFUSAL", None)
        self.addCleanup(setattr, door, "_T123D", None)

    def _arm(self):
        os.environ["LOOK_DRY_TRACE"] = "1"

    def _swallow_a_construct_refusal(self):
        """Force a typed construct refusal and swallow it (FHC-G5 slot)."""
        door._T123D = _StubTruck
        with self.assertRaises(Refused) as caught:
            door._refuse(
                self.REFUSAL_MESSAGE,
                code="E_NOT_A_KERNEL_ROW",
                verb="cut",
                carrier="boolean_operand",
                phase="admission",
            )
        swallowed = caught.exception
        door._T123D = None
        door._record_swallowed_refusal(swallowed)
        return swallowed

    def test_i_marker_carries_the_swallowed_refusal_payload(self):
        self._arm()
        self._swallow_a_construct_refusal()
        bd = door._build_truck_module()

        marker = bd.Box(1.0, 1.0, 1.0) - bd.Box(2.0, 2.0, 2.0)
        self.assertEqual(type(marker).__name__, "_SkipMarker")
        self.assertIsNotNone(marker.refusal)
        self.assertEqual(
            set(marker.refusal),
            {"verb", "refusal_code", "refusal_message", "client_site"},
        )
        self.assertEqual(marker.refusal["verb"], "cut")
        self.assertEqual(marker.refusal["refusal_code"], "E_NOT_A_KERNEL_ROW")
        self.assertEqual(marker.refusal["refusal_message"], self.REFUSAL_MESSAGE)
        self.assertEqual(
            marker.refusal["client_site"], "_swallow_a_construct_refusal"
        )

    def test_ii_op_trace_entry_carries_the_same_payload(self):
        self._arm()
        self._swallow_a_construct_refusal()
        bd = door._build_truck_module()

        marker = bd.Box(1.0, 1.0, 1.0) - bd.Box(2.0, 2.0, 2.0)
        self.assertIsNotNone(marker.refusal)
        cut_entries = [e for e in door._OP_TRACE if e.get("verb") == "cut"]
        self.assertTrue(cut_entries)
        traced = cut_entries[-1]
        self.assertEqual(traced["arg_types"], ["_Part(box)", "_Part(box)"])
        self.assertIsNotNone(traced.get("refusal"))
        self.assertEqual(traced.get("refusal"), marker.refusal)

    def test_iii_placement_error_quotes_the_swallowed_refusal(self):
        self._arm()
        self._swallow_a_construct_refusal()
        bd = door._build_truck_module()

        marker = bd.Box(1.0, 1.0, 1.0) - bd.Box(2.0, 2.0, 2.0)
        with self.assertRaises(TypeError) as caught:
            bd.Pos(0.0, 0.0, 0.0) * marker
        message = str(caught.exception)
        self.assertIn("E_NOT_A_KERNEL_ROW", message)
        self.assertIn(self.REFUSAL_MESSAGE, message)

    def test_iv_without_a_swallowed_refusal_the_marker_is_mute(self):
        self._arm()
        bd = door._build_truck_module()

        marker = bd.Box(1.0, 1.0, 1.0) - bd.Box(2.0, 2.0, 2.0)
        self.assertIsNone(marker.refusal)
        cut_entry = next(
            e for e in door._OP_TRACE
            if e.get("verb") == "cut" and e.get("arg_types")
        )
        self.assertNotIn("refusal", cut_entry)
        with self.assertRaises(TypeError) as caught:
            bd.Pos(0.0, 0.0, 0.0) * marker
        message = str(caught.exception)
        self.assertIn("cannot place a _SkipMarker with Pos(", message)
        self.assertNotIn("swallowed", message)


if __name__ == "__main__":
    unittest.main(verbosity=2)
