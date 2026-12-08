"""Record executed scenarios and derive requirements from the executable definitions."""

import ast
import inspect
import sys
import textwrap
from types import ModuleType

from .cli import check

def scenario_evidence(evidence, case, turns, calls, checks):
    """Record explicit scripted interaction and observed CLI outcomes, not model inference."""
    cases = evidence.setdefault("host_capability_scenarios", {})
    check(case not in cases, f"duplicate Host scenario: {case}")
    cases[case] = {
        "scripted_turns": turns,
        "observed_cli": sorted({f"{command}: exit {code}" for command, code in calls}),
        "assertions": checks,
        "status": "passed",
    }
    print(f"[PASS] Host Simulation {case}", file=sys.stderr)

def _called_function(expression, namespace):
    if isinstance(expression, ast.Name):
        return namespace.get(expression.id)
    if isinstance(expression, ast.Attribute):
        owner = _called_function(expression.value, namespace)
        if isinstance(owner, ModuleType):
            return vars(owner).get(expression.attr)
    return None


def scenario_names(entry):
    pending = [entry]
    visited, names = set(), set()
    while pending:
        function = pending.pop()
        if function in visited:
            continue
        visited.add(function)
        tree = ast.parse(textwrap.dedent(inspect.getsource(function)))
        for node in ast.walk(tree):
            if not isinstance(node, ast.Call):
                continue
            target = _called_function(node.func, function.__globals__)
            if target is scenario_evidence:
                if (len(node.args) < 2 or not isinstance(node.args[1], ast.Constant)
                        or not isinstance(node.args[1].value, str) or not node.args[1].value):
                    raise ValueError("scenario names must be literal at the execution site")
                names.add(node.args[1].value)
            elif (inspect.isfunction(target) and target is not scenario_names
                  and (target.__module__ == __package__
                       or target.__module__.startswith(__package__ + "."))):
                pending.append(target)
    if not names:
        raise ValueError("no executable scenarios")
    return names
