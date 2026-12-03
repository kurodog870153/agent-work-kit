"""Verify Host simulation's generated JSON Schema wire assertions without CLI fixtures."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "release"))
from host_simulation import check_contract, check_wire_value


class HostSimulationSchemaTests(unittest.TestCase):
    def contract(self):
        return {
            "contract_id": "projected-records",
            "schema": {
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "array",
                "items": {"$ref": "#/$defs/Record"},
                "$defs": {
                    "Record": {
                        "type": "object", "required": ["id", "version"], "additionalProperties": False,
                        "properties": {
                            "id": {"type": "string", "pattern": "^[a-z0-9-]+$"},
                            "version": {"type": "integer", "minimum": 1},
                            "items": {"type": "array", "items": {"$ref": "#/$defs/Item"}},
                            "state": {"anyOf": [{"enum": ["passed", "failed"]}, {"type": "null"}]},
                        },
                    },
                    "Item": {"oneOf": [
                        {"type": "object", "required": ["kind", "id"], "additionalProperties": False,
                         "properties": {"kind": {"const": "task"}, "id": {"type": "string"}}},
                        {"type": "object", "required": ["kind"], "additionalProperties": False,
                         "properties": {"kind": {"const": "discussion"}}},
                    ]},
                },
            },
        }

    def test_empty_and_projected_array_with_local_refs_and_nullable_fields(self):
        contract = self.contract()
        check_contract(contract)
        for value in ([], [{"id": "t-1", "version": 1}],
                      [{"id": "t-1", "version": 2, "state": None, "items": []}],
                      [{"id": "t-1", "version": 2, "state": "passed",
                        "items": [{"kind": "task", "id": "t-2"}, {"kind": "discussion"}]}]):
            with self.subTest(value=value):
                check_wire_value(contract, value)

    def test_missing_identity_wrong_types_invalid_variant_and_unknown_fields(self):
        contract = self.contract()
        for value in ({}, [{"id": "t-1"}], [{"id": "t-1", "version": True}],
                      [{"id": "t-1", "version": 0}], [{"id": "T 1", "version": 1}],
                      [{"id": "t-1", "version": 1, "state": "unknown"}],
                      [{"id": "t-1", "version": 1, "items": [{"kind": "task"}]}],
                      [{"id": "t-1", "version": 1, "items": [{"kind": "discussion", "id": "extra"}]}],
                      [{"id": "t-1", "version": 1, "extra": "unexpected"}]):
            with self.subTest(value=value), self.assertRaisesRegex(AssertionError, "wire schema mismatch"):
                check_wire_value(contract, value)

    def test_missing_and_external_references_even_in_unused_definitions(self):
        for ref in ("#/$defs/Missing", "https://example.invalid/schema"):
            contract = self.contract()
            contract["schema"]["$defs"]["Unused"] = {"$ref": ref}
            with self.subTest(ref=ref), self.assertRaises(AssertionError):
                check_contract(contract)

    def test_recursive_record_and_standard_const_semantics(self):
        contract = {"contract_id": "recursive", "schema": {
            "$defs": {"Node": {"type": "object", "properties": {"next": {"anyOf": [
                {"$ref": "#/$defs/Node"}, {"type": "null"}]}}}},
            "$ref": "#/$defs/Node"}}
        check_wire_value(contract, {"next": {"next": None}})
        with self.assertRaises(AssertionError):
            check_wire_value(contract, {"next": 3})
        with self.assertRaises(AssertionError):
            check_wire_value({"contract_id": "const", "schema": {"const": 1}}, True)

    def test_unknown_keyword_is_not_silently_ignored(self):
        contract = self.contract()
        contract["schema"]["unexpectedValidation"] = True
        with self.assertRaisesRegex(AssertionError, "unsupported schema keywords"):
            check_contract(contract)


if __name__ == "__main__":
    unittest.main()
