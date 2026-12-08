"""Verify that Host simulation checks typed payloads independently."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
from host_simulation.cli import response_id, typed_value


class HostSimulationWireTests(unittest.TestCase):
    def test_typed_wire_keeps_values_and_requires_expected_identity(self):
        expected = response_id("work", ("task", "get"))
        data = [{"id": "t-1", "version": 1, "specification": {"criteria": []}}]
        body = {"status": "ok", "data": {"schema": "work-task-get-response", "value": data}}
        self.assertEqual(typed_value(body, "data", expected), data)
        for invalid in (
            {"status": "ok", "data": data},
            {"status": "ok", "data": {"schema": "work-discussion-get-response", "value": data}},
            {"status": "ok", "data": {"schema": expected}},
            {**body, "error": None},
            {**body, "status": "error"},
        ):
            with self.subTest(invalid=invalid), self.assertRaises(AssertionError):
                typed_value(invalid, "data", expected)

    def test_error_has_its_own_typed_payload(self):
        error = {"reason": "not_found", "message": "Task missing"}
        body = {"status": "error", "error": {"schema": "work-error-response", "value": error}}
        self.assertEqual(typed_value(body, "error", "work-error-response"), error)
        with self.assertRaises(AssertionError):
            typed_value(body, "error", "skill-error-response")


if __name__ == "__main__":
    unittest.main()
