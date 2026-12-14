"""Review and apply an exact TASK candidate, then verify execution and acceptance."""

import json
import shutil

from ..cli import check, request
from ..evidence import scenario_evidence
from ..records import data_root, get_record, list_ids


def task_and_acceptance(work, root, evidence):
    """TASK, Execution/Attempt, two-level Acceptance, Revise and trace."""
    send = lambda *command, body: work.ok(*command, "--project-root", root, "--request", "-", stdin=body)  # noqa: E731
    task = request(schema="work-task-create-request", id="task-1", specification={
        "title": "Export", "goal": "Users can export",
        "deliverables": [{"id": "dl1", "text": "Export as PDF"}],
        "discussion_refs": [{"id": "disc-1", "version": 3, "requirements": [], "constraints": [], "decisions": ["dec1"]}],
        "criteria": [{"id": "c1", "text": "PDF opens", "deliverable_ids": ["dl1"]},
                     {"id": "c2", "text": "Docs updated", "deliverable_ids": []}]})

    def store_bytes():
        return {path.relative_to(data_root(root)): path.read_bytes()
                for path in data_root(root).rglob("*") if path.is_file()}

    def reviewed_task(draft, *, prior_publication_grant, reply_grants_publication):
        fields = dict(schema="work-task-preview-save-request", id="plan-1", drafts=[json.loads(draft)])
        formal_before = work.ok("task", "get", "--project-root", root, "--ids", "all", "--fields", "all")
        first = send("task-preview", "save", body=request(**fields))["envelope"]
        path = data_root(root) / "preview" / "task" / "plan-1.json"
        check(path.exists(), "Preview not stored")
        second = send("task-preview", "save", body=request(**{**fields, "expected_digest": first["digest"]}))["envelope"]
        reviewed = json.loads(path.read_text(encoding="utf-8"))
        check(reviewed == second, "stored Preview differs from returned envelope")
        check(list(path.parent.iterdir()) == [path], "duplicate Preview file")
        check(work.ok("task", "get", "--project-root", root, "--ids", "all", "--fields", "all") == formal_before,
              "Save or replacement published a formal TASK before approval")
        query = get_record(work, root, "task-preview", "plan-1")
        check({key: query[key] for key in ("schema", "digest", "preview")} == reviewed, "CLI review differs from saved Preview")
        check("derived" not in query and "version" not in query, "Preview Get all expanded Derived or Version")
        check(list_ids(work, root, "task-preview") == ["plan-1"], "Preview list missing saved candidate")
        check(get_record(work, root, "task-preview", "plan-1", "derived")["derived"]["conflict"] is None,
              "saved Preview conflicts before approval")

        def publish(approved_digest, publication_granted):
            if approved_digest == reviewed["digest"] and publication_granted:
                send("task-preview", "apply", body=request(
                    schema="work-task-preview-apply-request", id=reviewed["preview"]["id"],
                    approved_digest=approved_digest))

        before = len(work.calls)
        unchanged = store_bytes()
        for digest, grant in ((None, False), (None, True), (reviewed["digest"], False),
                              (first["digest"], True)):
            publish(digest, grant)
            check(not work.calls[before:] and store_bytes() == unchanged,
                  "missing, out-of-scope or stale approval facts changed the store")
        apply = dict(schema="work-task-preview-apply-request", id=reviewed["preview"]["id"],
                     approved_digest=reviewed["digest"])
        work.reject("approval_mismatch", "task-preview", "apply", "--project-root", root, "--request", "-",
                    stdin=request(**{**apply, "approved_digest": "not approved"}))
        check(store_bytes() == unchanged, "wrong-digest Apply changed the store")
        # Script one explicit reply after review. For a revision, retain the
        # effective publication grant and acquire only the new Digest approval.
        publication_granted = prior_publication_grant or reply_grants_publication
        publish(reviewed["digest"], publication_granted)
        check(not path.exists(), "successful Apply retained Preview")
        return publication_granted

    review_start = len(work.calls)
    # This reply also grants the version-1 execution, to be used after publication.
    execution_granted = True
    publication_granted = reviewed_task(task, prior_publication_grant=False, reply_grants_publication=True)
    log = data_root(root) / "log" / "task-1"

    def record_first_attempt(execution_granted):
        if execution_granted:
            log.mkdir(parents=True)
            (log / "build.log").write_text("initial build failed", encoding="utf-8")
            send("execution", "record", body=request(
                schema="work-execution-record-request", id="exec-1", task_id="task-1", task_version=1,
                attempt={"id": "at-1", "result": "failed", "changes": ["added button"], "anomalies": ["timeout"]}))

    check(get_record(work, root, "task", "task-1", "status")["version"] == 1,
          "authorized publication did not produce version 1")
    before = len(work.calls)
    published = store_bytes()
    record_first_attempt(False)
    check(not work.calls[before:] and store_bytes() == published and not log.exists(),
          "publication-scoped grant allowed execution")
    record_first_attempt(execution_granted)
    (log / "retry").mkdir()
    (log / "retry" / "test.log").write_text("export test passed", encoding="utf-8")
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
    work.reject("rule_violation", "task", "complete", "--project-root", root, "--request", "-", stdin=complete(1))
    send("task-acceptance", "record", body=accept(1, None, "failed"))
    work.reject("rule_violation", "task", "complete", "--project-root", root, "--request", "-", stdin=complete(1))
    send("task-acceptance", "record", body=accept(1, 1, "passed"))
    send("task", "complete", body=complete(1))

    # Requirement Acceptance is a separate record that completion did not create.
    work.reject("not_found", "requirement-acceptance", "get", "--project-root", root, "--ids", "req-1", "--fields", "all")
    requirement = lambda expected, version: request(  # noqa: E731
        **{"schema": "work-requirement-acceptance-record-request", "id": "req-1", "discussion_id": "disc-1", "discussion_version": 3, "scope": {"kind": "discussion"},
           **({"expected_version": expected} if expected else {}), "verdict": "passed", "evidence": "user confirmed",
           "origin": {"source": "user"}, "task_refs": [{"kind": "task", "id": "task-1", "version": version}]})
    send("requirement-acceptance", "record", body=requirement(None, 2))

    # Revise: affected Acceptance must be confirmed again and history is kept.
    reviewed_task(request(
        schema="work-task-revise-request", id="task-1", expected_version=2, reason="also CSV",
        changes={"deliverables": {"update": [{"id": "dl1", "text": "Export as PDF and CSV"}]},
                 "criteria": {"update": [{"id": "c1", "text": "PDF and CSV open", "deliverable_ids": ["dl1"]}]}},
        reconfirm_requirements=[{"discussion_id": "disc-1", "scope": {"kind": "discussion"}}]),
        prior_publication_grant=publication_granted, reply_grants_publication=False)
    work.reject("rule_violation", "task", "complete", "--project-root", root, "--request", "-", stdin=complete(3))
    check(get_record(work, root, "discussion", "disc-1", "derived")["derived"]["overall"] == "needs_reconfirm",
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
            refs = get_record(work, root, "task", task_id, "specification")["specification"]["discussion_refs"]
            check([ref["id"] for ref in refs] == ["disc-1"], f"{kind}: pinned Discussion missing")
            discussion_id = refs[0]["id"]
        check(discussion_id == "disc-1", f"{kind}: wrong Discussion anchor")
        check(list_ids(work, root, "task", "--discussion-ids", discussion_id) == ["task-1"], kind)
        check(list_ids(work, root, "execution", "--task-ids", "task-1") == ["exec-1"], kind)
        check(list_ids(work, root, "task-acceptance", "--task-ids", "task-1") == ["acc-1"], kind)
        check(list_ids(work, root, "requirement-acceptance", "--discussion-ids", discussion_id) == ["req-1"], kind)
        latest_attempt = get_record(work, root, "execution", "exec-1", "attempts")["attempts"]
        check([item["id"] for item in latest_attempt] == ["at-1", "at-2"] and latest_attempt[-1]["result"] == "succeeded",
              "latest Attempt missing from anchor")
    status = work.ok("status", "--project-root", root)
    check(all(status[kind.replace("-", "_")]["exists"] and status[kind.replace("-", "_")]["total"] == 1
              for kind, _ in anchors), status)
    check(status["execution"]["counts"] ==
          [{"status": name, "count": count} for name, count in (("succeeded", 1), ("failed", 0), ("interrupted", 0))],
          status)
    check(status["task"]["counts"] ==
          [{"status": name, "count": count} for name, count in (("open", 0), ("completed", 1), ("retired", 0))],
          status)
    check(not (data_root(root) / "txn").exists(), "unexpected transaction directory")
    check(not (data_root(root) / "write.tmp").exists(), "temporary file survived a successful write")
    check("build.log" not in json.dumps(work.ok("status", "--project-root", root)), "Log leaked into formal status")
    shutil.rmtree(log)
    check("export test" in json.dumps(get_record(work, root, "execution", "exec-1", "attempts")),
          "formal verification depended on disposable Log")
    latest_conclusion = get_record(work, root, "task-acceptance", "acc-1", "conclusions")["conclusions"]
    latest_conclusion = [item for item in latest_conclusion if item["criterion_id"] == "c1"][-1:]
    check(len(latest_conclusion) == 1 and latest_conclusion[0]["criterion_id"] == "c1"
          and latest_conclusion[0]["verdict"] == "passed", "latest formal conclusion not selected")
    evidence["record_query_anchors"] = len(anchors)
    evidence["host_task_preview_and_log"] = True
    evidence["actual_success_and_error_wire_contracts_checked"] = True
    scenario_evidence(evidence, "independent_candidate_and_operation_authority", [
        "After Save/Review, exercise both decisions missing, approval only, grant only, and stale approval.",
        "One reply approves the exact digest and explicitly grants publication and execution of TASK version 1.",
        "Observe the published TASK. Exercise publication-only permission, then use the explicit execution grant.",
        "Review the revision and approve its new digest; reuse the effective publication grant.",
    ], work.calls[review_start:], ["Rejected branches preserve CLI call count and store bytes",
                                   "CLI rejected the wrong digest without mutation",
                                   "Exact approval supports publication; execution needs its own grant",
                                   "Revision preserves history and requires fresh approval"])
