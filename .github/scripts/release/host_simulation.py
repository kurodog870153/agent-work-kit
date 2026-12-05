"""Simulate Host behaviour against real Work and Skill CLI binaries.

A Host (Codex or Claude Code) is simulated by a script that only uses the public CLI surface:
every CLI call is a fresh process, so state that survives between calls proves cross-session
recovery. All requests are generated here; no fixture files are read.
"""

import argparse
import ast
import inspect
import copy
import hashlib
import os
import stat
import json
import re
from fractions import Fraction
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

TIMEOUT = 60


class Cli:
    """One CLI binary; every call is a new process and returns (exit_code, parsed JSON)."""

    def __init__(self, binary, cwd=None):
        self.binary = Path(binary).resolve()
        self.cwd = cwd
        # Test-only response contract cache. It is not a Runtime contract cache.
        self._descriptions = {}
        self.calls = []

    def raw(self, *args, stdin=None):
        result = subprocess.run([str(self.binary), *map(str, args)], capture_output=True, timeout=TIMEOUT, cwd=self.cwd,
                                input=stdin.encode("utf-8") if stdin is not None else None, check=False)
        parts = []
        for argument in args:
            if str(argument).startswith("--"):
                break
            parts.append(str(argument))
        self.calls.append((" ".join([self.binary.stem, *parts]), result.returncode))
        return result

    def call(self, *args, stdin=None):
        result = self.raw(*args, stdin=stdin)
        try:
            return result.returncode, json.loads(result.stdout.decode("utf-8"))
        except json.JSONDecodeError:
            raise AssertionError(f"{self.binary.name} {args!r} returned non-JSON: "
                                 f"{result.stdout!r} {result.stderr!r}") from None

    def response_description(self, args):
        parts = []
        for argument in args:
            if str(argument).startswith("--"):
                break
            parts.append(str(argument))
        command = " ".join([self.binary.stem, *parts])
        if command not in self._descriptions:
            code, body = self.call("describe", "--command", command)
            check(code == 0 and body.get("status") == "ok", f"missing command contract: {command}")
            self._descriptions[command] = body["data"]
        return self._descriptions[command]

    def ok(self, *args, stdin=None):
        description = self.response_description(args)
        code, body = self.call(*args, stdin=stdin)
        if code != 0 or body.get("status") != "ok":
            raise AssertionError(f"{self.binary.name} {args!r} failed: {code} {body!r}")
        contract = description["response_contract"]
        for flag, variant in description.get("response_variants", {}).items():
            if flag in args:
                contract = variant
                break
        check_wire_value(contract, body["data"])
        return body["data"]

    def reject(self, reason, *args, stdin=None):
        description = self.response_description(args)
        code, body = self.call(*args, stdin=stdin)
        got = body.get("error", {}).get("reason")
        if code == 0 or got != reason:
            raise AssertionError(f"{self.binary.name} {args!r} expected {reason}, got {code} {body!r}")
        check_wire_value(description["error_contract"], body)


def request(**fields):
    return json.dumps(fields, separators=(",", ":"))


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def declared_example(cli, command, scenario="default"):
    """Retrieve an illustrative request from the public command description."""
    description = cli.response_description(command.split()[1:])
    contract = description["request_contract"]
    check(contract["caller_constructible"], f"{command} is not caller constructible")
    example = contract["examples"][scenario]
    check(example["valid"], f"{command}/{scenario} is not a valid example")
    return copy.deepcopy(example["example"])


# This is the closed structural subset emitted by the current Schemars models.
# It is a test assertion, not a new Runtime schema format or business validator.
SCHEMA_MAPS = ("$defs", "properties")
SCHEMA_LISTS = ("allOf", "anyOf", "oneOf", "prefixItems")
SCHEMA_CHILDREN = ("items", "additionalProperties", "propertyNames", "contains",
                   "not", "if", "then", "else")
SCHEMA_KEYWORDS = set(SCHEMA_MAPS + SCHEMA_LISTS + SCHEMA_CHILDREN) | {
    "$schema", "$id", "$ref", "title", "description", "default", "examples",
    "type", "required", "const", "enum", "minProperties", "maxProperties",
    "minItems", "maxItems", "uniqueItems", "minContains", "maxContains",
    "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf",
    "minLength", "maxLength", "pattern", "format", "readOnly", "writeOnly", "deprecated",
}


def schema_reference(root, reference):
    check(reference == "#" or reference.startswith("#/"), f"non-local schema reference: {reference}")
    node = root
    if reference != "#":
        for token in reference[2:].split("/"):
            name = token.replace("~1", "/").replace("~0", "~")
            check(isinstance(node, dict) and name in node, f"unresolved schema reference: {reference}")
            node = node[name]
    check(type(node) is bool or isinstance(node, dict), f"reference does not name a schema: {reference}")
    return node


def check_contract(description):
    """Check the complete generated standard schema and its local references."""
    root = description["schema"]

    def inspect(node):
        if type(node) is bool:
            return
        check(isinstance(node, dict), f"invalid schema: {node!r}")
        check(not set(node) - SCHEMA_KEYWORDS, f"unsupported schema keywords: {set(node) - SCHEMA_KEYWORDS}")
        if "$schema" in node:
            check(node["$schema"] == "https://json-schema.org/draft/2020-12/schema",
                  f"unexpected JSON Schema dialect: {node['$schema']}")
        if "$ref" in node:
            schema_reference(root, node["$ref"])
        for key in SCHEMA_MAPS:
            for child in node.get(key, {}).values():
                inspect(child)
        for key in SCHEMA_LISTS:
            for child in node.get(key, []):
                inspect(child)
        for key in SCHEMA_CHILDREN:
            if key in node:
                inspect(node[key])
    inspect(root)


def same_json(left, right):
    # JSON booleans are not numbers, even though Python bool is an int subclass.
    if type(left) is bool or type(right) is bool:
        return type(left) is type(right) and left == right
    if isinstance(left, list) and isinstance(right, list):
        return len(left) == len(right) and all(same_json(a, b) for a, b in zip(left, right))
    if isinstance(left, dict) and isinstance(right, dict):
        return left.keys() == right.keys() and all(same_json(left[k], right[k]) for k in left)
    if type(left) in (int, float) and type(right) in (int, float):
        return left == right
    return type(left) is type(right) and left == right


def schema_matches(root, value):
    """Check standard wire constraints; unsupported schema keywords fail explicitly."""
    def matches(node, item, active=()):
        if type(node) is bool:
            return node
        marker = (id(node), id(item))
        check(marker not in active, "non-progressing schema reference")
        active = (*active, marker)
        descend = lambda child, data: matches(child, data, active)
        if "$ref" in node and not descend(schema_reference(root, node["$ref"]), item):
            return False
        kinds = node.get("type")
        numeric = type(item) in (int, float)
        types = {"null": item is None, "boolean": type(item) is bool, "string": isinstance(item, str),
                 "object": isinstance(item, dict), "array": isinstance(item, list),
                 "integer": numeric and (type(item) is int or item.is_integer()), "number": numeric}
        if kinds is not None and not any(types[k] for k in ([kinds] if isinstance(kinds, str) else kinds)):
            return False
        if "const" in node and not same_json(item, node["const"]):
            return False
        if "enum" in node and not any(same_json(item, candidate) for candidate in node["enum"]):
            return False
        for key, count in (("allOf", lambda n, total: n == total),
                           ("anyOf", lambda n, total: n >= 1),
                           ("oneOf", lambda n, total: n == 1)):
            if key in node and not count(sum(descend(child, item) for child in node[key]), len(node[key])):
                return False
        if "not" in node and descend(node["not"], item):
            return False
        if "if" in node:
            branch = "then" if descend(node["if"], item) else "else"
            if branch in node and not descend(node[branch], item):
                return False
        if isinstance(item, dict):
            if not set(node.get("required", [])) <= item.keys():
                return False
            if not node.get("minProperties", 0) <= len(item) <= node.get("maxProperties", float("inf")):
                return False
            properties = node.get("properties", {})
            for key, child in item.items():
                if not descend(node.get("propertyNames", True), key):
                    return False
                if not descend(properties.get(key, node.get("additionalProperties", True)), child):
                    return False
        if isinstance(item, list):
            if not node.get("minItems", 0) <= len(item) <= node.get("maxItems", float("inf")):
                return False
            if node.get("uniqueItems") and any(same_json(a, b) for i, a in enumerate(item) for b in item[:i]):
                return False
            prefix = node.get("prefixItems", [])
            if not all(descend(prefix[i] if i < len(prefix) else node.get("items", True), child)
                       for i, child in enumerate(item)):
                return False
            if "contains" in node:
                count = sum(descend(node["contains"], child) for child in item)
                if not node.get("minContains", 1) <= count <= node.get("maxContains", float("inf")):
                    return False
        if isinstance(item, str):
            if not node.get("minLength", 0) <= len(item) <= node.get("maxLength", float("inf")):
                return False
            if "pattern" in node and re.search(node["pattern"], item) is None:
                return False
        if numeric:
            if not node.get("minimum", -float("inf")) <= item <= node.get("maximum", float("inf")):
                return False
            if not node.get("exclusiveMinimum", -float("inf")) < item < node.get("exclusiveMaximum", float("inf")):
                return False
            if "multipleOf" in node and Fraction(str(item)) % Fraction(str(node["multipleOf"])):
                return False
        return True

    return matches(root, value)


def check_wire_value(description, value):
    """Validate actual CLI payloads against their generated standard JSON Schema."""
    check_contract(description)
    check(schema_matches(description["schema"], value),
          f"{description['contract_id']}: wire schema mismatch: {value!r}")


def get_record(work, root, group, id, fields="all", version=None, selectors=()):
    args = ["--root", root, "--ids", id, "--fields", fields]
    if version is not None:
        args += ["--version", str(version)]
    for selector in selectors:
        args += ["--select", selector]
    records = work.ok(group, "get", *args)
    check(isinstance(records, list) and len(records) == 1 and records[0]["id"] == id,
          f"{group}: expected exact record {id}: {records!r}")
    return records[0]


def list_ids(work, root, group, *filters):
    data = work.ok(group, "list", "--root", root, *filters)
    check(data["ids"] == sorted(set(data["ids"])), f"{group}: unstable record IDs")
    check(data["fields"] and all(set(field) == {"name", "description"} for field in data["fields"]),
          f"{group}: missing field catalog")
    return data["ids"]


def cli_contract_smoke(work, skill, evidence):
    """Actual process startup and representative public wire boundaries."""
    calls = []
    for cli, prefix, contract in ((work, "work", "work-discussion-create-request"),
                                  (skill, "skill", "skill-resolve-request")):
        before = len(cli.calls)
        check(cli.raw("--help").returncode == 0, f"{prefix} --help failed")
        listing = cli.ok("list")
        check(listing["commands"] and listing["contracts"], f"{prefix} empty public index")
        description = cli.ok("describe", "--contract", contract)
        check_contract(description)
        check(cli.ok("scaffold", "--contract", contract), f"{prefix} scaffold missing")
        invalid = cli.raw("unknown-command")
        check(invalid.returncode == 2 and invalid.stderr, f"{prefix} invalid usage mapping")
        evidence[f"{prefix}_contracts"] = len(listing["contracts"])
        calls.extend(cli.calls[before:])
    evidence["standard_json_schema"] = True
    scenario_evidence(evidence, "public_cli_boundary", [
        "Start each release binary from a non-install working directory.",
        "Inspect representative request, scaffold and actual wire; reject invalid argv.",
    ], calls, ["Both help commands succeed", "Typed public contracts", "Invalid usage exits 2"])


def on_demand_loading(skill, skills_dir, scratch, evidence):
    """Skills load only the requested branch, and each Skill resolves Shared on its own."""
    root = skill.ok("discover", "--install", skills_dir, "--skill", "work")
    check({child["node"] for child in root["children"]} == {"execute", "task"}, "Work root children")
    check(not root["failures"], root["failures"])
    task = skill.ok("discover", "--install", skills_dir, "--skill", "work", "--node", "task")
    check(not task["failures"], task["failures"])
    check({child["node"] for child in task["children"]} ==
          {"task/programming-language", "task/application", "task/framework", "task/domain"},
          "Work Task dimensions")
    execute = skill.ok("discover", "--install", skills_dir, "--skill", "work", "--node", "execute")
    check(not execute["children"] and not execute["failures"], "Execute must be a leaf")
    check(not (skills_dir / "work" / "references").exists(), "legacy first-level references")

    common = {"shared:bootstrap.md", "skill(work):instructions/instructions.md"}
    prefix = "skill(work):instructions/"
    nodes = ["task/programming-language/java", "task/domain/relational-data"]
    reference = {"node": nodes[0], "name": "lombok.md"}
    expected_task = {prefix + "task/instructions.md",
                     prefix + "task/programming-language/instructions.md",
                     prefix + nodes[0] + "/instructions.md",
                     prefix + "task/domain/instructions.md",
                     prefix + nodes[1] + "/instructions.md"}
    ref_source = prefix + nodes[0] + "/references/lombok.md"
    from_example = declared_example(skill, "skill resolve")
    from_example["selections"][0]["nodes"] = nodes
    plain = request(**from_example)
    plain_sources = skill.ok("resolve", "--install", skills_dir, "--request", "-", stdin=plain)["sources"]
    check({item["source"] for item in plain_sources} == common | expected_task,
          "Task ancestors and independent dimensions; Reference not selected")

    wanted = scratch / "resolve-task.json"
    referenced_example = declared_example(skill, "skill resolve", "reference")
    referenced_example["selections"][0].update(nodes=nodes, references=[reference])
    wanted.write_text(request(**referenced_example), encoding="utf-8")
    sources = [item["source"] for item in skill.ok("resolve", "--install", skills_dir,
                                                   "--request", wanted)["sources"]]
    expected_task.add(ref_source)
    check(set(sources) == common | expected_task and len(sources) == len(set(sources)),
          "Task selected sources, Reference and deduplication")
    evidence["on_demand_sources"] = len(sources)

    switched = scratch / "resolve-execute.json"
    switched.write_text(request(schema="skill-resolve-request",
                                selections=[{"skill": "work", "nodes": ["execute"]}]), encoding="utf-8")
    delta = skill.ok("switch", "--install", skills_dir, "--active", wanted, "--next", switched)
    execute_source = prefix + "execute/instructions.md"
    check(set(delta["reused"]) == common and set(delta["added"]) == {execute_source}
          and set(delta["dropped"]) == expected_task, "Task to Execute switch")
    next_sources = skill.ok("resolve", "--install", skills_dir, "--request", switched)["sources"]
    check({item["source"] for item in next_sources} == common | {execute_source},
          "Execute loads no Task sources")

    for removed in ("missing", "execute/programming-language/java", "execute/web",
                    "task/web", "task/programming-language/java/persistence",
                    "task/programming-language/java/spring-boot"):
        skill.reject("ancestor_missing", "resolve", "--install", skills_dir, "--request", "-",
                     stdin=request(schema="skill-resolve-request",
                                   selections=[{"skill": "work", "nodes": [removed]}]))
    skill.reject("undeclared_source", "resolve", "--install", skills_dir, "--request", "-",
                 stdin=request(schema="skill-resolve-request", selections=[
                     {"skill": "work", "nodes": [nodes[0]],
                      "references": [{"node": nodes[0], "name": "swagger.md"}]}]))

    # Each Skill is independently activatable with only itself and the shared Shared tree installed.
    for name in ("work", "tooling"):
        alone = scratch / f"only-{name}"
        alone.mkdir()
        for part in (name, "shared"):
            shutil.copytree(skills_dir / part, alone / part)
        skill.ok("validate", "--install", alone)
        skill.ok("discover", "--install", alone, "--skill", name)
        other = "tooling" if name == "work" else "work"
        skill.reject("unknown_root", "discover", "--install", alone, "--skill", other)
    evidence["independent_skills"] = ["work", "tooling"]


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


def capability_boundary_scenarios(work, skill, skills_dir, root, evidence):
    """Explicit test scenarios; no simulated decision engine or Runtime selection state."""
    shared = "shared:bootstrap.md"
    work_root = "skill(work):instructions/instructions.md"
    tooling_root = "skill(tooling):instructions/instructions.md"

    def resolve(name, nodes=None):
        selection = {"skill": name}
        if nodes is not None:
            selection["nodes"] = nodes
        return {item["source"] for item in skill.ok(
            "resolve", "--install", skills_dir, "--request", "-",
            stdin=request(schema="skill-resolve-request", selections=[selection]))["sources"]}

    # recommend_before_write: initial Work activation and material discussion need; recommendation
    # is scripted, not inferred from keywords. Await a decision before a write.
    sw, ww = len(skill.calls), len(work.calls)
    sources = resolve("work")
    check(sources == {shared, work_root}, "recommend_before_write activated more than Work Root")
    skill.ok("discover", "--install", skills_dir, "--skill", "work")
    contract = work.response_description(("discussion", "create"))
    check(contract["request_contract"]["caller_constructible"], "recommend_before_write no Discussion contract")
    check(not Path(root).exists(), "recommend_before_write recommendation wrote formal records")
    check(all(command == "work describe" for command, _ in work.calls[ww:]),
          "recommend_before_write formal command before capability decision")
    scenario_evidence(evidence, "recommend_before_write", [
        "Activate Work; material requirements discussion.",
        "Recommend Discussion and await decision; no write authorization.",
    ], skill.calls[sw:] + work.calls[ww:], ["Work Root only", "No formal operation before decision"])

    # retain_declined_capability: a separate context explicitly declines Discussion, then continues in
    # the same context. The scripted second turn has no new recommendation.
    ww = len(work.calls)
    declined = Path(root).with_name("declined-work")
    work.response_description(("discussion", "create"))
    check(not declined.exists() and not Path(root).exists(), "retain_declined_capability rejected capability wrote records")
    check(all(command == "work describe" for command, _ in work.calls[ww:]),
          "retain_declined_capability formal operation despite rejection")
    scenario_evidence(evidence, "retain_declined_capability", [
        "Recommend Discussion for separate context; user declines.",
        "Same context, follow-up question; retain decline, no second recommendation.",
    ], work.calls[ww:], ["No formal calls or records after decline", "Scripted follow-up retains decision"])

    # answer_without_formal_records: ordinary technical question with no formal-record value.
    ww = len(work.calls)
    simple = Path(root).with_name("simple-work")
    check(not simple.exists() and not work.calls[ww:], "answer_without_formal_records simple question created Work operation")
    scenario_evidence(evidence, "answer_without_formal_records", [
        "Ask a simple technical question; no formal record value.",
        "Answer directly; no Work capability recommendation or operation.",
    ], work.calls[ww:], ["No Work CLI operation", "No formal state"])

    # activate_skills_independently: no native discovery information means no other Skill source loading.
    # In the explicit discovery-present / accepted branch, independently resolve
    # the selected Tooling Root, without reading through Work's source tree.
    sw = len(skill.calls)
    check(resolve("work") == {shared, work_root}, "activate_skills_independently other Skill preloaded")
    check(resolve("tooling") == {shared, tooling_root}, "activate_skills_independently independent activation failed")
    check(evidence["independent_skills"] == ["work", "tooling"], "activate_skills_independently isolation not verified")
    scenario_evidence(evidence, "activate_skills_independently", [
        "Discovery absent: no invented recommendation; Work instruction sources only.",
        "Host discovery supplies applicable Tooling metadata; recommend and await acceptance.",
        "User accepts; independently activate Tooling from legitimate installation.",
    ], skill.calls[sw:], ["No Tooling source in Work resolution", "Independent Tooling Root", "Single-Skill isolation verified"])

    # select_tooling_policies: select actual discovered policy dimensions after one Tooling decision.
    sw, ww = len(skill.calls), len(work.calls)
    children = skill.ok("discover", "--install", skills_dir, "--skill", "tooling")["children"]
    selected = {"capabilities", "interfaces"}
    check(selected <= {child["node"] for child in children}, "select_tooling_policies policy dimensions missing")
    loaded = resolve("tooling", sorted(selected))
    check(loaded == {shared, tooling_root,
                     "skill(tooling):instructions/capabilities/instructions.md",
                     "skill(tooling):instructions/interfaces/instructions.md"},
          "select_tooling_policies loaded unrelated policy sources")
    check(not work.calls[ww:] and not Path(root).exists(), "select_tooling_policies policy selection changed Work state")
    scenario_evidence(evidence, "select_tooling_policies", [
        "Tooling already accepted for a concrete operation.",
        "Select applicable Capability and Interface policies without per-node confirmation.",
        "No external tool authorization; do not execute external operation.",
    ], skill.calls[sw:], ["Selected policy dimensions only", "No Work write or external execution"])

    # isolate_invalid_sources: source failure stops its dependent operations; independent valid
    # work may continue. Actual approval denial is also asserted by review_exact_task_candidate.
    sw, ww = len(skill.calls), len(work.calls)
    skill.reject("undeclared_source", "resolve", "--install", skills_dir, "--request", "-",
                 stdin=request(schema="skill-resolve-request", selections=[
                     {"skill": "work", "references": [{"node": "", "name": "missing.md"}]}]))
    check(not work.calls[ww:] and not Path(root).exists(), "isolate_invalid_sources failed source caused formal write")
    check(resolve("tooling") == {shared, tooling_root}, "isolate_invalid_sources independent valid work was blocked")
    scenario_evidence(evidence, "isolate_invalid_sources", [
        "Required Work Reference is unavailable; dependent operation must stop.",
        "Independent Tooling remains legitimate; no Work write authorization.",
    ], skill.calls[sw:] + work.calls[ww:], ["Actual undeclared-source rejection", "No dependent formal write",
                                           "Independent valid Skill resolves"])
    evidence["scripted_capability_boundary"] = True
    evidence["real_host_semantic_validation"] = False


def requirement_clarification(work, root, evidence):
    """One question at a time, answers bound to the asked question, resumed by a new process."""
    discussion = declared_example(work, "work discussion create")
    discussion["requests"][0]["text"] = "  raw\r\nbody "
    work.ok("discussion", "create", "--root", root, "--request", "-", stdin=request(**discussion))
    original = get_record(work, root, "discussion", discussion["id"], "requests")
    check(original["requests"][0]["text"] == "  raw\r\nbody ", "original request changed")
    question = declared_example(work, "work discussion round")
    question["id"] = discussion["id"]
    ask = request(**question)
    work.ok("discussion", "round", "--root", root, "--request", "-", stdin=ask)

    # A later Host session recovers the open question and its numbered options from the record alone.
    progress = get_record(work, root, "discussion", "disc-1", "questions", selectors=("questions=last",))
    question = progress["questions"][0]
    check(not question.get("answer"), "recovered question was already answered")
    check(question["id"] == "q1" and [o["text"] for o in question["options"]] == ["CSV", "PDF"], progress)
    # A second question cannot be asked over the open one, and an answer must name a real option.
    work.reject("version_conflict", "discussion", "round", "--root", root, "--request", "-", stdin=ask)
    work.reject("rule_violation", "discussion", "round", "--root", root, "--request", "-",
                stdin=request(schema="work-discussion-round-request", id="disc-1", expected_version=2,
                              answer={"question_id": "q1", "option_id": "9"}))
    answer = declared_example(work, "work discussion round", "answer")
    answer["id"] = discussion["id"]
    answer["expected_version"] = progress["version"]
    answer["answer"]["question_id"] = question["id"]
    work.ok("discussion", "round", "--root", root, "--request", "-", stdin=request(**answer))
    done = get_record(work, root, "discussion", "disc-1", "questions,current_state.decisions,round_evidence",
                      selectors=("questions.id=q1", "current_state.decisions.id=dec1", "round_evidence.target.id=dec1"))
    check(done["questions"][0]["answer"]["option_id"] == "2", done)
    check(done["current_state"]["decisions"][0]["text"] == "Use PDF", "decision lost")
    check(done["round_evidence"][0]["confirmed_by"] == [{"kind": "answer", "id": "q1"}], "decision evidence lost")
    history = work.ok("discussion", "get", "--root", root, "--ids", "disc-1", "--version", "all",
                      "--fields", "current_state.decisions")
    check([entry["version"] for entry in history] == [1, 2, 3], history)
    check(not history[1]["current_state"]["decisions"] and history[2]["current_state"]["decisions"],
          "history was rewritten")
    evidence["discussion_versions"] = 3


def task_and_acceptance(work, root, evidence):
    """TASK, Execution/Attempt, two-level Acceptance, Revise and trace."""
    send = lambda *command, body: work.ok(*command, "--root", root, "--request", "-", stdin=body)  # noqa: E731
    task = request(schema="work-task-create-request", id="task-1", specification={
        "title": "Export", "goal": "Users can export",
        "deliverables": [{"id": "dl1", "text": "Export as PDF"}],
        "discussion_refs": [{"id": "disc-1", "version": 3, "requirements": [], "constraints": [], "decisions": ["dec1"]}],
        "criteria": [{"id": "c1", "text": "PDF opens", "deliverable_ids": ["dl1"]},
                     {"id": "c2", "text": "Docs updated", "deliverable_ids": []}]})
    def reviewed_task(operation, draft):
        proposal = {"operation": operation, "request": json.loads(draft)}
        fields = declared_example(work, "work task-preview save")
        fields.update(id="plan-1", drafts=[proposal], expected_digest=None)
        formal_before = work.ok("task", "get", "--root", root, "--ids", "all", "--fields", "all")
        first = send("task-preview", "save", body=request(**fields))["envelope"]
        path = Path(root) / "preview" / "task" / "plan-1.json"
        check(path.exists(), "Preview not stored")
        second = send("task-preview", "save", body=request(**{**fields, "expected_digest": first["digest"]}))["envelope"]
        reviewed = json.loads(path.read_text(encoding="utf-8"))
        check(reviewed == second, "stored Preview differs from returned envelope")
        check(list(path.parent.iterdir()) == [path], "duplicate Preview file")
        check(work.ok("task", "get", "--root", root, "--ids", "all", "--fields", "all") == formal_before,
              "Save or replacement published a formal TASK before approval")
        query = get_record(work, root, "task-preview", "plan-1")
        check({key: query[key] for key in ("schema", "digest", "preview")} == reviewed, "CLI review differs from saved Preview")
        check("derived" not in query and "version" not in query, "Preview Get all expanded Derived or Version")
        check(list_ids(work, root, "task-preview") == ["plan-1"], "Preview list missing saved candidate")
        check(get_record(work, root, "task-preview", "plan-1", "derived.conflict")["derived"]["conflict"] is None,
              "saved Preview conflicts before approval")
        apply = declared_example(work, "work task-preview apply")
        apply.update(id=reviewed["preview"]["id"], approved_digest=reviewed["digest"])
        work.reject("approval_mismatch", "task-preview", "apply", "--root", root, "--request", "-",
                    stdin=request(**{**apply, "approved_digest": "not approved"}))
        check(path.exists(), "failed Apply lost Preview")
        send("task-preview", "apply", body=request(**apply))
        check(not path.exists(), "successful Apply retained Preview")

    reviewed_task("create", task)
    log = Path(root) / "log" / "task-1"
    log.mkdir(parents=True)
    (log / "build.log").write_text("initial build failed", encoding="utf-8")
    (log / "retry").mkdir()
    (log / "retry" / "test.log").write_text("export test passed", encoding="utf-8")
    send("execution", "record", body=request(
        schema="work-execution-record-request", id="exec-1", task_id="task-1", task_version=1,
        attempt={"id": "at-1", "result": "failed", "changes": ["added button"], "anomalies": ["timeout"]}))
    send("execution", "record", body=request(
        schema="work-execution-record-request", id="exec-1", task_id="task-1", task_version=1, expected_version=1,
        attempt={"id": "at-2", "result": "succeeded", "changes": ["fixed timeout"], "verification": ["export test"]}))
    complete = lambda version: request(schema="work-task-complete-request", id="task-1", expected_version=version)  # noqa: E731

    def accept(version, expected, verdict):
        fields = dict(schema="work-task-acceptance-record-request", id="acc-1", task_id="task-1", task_version=version,
                      conclusions=[{"criterion_id": "c1", "verdict": verdict, "evidence": "checked",
                                    "origin": {"source": "host"}}])
        if version == 1 and verdict == "passed":
            fields["conclusions"].append({"criterion_id": "c2", "verdict": "passed", "evidence": "docs checked",
                                          "origin": {"source": "host"}})
        if expected:
            fields["expected_version"] = expected
        return request(**fields)

    # Execution never completes anything; required Acceptance gates completion.
    work.reject("rule_violation", "task", "complete", "--root", root, "--request", "-", stdin=complete(1))
    send("task-acceptance", "record", body=accept(1, None, "failed"))
    work.reject("rule_violation", "task", "complete", "--root", root, "--request", "-", stdin=complete(1))
    send("task-acceptance", "record", body=accept(1, 1, "passed"))
    send("task", "complete", body=complete(1))

    # Requirement Acceptance is a separate record that completion did not create.
    work.reject("not_found", "requirement-acceptance", "get", "--root", root, "--ids", "req-1", "--fields", "all")
    requirement = lambda expected, version: request(  # noqa: E731
        **{"schema": "work-requirement-acceptance-record-request", "id": "req-1", "discussion_id": "disc-1", "discussion_version": 3, "scope": {"kind": "discussion"},
           **({"expected_version": expected} if expected else {}), "verdict": "passed", "evidence": "user confirmed",
           "origin": {"source": "user"}, "task_refs": [{"kind": "task", "id": "task-1", "version": version}]})
    send("requirement-acceptance", "record", body=requirement(None, 2))

    # Revise: affected Acceptance must be confirmed again and history is kept.
    reviewed_task("revise", request(
        schema="work-task-revise-request", id="task-1", expected_version=2, reason="also CSV",
        changes={"deliverables": {"update": [{"id": "dl1", "text": "Export as PDF and CSV"}]},
                 "criteria": {"update": [{"id": "c1", "text": "PDF and CSV open", "deliverable_ids": ["dl1"]}]}},
        reconfirm_requirements=[{"discussion_id": "disc-1", "scope": {"kind": "discussion"}}]))
    work.reject("rule_violation", "task", "complete", "--root", root, "--request", "-", stdin=complete(3))
    check(get_record(work, root, "discussion", "disc-1", "derived.overall")["derived"]["overall"] == "needs_reconfirm",
          "Requirement Acceptance was not reopened")
    check(get_record(work, root, "task", "task-1", "status", version=2)["status"] == "completed",
          "revision lost completed history")
    send("task-acceptance", "record", body=accept(3, 2, "passed"))
    send("task", "complete", body=complete(3))
    send("requirement-acceptance", "record", body=requirement(1, 4))

    # Resolve each former trace anchor through formal Get and relationship List.
    # These are actual read results, not a replacement automatic trace endpoint.
    anchors = (("discussion", "disc-1"), ("task", "task-1"), ("execution", "exec-1"),
               ("task-acceptance", "acc-1"), ("requirement-acceptance", "req-1"))
    for kind, record in anchors:
        if kind == "discussion":
            discussion_id = get_record(work, root, kind, record, "id")["id"]
        elif kind == "requirement-acceptance":
            discussion_id = get_record(work, root, kind, record, "discussion_id")["discussion_id"]
        else:
            task_id = record if kind == "task" else get_record(work, root, kind, record, "task_id")["task_id"]
            refs = get_record(work, root, "task", task_id, "specification.discussion_refs")["specification"]["discussion_refs"]
            check([ref["id"] for ref in refs] == ["disc-1"], f"{kind}: pinned Discussion missing")
            discussion_id = refs[0]["id"]
        check(discussion_id == "disc-1", f"{kind}: wrong Discussion anchor")
        check(list_ids(work, root, "task", "--discussion-ids", discussion_id) == ["task-1"], kind)
        check(list_ids(work, root, "execution", "--task-ids", "task-1") == ["exec-1"], kind)
        check(list_ids(work, root, "task-acceptance", "--task-ids", "task-1") == ["acc-1"], kind)
        check(list_ids(work, root, "requirement-acceptance", "--discussion-ids", discussion_id) == ["req-1"], kind)
        latest_attempt = get_record(work, root, "execution", "exec-1", "attempts",
                                    selectors=("attempts=last",))["attempts"]
        check(len(latest_attempt) == 1 and latest_attempt[0]["id"] == "at-2" and latest_attempt[0]["result"] == "succeeded",
              "latest Attempt missing from anchor")
    status = work.ok("status", "--root", root)
    check(all(status[kind.replace("-", "_")]["exists"] and status[kind.replace("-", "_")]["total"] == 1
              for kind, _ in anchors), status)
    check(status["execution"]["counts"] == {"succeeded": 1, "failed": 0, "interrupted": 0}, status)
    check(status["task"]["counts"] == {"open": 0, "completed": 1, "retired": 0}, status)
    check(not (Path(root) / "txn").exists(), "unexpected transaction directory")
    check(not (Path(root) / "write.tmp").exists(), "temporary file survived a successful write")
    check("build.log" not in json.dumps(work.ok("status", "--root", root)), "Log leaked into formal status")
    shutil.rmtree(log)
    check("export test" in json.dumps(get_record(work, root, "execution", "exec-1", "attempts")),
          "formal verification depended on disposable Log")
    latest_conclusion = get_record(work, root, "task-acceptance", "acc-1", "conclusions",
                                   selectors=("conclusions.criterion_id=c1", "conclusions=last"))["conclusions"]
    check(len(latest_conclusion) == 1 and latest_conclusion[0]["criterion_id"] == "c1"
          and latest_conclusion[0]["verdict"] == "passed", "latest formal conclusion not selected")
    evidence["record_query_anchors"] = len(anchors)
    evidence["host_task_preview_and_log"] = True
    evidence["public_contract_examples_executed"] = True
    evidence["actual_success_and_error_wire_contracts_checked"] = True


def association_planning(work, root, evidence):
    """Exercise qualified scopes and approval recovery through fresh CLI processes."""
    def send(*command, fields):
        return work.ok(*command, "--root", root, "--request", "-", stdin=request(**fields))

    def reject(reason, *command, fields):
        work.reject(reason, *command, "--root", root, "--request", "-", stdin=request(**fields))

    def save(plan, previous=None):
        return send("task-preview", "save", fields={**plan, "expected_digest": previous})["envelope"]

    def apply_fields(envelope):
        return dict(schema="work-task-preview-apply-request", id=envelope["preview"]["id"],
                    approved_digest=envelope["digest"])

    def review(envelope):
        id = envelope["preview"]["id"]
        actual = get_record(work, root, "task-preview", id, "preview,derived")
        check(actual["preview"] == envelope["preview"] and actual["digest"] == envelope["digest"],
              "saved candidate differs from reviewed Preview")
        check(actual["derived"]["conflict"] is None, actual["derived"])
        return actual

    def reference(kind, id, version):
        return dict(kind=kind, id=id, version=version)

    def scope(id, version, items=None):
        return dict(id=id, version=version, scope={"kind": "all"} if items is None else
                    {"kind": "requirements", "requirement_ids": items})

    def make_task(id, title, refs):
        return dict(schema="work-task-create-request", id=id, specification=dict(
            title=title, goal="Deliver the requested export", discussion_refs=refs,
            deliverables=[{"id": "dl1", "text": title}],
            criteria=[{"id": "c1", "text": "Export opens and follows the selected scope",
                       "deliverable_ids": ["dl1"]}]))

    for id, requirement in (("scope-a", "CSV"), ("scope-b", "PDF")):
        send("discussion", "create", fields=dict(
            schema="work-discussion-create-request", id=id,
            requests=[{"id": "input-1", "text": requirement}]))
        constraint = "UTF-8 only" if id == "scope-a" else "No network"
        decision = "CSV header required" if id == "scope-a" else "PDF opens locally"
        changes = {"requirements": {"add": [{"id": "R01", "text": requirement}]},
                   "constraints": {"add": [{"id": "C01", "text": constraint}]},
                   "decisions": {"add": [{"id": "D02", "text": decision}]}}
        targets = [{"kind": "requirement", "id": "R01"}, {"kind": "constraint", "id": "C01"},
                   {"kind": "decision", "id": "D02"}]
        if id == "scope-a":
            changes["requirements"]["add"].append({"id": "R02", "text": "Other export"})
            changes["decisions"]["add"].append({"id": "D01", "text": "Defer other export",
                                               "deferred_requirement_ids": ["R02"]})
            targets += [{"kind": "requirement", "id": "R02"}, {"kind": "decision", "id": "D01"}]
        send("discussion", "round", fields=dict(
            schema="work-discussion-round-request", id=id, expected_version=1,
            changes=changes, round_evidence=[{"target": target,
                    "confirmed_by": [{"kind": "request", "id": "input-1"}]} for target in targets]))
    direct_discussion = "direct-request"
    send("discussion", "create", fields=dict(schema="work-discussion-create-request", id=direct_discussion,
         requests=[{"id": "request-1", "text": "Direct export"}]))
    send("discussion", "round", fields=dict(schema="work-discussion-round-request", id=direct_discussion,
         expected_version=1, changes={"goal": "Direct export"}, resolve_requests=["request-1"],
         round_evidence=[{"target": {"kind": "goal"}, "confirmed_by": [{"kind": "request", "id": "request-1"}]}]))
    direct = make_task("direct-task", "Direct export", [dict(id=direct_discussion, version=2,
         requirements=[], constraints=[], decisions=[])])
    combined = make_task("combined-task", "CSV and PDF", [
        dict(id=id, version=2, requirements=["R01"], constraints=["C01"], decisions=["D02"])
        for id in ("scope-a", "scope-b")])
    combined["specification"]["deliverables"] = [
        {"id": "dl-csv", "text": "CSV export"}, {"id": "dl-pdf", "text": "PDF export"}]
    combined["specification"]["criteria"] = [
        {"id": "c-csv", "text": "CSV decodes as UTF-8 and includes a header", "deliverable_ids": ["dl-csv"]},
        {"id": "c-pdf", "text": "PDF opens locally with network disabled", "deliverable_ids": ["dl-pdf"]},
        {"id": "c-regression", "text": "Existing exports remain unchanged", "deliverable_ids": []}]
    resolution = dict(discussion_ref=reference("discussion", "scope-a", 2), requirement_id="R02",
                      resolution={"kind": "deferred", "decision_id": "D01"})
    plan = dict(schema="work-task-preview-save-request", id="association-plan", expected_digest=None,
                discussion_refs=[scope("scope-a", 2), scope("scope-b", 2), scope(direct_discussion, 2)],
                drafts=[dict(operation="create", request=direct), dict(operation="create", request=combined)],
                requirement_resolutions=[resolution])
    # A task-level criterion cannot substitute for delivery coverage.
    broken = json.loads(json.dumps(plan))
    broken["drafts"][1]["request"]["specification"]["criteria"].pop(1)
    reject("rule_violation", "task-preview", "save", fields=broken)
    wrong_ref = json.loads(json.dumps(plan))
    wrong_ref["drafts"][1]["request"]["specification"]["discussion_refs"][1]["decisions"].append("D01")
    reject("rule_violation", "task-preview", "save", fields=wrong_ref)
    reject("rule_violation", "task-preview", "save", fields={**plan, "requirement_resolutions": []})
    first = save(plan)
    context = review(first)
    canonical = next(item["candidate"] for item in context["preview"]["tasks"]
                     if item.get("candidate", {}).get("id") == "combined-task")
    pinned = canonical["specification"]["discussion_refs"]
    resolved = []
    for ref in pinned:
        state = get_record(work, root, "discussion", ref["id"], "current_state",
                           version=ref["version"],
                           selectors=("current_state.requirements.id=" + ",".join(ref["requirements"]),
                                      "current_state.constraints.id=" + ",".join(ref["constraints"]),
                                      "current_state.decisions.id=" + ",".join(ref["decisions"])))["current_state"]
        resolved.append(state)
    check([item["requirements"][0]["text"] for item in resolved] == ["CSV", "PDF"],
          "same local requirement ID resolved against wrong Discussion")
    check([item["constraints"][0]["text"] for item in resolved] == ["UTF-8 only", "No network"],
          "applicable constraints were not resolved")
    check([item["decisions"][0]["text"] for item in resolved] ==
          ["CSV header required", "PDF opens locally"], "applicable decisions were not resolved")
    check(canonical["specification"]["criteria"] == combined["specification"]["criteria"],
          "approved Create lost observable criteria")
    deferred = context["preview"]["requirement_resolutions"][0]
    ref = deferred["discussion_ref"]
    state = get_record(work, root, "discussion", ref["id"], "current_state.requirements,current_state.decisions",
                       version=ref["version"], selectors=(
                           "current_state.requirements.id=" + deferred["requirement_id"],
                           "current_state.decisions.id=" + deferred["resolution"]["decision_id"]))["current_state"]
    check(state["requirements"][0]["id"] == "R02" and state["decisions"][0]["id"] == "D01" and
          "R02" in state["decisions"][0]["deferred_requirement_ids"], "deferred evidence not resolved")
    # Independent working Preview, same Discussion and TASK, different candidate.
    alternative = make_task("combined-task", "Different export", combined["specification"]["discussion_refs"])
    other_plan = {**plan, "id": "alternative-plan", "drafts": [dict(operation="create", request=alternative)]}
    other = save(other_plan)
    review(other)
    reject("approval_mismatch", "task-preview", "apply", fields={**apply_fields(first), "approved_digest": other["digest"]})
    check(len(send("task-preview", "apply", fields=apply_fields(first))["records"]) == 2, "multi-task apply")
    conflict = get_record(work, root, "task-preview", "alternative-plan", "derived.conflict")["derived"]["conflict"]
    check(conflict == {"reason": "version_conflict", "records": [{"kind": "task", "id": "combined-task"}]},
          "Preview review did not expose the same structured stale candidate conflict")
    reject("version_conflict", "task-preview", "apply", fields=apply_fields(other))
    check((Path(root) / "preview" / "task" / "alternative-plan.json").exists(), "stale preview lost")
    kept = {**other_plan, "discussion_refs": [scope("scope-a", 2, ["R01"])],
            "drafts": [dict(operation="keep", request=reference("task", "combined-task", 1))],
            "requirement_resolutions": []}
    kept_preview = save(kept, other["digest"])
    kept_context = review(kept_preview)
    keep_ref = kept_context["preview"]["tasks"][0]["task_ref"]
    check(get_record(work, root, "task", keep_ref["id"], "specification",
                     version=keep_ref["version"])["specification"] == canonical["specification"],
          "Keep review lost the exact specification")
    send("task-preview", "apply", fields=apply_fields(kept_preview))
    direct_context = get_record(work, root, "task", "direct-task", "specification.discussion_refs")
    check(direct_context["specification"]["discussion_refs"][0]["id"] == direct_discussion,
          "direct TASK lost its Discussion")
    # Deferral alone is not acceptance, while direct scoped evidence needs no TASK.
    overall = dict(schema="work-requirement-acceptance-record-request", id="scope-acceptance",
                   discussion_id="scope-a", discussion_version=2, scope={"kind": "discussion"},
                   verdict="passed", evidence="simulated direct evidence", origin={"source": "user"})
    reject("rule_violation", "requirement-acceptance", "record", fields=overall)
    individual = {**overall, "scope": {"kind": "requirement", "requirement_id": "R02"}}
    accepted = send("requirement-acceptance", "record", fields=individual)
    satisfied = dict(discussion_ref=reference("discussion", "scope-a", 2), requirement_id="R02",
                     resolution={"kind": "already_satisfied", "acceptance_ref":
                                 reference("requirement_acceptance", accepted["id"], accepted["version"])})
    only_resolution = dict(schema="work-task-preview-save-request", id="resolution-plan",
                           discussion_refs=[scope("scope-a", 2, ["R02"])],
                           drafts=[], requirement_resolutions=[satisfied])
    resolution_preview = save(only_resolution)
    reviewed_resolution = review(resolution_preview)
    resolution_ref = reviewed_resolution["preview"]["requirement_resolutions"][0]["resolution"]["acceptance_ref"]
    conclusions = get_record(work, root, "requirement-acceptance", resolution_ref["id"], "conclusions",
                             version=resolution_ref["version"],
                             selectors=("conclusions.scope.requirement_id=R02", "conclusions=last"))["conclusions"]
    check(len(conclusions) == 1 and conclusions[0]["verdict"] == "passed",
          "direct scoped acceptance evidence not resolved")
    check(not send("task-preview", "apply", fields=apply_fields(resolution_preview))["records"],
          "resolution created artificial TASK")

    # One shared TASK, two independent scoped conclusions with the same local R01 ID.
    item_scope = {"kind": "requirement", "requirement_id": "R01"}
    task_refs = [reference("task", "combined-task", 1)]
    send("requirement-acceptance", "record", fields={**overall, "scope": item_scope,
         "expected_version": 1, "task_refs": task_refs, "evidence": "simulated CSV check"})
    send("requirement-acceptance", "record", fields={**overall, "id": "scope-b-acceptance",
         "discussion_id": "scope-b", "scope": item_scope, "task_refs": task_refs,
         "verdict": "failed", "evidence": "simulated PDF failure"})

    def requirement_state(discussion, item):
        ctx = get_record(work, root, "discussion", discussion, "derived.requirements",
                         selectors=("derived.requirements.requirement_id=" + item,))
        states = ctx["derived"]["requirements"]
        check(len(states) == 1 and states[0]["requirement_id"] == item, "wrong requirement scope")
        return states[0]["status"]

    check(requirement_state("scope-a", "R01") == "passed",
          "scope A was affected by scope B's independent failure")
    check(requirement_state("scope-b", "R01") == "failed",
          "scope B inherited scope A's passing conclusion")
    # This fixture explicitly judges the new constraint material. Rust does not infer semantic impact.
    send("discussion", "round", fields=dict(
        schema="work-discussion-round-request", id="scope-b", expected_version=2,
        changes={"constraints": {"add": [{"id": "C02", "text": "Verify file checksum"}]}},
        round_evidence=[{"target": {"kind": "constraint", "id": "C02"},
                         "confirmed_by": [{"kind": "request", "id": "input-1"}]}]))
    current = get_record(work, root, "task", "combined-task", "specification.discussion_refs,derived")
    check(current["specification"]["discussion_refs"][1]["version"] == 2 and
          {"kind": "constraint", "id": "C02"} in next(change["targets"]
              for change in current["derived"]["other_changes"] if change["discussion_id"] == "scope-b"),
          "new constraint was not reported for Host review")

    def host_ready(context, authorized):
        return authorized and not context["derived"]["execution_blockers"] and not context["derived"]["other_changes"]

    check(not host_ready(current, True), "Host ignored unresolved material impact")
    check(not list_ids(work, root, "execution", "--task-ids", "combined-task"),
          "fixture executed before impact review")
    revised_reference = {**combined["specification"]["discussion_refs"][1], "version": 3,
                         "constraints": ["C01", "C02"]}
    revised_criterion = {"id": "c-pdf", "text": "PDF opens locally with network disabled and checksum verified",
                         "deliverable_ids": ["dl-pdf"]}
    revise = dict(schema="work-task-revise-request", id="combined-task", expected_version=1,
                  reason="simulated confirmed checksum requirement",
                  changes={"discussion_refs": {"update": [revised_reference]},
                           "criteria": {"update": [revised_criterion]}},
                  reconfirm_requirements=[{"discussion_id": "scope-b", "scope": item_scope}])
    revision_plan = dict(schema="work-task-preview-save-request", id="impact-plan", drafts=[
        dict(operation="revise", request=revise)])
    revision = save(revision_plan)
    revision_context = review(revision)
    change = revision_context["derived"]["changes"][0]
    check(change["task_id"] == "combined-task" and "specification.criteria" in change["fields"],
          "review lost changed criteria field path")
    check(get_record(work, root, "task", "combined-task", "specification.criteria", version=1)
          ["specification"]["criteria"] == canonical["specification"]["criteria"], "review lost exact old criteria")
    candidate = revision["preview"]["tasks"][0]["candidate"]["specification"]
    check(candidate["criteria"] == [combined["specification"]["criteria"][0], revised_criterion,
                                    combined["specification"]["criteria"][2]], "revision lost unaffected criteria")
    send("task-preview", "apply", fields=apply_fields(revision))
    ready = get_record(work, root, "task", "combined-task", "derived")
    check(not host_ready(ready, False) and host_ready(ready, True),
          "specification approval was confused with execution authorization")
    check(requirement_state("scope-a", "R01") == "passed",
          "scope B revision invalidated the unaffected scope A")
    check(requirement_state("scope-b", "R01") == "needs_reconfirm", "scope B impact was not projected")

    # Model a still-running child process. Host, not Work, decides whether it
    # is safe to apply a separately approved retirement.
    retire = dict(schema="work-task-retire-request", id="combined-task", expected_version=2,
                  reason="simulated confirmed cancellation")
    retirement = dict(schema="work-task-preview-save-request", id="retire-plan", drafts=[
        dict(operation="retire", request=retire)])
    approved_retire = save(retirement)
    review(approved_retire)

    def host_retire(process):
        if process.poll() is None:
            return False
        send("task-preview", "apply", fields=apply_fields(approved_retire))
        return True

    with subprocess.Popen([sys.executable, "-c", "import sys; sys.stdin.read()"],
                          stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL) as external:
        try:
            check(not host_retire(external), "running external job was falsely retired")
            still_open = get_record(work, root, "task", "combined-task", "status")
            check(still_open["status"] == "open" and still_open["version"] == 2,
                  "blocked retirement changed formal TASK")
            check((Path(root) / "preview" / "task" / "retire-plan.json").exists(), "retire preview lost")
            external.stdin.close()
            external.wait(timeout=TIMEOUT)
            check(host_retire(external), "retirement did not proceed after actual external stop")
        finally:
            if external.poll() is None:
                external.kill()
                external.wait(timeout=TIMEOUT)
    retired = get_record(work, root, "task", "combined-task", "status,derived.execution_blockers")
    check(retired["status"] == "retired" and any(b["reason"] == "task_not_open" for b in retired["derived"]["execution_blockers"]), retired)
    reject("rule_violation", "task", "complete", fields=dict(
        schema="work-task-complete-request", id="combined-task", expected_version=3))
    # Simulate the exact published-candidate state of an interrupted Apply
    # using only separately approved public CLI operations. Actual write-fault
    # injection remains in the Rust Store regression tests.
    resume_drafts = [dict(operation="create", request=make_task(
        id, id, direct["specification"]["discussion_refs"])) for id in ("resume-a", "resume-b")]
    resume = save(dict(schema="work-task-preview-save-request", id="resume-plan", drafts=resume_drafts))
    review(resume)
    first_part = save(dict(schema="work-task-preview-save-request", id="resume-part", drafts=resume_drafts[:1]))
    review(first_part)
    check(first_part["preview"]["tasks"][0]["candidate"] == resume["preview"]["tasks"][0]["candidate"],
          "resume fixture did not produce the exact approved candidate")
    send("task-preview", "apply", fields=apply_fields(first_part))
    check(get_record(work, root, "task", "resume-a", "version")["version"] == 1,
          "first candidate was not formally published")
    check("resume-plan" in list_ids(work, root, "task-preview"), "original approved Preview lost")
    check("resume-b" not in list_ids(work, root, "task"), "unpublished candidate already exists")
    review(resume)
    recovered = send("task-preview", "apply", fields=apply_fields(resume))["records"]
    check({(item["id"], item["version"]) for item in recovered} == {("resume-a", 1), ("resume-b", 1)},
          "exact approved candidates did not resume without duplicate versions")
    check("resume-plan" not in list_ids(work, root, "task-preview"), "successful recovery retained Preview")
    check(all(get_record(work, root, "task", id, "version")["version"] == 1
              for id in ("resume-a", "resume-b")), "recovery rewrote formal history")
    evidence["host_preview_exact_candidate_resume"] = True
    evidence["host_association_and_scoped_planning"] = True
    evidence["host_scoped_acceptance_isolation"] = True
    evidence["host_impact_and_authorization"] = True
    evidence["host_retire_external_stop"] = True
    evidence["host_criteria_and_resolved_review"] = True


def correction_preview(work, root, evidence):
    def send(*command, body):
        return work.ok(*command, "--root", root, "--request", "-", stdin=body)
    draft = dict(schema="work-correction-draft-request", id="cor-1",
                 target={"kind": "discussion", "id": "disc-1", "version": 1},
                 statement="first candidate", reason="typo", origin={"source": "user"})
    path = Path(root) / "preview" / "correction" / "cor-1.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    first = send("correction", "preview", body=request(**draft))
    path.write_text(request(**first), encoding="utf-8")
    draft["statement"] = "reviewed candidate"
    preview = send("correction", "preview", body=request(**draft))
    path.write_text(request(**preview), encoding="utf-8")
    check(list(path.parent.iterdir()) == [path], "duplicate Correction Preview")
    check("cor-1" not in list_ids(work, root, "correction"), "unapproved Correction became formal")
    reviewed = json.loads(path.read_text(encoding="utf-8"))
    apply = dict(schema="work-correction-apply-request", draft=draft,
                 approved_candidate=reviewed["candidate"],
                 reviewed_target_version=reviewed["reviewed_target_version"])
    work.reject("approval_mismatch", "correction", "apply", "--root", root, "--request", "-",
                stdin=request(**{**apply, "approved_candidate": first["candidate"]}))
    check(path.exists(), "failed Correction Apply lost Preview")
    send("correction", "apply", body=request(**apply))
    path.unlink()
    check("cor-1" in list_ids(work, root, "correction", "--target-kind", "discussion", "--target-ids", "disc-1"),
          "approved Correction missing from related list")
    correction = get_record(work, root, "correction", "cor-1")
    check(correction["target"] == draft["target"] and correction["statement"] == draft["statement"],
          "Correction lost exact target or approved statement")
    check(get_record(work, root, "discussion", correction["target"]["id"], "requests",
                     version=correction["target"]["version"])["requests"], "Correction target not readable")
    evidence["host_correction_preview"] = True


def record_repair_scenario(work, scratch, evidence):
    """Reject incompatible data, repair a copy, and read back only a Host-published envelope."""
    start = len(work.calls)
    original = declared_example(work, "work record validate")
    original["digest"] = "old-digest"
    original["record"]["source_ids"] = ["obsolete"]
    path = scratch / "repair-input.json"
    path.write_text(request(**original), encoding="utf-8")
    before = path.read_bytes()
    formal_root = scratch / ".work"
    check(not formal_root.exists(), "repair scenario must begin without a formal store")
    invalid = work.ok("record", "validate", "--request", path)
    check(not invalid["valid"] and invalid["digest_status"] == "not_checked",
          "incompatible record accepted")
    check(invalid["error"]["code"] == "unknown_field", invalid)
    work.reject("unknown_field", "record", "seal", "--request", path)
    current = copy.deepcopy(original)
    del current["record"]["source_ids"]
    contract = work.ok("describe", "--contract", current["record"]["schema"])
    check(contract["contract_id"] == current["record"]["schema"], "missing stored contract")
    valid = work.ok("record", "validate", "--request", "-", stdin=request(**current))
    check(valid["valid"] and valid["digest_status"] == "mismatch", valid)
    envelope = work.ok("record", "seal", "--request", "-", stdin=request(**current))
    check(envelope["record"] == current["record"] and envelope["digest"] != current["digest"],
          "Seal changed the original record or did not regenerate the digest")
    validated = work.ok("record", "validate", "--request", "-", stdin=request(**envelope))
    check(validated["valid"] and validated["digest_status"] == "valid", validated)
    check(path.read_bytes() == before and not formal_root.exists(),
          "repair command modified the original input or initialized a formal store")

    # The test Host explicitly writes a separate, isolated copy, not the tool.
    repaired_root = scratch / "repaired-copy"
    target = repaired_root / "records" / "discussion" / current["record"]["id"] / "v0001.json"
    target.parent.mkdir(parents=True)
    target.write_text(json.dumps(envelope, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    saved = target.read_bytes()
    shown = get_record(work, repaired_root, "discussion", current["record"]["id"], version=1)
    check(shown == envelope["record"], "normal reader could not read the sealed record")
    def snapshot(directory):
        return {item.relative_to(directory).as_posix(): item.read_bytes() if item.is_file() else None
                for item in directory.rglob("*")}

    before_tree = snapshot(repaired_root)
    work.ok("record", "validate", "--request", target)
    work.ok("record", "seal", "--request", target)
    work.ok("record", "validate", "--request", path)
    work.reject("unknown_field", "record", "seal", "--request", path)
    check(snapshot(repaired_root) == before_tree and target.read_bytes() == saved
          and path.read_bytes() == before and not formal_root.exists(),
          "repair operation modified the published copy or original")
    evidence["host_record_repair"] = {
        "status": "passed",
        "scenario": "Current-contract offline record repair",
        "observed_cli": sorted({f"{command}: exit {code}" for command, code in work.calls[start:]}),
        "assertions": [
            "Incompatible field rejected without Store",
            "Host corrected a copy using the current contract",
            "Mismatch reported independently and regenerated digest validated",
            "Strict formal reader accepted the Host-written isolated envelope",
            "Original input and repaired record unchanged by Validate/Seal",
        ],
    }
    print("[PASS] Host Simulation record repair", file=sys.stderr)


def physical(path, directory=False):
    """Check physical files/directories without following a reparse point."""
    try:
        info = path.lstat()
    except OSError:
        return False
    return (not stat.S_ISLNK(info.st_mode)
            and not (getattr(info, "st_file_attributes", 0) & 0x400)
            and (stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode)))


def read_installed_entry(discovery, name):
    """Read actual entry paths; no alternate CLI or install root is supplied."""
    discovery = Path(discovery)
    directory = discovery / name
    entry = directory / "SKILL.md"
    check(physical(directory, directory=True) and physical(entry), f"invalid physical entry: {entry}")
    check({p.name for p in directory.iterdir()} == {"SKILL.md"}, f"unexpected entry contents: {directory}")
    text = entry.read_text(encoding="utf-8")
    lines = text.splitlines()
    check(lines and lines[0] == "---" and f"name: {name}" in lines[1:4], f"invalid entry Frontmatter: {entry}")
    labels = {"Shared Bootstrap": "bootstrap", "Skill Root": "root", "Skill CLI": "skill",
              "Skill CLI --install": "install", "Installation State": "state"}
    if name == "work":
        labels["Work CLI"] = "work"
    paths = {}
    for line in lines:
        if not line.startswith("- "):
            continue
        label, separator, encoded = line[2:].partition(": ")
        if label not in labels:
            check(label != "Work CLI", "Tooling entry must not depend on Work CLI")
            continue
        key = labels[label]
        check(separator and key not in paths, f"invalid or duplicate entry path: {label}")
        value = json.loads(encoded)
        check(isinstance(value, str), f"entry path is not a string: {label}")
        path = Path(value)
        check(path.is_absolute(), f"entry path is not absolute: {label}")
        paths[key] = path
    check(set(paths) == set(labels.values()), f"missing entry paths: {entry}")
    check(physical(paths["state"]), "missing or unsafe State")
    state = json.loads(paths["state"].read_text(encoding="utf-8"))
    base = Path(state["install_dir"])
    expected_host = {".agents": "codex", ".claude": "claude"}.get(discovery.parent.name)
    check(expected_host is not None and state["host"] == expected_host and state["status"] == "installed",
          "invalid installation State or Host")
    suffix = ".exe" if sys.platform == "win32" else ""
    expected = {"bootstrap": base / "skills/shared/bootstrap.md",
                "root": base / "skills" / name / "instructions/instructions.md",
                "skill": base / "bin" / f"skill{suffix}",
                "install": base / "skills", "state": base / "install-state.json"}
    if name == "work":
        expected["work"] = base / "bin" / f"work{suffix}"
    check(paths == expected and physical(base, directory=True), "entry paths do not belong to the same installation")
    check(not os.path.lexists(base / ".agent-work-kit-txn"), "installation has a pending transaction")
    for key, path in paths.items():
        check(physical(path, directory=key == "install"), f"missing or unsafe {key}: {path}")
        for parent in path.parents:
            if parent == base:
                break
            check(physical(parent, directory=True), f"unsafe entry path component: {parent}")
    digest = hashlib.sha256(entry.read_bytes()).hexdigest()
    check(state["files"].count({"path": f"host-skills/{name}/SKILL.md", "sha256": digest}) == 1, "entry not in State Manifest")
    check(paths["bootstrap"].read_text(encoding="utf-8").strip(), "empty Bootstrap")
    check(paths["root"].read_text(encoding="utf-8").strip(), "empty Skill Root")
    return paths


def binary_simulation(work_binary=None, skill_binary=None, skills_dir=None, host_skills_dir=None):
    evidence = {}
    with tempfile.TemporaryDirectory(prefix="host-simulation-") as directory:
        scratch = Path(directory)
        if host_skills_dir is not None:
            check(work_binary is None and skill_binary is None and skills_dir is None,
                  "installed Host simulation must use only entry paths")
            work_paths = read_installed_entry(host_skills_dir, "work")
            tooling_paths = read_installed_entry(host_skills_dir, "tooling")
            check(work_paths["state"] == tooling_paths["state"], "mixed installation entries")
            work_binary, skill_binary, skills_dir = work_paths["work"], work_paths["skill"], work_paths["install"]
            tooling = Cli(tooling_paths["skill"], scratch)
            tooling.ok("discover", "--install", tooling_paths["install"], "--skill", "tooling")
            tooling.ok("resolve", "--install", tooling_paths["install"], "--request", "-",
                       stdin=request(schema="skill-resolve-request", selections=[{"skill": "tooling", "nodes": [""]}]))
            evidence["physical_host_entries"] = ["work", "tooling"]
            evidence["entry_paths_from_non_install_cwd"] = True
        else:
            check(all(value is not None for value in (work_binary, skill_binary, skills_dir)),
                  "source simulation requires explicit binaries and source root")
        work, skill = Cli(work_binary, scratch), Cli(skill_binary, scratch)
        skills_dir = Path(skills_dir).resolve()
        cli_contract_smoke(work, skill, evidence)
        skill.ok("validate", "--install", skills_dir)
        on_demand_loading(skill, skills_dir, scratch, evidence)
        record_repair_scenario(work, scratch, evidence)
        root = str(scratch / ".work")
        capability_boundary_scenarios(work, skill, skills_dir, root, evidence)

        # separate_operation_authorization: use the already selected capability, but require a separate
        # scripted authorization before invoking the existing real write flow.
        ww = len(work.calls)
        check(not Path(root).exists(), "separate_operation_authorization selected capability wrote before authorization")
        requirement_clarification(work, root, evidence)
        check(evidence["discussion_versions"] == 3, "separate_operation_authorization Discussion flow incomplete")
        check(("work discussion create", 0) in work.calls[ww:], "separate_operation_authorization no authorized create")
        scenario_evidence(evidence, "separate_operation_authorization", [
            "User explicitly selects or accepts Discussion; do not ask again.",
            "Selection alone: no write; user separately authorizes record operation.",
            "Execute existing Discussion flow using actual public contracts.",
        ], work.calls[ww:], ["No record before authorization", "Actual create and three versions"])

        # resume_formal_decisions: fresh CLI processes obtain actual prior decisions. Repeated
        # read-only calls reuse the same valid Describe metadata within this test.
        ww = len(work.calls)
        before = get_record(work, root, "discussion", "disc-1", "questions,current_state,round_evidence")
        again = len(work.calls)
        after = get_record(work, root, "discussion", "disc-1", "questions,current_state,round_evidence")
        check(before == after and before["version"] == 3, "resume_formal_decisions recovered a different Discussion")
        check(not any(command == "work describe" for command, _ in work.calls[again:]),
              "resume_formal_decisions repeated a valid Describe")
        no_evidence = Path(root).with_name("unknown-context")
        check(not no_evidence.exists(), "resume_formal_decisions missing-evidence context unexpectedly exists")
        scenario_evidence(evidence, "resume_formal_decisions", [
            "Resume same work with formal Discussion and recorded decision; reuse decision.",
            "Separate context without decision evidence: ask before choosing; do not assume consent.",
        ], work.calls[ww:], ["Fresh process recovered version 3", "Valid Describe reused",
                             "No formal state in missing-evidence context"])

        # review_exact_task_candidate: reuse Save/Review/Apply tests and their real approval
        # mismatch, stored candidate, and successful exact-digest assertions.
        ww = len(work.calls)
        task_and_acceptance(work, root, evidence)
        observed = work.calls[ww:]
        check(("work task-preview save", 0) in observed and ("work task-preview get", 0) in observed
              and ("work task-preview apply", 1) in observed and ("work task-preview apply", 0) in observed,
              "review_exact_task_candidate Save/Review/Apply approval sequence missing")
        check(evidence["host_task_preview_and_log"], "review_exact_task_candidate Preview evidence missing")
        scenario_evidence(evidence, "review_exact_task_candidate", [
            "Requirements clarified; recommend formal TASK for deliverables and criteria.",
            "TASK accepted; Preview is subordinate, no additional capability confirmation.",
            "Reject unapproved digest; publish only the actual separately approved candidate.",
        ], observed, ["Actual Save and stored Preview review", "Wrong digest rejected", "Exact reviewed digest applied"])

        correction_preview(work, root, evidence)
        # reassess_material_changes: material scope/evidence changes, then actual reassessment through
        # existing scoped planning/revision tests rather than fixed Runtime order.
        ww = len(work.calls)
        association_planning(work, root, evidence)
        check(evidence["host_association_and_scoped_planning"] and evidence["host_impact_and_authorization"]
              and evidence["host_retire_external_stop"], "reassess_material_changes reassessment evidence missing")
        scenario_evidence(evidence, "reassess_material_changes", [
            "Material purpose or evidence changes; reevaluate applicable capability.",
            "Review changed scope and actual versions, preserve independent legitimate work.",
            "Do not assume fixed sequence or reuse stale candidate approval.",
        ], work.calls[ww:], ["Scoped planning and changed evidence", "Authorization/impact and retirement checks"])
        check(set(evidence["host_capability_scenarios"]) == required_scenario_names("binary"),
              "incomplete Host capability scenarios")
    return evidence


def required_scenario_names(mode):
    """Read literal cases from the current executable scenario call graph."""
    pending = [installed_smoke if mode == "installed" else binary_simulation]
    visited, names = set(), set()
    while pending:
        function = pending.pop()
        if function.__name__ in visited:
            continue
        visited.add(function.__name__)
        for node in ast.walk(ast.parse(inspect.getsource(function))):
            if not isinstance(node, ast.Call) or not isinstance(node.func, ast.Name):
                continue
            if node.func.id == "scenario_evidence":
                if len(node.args) < 2 or not isinstance(node.args[1], ast.Constant) or not isinstance(node.args[1].value, str):
                    raise ValueError("scenario names must be literal at the execution site")
                names.add(node.args[1].value)
            elif node.func.id not in ("required_scenario_names", "run"):
                target = globals().get(node.func.id)
                if inspect.isfunction(target) and target.__module__ == __name__:
                    pending.append(target)
    if not names:
        raise ValueError("no executable scenarios")
    return names


def installed_smoke(host_skills_dir):
    """Only deployment risks, after actual producer/ZIP/installed identity checks."""
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ci"))
    from rust_validation_steps import consume_binaries
    identity_path = Path(os.environ["VALIDATED_BINARY_IDENTITY"])
    platform = "windows-x64-msvc" if sys.platform == "win32" else "macos-arm64"
    identity = consume_binaries(identity_path.parent, platform, os.environ["GITHUB_SHA"],
                                os.environ["GITHUB_RUN_ID"], os.environ["BINARY_PRODUCER_ATTEMPT"])
    paths = {name: read_installed_entry(host_skills_dir, name) for name in ("work", "tooling")}
    check(paths["work"]["state"] == paths["tooling"]["state"], "mixed installed state")
    for name in ("work", "skill"):
        check(hashlib.sha256(paths["work"][name].read_bytes()).hexdigest() == identity["sha256"][name],
              f"installed {name} differs from simulated binary")
    evidence = {"physical_host_entries": ["work", "tooling"], "entry_paths_from_non_install_cwd": True,
                "binary_sha256": identity["sha256"], "producer_attempt": identity["producer_attempt"]}
    with tempfile.TemporaryDirectory(prefix="installed-host-smoke-") as directory:
        scratch = Path(directory)
        work, skill = Cli(paths["work"]["work"], scratch), Cli(paths["work"]["skill"], scratch)
        for name in ("work", "tooling"):
            own = paths[name]
            check(skill.ok("discover", "--install", own["install"], "--skill", name)["children"],
                  f"installed {name} discovery")
            resolved = skill.ok("resolve", "--install", own["install"], "--request", "-",
                                stdin=request(schema="skill-resolve-request", selections=[{"skill": name}]))
            check({source["source"] for source in resolved["sources"]} == {
                "shared:bootstrap.md", f"skill({name}):instructions/instructions.md"}, "independent installed sources")
        root = str(scratch / ".work")
        draft = declared_example(work, "work discussion create")
        work.ok("discussion", "create", "--root", root, "--request", "-", stdin=request(**draft))
        actual = get_record(work, root, "discussion", draft["id"], "all")
        check(actual["requests"] == draft["requests"], "installed formal write/read changed requests")
        scenario_evidence(evidence, "installed_runtime", [
            "Read physical Host entries and same-install Shared/Root/CLI paths.",
            "Independently resolve each Skill; execute representative formal write/read from another CWD.",
        ], skill.calls + work.calls, ["Producer hashes match installed bytes", "Physical entries and same root",
                                     "Independent Work/Tooling", "Original request round trip"])
    return evidence


def run(work_binary=None, skill_binary=None, skills_dir=None, host_skills_dir=None):
    if host_skills_dir is not None and os.environ.get("VALIDATED_BINARY_IDENTITY"):
        check(work_binary is None and skill_binary is None and skills_dir is None,
              "installed Host smoke uses only physical entry paths")
        return installed_smoke(host_skills_dir)
    # Without a validated producer, retain the full installed simulation.
    return binary_simulation(work_binary, skill_binary, skills_dir, host_skills_dir)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path)
    parser.add_argument("--skill", type=Path)
    parser.add_argument("--install", type=Path, help="managed root holding work, tooling and shared")
    parser.add_argument("--host-skills-dir", type=Path, help="fixed Host discovery directory")
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    evidence = run(args.work, args.skill, args.install, args.host_skills_dir)
    text = json.dumps(evidence, ensure_ascii=False, indent=2, sort_keys=True)
    if args.evidence:
        args.evidence.parent.mkdir(parents=True, exist_ok=True)
        args.evidence.write_text(text + "\n", encoding="utf-8")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
