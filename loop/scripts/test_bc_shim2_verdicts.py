"""BC-SHIM-2 unit smoke: the C4 verdict vocabulary and the stable counters.

Plain ``unittest``. Run directly::

    python loop/scripts/test_bc_shim2_verdicts.py

Covers every verdict class, in particular the new ``not_built`` (a synthetic
run record whose result hash equals an operand hash) and
``constructed_with_notes``, plus the proof that the stable-counters exclusion
list ignores the new ``not_built_check`` / ``ledger_notes`` keys.
"""

from __future__ import annotations

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import census_row_driver as driver


def make_run(**overrides):
    record = {
        "door_ok": True,
        "hit_ceiling": False,
        "counters": {"solid_count": 1, "emit_us": 12.0},
        "facts": {"solid_count": 1},
        "result_stl_sha256": "result-hash",
        "operands": [{"name": "op0", "sha256": "operand-hash"}],
        "ledger_notes": None,
        "op_trace": None,
        "door_refusal_payload": {},
    }
    record.update(overrides)
    return record


class VerdictVocabularyTest(unittest.TestCase):
    def test_constructed(self):
        derived = driver.derive_verdict(make_run(), [make_run()], {})
        self.assertEqual(derived["verdict"], "constructed")
        self.assertEqual(derived["not_built_check"]["match"], False)

    def test_constructed_with_notes(self):
        notes = ["p2:float_decided", "snap:canonical"]
        derived = driver.derive_verdict(
            make_run(ledger_notes=notes), [make_run(ledger_notes=notes)], {}
        )
        self.assertEqual(derived["verdict"], "constructed_with_notes")
        self.assertEqual(derived["ledger_notes"], notes)

    def test_not_built(self):
        record = make_run(
            result_stl_sha256="same-hash",
            operands=[{"name": "skin", "sha256": "same-hash"}],
        )
        derived = driver.derive_verdict(record, [record], {})
        self.assertEqual(derived["verdict"], "not_built")
        check = derived["not_built_check"]
        self.assertTrue(check["match"])
        self.assertEqual(check["result_sha256"], "same-hash")
        self.assertEqual(check["operands"], ["same-hash"])

    def test_not_built_from_fixture_fallback(self):
        record = make_run(
            result_stl_sha256="skin-hash",
            operands=None,
            fixture={"operands": [{"name": "skin", "sha256": "skin-hash"}]},
        )
        derived = driver.derive_verdict(record, [record], {})
        self.assertEqual(derived["verdict"], "not_built")

    def test_refused_payload_fields(self):
        record = make_run(
            door_ok=False,
            door_refusal_payload={
                "refusal_code": "E_EMPTY",
                "typed": True,
                "verb": "cut",
                "carrier": "boolean_result",
                "payload": {"case": "empty"},
                "client_site": {"module": "lib.foo", "via": "_loft_stack"},
            },
        )
        derived = driver.derive_verdict(record, [record], {})
        self.assertEqual(derived["verdict"], "refused")
        self.assertEqual(derived["refusal_property"], {"case": "empty"})
        self.assertEqual(
            derived["refusal_where"], {"module": "lib.foo", "via": "_loft_stack"}
        )

    def test_refused_absent_fields_ok(self):
        derived = driver.derive_verdict(make_run(door_ok=False), [], {})
        self.assertEqual(derived["verdict"], "refused")
        self.assertIsNone(derived["refusal_property"])
        self.assertIsNone(derived["refusal_where"])

    def test_ceiling(self):
        record = make_run(door_ok=None, hit_ceiling=True)
        derived = driver.derive_verdict(record, [record], {})
        self.assertEqual(derived["verdict"], "ceiling")

    def test_nondeterministic(self):
        first = make_run(counters={"solid_count": 1})
        second = make_run(counters={"solid_count": 2})
        derived = driver.derive_verdict(first, [second], {})
        self.assertEqual(derived["verdict"], "nondeterministic")

    def test_facts_mismatch(self):
        reference = {"facts": {"solid_count": 7}}
        derived = driver.derive_verdict(make_run(), [make_run()], reference)
        self.assertEqual(derived["verdict"], "facts_mismatch")

    def test_not_built_wins_over_facts_mismatch(self):
        record = make_run(
            result_stl_sha256="same-hash",
            operands=[{"name": "skin", "sha256": "same-hash"}],
            facts={"solid_count": 1},
        )
        reference = {"facts": {"solid_count": 99}}
        derived = driver.derive_verdict(record, [record], reference)
        self.assertEqual(derived["verdict"], "not_built")

    def test_exact_vocabulary_names(self):
        names = {
            "constructed",
            "constructed_with_notes",
            "not_built",
            "refused",
            "ceiling",
            "nondeterministic",
            "facts_mismatch",
        }
        produced = {
            driver.derive_verdict(make_run(), [make_run()], {})["verdict"],
            driver.derive_verdict(make_run(ledger_notes=["x"]), [make_run(ledger_notes=["x"])], {})["verdict"],
            driver.derive_verdict(
                make_run(result_stl_sha256="h", operands=[{"sha256": "h"}]),
                [make_run(result_stl_sha256="h", operands=[{"sha256": "h"}])],
                {},
            )["verdict"],
            driver.derive_verdict(make_run(door_ok=False), [], {})["verdict"],
            driver.derive_verdict(make_run(door_ok=None, hit_ceiling=True), [], {})["verdict"],
            driver.derive_verdict(make_run(counters={"a": 1}), [make_run(counters={"a": 2})], {})["verdict"],
            driver.derive_verdict(make_run(), [make_run()], {"facts": {"solid_count": 9}})["verdict"],
        }
        self.assertEqual(produced, names)


class StableCountersTest(unittest.TestCase):
    def test_new_keys_excluded(self):
        left = {
            "counters": {
                "solid_count": 3,
                "not_built_check": {"match": True, "result_sha256": "a"},
                "ledger_notes": ["float", "snap"],
                "emit_us": 1.0,
            }
        }
        right = {
            "counters": {
                "solid_count": 3,
                "not_built_check": {"match": False, "result_sha256": "b"},
                "ledger_notes": ["different"],
                "emit_us": 999.0,
            }
        }
        self.assertEqual(driver.stable_counters(left), driver.stable_counters(right))
        self.assertEqual(driver.stable_counters(left), {"solid_count": 3})

    def test_new_keys_carry_no_weight(self):
        first = make_run(
            counters={"solid_count": 2, "not_built_check": {"match": True}}
        )
        second = make_run(
            counters={"solid_count": 2, "not_built_check": {"match": False}}
        )
        derived = driver.derive_verdict(first, [second], {})
        self.assertEqual(derived["verdict"], "constructed")

    def test_real_counter_still_compared(self):
        first = make_run(counters={"solid_count": 2})
        second = make_run(counters={"solid_count": 5})
        derived = driver.derive_verdict(first, [second], {})
        self.assertEqual(derived["verdict"], "nondeterministic")


class NotBuiltCheckTest(unittest.TestCase):
    def test_no_operands_is_undecided(self):
        check = driver.not_built_check(make_run(operands=[]))
        self.assertIsNone(check["match"])

    def test_result_hash_match(self):
        check = driver.not_built_check(
            make_run(result_stl_sha256="x", operands=[{"sha256": "x"}])
        )
        self.assertTrue(check["match"])

    def test_result_hash_miss(self):
        check = driver.not_built_check(
            make_run(result_stl_sha256="x", operands=[{"sha256": "y"}])
        )
        self.assertFalse(check["match"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
