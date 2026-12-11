"""Required evidence follows actual scenario calls across modules."""

import sys
import unittest
from pathlib import Path
from types import FunctionType, ModuleType

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "release"))
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "ci"))
from host_simulation.evidence import scenario_evidence as record, scenario_names
from host_simulation.simulation import required_scenario_names
from strict_validation_evidence import complete_capability_scenarios


peer = ModuleType("host_simulation.scenarios.peer")


def first():
    record({}, "first", [], [], [])
    peer.same_name()
    external()


def second():
    peer_record({}, "second", [], [], [])
    back()


first.__name__ = "same_name"
# The second function resolves aliases only from the peer module's globals.
peer.peer_record = record
peer.back = first
peer.same_name = FunctionType(second.__code__, vars(peer), "same_name")
first.__module__ = "host_simulation.scenarios.first"


def external():
    record({}, "external", [], [], [])


def nonliteral(case):
    record({}, case, [], [], [])


def no_scenario():
    return None


class ScenarioEvidenceTests(unittest.TestCase):
    def test_module_aliases_same_name_cycle_and_external_scope(self):
        self.assertEqual(scenario_names(first), {"first", "second"})

    def test_rejects_nonliteral_and_missing_scenarios(self):
        with self.assertRaisesRegex(ValueError, "must be literal"):
            scenario_names(nonliteral)
        with self.assertRaisesRegex(ValueError, "no executable scenarios"):
            scenario_names(no_scenario)

    def test_gate_requires_all_and_only_the_executed_scope(self):
        binary = required_scenario_names("binary")
        installed = required_scenario_names("installed")
        self.assertEqual(installed, {"installed_runtime"})
        self.assertFalse(binary & installed)
        self.assertIn("reassess_material_changes", binary)
        self.assertIn("public_cli_boundary", binary)
        valid = {"status": "passed", "scripted_turns": ["turn"],
                 "observed_cli": ["work status: exit 0"], "assertions": ["asserted"]}
        evidence = {"host_capability_scenarios": {name: valid for name in binary}}
        self.assertTrue(complete_capability_scenarios(evidence, "binary"))
        self.assertFalse(complete_capability_scenarios(evidence, "installed"))
        evidence["host_capability_scenarios"]["unexpected"] = valid
        self.assertFalse(complete_capability_scenarios(evidence, "binary"))
        evidence["host_capability_scenarios"].pop("unexpected")
        evidence["host_capability_scenarios"].pop("reassess_material_changes")
        self.assertFalse(complete_capability_scenarios(evidence, "binary"))
