"""Scoped planning, acceptance, revision, retirement and recovery."""

import json
import subprocess
import sys

from ..cli import TIMEOUT, check, request
from ..records import data_root, get_record, list_ids


class PlanningPreview:
    """Public CLI operations shared by the scoped planning scenarios."""

    def __init__(self, work, root):
        self.work = work
        self.root = root

    def send(self, *command, fields):
        return self.work.ok(*command, "--project-root", self.root, "--request", "-", stdin=request(**fields))

    def reject(self, reason, *command, fields):
        self.work.reject(reason, *command, "--project-root", self.root, "--request", "-", stdin=request(**fields))

    def save(self, plan, previous=None):
        return self.send("task-preview", "save", fields={**plan, "expected_digest": previous})["envelope"]

    def apply_fields(self, envelope):
        return dict(schema="work-task-preview-apply-request", id=envelope["preview"]["id"],
                    approved_digest=envelope["digest"])

    def review(self, envelope):
        id = envelope["preview"]["id"]
        actual = get_record(self.work, self.root, "task-preview", id, "preview,derived")
        check(actual["preview"] == envelope["preview"] and actual["digest"] == envelope["digest"],
              "saved candidate differs from reviewed Preview")
        check(actual["derived"]["conflict"] is None, actual["derived"])
        return actual

    def reference(self, kind, id, version):
        return dict(kind=kind, id=id, version=version)

    def scope(self, id, version, items=None):
        return dict(id=id, version=version, scope={"kind": "all"} if items is None else
                    {"kind": "requirements", "requirement_ids": items})

    def make_task(self, id, title, refs):
        return dict(schema="work-task-create-request", id=id, specification=dict(
            title=title, goal="Deliver the requested export", discussion_refs=refs,
            deliverables=[{"id": "dl1", "text": title}],
            criteria=[{"id": "c1", "text": "Export opens and follows the selected scope",
                       "deliverable_ids": ["dl1"]}]))


def verify_scoped_planning(preview, work, root):
    for id, requirement in (("scope-a", "CSV"), ("scope-b", "PDF")):
        preview.send("discussion", "create", fields=dict(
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
        preview.send("discussion", "round", fields=dict(
            schema="work-discussion-round-request", id=id, expected_version=1,
            changes=changes, round_evidence=[{"target": target,
                    "confirmed_by": [{"kind": "request", "id": "input-1"}]} for target in targets]))
    direct_discussion = "direct-request"
    preview.send("discussion", "create", fields=dict(schema="work-discussion-create-request", id=direct_discussion,
         requests=[{"id": "request-1", "text": "Direct export"}]))
    preview.send("discussion", "round", fields=dict(schema="work-discussion-round-request", id=direct_discussion,
         expected_version=1, changes={"goal": "Direct export"}, resolve_requests=["request-1"],
         round_evidence=[{"target": {"kind": "goal"}, "confirmed_by": [{"kind": "request", "id": "request-1"}]}]))
    direct = preview.make_task("direct-task", "Direct export", [dict(id=direct_discussion, version=2,
         requirements=[], constraints=[], decisions=[])])
    combined = preview.make_task("combined-task", "CSV and PDF", [
        dict(id=id, version=2, requirements=["R01"], constraints=["C01"], decisions=["D02"])
        for id in ("scope-a", "scope-b")])
    combined["specification"]["deliverables"] = [
        {"id": "dl-csv", "text": "CSV export"}, {"id": "dl-pdf", "text": "PDF export"}]
    combined["specification"]["criteria"] = [
        {"id": "c-csv", "text": "CSV decodes as UTF-8 and includes a header", "deliverable_ids": ["dl-csv"]},
        {"id": "c-pdf", "text": "PDF opens locally with network disabled", "deliverable_ids": ["dl-pdf"]},
        {"id": "c-regression", "text": "Existing exports remain unchanged", "deliverable_ids": []}]
    resolution = dict(discussion_ref=preview.reference("discussion", "scope-a", 2), requirement_id="R02",
                      resolution={"kind": "deferred", "decision_id": "D01"})
    plan = dict(schema="work-task-preview-save-request", id="association-plan", expected_digest=None,
                discussion_refs=[preview.scope("scope-a", 2), preview.scope("scope-b", 2), preview.scope(direct_discussion, 2)],
                drafts=[direct, combined],
                requirement_resolutions=[resolution])
    # A task-level criterion cannot substitute for delivery coverage.
    broken = json.loads(json.dumps(plan))
    broken["drafts"][1]["specification"]["criteria"].pop(1)
    preview.reject("rule_violation", "task-preview", "save", fields=broken)
    wrong_ref = json.loads(json.dumps(plan))
    wrong_ref["drafts"][1]["specification"]["discussion_refs"][1]["decisions"].append("D01")
    preview.reject("rule_violation", "task-preview", "save", fields=wrong_ref)
    preview.reject("rule_violation", "task-preview", "save", fields={**plan, "requirement_resolutions": []})
    first = preview.save(plan)
    context = preview.review(first)
    canonical = next(item["candidate"] for item in context["preview"]["tasks"]
                     if item.get("candidate", {}).get("id") == "combined-task")
    pinned = canonical["specification"]["discussion_refs"]
    resolved = []
    for ref in pinned:
        state = get_record(work, root, "discussion", ref["id"], "current_state",
                           version=ref["version"])["current_state"]
        resolved.append({field: [item for item in state[field] if item["id"] in ref[field]]
                         for field in ("requirements", "constraints", "decisions")})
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
    state = get_record(work, root, "discussion", ref["id"], "current_state", version=ref["version"])["current_state"]
    decision = next(item for item in state["decisions"] if item["id"] == deferred["resolution"]["decision_id"])
    check(any(item["id"] == deferred["requirement_id"] == "R02" for item in state["requirements"]) and
          decision["id"] == "D01" and "R02" in decision["deferred_requirement_ids"], "deferred evidence not resolved")
    # Independent working Preview, same Discussion and TASK, different candidate.
    alternative = preview.make_task("combined-task", "Different export", combined["specification"]["discussion_refs"])
    other_plan = {**plan, "id": "alternative-plan", "drafts": [alternative]}
    other = preview.save(other_plan)
    preview.review(other)
    preview.reject("approval_mismatch", "task-preview", "apply", fields={**preview.apply_fields(first), "approved_digest": other["digest"]})
    check(len(preview.send("task-preview", "apply", fields=preview.apply_fields(first))["records"]) == 2, "multi-task apply")
    conflict = get_record(work, root, "task-preview", "alternative-plan", "derived")["derived"]["conflict"]
    check(conflict == {"reason": "version_conflict", "records": [{"kind": "task", "id": "combined-task"}]},
          "Preview review did not expose the same structured stale candidate conflict")
    preview.reject("version_conflict", "task-preview", "apply", fields=preview.apply_fields(other))
    check((data_root(root) / "preview" / "task" / "alternative-plan.json").exists(), "stale preview lost")
    kept = {**other_plan, "discussion_refs": [preview.scope("scope-a", 2, ["R01"])],
            "drafts": [dict(schema="work-task-keep-request", id="combined-task", expected_version=1)],
            "requirement_resolutions": []}
    kept_preview = preview.save(kept, other["digest"])
    kept_context = preview.review(kept_preview)
    keep_ref = kept_context["preview"]["tasks"][0]["task_ref"]
    check(get_record(work, root, "task", keep_ref["id"], "specification",
                     version=keep_ref["version"])["specification"] == canonical["specification"],
          "Keep review lost the exact specification")
    preview.send("task-preview", "apply", fields=preview.apply_fields(kept_preview))
    direct_context = get_record(work, root, "task", "direct-task", "specification")
    check(direct_context["specification"]["discussion_refs"][0]["id"] == direct_discussion,
          "direct TASK lost its Discussion")
    return direct, combined, canonical


def requirement_state(work, root, discussion, item):
    ctx = get_record(work, root, "discussion", discussion, "derived")
    states = [state for state in ctx["derived"]["requirements"] if state["requirement_id"] == item]
    check(len(states) == 1 and states[0]["requirement_id"] == item, "wrong requirement scope")
    return states[0]["status"]


def verify_scoped_acceptance(preview, work, root, item_scope):
    # Deferral alone is not acceptance, while direct scoped evidence needs no TASK.
    overall = dict(schema="work-requirement-acceptance-record-request", id="scope-acceptance",
                   discussion_id="scope-a", discussion_version=2, scope={"kind": "discussion"},
                   verdict="passed", evidence="simulated direct evidence", origin={"source": "user"})
    preview.reject("rule_violation", "requirement-acceptance", "record", fields=overall)
    individual = {**overall, "scope": {"kind": "requirement", "requirement_id": "R02"}}
    accepted = preview.send("requirement-acceptance", "record", fields=individual)
    satisfied = dict(discussion_ref=preview.reference("discussion", "scope-a", 2), requirement_id="R02",
                     resolution={"kind": "already_satisfied", "acceptance_ref":
                                 preview.reference("requirement_acceptance", accepted["id"], accepted["version"])})
    only_resolution = dict(schema="work-task-preview-save-request", id="resolution-plan",
                           discussion_refs=[preview.scope("scope-a", 2, ["R02"])],
                           drafts=[], requirement_resolutions=[satisfied])
    resolution_preview = preview.save(only_resolution)
    reviewed_resolution = preview.review(resolution_preview)
    resolution_ref = reviewed_resolution["preview"]["requirement_resolutions"][0]["resolution"]["acceptance_ref"]
    conclusions = get_record(work, root, "requirement-acceptance", resolution_ref["id"], "conclusions",
                             version=resolution_ref["version"])["conclusions"]
    conclusions = [item for item in conclusions if item["scope"].get("requirement_id") == "R02"][-1:]
    check(len(conclusions) == 1 and conclusions[0]["verdict"] == "passed",
          "direct scoped acceptance evidence not resolved")
    check(not preview.send("task-preview", "apply", fields=preview.apply_fields(resolution_preview))["records"],
          "resolution created artificial TASK")

    # One shared TASK, two independent scoped conclusions with the same local R01 ID.
    task_refs = [preview.reference("task", "combined-task", 1)]
    preview.send("requirement-acceptance", "record", fields={**overall, "scope": item_scope,
         "expected_version": 1, "task_refs": task_refs, "evidence": "simulated CSV check"})
    preview.send("requirement-acceptance", "record", fields={**overall, "id": "scope-b-acceptance",
         "discussion_id": "scope-b", "scope": item_scope, "task_refs": task_refs,
         "verdict": "failed", "evidence": "simulated PDF failure"})

    check(requirement_state(work, root, "scope-a", "R01") == "passed",
          "scope A was affected by scope B's independent failure")
    check(requirement_state(work, root, "scope-b", "R01") == "failed",
          "scope B inherited scope A's passing conclusion")


def verify_revision_and_retirement(preview, work, root, combined, canonical, item_scope):
    # This fixture explicitly judges the new constraint material. Rust does not infer semantic impact.
    preview.send("discussion", "round", fields=dict(
        schema="work-discussion-round-request", id="scope-b", expected_version=2,
        changes={"constraints": {"add": [{"id": "C02", "text": "Verify file checksum"}]}},
        round_evidence=[{"target": {"kind": "constraint", "id": "C02"},
                         "confirmed_by": [{"kind": "request", "id": "input-1"}]}]))
    current = get_record(work, root, "task", "combined-task", "specification,derived")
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
        revise])
    revision = preview.save(revision_plan)
    revision_context = preview.review(revision)
    change = revision_context["derived"]["changes"][0]
    check(change["task_id"] == "combined-task" and "specification.criteria" in change["fields"],
          "review lost changed criteria field path")
    check(get_record(work, root, "task", "combined-task", "specification", version=1)
          ["specification"]["criteria"] == canonical["specification"]["criteria"], "review lost exact old criteria")
    candidate = revision["preview"]["tasks"][0]["candidate"]["specification"]
    check(candidate["criteria"] == [combined["specification"]["criteria"][0], revised_criterion,
                                    combined["specification"]["criteria"][2]], "revision lost unaffected criteria")
    preview.send("task-preview", "apply", fields=preview.apply_fields(revision))
    ready = get_record(work, root, "task", "combined-task", "derived")
    check(not host_ready(ready, False) and host_ready(ready, True),
          "specification approval was confused with execution authorization")
    check(requirement_state(work, root, "scope-a", "R01") == "passed",
          "scope B revision invalidated the unaffected scope A")
    check(requirement_state(work, root, "scope-b", "R01") == "needs_reconfirm", "scope B impact was not projected")

    # Model a still-running child process. Host, not Work, decides whether it
    # is safe to apply a separately approved retirement.
    retire = dict(schema="work-task-retire-request", id="combined-task", expected_version=2,
                  reason="simulated confirmed cancellation")
    retirement = dict(schema="work-task-preview-save-request", id="retire-plan", drafts=[
        retire])
    approved_retire = preview.save(retirement)
    preview.review(approved_retire)

    def host_retire(process):
        if process.poll() is None:
            return False
        preview.send("task-preview", "apply", fields=preview.apply_fields(approved_retire))
        return True

    with subprocess.Popen([sys.executable, "-c", "import sys; sys.stdin.read()"],
                          stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
                          stderr=subprocess.DEVNULL) as external:
        try:
            check(not host_retire(external), "running external job was falsely retired")
            still_open = get_record(work, root, "task", "combined-task", "status")
            check(still_open["status"] == "open" and still_open["version"] == 2,
                  "blocked retirement changed formal TASK")
            check((data_root(root) / "preview" / "task" / "retire-plan.json").exists(), "retire preview lost")
            external.stdin.close()
            external.wait(timeout=TIMEOUT)
            check(host_retire(external), "retirement did not proceed after actual external stop")
        finally:
            if external.poll() is None:
                external.kill()
                external.wait(timeout=TIMEOUT)
    retired = get_record(work, root, "task", "combined-task", "status,derived")
    check(retired["status"] == "retired" and any(b["reason"] == "task_not_open" for b in retired["derived"]["execution_blockers"]), retired)
    preview.reject("rule_violation", "task", "complete", fields=dict(
        schema="work-task-complete-request", id="combined-task", expected_version=3))


def verify_interrupted_apply(preview, work, root, direct):
    # Simulate the exact published-candidate state of an interrupted Apply
    # using only separately approved public CLI operations. Actual write-fault
    # injection remains in the Rust Store regression tests.
    resume_drafts = [preview.make_task(id, id, direct["specification"]["discussion_refs"]) for id in ("resume-a", "resume-b")]
    resume = preview.save(dict(schema="work-task-preview-save-request", id="resume-plan", drafts=resume_drafts))
    preview.review(resume)
    first_part = preview.save(dict(schema="work-task-preview-save-request", id="resume-part", drafts=resume_drafts[:1]))
    preview.review(first_part)
    check(first_part["preview"]["tasks"][0]["candidate"] == resume["preview"]["tasks"][0]["candidate"],
          "resume fixture did not produce the exact approved candidate")
    preview.send("task-preview", "apply", fields=preview.apply_fields(first_part))
    check(get_record(work, root, "task", "resume-a", "version")["version"] == 1,
          "first candidate was not formally published")
    check("resume-plan" in list_ids(work, root, "task-preview"), "original approved Preview lost")
    check("resume-b" not in list_ids(work, root, "task"), "unpublished candidate already exists")
    preview.review(resume)
    recovered = preview.send("task-preview", "apply", fields=preview.apply_fields(resume))["records"]
    check({(item["id"], item["version"]) for item in recovered} == {("resume-a", 1), ("resume-b", 1)},
          "exact approved candidates did not resume without duplicate versions")
    check("resume-plan" not in list_ids(work, root, "task-preview"), "successful recovery retained Preview")
    check(all(get_record(work, root, "task", id, "version")["version"] == 1
              for id in ("resume-a", "resume-b")), "recovery rewrote formal history")


def reassess_planning(work, root, evidence):
    preview = PlanningPreview(work, root)
    item_scope = {"kind": "requirement", "requirement_id": "R01"}
    direct, combined, canonical = verify_scoped_planning(preview, work, root)
    verify_scoped_acceptance(preview, work, root, item_scope)
    verify_revision_and_retirement(preview, work, root, combined, canonical, item_scope)
    verify_interrupted_apply(preview, work, root, direct)
    evidence["host_preview_exact_candidate_resume"] = True
    evidence["host_association_and_scoped_planning"] = True
    evidence["host_scoped_acceptance_isolation"] = True
    evidence["host_impact_and_authorization"] = True
    evidence["host_retire_external_stop"] = True
    evidence["host_criteria_and_resolved_review"] = True
