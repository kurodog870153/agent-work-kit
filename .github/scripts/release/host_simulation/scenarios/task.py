"""Review and apply an exact TASK candidate, then verify execution and acceptance."""

import json
import shutil

from ..cli import check, request
from ..evidence import scenario_evidence
from ..records import data_root, get_record, list_ids


def task_and_acceptance(work, skill, skills_dir, root, evidence):
    """TASK, Execution/Attempt, two-level Acceptance, Revise and trace."""
    send = lambda *command, body: work.ok(*command, "--project-root", root, "--request", "-", stdin=body)  # noqa: E731
    task = request(schema="work-task-create-request", id="task-1", specification={
        "title": "Export", "goal": "Users can export",
        "deliverables": [{"id": "dl1", "text": "Export as PDF"}],
        "discussion_refs": [{"id": "disc-1", "version": 3, "requirements": [], "constraints": [], "decisions": ["dec1"]}],
        "constraints": [{"id": "export-format", "text": "Preserve PDF export compatibility"}],
        "criteria": [{"id": "c1", "text": "PDF opens", "deliverable_ids": ["dl1"]},
                     {"id": "c2", "text": "Designated reviewer confirms the docs update", "deliverable_ids": []}]})

    def store_bytes():
        return {path.relative_to(data_root(root)): path.read_bytes()
                for path in data_root(root).rglob("*") if path.is_file()}

    def formal_tasks():
        ids = list_ids(work, root, "task")
        if not ids:
            return []
        records = work.ok("task", "get", "--project-root", root, "--ids", ",".join(ids), "--fields", "all")
        check([record["id"] for record in records] == ids, "TASK snapshot omitted a listed ID")
        return records

    def reviewed_task(draft, *, prior_publication_grant, reply_grants_publication):
        candidate = json.loads(draft)
        earlier = json.loads(draft)
        if "specification" in earlier:
            earlier["specification"]["title"] = "Earlier TASK candidate"
        else:
            earlier["changes"]["deliverables"]["update"][0]["text"] = "Export as PDF and spreadsheet"
        fields = dict(schema="work-task-preview-save-request", id="plan-1", drafts=[earlier])
        formal_before = formal_tasks()
        first = send("task-preview", "save", body=request(**fields))["envelope"]
        path = data_root(root) / "preview" / "task" / "plan-1.json"
        check(path.exists(), "Preview not stored")
        replacement = {**fields, "drafts": [candidate], "expected_digest": first["digest"]}
        second = send("task-preview", "save", body=request(**replacement))["envelope"]
        check(first["digest"] != second["digest"], "material revision retained the previous digest")
        reviewed = json.loads(path.read_text(encoding="utf-8"))
        check(reviewed == second, "stored Preview differs from returned envelope")
        check(list(path.parent.iterdir()) == [path], "duplicate Preview file")
        check(formal_tasks() == formal_before,
              "Save or replacement published a formal TASK before approval")
        query = get_record(work, root, "task-preview", "plan-1")
        check({key: query[key] for key in ("schema", "digest", "preview")} == reviewed, "CLI review differs from saved Preview")
        check("derived" not in query and "version" not in query, "Preview Get all expanded Derived or Version")
        check(list_ids(work, root, "task-preview") == ["plan-1"], "Preview list missing saved candidate")
        check(get_record(work, root, "task-preview", "plan-1", "derived")["derived"]["conflict"] is None,
              "saved Preview conflicts before approval")

        def publish(requested_digest, active_approval, publication_granted):
            if requested_digest == reviewed["digest"] == active_approval and publication_granted:
                send("task-preview", "apply", body=request(
                    schema="work-task-preview-apply-request", id=reviewed["preview"]["id"],
                    approved_digest=requested_digest))

        before = len(work.calls)
        unchanged = store_bytes()
        for digest, grant in ((None, False), (None, True), (reviewed["digest"], False),
                              (first["digest"], True)):
            publish(reviewed["digest"], digest, grant)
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
        def resave():
            before_resave = store_bytes()
            identical = send("task-preview", "save", body=request(
                **{**replacement, "expected_digest": reviewed["digest"]}))["envelope"]
            check(identical == reviewed and store_bytes() == before_resave,
                  "identical Save changed the approved Preview or store")
            return identical["digest"]

        active_approval = reviewed["digest"]
        lifecycle_start = len(work.calls)
        if "specification" in earlier:
            for event in ("cancelled", "deleted", "completed", "approval revoked"):
                check(active_approval == reviewed["digest"] and publication_granted,
                      f"{event}: fixture requires a valid approval and independent grant")
                # Script a Host observation about the previous review. The
                # same-content Save stands in for the currently available candidate.
                old_approval = active_approval
                active_approval = None
                current_digest = resave()
                check(current_digest == old_approval, f"{event}: expected the same candidate digest")
                before, unchanged = len(work.calls), store_bytes()
                publish(old_approval, active_approval, publication_granted)
                check(len(work.calls) == before and store_bytes() == unchanged,
                      f"{event}: invalidated approval reached Apply or changed the store")
                reread = get_record(work, root, "task-preview", "plan-1")
                check({key: reread[key] for key in ("schema", "digest", "preview")} == reviewed,
                      f"{event}: fresh review did not match the exact candidate")
                # A new scripted user reply approves the result of that review.
                active_approval = reread["digest"]
        publish(resave(), active_approval, publication_granted)
        check(not path.exists(), "successful Apply retained Preview")
        if "specification" in earlier:
            check(formal_tasks() != formal_before, "fresh approval did not publish the TASK")
            scenario_evidence(evidence, "task_preview_approval_lifecycle", [
                "Start each turn with an exact reviewed approval and a separate publication grant.",
                "Observe cancellation, deletion, completion or revocation and invalidate the previous approval.",
                "Review the available candidate again and obtain a fresh approval before publication.",
            ], work.calls[lifecycle_start:], [
                "Same-content Save preserves the digest after each simulated Host observation",
                "Each invalidated approval leaves CLI call count and store bytes unchanged despite the valid grant",
                "Exact fresh review and approval permit publication and Preview cleanup",
            ])
        return publication_granted

    task_policy_start = len(skill.calls)
    task_policy = skill.ok("resolve", "--install", skills_dir, "--request", "-", stdin=request(
        schema="skill-resolve-request", selections=[{"skill": "work", "nodes": ["task", "technical/domain/software-development"]}]))
    technical_sources = ["skill(work):instructions/technical/instructions.md",
                         "skill(work):instructions/technical/domain/instructions.md",
                         "skill(work):instructions/technical/domain/software-development/instructions.md"]
    check([item["source"] for item in task_policy["sources"]] ==
          ["shared:bootstrap.md", "skill(work):instructions/instructions.md",
           "skill(work):instructions/task/instructions.md", *technical_sources], "wrong Task and Technical source chain")
    review_start = len(work.calls)
    # This reply also grants the version-1 execution, to be used after publication.
    execution_granted = True
    publication_granted = reviewed_task(task, prior_publication_grant=False, reply_grants_publication=True)
    log = data_root(root) / "log" / "task-1"

    def resolve_execute():
        result = skill.ok("resolve", "--install", skills_dir, "--request", "-", stdin=request(
            schema="skill-resolve-request", selections=[{"skill": "work", "nodes": ["execute", "technical/domain/software-development"]}]))
        check([item["source"] for item in result["sources"]] ==
              ["shared:bootstrap.md", "skill(work):instructions/instructions.md",
               "skill(work):instructions/execute/instructions.md", *technical_sources],
              "wrong Execute and Technical source chain")
        return result

    def record_first_attempt(target, approved, granted, declined, material_conflict=False):
        if target == "task-1" and approved and granted and not declined and not material_conflict:
            resolve_execute()
            log.mkdir(parents=True)
            (log / "build.log").write_text("initial build failed", encoding="utf-8")
            send("execution", "record", body=request(
                schema="work-execution-record-request", id="exec-1", task_id="task-1", task_version=1,
                attempt={"id": "at-1", "result": "failed", "changes": ["added button"], "anomalies": ["timeout"]}))

    check(get_record(work, root, "task", "task-1", "status")["version"] == 1,
          "authorized publication did not produce version 1")
    specification = get_record(work, root, "task", "task-1", "specification")["specification"]
    check(specification["constraints"] == [{"id": "export-format", "text": "Preserve PDF export compatibility"}],
          "Task-specific constraints did not round-trip")
    before = len(work.calls)
    published = store_bytes()
    skill_before = len(skill.calls)
    for facts in ((None, True, True, False), ("task-1", None, True, False),
                  ("task-1", True, None, False), ("task-1", True, False, False),
                  ("task-1", True, True, True)):
        record_first_attempt(*facts)
    check(not work.calls[before:] and not skill.calls[skill_before:]
          and store_bytes() == published and not log.exists(),
          "unresolved target, approval, grant or refusal allowed execution")
    invalid_sources = root.with_name("missing-execute")
    shutil.copytree(skills_dir / "shared", invalid_sources / "shared")
    invalid_work_root = invalid_sources / "work" / "instructions"
    invalid_work_root.mkdir(parents=True)
    shutil.copyfile(skills_dir / "work" / "instructions" / "instructions.md", invalid_work_root / "instructions.md")
    skill.reject("ancestor_missing", "resolve", "--install", invalid_sources, "--request", "-", stdin=request(
        schema="skill-resolve-request", selections=[{"skill": "work", "nodes": ["execute"]}]))
    check(not work.calls[before:] and store_bytes() == published and not log.exists(),
          "missing Execute source allowed execution")
    invalid_technical = root.with_name("missing-technical")
    shutil.copytree(skills_dir / "shared", invalid_technical / "shared")
    shutil.copytree(skills_dir / "work", invalid_technical / "work")
    (invalid_technical / "work/instructions/technical/domain/software-development/instructions.md").unlink()
    skill.reject("ancestor_missing", "resolve", "--install", invalid_technical, "--request", "-", stdin=request(
        schema="skill-resolve-request", selections=[{"skill": "work", "nodes": ["execute", "technical/domain/software-development"]}]))
    check(not work.calls[before:] and store_bytes() == published and not log.exists(),
          "missing necessary technical source allowed execution")
    # A material specification conflict is a Host fact, not a resolver error.
    # The valid source set supplies no authority to change the approved specification.
    resolve_execute()
    record_first_attempt("task-1", True, execution_granted, False, material_conflict=True)
    check(not work.calls[before:] and store_bytes() == published and not log.exists(),
          "unresolved material technical conflict changed the approved specification or executed work")
    scenario_evidence(evidence, "formal_technical_policy_boundary", [
        "Plan an approved software task with a task-specific constraint; select Technical separately.",
        "Required Software Development source is missing in a separate fixture; reject dependent execution.",
        "Sources become valid but a scripted material conflict remains; stop until the conflict is resolved.",
    ], skill.calls[task_policy_start:], ["Task and Execute select Technical independently",
                                        "Task-specific constraint round-tripped; formal bytes unchanged",
                                        "Invalid necessary source and unresolved conflict cause no dependent Work call"])
    record_first_attempt("task-1", True, execution_granted, False)
    failed = get_record(work, root, "execution", "exec-1", "attempts")
    check(failed["version"] == 1 and len(failed["attempts"]) == 1
          and failed["attempts"][0]["result"] == "failed"
          and failed["attempts"][0]["task_version"] == 1, "failed Attempt not confirmed")

    # Same valid source context and execution grant on resume.
    resume_skill_start = len(skill.calls)
    (log / "retry").mkdir()
    (log / "retry" / "test.log").write_text("export test passed", encoding="utf-8")
    attempt = {"id": "at-2", "result": "succeeded", "changes": ["fixed timeout"], "verification": ["export test"]}
    body = dict(schema="work-execution-record-request", id="exec-1", task_id="task-1", task_version=1, attempt=attempt)
    work.reject("version_conflict", "execution", "record", "--project-root", root, "--request", "-",
                stdin=request(**body, expected_version=2))
    after_rejection = get_record(work, root, "execution", "exec-1", "attempts")
    check(after_rejection == failed, "rejected save changed the Attempt history")
    # Model loss of the reply by discarding the response to the real write.
    send("execution", "record", body=request(**body, expected_version=after_rejection["version"]))
    recovered = get_record(work, root, "execution", "exec-1", "attempts")
    check(recovered["version"] == 2 and len(recovered["attempts"]) == 2
          and recovered["attempts"][0] == failed["attempts"][0]
          and all(recovered["attempts"][1][field] == value for field, value in attempt.items())
          and recovered["attempts"][1]["task_version"] == 1, "recovery lost evidence or duplicated an Attempt")
    check(not skill.calls[resume_skill_start:], "resume reloaded the still-valid Execute source")
    scenario_evidence(evidence, "execute_entry_and_attempt_recovery", [
        "Stop for unknown target, approval or grant, publication-only authority, or a conflicting refusal.",
        "Use the explicit execution grant and load Execute. Save the observed failed outcome.",
        "Resume under the same sources and grant. Inspect state after rejected save and after simulated loss of the next reply.",
    ], skill.calls[skill_before:] + work.calls[before:], [
        "Denied branches preserve files and make no dependent Work calls",
        "Missing Execute source is rejected by Skill CLI",
        "Execute resolves Shared, Work Root, Execute and applicable Technical policies in order",
        "Failed and recovered Attempts retain actual TASK version 1, distinct IDs and evidence",
        "Rejected save preserves history; confirmed write needs no replay or new source resolution",
    ])
    complete = lambda version: request(schema="work-task-complete-request", id="task-1", expected_version=version)  # noqa: E731

    def accept(version, expected, verdict):
        fields = dict(schema="work-task-acceptance-record-request", id="acc-1", task_id="task-1", task_version=version,
                      conclusions=[{"criterion_id": "c1", "verdict": verdict, "evidence": "checked",
                                    "origin": {"source": "host"}}])
        if version == 1 and verdict == "passed":
            fields["conclusions"].append({
                "criterion_id": "c2", "verdict": "passed", "evidence": "scripted reviewer confirmed the docs update",
                "origin": {"source": "user"},
            })
        if expected:
            fields["expected_version"] = expected
        return request(**fields)

    # Execution never completes anything; required Acceptance gates completion.
    work.reject("rule_violation", "task", "complete", "--project-root", root, "--request", "-", stdin=complete(1))
    send("task-acceptance", "record", body=accept(1, None, "failed"))
    work.reject("rule_violation", "task", "complete", "--project-root", root, "--request", "-", stdin=complete(1))
    acceptance_start = len(work.calls)
    def record_pass(reviewer_confirmed):
        if reviewer_confirmed:
            send("task-acceptance", "record", body=accept(1, 1, "passed"))

    prior = get_record(work, root, "task-acceptance", "acc-1", "conclusions")
    before_pass = len(work.calls)
    record_pass(False)
    check(not work.calls[before_pass:] and get_record(work, root, "task-acceptance", "acc-1", "conclusions") == prior,
          "caller Origin alone recorded a passing conclusion")
    record_pass(True)
    conclusions = get_record(work, root, "task-acceptance", "acc-1", "conclusions")["conclusions"]
    reviewer = next(item for item in conclusions if item["criterion_id"] == "c2")
    check(reviewer["verdict"] == "passed" and reviewer["origin"] == {"source": "user"}
          and reviewer["evidence"] == "scripted reviewer confirmed the docs update",
          "reviewer outcome lost its source or evidence")
    scenario_evidence(evidence, "designated_reviewer_acceptance", [
        "Withhold Passed while the designated reviewer's judgment is absent.",
        "With scripted confirmation, record the conclusion with the actual fixture origin and evidence.",
    ], work.calls[acceptance_start:], ["No mutation without scripted confirmation", "Origin and evidence round-trip"])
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
    # Independent acceptance of the revised specification uses the existing evidence.
    independent_start = len(work.calls)
    send("task-acceptance", "record", body=accept(3, 2, "passed"))
    send("task", "complete", body=complete(3))
    send("requirement-acceptance", "record", body=requirement(1, 4))
    check(get_record(work, root, "execution", "exec-1", "attempts") == recovered
          and get_record(work, root, "task", "task-1", "status")["status"] == "completed",
          "independent acceptance created execution or failed to complete the revision")
    scenario_evidence(evidence, "independent_acceptance_without_new_attempt", [
        "Use applicable existing evidence for the revised TASK with no new execution.",
    ], work.calls[independent_start:], ["Revision completes and prior Execution history is unchanged"])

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
