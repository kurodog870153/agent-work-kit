"""Public contract discovery and on-demand source loading."""

import shutil

from ..cli import check, request, response_id
from ..evidence import scenario_evidence


def cli_contract_smoke(work, skill, evidence):
    """Actual process startup and representative public wire boundaries."""
    calls = []
    for cli, prefix, contract in ((work, "work", "work-discussion-create-request"),
                                  (skill, "skill", "skill-resolve-request")):
        before = len(cli.calls)
        check(cli.raw("--help").returncode == 0, f"{prefix} --help failed")
        listing = cli.ok("list")
        command = {"work": "work discussion create", "skill": "skill resolve"}[prefix]
        leaves = listing["commands"]
        check(set(listing) == {"commands"} and any(
            leaf["command"] == command and leaf["description"] for leaf in leaves), f"{prefix} missing public leaf")
        description = cli.response_description(command.split()[1:])
        check(description["request_contract"] == contract, f"{command}: wrong request contract")
        check(description["response_contract"] == response_id(prefix, command.split()[1:]),
              f"{command}: wrong response contract")
        document = cli.ok("describe", "--contract", contract)
        check(document["contract_id"] == contract and document["kind"] == "request", "wrong request description")
        fields = {field["name"]: field for field in document["fields"]}
        check(fields["schema"]["choices"] == [contract], "incorrect request schema identifier")
        item = fields["requests" if prefix == "work" else "selections"]["items"]
        obj = cli.ok("describe", "--object", item["object_id"])
        check(obj["object_id"] == item["object_id"] and
              ("text" if prefix == "work" else "skill") in {field["name"] for field in obj["fields"]},
              "missing nested request field")
        invalid = cli.raw("unknown-command")
        check(invalid.returncode == 2 and invalid.stderr, f"{prefix} invalid usage mapping")
        evidence[f"{prefix}_commands"] = len(leaves)
        calls.extend(cli.calls[before:])
    evidence["public_discovery_checked"] = True
    scenario_evidence(evidence, "public_cli_boundary", [
        "Start each release binary from a non-install working directory.",
        "Inspect representative command, request and nested object; reject invalid argv.",
    ], calls, ["Both help commands succeed", "Typed public contracts", "Invalid usage exits 2"])


def on_demand_loading(skill, skills_dir, scratch, evidence):
    """Skills load only the requested branch, and each Skill resolves Shared on its own."""
    start = len(skill.calls)
    root = skill.ok("discover", "--install", skills_dir, "--skill", "work")
    check({child["node"] for child in root["children"]} == {"execute", "task", "technical"},
          "Work root children")
    check(not root["failures"], root["failures"])
    for phase in ("task", "execute"):
        found = skill.ok("discover", "--install", skills_dir, "--skill", "work", "--node", phase)
        check(not found["children"] and not found["failures"], f"{phase} must be a leaf")
    technical = skill.ok("discover", "--install", skills_dir, "--skill", "work", "--node", "technical")
    check(not technical["failures"] and {child["node"] for child in technical["children"]} ==
          {"technical/programming-language", "technical/application", "technical/framework", "technical/domain"},
          "Technical dimensions")
    check(not (skills_dir / "work" / "references").exists(), "legacy first-level references")

    common = {"shared:bootstrap.md", "skill(work):instructions/instructions.md"}
    prefix = "skill(work):instructions/"
    nodes = ["technical/programming-language/java", "technical/domain/software-development",
             "technical/domain/relational-data"]
    reference = {"node": nodes[0], "name": "lombok.md"}
    expected_technical = {prefix + "technical/instructions.md",
                          prefix + "technical/programming-language/instructions.md",
                          prefix + "technical/domain/instructions.md",
                          *(prefix + node + "/instructions.md" for node in nodes)}
    ref_source = prefix + nodes[0] + "/references/lombok.md"
    task_source = prefix + "task/instructions.md"
    execute_source = prefix + "execute/instructions.md"
    plain = request(schema="skill-resolve-request", selections=[{"skill": "work", "nodes": nodes}])
    plain_sources = skill.ok("resolve", "--install", skills_dir, "--request", "-", stdin=plain)["sources"]
    check({item["source"] for item in plain_sources} == common | expected_technical,
          "Independent technical ancestors; Reference not selected")

    wanted = scratch / "resolve-task.json"
    wanted.write_text(request(schema="skill-resolve-request", selections=[
        {"skill": "work", "nodes": ["task", *nodes], "references": [reference]}]), encoding="utf-8")
    sources = [item["source"] for item in skill.ok("resolve", "--install", skills_dir,
                                                   "--request", wanted)["sources"]]
    expected_technical.add(ref_source)
    check(set(sources) == common | expected_technical | {task_source} and len(sources) == len(set(sources)),
          "Task and applicable Technical sources, Reference and deduplication")
    evidence["on_demand_sources"] = len(sources)

    switched = scratch / "resolve-execute.json"
    switched.write_text(request(schema="skill-resolve-request", selections=[
        {"skill": "work", "nodes": ["execute", *nodes], "references": [reference]}]), encoding="utf-8")
    delta = skill.ok("switch", "--install", skills_dir, "--active", wanted, "--next", switched)
    check(delta["reset"] is False and set(delta["reused"]) == common | expected_technical
          and set(delta["added"]) == {execute_source} and set(delta["dropped"]) == {task_source},
          "Task to Execute retains still-applicable Technical sources")
    for active, next_input, stdin in (
        ("-", switched, wanted.read_text(encoding="utf-8")),
        (wanted, "-", switched.read_text(encoding="utf-8")),
    ):
        check(skill.ok("switch", "--install", skills_dir, "--active", active, "--next", next_input,
                       stdin=stdin) == delta, "Skill Switch transport changed the delta")
    skill.reject("invalid_request", "switch", "--install", skills_dir, "--active", "-", "--next", "-")
    next_sources = skill.ok("resolve", "--install", skills_dir, "--request", switched)["sources"]
    check({item["source"] for item in next_sources} == common | expected_technical | {execute_source},
          "Execute independently loads the selected Technical sources, not Task")
    scope_change = request(schema="skill-resolve-request", selections=[{"skill": "work", "nodes": ["execute"]}])
    dropped = skill.ok("switch", "--install", skills_dir, "--active", switched, "--next", "-", stdin=scope_change)
    check(dropped["reset"] is False and set(dropped["reused"]) == common | {execute_source}
          and not dropped["added"] and set(dropped["dropped"]) == expected_technical,
          "Scope change removes inapplicable Technical policies and References")

    language_nodes = ["technical/programming-language/rust", "technical/programming-language/lean",
                      "technical/domain/software-development", "technical/domain/formal-verification"]
    language_sources = skill.ok("resolve", "--install", skills_dir, "--request", "-", stdin=request(
        schema="skill-resolve-request", selections=[{"skill": "work", "nodes": language_nodes}]))["sources"]
    expected_languages = common | {prefix + "technical/instructions.md",
                                   prefix + "technical/programming-language/instructions.md",
                                   prefix + "technical/domain/instructions.md",
                                   *(prefix + node + "/instructions.md" for node in language_nodes)}
    check({item["source"] for item in language_sources} == expected_languages
          and len(language_sources) == len(expected_languages), "Independent applicable language and domain sources")

    skill.reject("ancestor_missing", "resolve", "--install", skills_dir, "--request", "-",
                 stdin=request(schema="skill-resolve-request",
                               selections=[{"skill": "work", "nodes": ["missing"]}]))
    skill.reject("undeclared_source", "resolve", "--install", skills_dir, "--request", "-",
                 stdin=request(schema="skill-resolve-request", selections=[
                     {"skill": "work", "nodes": [nodes[0]],
                      "references": [{"node": nodes[0], "name": "swagger.md"}]}]))
    skill.reject("undeclared_source", "resolve", "--install", skills_dir, "--request", "-",
                 stdin=request(schema="skill-resolve-request", selections=[
                     {"skill": "work", "nodes": ["execute"], "references": [reference]}]))
    scenario_evidence(evidence, "independent_technical_selection_and_switch", [
        "Host supplies applicable technical branches independently of formal work phase.",
        "Switch from Task to Execute with unchanged technical need; then change scope.",
        "Select applicable Rust, Lean and formal verification policies together in a separate context.",
    ], skill.calls[start:], ["Three independent root branches and exact applicable sources",
                             "Reference selection and ancestor deduplication",
                             "Phase switch reuses Technical; scope change drops it",
                             "Both transports agree; invalid requests and References reject"])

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
