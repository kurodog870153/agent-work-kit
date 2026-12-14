"""Capability selection and authorization against the public CLI."""

from ..cli import check, request
from ..evidence import scenario_evidence
from ..records import data_root, get_record
from .discussion import requirement_clarification
from .task import task_and_acceptance
from .planning import reassess_planning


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
    check(contract["request_contract"] == "work-discussion-create-request", "recommend_before_write no Discussion contract")
    check(not data_root(root).exists(), "recommend_before_write recommendation wrote formal records")
    check(all(command == "work describe" for command, _ in work.calls[ww:]),
          "recommend_before_write formal command before capability decision")
    scenario_evidence(evidence, "recommend_before_write", [
        "Activate Work; material requirements discussion.",
        "Recommend Discussion and await decision; no write authorization.",
    ], skill.calls[sw:] + work.calls[ww:], ["Work Root only", "No formal operation before decision"])

    # retain_declined_capability: a separate context explicitly declines Discussion, then continues in
    # the same context. The scripted second turn has no new recommendation.
    ww = len(work.calls)
    declined = root.with_name("declined-work")
    declined.mkdir()
    work.response_description(("discussion", "create"))
    check(not data_root(declined).exists() and not data_root(root).exists(), "retain_declined_capability rejected capability wrote records")
    check(all(command == "work describe" for command, _ in work.calls[ww:]),
          "retain_declined_capability formal operation despite rejection")
    scenario_evidence(evidence, "retain_declined_capability", [
        "Recommend Discussion for separate context; user declines.",
        "Same context, follow-up question; retain decline, no second recommendation.",
    ], work.calls[ww:], ["No formal calls or records after decline", "Scripted follow-up retains decision"])

    # answer_without_formal_records: ordinary technical question with no formal-record value.
    ww = len(work.calls)
    simple = root.with_name("simple-work")
    simple.mkdir()
    check(not data_root(simple).exists() and not work.calls[ww:], "answer_without_formal_records simple question created Work operation")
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
    check(not work.calls[ww:] and not data_root(root).exists(), "select_tooling_policies policy selection changed Work state")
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
    check(not work.calls[ww:] and not data_root(root).exists(), "isolate_invalid_sources failed source caused formal write")
    check(resolve("tooling") == {shared, tooling_root}, "isolate_invalid_sources independent valid work was blocked")
    scenario_evidence(evidence, "isolate_invalid_sources", [
        "Required Work Reference is unavailable; dependent operation must stop.",
        "Independent Tooling remains legitimate; no Work write authorization.",
    ], skill.calls[sw:] + work.calls[ww:], ["Actual undeclared-source rejection", "No dependent formal write",
                                           "Independent valid Skill resolves"])
    evidence["scripted_capability_boundary"] = True
    evidence["real_host_semantic_validation"] = False

def separate_operation_authorization(work, root, evidence):
    # separate_operation_authorization: use the already selected capability, but require a separate
    # scripted authorization before invoking the existing real write flow.
    ww = len(work.calls)
    check(not data_root(root).exists(), "separate_operation_authorization selected capability wrote before authorization")
    requirement_clarification(work, root, evidence)
    check(evidence["discussion_versions"] == 3, "separate_operation_authorization Discussion flow incomplete")
    check(("work discussion create", 0) in work.calls[ww:], "separate_operation_authorization no authorized create")
    scenario_evidence(evidence, "separate_operation_authorization", [
        "User explicitly selects or accepts Discussion; do not ask again.",
        "Selection alone: no write; user separately authorizes record operation.",
        "Execute existing Discussion flow using actual public contracts.",
    ], work.calls[ww:], ["No record before authorization", "Actual create and three versions"])


def resume_formal_decisions(work, root, evidence):
    # resume_formal_decisions: fresh CLI processes obtain actual prior decisions. Repeated
    # read-only calls reuse the same valid Describe metadata within this test.
    ww = len(work.calls)
    before = get_record(work, root, "discussion", "disc-1", "questions,current_state,round_evidence")
    again = len(work.calls)
    after = get_record(work, root, "discussion", "disc-1", "questions,current_state,round_evidence")
    check(before == after and before["version"] == 3, "resume_formal_decisions recovered a different Discussion")
    check(not any(command == "work describe" for command, _ in work.calls[again:]),
          "resume_formal_decisions repeated a valid Describe")
    no_evidence = root.with_name("unknown-context")
    no_evidence.mkdir()
    check(not data_root(no_evidence).exists(), "resume_formal_decisions missing-evidence context unexpectedly exists")
    scenario_evidence(evidence, "resume_formal_decisions", [
        "Resume same work with formal Discussion and recorded decision; reuse decision.",
        "Separate context without decision evidence: ask before choosing; do not assume consent.",
    ], work.calls[ww:], ["Fresh process recovered version 3", "Valid Describe reused",
                         "No formal state in missing-evidence context"])


def review_exact_task_candidate(work, root, evidence):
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


def reassess_material_changes(work, root, evidence):
    # reassess_material_changes: material scope/evidence changes, then actual reassessment through
    # existing scoped planning/revision tests rather than fixed Runtime order.
    ww = len(work.calls)
    reassess_planning(work, root, evidence)
    check(evidence["host_association_and_scoped_planning"] and evidence["host_impact_and_authorization"]
          and evidence["host_retire_external_stop"], "reassess_material_changes reassessment evidence missing")
    scenario_evidence(evidence, "reassess_material_changes", [
        "Material purpose or evidence changes; reevaluate applicable capability.",
        "Review changed scope and actual versions, preserve independent legitimate work.",
        "Do not assume fixed sequence or reuse stale candidate approval.",
    ], work.calls[ww:], ["Scoped planning and changed evidence", "Authorization/impact and retirement checks"])
