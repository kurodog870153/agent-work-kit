//! Use-case tests of TASK, Execution, Acceptance, Revise and traceability on
//! the in-memory store.

use work_model::{
    AttemptInput, AttemptResult, ConclusionInput, Criterion, CriterionStatus, DiscussionRef,
    EXECUTION_RECORD_SCHEMA, ExecutionRecordRequest, Item, Origin, OriginSource,
    REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, Reason, RecordKind, RecordRef,
    RequirementAcceptanceRecordRequest, RequirementScope, TASK_ACCEPTANCE_RECORD_SCHEMA,
    TASK_APPLY_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_CREATE_SCHEMA, TASK_PLAN_SCHEMA,
    TASK_PREVIEW_SCHEMA, TASK_REVISE_SCHEMA, TaskAcceptanceRecordRequest, TaskApplyRequest,
    TaskChanges, TaskCompleteRequest, TaskCreateRequest, TaskDraft, TaskPlanRequest,
    TaskPreviewRequest, TaskReviseRequest, TaskSpecification, TaskStatus, Verdict,
};

use crate::memory::{MemoryStore, discussion, id};
use crate::*;

// Test helpers exercise the same mandatory review-and-approval path as the CLI.
fn fixture_store() -> MemoryStore {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d0")).unwrap();
    store
}

fn plan(drafts: Vec<TaskDraft>) -> TaskPlanRequest {
    TaskPlanRequest {
        schema: TASK_PLAN_SCHEMA.to_owned(),
        id: id("plan-1"),
        discussion_refs: Vec::new(),
        drafts,
        requirement_resolutions: Vec::new(),
    }
}

fn preview(
    store: &MemoryStore,
    input: TaskPlanRequest,
    expected_digest: Option<String>,
) -> Result<work_model::TaskPreviewEnvelope, work_model::WorkError> {
    let reviewed_dependencies = task_plan(store, input.clone())?.reviewed_dependencies;
    task_preview(
        store,
        TaskPreviewRequest {
            schema: TASK_PREVIEW_SCHEMA.to_owned(),
            plan: input,
            expected_digest,
            reviewed_dependencies,
        },
    )
}

fn apply(store: &MemoryStore, digest: String) -> Result<Vec<RecordRef>, work_model::WorkError> {
    task_apply(
        store,
        TaskApplyRequest {
            schema: TASK_APPLY_SCHEMA.to_owned(),
            id: id("plan-1"),
            approved_digest: digest,
        },
    )
}

fn approved(store: &MemoryStore, draft: TaskDraft) -> Result<RecordRef, work_model::WorkError> {
    let reviewed = preview(store, plan(vec![draft]), None)?;
    Ok(apply(store, reviewed.digest)?.remove(0))
}

fn create_task(
    store: &MemoryStore,
    request: TaskCreateRequest,
) -> Result<RecordRef, work_model::WorkError> {
    approved(store, TaskDraft::Create(request))
}

fn revise_task(
    store: &MemoryStore,
    request: TaskReviseRequest,
) -> Result<RecordRef, work_model::WorkError> {
    approved(store, TaskDraft::Revise(Box::new(request)))
}

fn criterion(name: &str, text: &str) -> Criterion {
    Criterion {
        id: name.to_owned(),
        text: text.to_owned(),
        deliverable_ids: if name == "c1" {
            vec!["dl1".to_owned()]
        } else {
            Vec::new()
        },
    }
}

fn task(name: &str, discussions: &[&str]) -> TaskCreateRequest {
    TaskCreateRequest {
        schema: TASK_CREATE_SCHEMA.to_owned(),
        id: id(name),
        specification: TaskSpecification {
            title: "Export".to_owned(),
            goal: "Add export".to_owned(),
            deliverables: vec![Item {
                id: "dl1".to_owned(),
                text: "CSV".to_owned(),
            }],
            constraints: Vec::new(),
            decisions: Vec::new(),
            criteria: vec![criterion("c1", "csv"), criterion("c2", "pdf")],
            discussion_refs: (if discussions.is_empty() {
                &["d0"][..]
            } else {
                discussions
            })
            .iter()
            .map(|v| DiscussionRef {
                id: id(v),
                version: 1,
                requirements: Vec::new(),
                constraints: Vec::new(),
                decisions: Vec::new(),
            })
            .collect(),
            dependencies: Vec::new(),
        },
    }
}

fn revise(name: &str, version: u32) -> TaskReviseRequest {
    TaskReviseRequest {
        schema: TASK_REVISE_SCHEMA.to_owned(),
        id: id(name),
        expected_version: version,
        reason: "scope moved".to_owned(),
        changes: TaskChanges::default(),
        reconfirm_criteria: Vec::new(),
        reconfirm_requirements: Vec::new(),
    }
}

fn complete(name: &str, version: u32) -> TaskCompleteRequest {
    TaskCompleteRequest {
        schema: TASK_COMPLETE_SCHEMA.to_owned(),
        id: id(name),
        expected_version: version,
    }
}

fn origin(source: OriginSource) -> Origin {
    Origin {
        source,
        reference: None,
    }
}

fn judge(
    name: &str,
    task_name: &str,
    task_version: u32,
    expected: Option<u32>,
    items: &[(&str, Verdict)],
) -> TaskAcceptanceRecordRequest {
    TaskAcceptanceRecordRequest {
        schema: TASK_ACCEPTANCE_RECORD_SCHEMA.to_owned(),
        id: id(name),
        task_id: id(task_name),
        task_version,
        expected_version: expected,
        conclusions: items
            .iter()
            .map(|(criterion, verdict)| ConclusionInput {
                criterion_id: (*criterion).to_owned(),
                verdict: *verdict,
                evidence: "checked".to_owned(),
                origin: origin(OriginSource::Host),
                correction_refs: Vec::new(),
                dependency_refs: Vec::new(),
            })
            .collect(),
    }
}

fn attempt(
    name: &str,
    task_name: &str,
    expected: Option<u32>,
    attempt: &str,
) -> ExecutionRecordRequest {
    ExecutionRecordRequest {
        schema: EXECUTION_RECORD_SCHEMA.to_owned(),
        id: id(name),
        task_id: id(task_name),
        task_version: 1,
        expected_version: expected,
        attempt: AttemptInput {
            id: attempt.to_owned(),
            result: AttemptResult::Succeeded,
            changes: vec!["edited".to_owned()],
            anomalies: Vec::new(),
            verification: vec!["cargo test".to_owned()],
            evidence: Vec::new(),
        },
    }
}

fn requirement(
    name: &str,
    discussion: &str,
    expected: Option<u32>,
    refs: Vec<RecordRef>,
) -> RequirementAcceptanceRecordRequest {
    RequirementAcceptanceRecordRequest {
        schema: REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA.to_owned(),
        id: id(name),
        discussion_id: id(discussion),
        discussion_version: 1,
        scope: RequirementScope::Discussion,
        correction_refs: Vec::new(),
        expected_version: expected,
        verdict: Verdict::Passed,
        evidence: "user confirmed".to_owned(),
        origin: origin(OriginSource::User),
        task_refs: refs,
    }
}

fn task_ref(name: &str, version: u32) -> RecordRef {
    RecordRef {
        kind: RecordKind::Task,
        id: id(name),
        version,
    }
}

fn statuses(store: &MemoryStore, name: &str) -> Vec<CriterionStatus> {
    show_task(store, &id(name), None)
        .unwrap()
        .criteria
        .into_iter()
        .map(|state| state.status)
        .collect()
}

fn reason<T>(result: Result<T, work_model::WorkError>) -> Reason {
    match result {
        Ok(_) => panic!("expected a failure"),
        Err(error) => error.reason,
    }
}

#[test]
fn tasks_link_existing_records_and_one_discussion_serves_many_tasks() {
    let store = fixture_store();
    let mut without_discussion = task("unlinked", &[]);
    without_discussion.specification.discussion_refs.clear();
    assert_eq!(
        reason(create_task(&store, without_discussion)),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(create_task(&store, task("t1", &["d1"]))),
        Reason::NotFound
    );
    create_discussion(&store, discussion("d1")).unwrap();
    let mut wrong_version = task("invalid-version", &["d1"]);
    wrong_version.specification.discussion_refs[0].version = 2;
    assert_eq!(reason(create_task(&store, wrong_version)), Reason::NotFound);
    create_task(&store, task("t1", &["d1"])).unwrap();
    create_task(&store, task("t2", &["d1"])).unwrap();
    assert_eq!(
        reason(create_task(&store, task("t1", &[]))),
        Reason::AlreadyExists
    );
    let mut wrong = task("t3", &[]);
    wrong.schema = "other".to_owned();
    assert_eq!(reason(create_task(&store, wrong)), Reason::InvalidRequest);
    let view = show_task(&store, &id("t1"), None).unwrap();
    assert_eq!(view.record.status, TaskStatus::Open);
    assert!(!view.completable);
}

#[test]
fn a_task_completes_only_after_all_criteria_pass() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    assert_eq!(
        reason(complete_task(&store, complete("t1", 1))),
        Reason::RuleViolation
    );

    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, None, &[("c1", Verdict::Passed)]),
    )
    .unwrap();
    assert_eq!(
        reason(complete_task(&store, complete("t1", 1))),
        Reason::RuleViolation
    );
    assert_eq!(
        statuses(&store, "t1"),
        [CriterionStatus::Passed, CriterionStatus::Missing]
    );

    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, Some(1), &[("c2", Verdict::Failed)]),
    )
    .unwrap();
    assert_eq!(
        reason(complete_task(&store, complete("t1", 1))),
        Reason::RuleViolation
    );
    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, Some(2), &[("c2", Verdict::Passed)]),
    )
    .unwrap();
    assert!(show_task(&store, &id("t1"), None).unwrap().completable);

    assert_eq!(
        reason(complete_task(&store, complete("t1", 9))),
        Reason::VersionConflict
    );
    complete_task(&store, complete("t1", 1)).unwrap();
    let view = show_task(&store, &id("t1"), None).unwrap();
    assert_eq!(
        (view.latest_version, view.record.status),
        (2, TaskStatus::Completed)
    );
    assert_eq!(
        reason(complete_task(&store, complete("t1", 2))),
        Reason::RuleViolation
    );
}

#[test]
fn execution_results_and_task_completion_never_pass_acceptance_by_themselves() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    create_task(&store, task("t1", &["d1"])).unwrap();
    record_execution(&store, attempt("e1", "t1", None, "a1")).unwrap();
    assert_eq!(
        reason(complete_task(&store, complete("t1", 1))),
        Reason::RuleViolation
    );

    record_task_acceptance(
        &store,
        judge(
            "a1",
            "t1",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("t1", 1)).unwrap();

    // Completing every task does not create or pass a Requirement Acceptance.
    assert!(
        status(&store)
            .unwrap()
            .iter()
            .all(|item| item.kind != RecordKind::RequirementAcceptance)
    );
    record_requirement_acceptance(
        &store,
        requirement("r1", "d1", None, vec![task_ref("t1", 2)]),
    )
    .unwrap();
    let view = show_requirement_acceptance(&store, &id("r1"), None).unwrap();
    assert_eq!(view.state.verdict, Some(Verdict::Passed));
    assert!(!view.state.needs_reconfirm);
}

#[test]
fn acceptance_records_are_unique_per_subject_and_validate_references() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    create_task(&store, task("t1", &["d1"])).unwrap();
    create_task(&store, task("t2", &[])).unwrap();

    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, None, &[("c1", Verdict::Passed)]),
    )
    .unwrap();
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("a2", "t1", 1, None, &[("c1", Verdict::Passed)])
        )),
        Reason::AlreadyExists
    );
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("a3", "t2", 4, None, &[("c1", Verdict::Passed)])
        )),
        Reason::VersionConflict
    );
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("a3", "t2", 1, None, &[("zz", Verdict::Passed)])
        )),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("ghost", "t1", 1, Some(1), &[("c1", Verdict::Passed)])
        )),
        Reason::NotFound
    );

    record_requirement_acceptance(
        &store,
        requirement("r1", "d1", None, vec![task_ref("t1", 1)]),
    )
    .unwrap();
    assert_eq!(
        reason(record_requirement_acceptance(
            &store,
            requirement("r2", "d1", None, Vec::new())
        )),
        Reason::AlreadyExists
    );
    assert_eq!(
        reason(record_requirement_acceptance(
            &store,
            requirement("r3", "ghost", None, Vec::new())
        )),
        Reason::NotFound
    );
    create_discussion(&store, discussion("d2")).unwrap();
    assert_eq!(
        reason(record_requirement_acceptance(
            &store,
            requirement("r3", "d2", None, vec![task_ref("t1", 1)])
        )),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(record_requirement_acceptance(
            &store,
            requirement("r3", "d1", Some(1), vec![task_ref("t1", 7)])
        )),
        Reason::NotFound
    );
}

#[test]
fn revising_a_task_reconfirms_only_what_it_affects_and_keeps_history() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    create_task(&store, task("t1", &["d1"])).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "a1",
            "t1",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("t1", 1)).unwrap();
    record_requirement_acceptance(
        &store,
        requirement("r1", "d1", None, vec![task_ref("t1", 2)]),
    )
    .unwrap();

    let mut change = revise("t1", 2);
    change
        .changes
        .criteria
        .update
        .push(criterion("c2", "pdf and xlsx"));
    change
        .reconfirm_requirements
        .push(work_model::RequirementImpact {
            discussion_id: id("d1"),
            scope: RequirementScope::Discussion,
        });
    revise_task(&store, change).unwrap();

    let view = show_task(&store, &id("t1"), None).unwrap();
    assert_eq!(
        (view.latest_version, view.record.status),
        (3, TaskStatus::Open)
    );
    assert!(!view.completable);
    assert_eq!(
        statuses(&store, "t1"),
        [CriterionStatus::Passed, CriterionStatus::NeedsReconfirm]
    );
    assert_eq!(
        reason(complete_task(&store, complete("t1", 3))),
        Reason::RuleViolation
    );
    assert!(
        show_requirement_acceptance(&store, &id("r1"), None)
            .unwrap()
            .state
            .needs_reconfirm
    );

    // Published versions stay readable exactly as they were.
    let old = show_task(&store, &id("t1"), Some(2)).unwrap();
    assert_eq!(old.record.specification.criteria[1].text, "pdf");
    assert_eq!(old.record.status, TaskStatus::Completed);
    assert_eq!(old.criteria[1].status, CriterionStatus::Passed);
    assert!(show_task(&store, &id("t1"), Some(9)).is_err());

    record_task_acceptance(
        &store,
        judge("a1", "t1", 3, Some(1), &[("c2", Verdict::Passed)]),
    )
    .unwrap();
    complete_task(&store, complete("t1", 3)).unwrap();
    record_requirement_acceptance(
        &store,
        requirement("r1", "d1", Some(1), vec![task_ref("t1", 4)]),
    )
    .unwrap();
    assert!(
        !show_requirement_acceptance(&store, &id("r1"), None)
            .unwrap()
            .state
            .needs_reconfirm
    );

    assert_eq!(
        reason(revise_task(&store, revise("t1", 4))),
        Reason::InvalidRequest
    );
    assert_eq!(
        reason(revise_task(&store, revise("ghost", 1))),
        Reason::NotFound
    );
}

#[test]
fn an_independent_new_requirement_becomes_its_own_task() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "a1",
            "t1",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("t1", 1)).unwrap();
    create_task(&store, task("t2", &[])).unwrap();
    assert_eq!(
        show_task(&store, &id("t1"), None).unwrap().record.status,
        TaskStatus::Completed
    );
    assert_eq!(
        statuses(&store, "t2"),
        [CriterionStatus::Missing, CriterionStatus::Missing]
    );
}

#[test]
fn executions_keep_every_attempt_and_stay_tied_to_one_task() {
    let store = fixture_store();
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "ghost", None, "a1"))),
        Reason::NotFound
    );
    create_task(&store, task("t1", &[])).unwrap();
    create_task(&store, task("t2", &[])).unwrap();
    record_execution(&store, attempt("e1", "t1", None, "a1")).unwrap();
    let mut failed = attempt("e1", "t1", Some(1), "a2");
    failed.attempt.result = AttemptResult::Failed;
    failed.attempt.anomalies = vec!["timeout".to_owned()];
    record_execution(&store, failed).unwrap();

    let (record, newest, _) = show_execution(&store, &id("e1"), None).unwrap();
    assert_eq!((newest, record.attempts.len()), (2, 2));
    assert_eq!(
        show_execution(&store, &id("e1"), Some(1))
            .unwrap()
            .0
            .attempts
            .len(),
        1
    );
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "t1", Some(1), "a3"))),
        Reason::VersionConflict
    );
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "t2", Some(2), "a3"))),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "t1", Some(2), "a2"))),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "t1", None, "a1"))),
        Reason::AlreadyExists
    );
}

#[test]
fn a_failed_commit_leaves_acceptance_unchanged() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    *store.fail_commit.borrow_mut() = true;
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("a1", "t1", 1, None, &[("c1", Verdict::Passed)])
        )),
        Reason::StorageFailure
    );
    *store.fail_commit.borrow_mut() = false;
    assert!(
        show_task(&store, &id("t1"), None)
            .unwrap()
            .acceptance
            .is_none()
    );
    assert_eq!(
        statuses(&store, "t1"),
        [CriterionStatus::Missing, CriterionStatus::Missing]
    );
}

#[test]
fn trace_links_discussion_task_execution_and_acceptance() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    create_task(&store, task("t1", &["d1"])).unwrap();
    create_task(&store, task("t2", &["d1"])).unwrap();
    create_task(&store, task("t3", &[])).unwrap();
    record_execution(&store, attempt("e1", "t1", None, "a1")).unwrap();
    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, None, &[("c1", Verdict::Passed)]),
    )
    .unwrap();
    record_requirement_acceptance(&store, requirement("r1", "d1", None, Vec::new())).unwrap();

    let from_discussion = trace(&store, RecordKind::Discussion, &id("d1")).unwrap();
    let task_ids: Vec<_> = from_discussion
        .tasks
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(task_ids, ["t1", "t2"]);
    assert_eq!(from_discussion.discussions, [id("d1")]);
    assert_eq!(from_discussion.requirement_acceptances, [id("r1")]);
    let first = &from_discussion.tasks[0];
    assert_eq!(first.executions[0].attempts, 1);
    assert_eq!(first.acceptance, Some(id("a1")));
    assert_eq!(first.criteria[0].status, CriterionStatus::Passed);

    for (kind, name) in [
        (RecordKind::Task, "t1"),
        (RecordKind::Execution, "e1"),
        (RecordKind::TaskAcceptance, "a1"),
    ] {
        let found = trace(&store, kind, &id(name)).unwrap();
        assert_eq!(found.discussions, [id("d1")], "{name}");
        assert_eq!(found.tasks.len(), 1, "{name}");
        assert_eq!(found.requirement_acceptances, [id("r1")], "{name}");
    }
    assert_eq!(
        trace(&store, RecordKind::Discussion, &id("d1"))
            .unwrap()
            .tasks
            .len(),
        2
    );
    let from_requirement = trace(&store, RecordKind::RequirementAcceptance, &id("r1")).unwrap();
    assert_eq!(from_requirement.tasks[0].id, id("t1"));
    assert_eq!(
        reason(trace(&store, RecordKind::Task, &id("ghost"))),
        Reason::NotFound
    );
    assert_eq!(
        reason(trace(&store, RecordKind::Correction, &id("x"))),
        Reason::NotFound
    );
}

#[test]
fn task_approval_rejects_missing_changed_or_stale_review() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    let input = plan(vec![TaskDraft::Create(task("t1", &["d1"]))]);
    let reviewed = preview(&store, input.clone(), None).unwrap();
    assert_eq!(
        reason(apply(&store, String::new())),
        Reason::ApprovalMismatch
    );
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t1")).unwrap(),
        None
    );
    let mut change = crate::memory::round("d1", 1);
    change.add_pending.push(work_model::NewPending {
        id: "p".to_owned(),
        text: "check".to_owned(),
    });
    discussion_round(&store, change).unwrap();
    assert_eq!(
        reason(apply(&store, reviewed.digest.clone())),
        Reason::VersionConflict
    );
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t1")).unwrap(),
        None
    );
    let current = preview(&store, input, Some(reviewed.digest)).unwrap();
    assert_eq!(apply(&store, current.digest).unwrap()[0].version, 1);
}

#[test]
fn revision_approval_rejects_replacement_and_new_acceptance() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    let mut revision = revise("t1", 1);
    revision.changes.goal = Some("Add CSV".to_owned());
    let input = plan(vec![TaskDraft::Revise(Box::new(revision.clone()))]);
    let reviewed = preview(&store, input.clone(), None).unwrap();
    revision.changes.goal = Some("Unapproved scope".to_owned());
    let changed = preview(
        &store,
        plan(vec![TaskDraft::Revise(Box::new(revision))]),
        Some(reviewed.digest.clone()),
    )
    .unwrap();
    assert_eq!(
        reason(apply(&store, reviewed.digest)),
        Reason::ApprovalMismatch
    );
    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, None, &[("c1", Verdict::Passed)]),
    )
    .unwrap();
    assert_eq!(
        reason(apply(&store, changed.digest.clone())),
        Reason::VersionConflict
    );
    let current = preview(&store, input, Some(changed.digest)).unwrap();
    apply(&store, current.digest.clone()).unwrap();
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t1")).unwrap(),
        Some(2)
    );
    assert_eq!(reason(apply(&store, current.digest)), Reason::NotFound);
}

#[test]
fn multi_task_plan_publishes_dependencies_first_and_recovers_exact_partial_results() {
    let store = fixture_store();
    let upstream = task("upstream", &[]);
    let mut downstream = task("downstream", &[]);
    downstream.specification.dependencies.push(id("upstream"));
    let reviewed = preview(
        &store,
        plan(vec![
            TaskDraft::Create(downstream),
            TaskDraft::Create(upstream),
        ]),
        None,
    )
    .unwrap();
    // Simulate a successful first publication followed by an interrupted Apply.
    let first = reviewed.preview.tasks[1].candidate().unwrap();
    store
        .write_approved(
            &reviewed.preview.id,
            &reviewed.digest,
            &reviewed.preview.reviewed_dependencies,
            &StoredRecord::Task(first.clone()),
        )
        .unwrap();
    *store.fail_commit.borrow_mut() = true;
    assert_eq!(
        reason(apply(&store, reviewed.digest.clone())),
        Reason::StorageFailure
    );
    assert!(store.read_preview(&reviewed.preview.id).unwrap().is_some());
    assert_eq!(
        store
            .latest_version(RecordKind::Task, &id("upstream"))
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Task, &id("downstream"))
            .unwrap(),
        None
    );
    *store.fail_commit.borrow_mut() = false;
    assert_eq!(apply(&store, reviewed.digest).unwrap().len(), 2);
    assert_eq!(
        store
            .latest_version(RecordKind::Task, &id("upstream"))
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Task, &id("downstream"))
            .unwrap(),
        Some(1)
    );
    assert!(store.read_preview(&reviewed.preview.id).unwrap().is_none());
}

#[test]
fn a_cycle_is_rejected_before_any_publication() {
    let store = fixture_store();
    let mut a = task("a", &[]);
    let mut b = task("b", &[]);
    a.specification.dependencies.push(id("b"));
    b.specification.dependencies.push(id("a"));
    assert_eq!(
        reason(task_plan(
            &store,
            plan(vec![TaskDraft::Create(a), TaskDraft::Create(b)])
        )),
        Reason::RuleViolation
    );
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());
}

#[test]
fn context_survives_preview_cleanup_and_correction_invalidates_old_evidence() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "a1",
            "t1",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    assert!(task_context(&store, &id("t1")).unwrap().completable);
    let draft = work_model::CorrectionDraftRequest {
        schema: work_model::DRAFT_REQUEST_SCHEMA.to_owned(),
        id: id("fix1"),
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id("d0"),
            version: 1,
        },
        statement: "corrected requirement".to_owned(),
        reason: "evidence changed".to_owned(),
        origin: origin(OriginSource::User),
    };
    let (candidate, version) = correction_preview(&store, draft.clone()).unwrap();
    let correction = correction_apply(
        &store,
        work_model::CorrectionApplyRequest {
            schema: work_model::APPLY_REQUEST_SCHEMA.to_owned(),
            draft,
            approved_candidate: candidate,
            reviewed_target_version: version,
        },
    )
    .unwrap();
    let context = task_context(&store, &id("t1")).unwrap();
    assert!(!context.completable);
    assert_eq!(context.criteria[0].status, CriterionStatus::NeedsReconfirm);
    assert_eq!(context.corrections[0].id, correction.id);
    assert_eq!(
        reason(record_task_acceptance(
            &store,
            judge("a1", "t1", 1, Some(1), &[("c1", Verdict::Passed)])
        )),
        Reason::RuleViolation
    );
    let mut request = judge(
        "a1",
        "t1",
        1,
        Some(1),
        &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
    );
    for item in &mut request.conclusions {
        item.correction_refs.push(correction.clone());
    }
    record_task_acceptance(&store, request).unwrap();
    assert!(task_context(&store, &id("t1")).unwrap().completable);
}

#[test]
fn preview_context_reports_stale_dependencies_without_replacing_the_candidate() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    let envelope = preview(
        &store,
        plan(vec![TaskDraft::Create(task("t1", &["d1"]))]),
        None,
    )
    .unwrap();
    let context = preview_context(&store, &id("plan-1")).unwrap();
    assert!(context.consistent);
    assert_eq!(context.envelope, envelope);
    assert_eq!(context.candidates[0].discussions[0].reference.version, 1);
}

fn add_requirement(store: &MemoryStore, name: &str, value: &str) {
    create_discussion(store, discussion(name)).unwrap();
    let mut change = crate::memory::round(name, 1);
    change.changes.requirements.add.push(Item {
        id: "R01".to_owned(),
        text: value.to_owned(),
    });
    change.round_evidence.push(work_model::RoundEvidence {
        target: work_model::StateTarget::Requirement {
            id: "R01".to_owned(),
        },
        confirmed_by: vec![work_model::EvidenceRef::Request {
            id: "request-1".to_owned(),
        }],
    });
    discussion_round(store, change).unwrap();
}

fn scoped_request(
    name: &str,
    expected: Option<u32>,
    verdict: Verdict,
) -> RequirementAcceptanceRecordRequest {
    let mut request = requirement("req-a", name, expected, Vec::new());
    request.discussion_version = 2;
    request.scope = RequirementScope::Requirement {
        requirement_id: "R01".to_owned(),
    };
    request.verdict = verdict;
    request
}

#[test]
fn overall_pass_cannot_hide_a_known_failed_requirement() {
    let store = fixture_store();
    add_requirement(&store, "d1", "CSV");
    let mut overall = requirement("req-a", "d1", None, Vec::new());
    overall.discussion_version = 2;
    record_requirement_acceptance(&store, overall.clone()).unwrap();
    record_requirement_acceptance(&store, scoped_request("d1", Some(1), Verdict::Failed)).unwrap();
    let view = show_requirement_acceptance(&store, &id("req-a"), None).unwrap();
    assert!(view.state.needs_reconfirm);
    assert_eq!(view.requirements[0].state.verdict, Some(Verdict::Failed));

    overall.expected_version = Some(2);
    assert_eq!(
        reason(record_requirement_acceptance(&store, overall.clone())),
        Reason::RuleViolation
    );
    record_requirement_acceptance(&store, scoped_request("d1", Some(2), Verdict::Passed)).unwrap();
    overall.expected_version = Some(3);
    record_requirement_acceptance(&store, overall).unwrap();
    assert!(
        !show_requirement_acceptance(&store, &id("req-a"), None)
            .unwrap()
            .state
            .needs_reconfirm
    );
}

fn all_scope(name: &str, version: u32) -> work_model::PlanningDiscussionRef {
    work_model::PlanningDiscussionRef {
        id: id(name),
        version,
        scope: work_model::PlanningScope::All,
    }
}

#[test]
fn multi_discussion_coverage_is_qualified_and_intermediate_changes_require_revision() {
    let store = fixture_store();
    add_requirement(&store, "d1", "CSV");
    add_requirement(&store, "d2", "PDF");
    let mut request = task("combined", &["d1", "d2"]);
    for reference in &mut request.specification.discussion_refs {
        reference.version = 2;
        reference.requirements.push("R01".to_owned());
    }
    let mut proposal = plan(vec![TaskDraft::Create(request.clone())]);
    proposal.discussion_refs = vec![all_scope("d1", 2), all_scope("d2", 2)];
    let saved = preview(&store, proposal, None).unwrap();
    apply(&store, saved.digest).unwrap();

    for (version, text) in [(2, "CSV and XLSX"), (3, "CSV")] {
        let mut change = crate::memory::round("d1", version);
        change.changes.requirements.update.push(Item {
            id: "R01".to_owned(),
            text: text.to_owned(),
        });
        change.round_evidence.push(work_model::RoundEvidence {
            target: work_model::StateTarget::Requirement {
                id: "R01".to_owned(),
            },
            confirmed_by: vec![work_model::EvidenceRef::Request {
                id: "request-1".to_owned(),
            }],
        });
        discussion_round(&store, change).unwrap();
    }
    let mut keep = plan(vec![TaskDraft::Keep(task_ref("combined", 1))]);
    keep.discussion_refs = vec![all_scope("d2", 2)];
    assert!(task_plan(&store, keep.clone()).is_ok());
    keep.discussion_refs.push(all_scope("d1", 4));
    assert_eq!(reason(task_plan(&store, keep)), Reason::RuleViolation);

    let mut change = revise("combined", 1);
    let mut reference = request.specification.discussion_refs[0].clone();
    reference.version = 4;
    change.changes.discussion_refs.update.push(reference);
    let mut proposal = plan(vec![TaskDraft::Revise(Box::new(change))]);
    proposal.discussion_refs = vec![all_scope("d1", 4), all_scope("d2", 2)];
    let saved = preview(&store, proposal, None).unwrap();
    apply(&store, saved.digest).unwrap();
    let record = show_task(&store, &id("combined"), None).unwrap().record;
    assert_eq!(record.specification.discussion_refs[0].version, 4);
    assert_eq!(
        record.specification.discussion_refs[1],
        request.specification.discussion_refs[1]
    );
}

#[test]
fn direct_scoped_resolution_must_not_be_invalidated_by_its_own_plan() {
    let store = fixture_store();
    add_requirement(&store, "d1", "CSV");
    let mut request = task("evidence", &["d1"]);
    request.specification.discussion_refs[0].version = 2;
    request.specification.discussion_refs[0]
        .requirements
        .push("R01".to_owned());
    create_task(&store, request).unwrap();
    let mut acceptance = scoped_request("d1", None, Verdict::Passed);
    acceptance.task_refs.push(task_ref("evidence", 1));
    let accepted = record_requirement_acceptance(&store, acceptance).unwrap();
    let mut proposal = plan(Vec::new());
    proposal.discussion_refs = vec![all_scope("d1", 2)];
    proposal
        .requirement_resolutions
        .push(work_model::RequirementResolution {
            discussion_ref: RecordRef {
                kind: RecordKind::Discussion,
                id: id("d1"),
                version: 2,
            },
            requirement_id: "R01".to_owned(),
            resolution: work_model::Resolution::AlreadySatisfied {
                acceptance_ref: accepted,
            },
        });
    assert!(task_plan(&store, proposal.clone()).is_ok());
    proposal
        .drafts
        .push(TaskDraft::Retire(work_model::TaskRetireRequest {
            schema: work_model::TASK_RETIRE_SCHEMA.to_owned(),
            id: id("evidence"),
            expected_version: 1,
            reason: "cancelled".to_owned(),
        }));
    assert_eq!(reason(task_plan(&store, proposal)), Reason::RuleViolation);
}

#[test]
fn apply_revalidates_canonical_candidates_and_required_dependency_sets() {
    let store = fixture_store();
    let plan = task_plan(&store, plan(vec![TaskDraft::Create(task("t1", &[]))])).unwrap();
    let mut invalid = plan.clone();
    let work_model::TaskPlanItem::Create { candidate } = &mut invalid.tasks[0] else {
        panic!("expected create");
    };
    candidate.status = TaskStatus::Completed;
    let saved = store.save_preview(&invalid, None).unwrap();
    assert!(!preview_context(&store, &id("plan-1")).unwrap().consistent);
    assert_eq!(
        reason(apply(&store, saved.digest.clone())),
        Reason::RuleViolation
    );
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());

    let mut unlinked = plan.clone();
    let work_model::TaskPlanItem::Create { candidate } = &mut unlinked.tasks[0] else {
        panic!("expected create");
    };
    candidate.specification.discussion_refs.clear();
    let saved = store.save_preview(&unlinked, Some(&saved.digest)).unwrap();
    assert!(!preview_context(&store, &id("plan-1")).unwrap().consistent);
    assert_eq!(
        reason(apply(&store, saved.digest.clone())),
        Reason::RuleViolation
    );
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());

    let mut incomplete = plan;
    incomplete.reviewed_dependencies.collections.clear();
    let saved = store
        .save_preview(&incomplete, Some(&saved.digest))
        .unwrap();
    assert_eq!(reason(apply(&store, saved.digest)), Reason::VersionConflict);
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());
    assert!(store.read_preview(&id("plan-1")).unwrap().is_some());
}

#[test]
fn new_related_correction_stales_approval_but_unrelated_correction_does_not() {
    let store = fixture_store();
    create_discussion(&store, discussion("d-other")).unwrap();
    let proposal = plan(vec![TaskDraft::Create(task("t1", &[]))]);
    let reviewed = preview(&store, proposal.clone(), None).unwrap();
    for (name, target) in [("fix-other", "d-other"), ("fix-related", "d0")] {
        let draft = work_model::CorrectionDraftRequest {
            schema: work_model::DRAFT_REQUEST_SCHEMA.to_owned(),
            id: id(name),
            target: RecordRef {
                kind: RecordKind::Discussion,
                id: id(target),
                version: 1,
            },
            statement: "corrected".to_owned(),
            reason: "typo".to_owned(),
            origin: origin(OriginSource::User),
        };
        let (candidate, version) = correction_preview(&store, draft.clone()).unwrap();
        correction_apply(
            &store,
            work_model::CorrectionApplyRequest {
                schema: work_model::APPLY_REQUEST_SCHEMA.to_owned(),
                draft,
                approved_candidate: candidate,
                reviewed_target_version: version,
            },
        )
        .unwrap();
        let view = preview_context(&store, &id("plan-1")).unwrap();
        assert_eq!(view.consistent, target == "d-other");
    }
    assert_eq!(
        reason(apply(&store, reviewed.digest.clone())),
        Reason::VersionConflict
    );
    let replacement = preview(&store, proposal, Some(reviewed.digest)).unwrap();
    apply(&store, replacement.digest).unwrap();
}

#[test]
fn apply_recovers_when_publication_succeeds_but_return_fails() {
    let store = fixture_store();
    let proposal = plan(vec![
        TaskDraft::Create(task("t1", &[])),
        TaskDraft::Create(task("t2", &[])),
    ]);
    let saved = preview(&store, proposal, None).unwrap();
    *store.fail_after_commit.borrow_mut() = true;
    assert_eq!(
        reason(apply(&store, saved.digest.clone())),
        Reason::StorageFailure
    );
    assert_eq!(store.ids(RecordKind::Task).unwrap(), vec![id("t1")]);
    assert_eq!(
        store.read_preview(&saved.preview.id).unwrap(),
        Some(saved.clone())
    );
    *store.fail_after_commit.borrow_mut() = false;
    assert_eq!(apply(&store, saved.digest).unwrap().len(), 2);
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t1")).unwrap(),
        Some(1)
    );
    assert!(store.read_preview(&id("plan-1")).unwrap().is_none());
}

#[test]
fn prerequisites_must_be_currently_accepted_even_after_historical_completion() {
    let store = fixture_store();
    create_task(&store, task("upstream", &[])).unwrap();
    let mut request = task("downstream", &[]);
    request.specification.dependencies.push(id("upstream"));
    create_task(&store, request).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "down-acc",
            "downstream",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    assert_eq!(
        reason(record_execution(
            &store,
            attempt("e1", "downstream", None, "a1")
        )),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(complete_task(&store, complete("downstream", 1))),
        Reason::RuleViolation
    );
    record_task_acceptance(
        &store,
        judge(
            "up-acc",
            "upstream",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("upstream", 1)).unwrap();
    assert!(
        task_context(&store, &id("downstream"))
            .unwrap()
            .dependencies[0]
            .available
    );
    let draft = work_model::CorrectionDraftRequest {
        schema: work_model::DRAFT_REQUEST_SCHEMA.to_owned(),
        id: id("fix-upstream"),
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id("d0"),
            version: 1,
        },
        statement: "corrected prerequisite evidence".to_owned(),
        reason: "wrong evidence".to_owned(),
        origin: origin(OriginSource::User),
    };
    let (candidate, version) = correction_preview(&store, draft.clone()).unwrap();
    correction_apply(
        &store,
        work_model::CorrectionApplyRequest {
            schema: work_model::APPLY_REQUEST_SCHEMA.to_owned(),
            draft,
            approved_candidate: candidate,
            reviewed_target_version: version,
        },
    )
    .unwrap();
    assert_eq!(
        show_task(&store, &id("upstream"), None)
            .unwrap()
            .record
            .status,
        TaskStatus::Completed
    );
    assert!(
        !task_context(&store, &id("downstream"))
            .unwrap()
            .dependencies[0]
            .available
    );
    assert_eq!(
        reason(record_execution(
            &store,
            attempt("e1", "downstream", None, "a1")
        )),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(complete_task(&store, complete("downstream", 1))),
        Reason::RuleViolation
    );
}

#[test]
fn preview_diff_contains_exact_before_values_and_keep_specification() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
    create_task(&store, task("t2", &[])).unwrap();
    let mut change = revise("t1", 1);
    change.changes.goal = Some("New goal".to_owned());
    change.changes.deliverables.update.push(Item {
        id: "dl1".to_owned(),
        text: "PDF".to_owned(),
    });
    let saved = preview(
        &store,
        plan(vec![
            TaskDraft::Revise(Box::new(change)),
            TaskDraft::Keep(task_ref("t2", 1)),
        ]),
        None,
    )
    .unwrap();
    let view = preview_context(&store, &saved.preview.id).unwrap();
    assert_eq!(view.envelope, saved);
    assert!(
        view.candidates[0]
            .changes
            .contains(&work_model::TaskFieldBefore::Goal("Add export".to_owned()))
    );
    assert!(
        view.candidates[0]
            .changes
            .contains(&work_model::TaskFieldBefore::Deliverables(vec![Item {
                id: "dl1".to_owned(),
                text: "CSV".to_owned()
            }]))
    );
    assert!(view.candidates[1].changes.is_empty());
    assert_eq!(view.candidates[1].kept_task.as_ref().unwrap().id, id("t2"));
}

#[test]
fn planning_context_resolves_scope_coverage_and_discussion_corrections_without_acceptance() {
    let store = fixture_store();
    add_requirement(&store, "d1", "CSV");
    let mut request = task("t1", &["d1"]);
    request.specification.discussion_refs[0].version = 2;
    request.specification.discussion_refs[0]
        .requirements
        .push("R01".to_owned());
    create_task(&store, request.clone()).unwrap();
    let draft = work_model::CorrectionDraftRequest {
        schema: work_model::DRAFT_REQUEST_SCHEMA.to_owned(),
        id: id("discussion-fix"),
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id("d1"),
            version: 2,
        },
        statement: "corrected requirement".to_owned(),
        reason: "typo".to_owned(),
        origin: origin(OriginSource::User),
    };
    let (candidate, version) = correction_preview(&store, draft.clone()).unwrap();
    correction_apply(
        &store,
        work_model::CorrectionApplyRequest {
            schema: work_model::APPLY_REQUEST_SCHEMA.to_owned(),
            draft,
            approved_candidate: candidate,
            reviewed_target_version: version,
        },
    )
    .unwrap();
    let context = planning_context(
        &store,
        work_model::PlanningContextRequest {
            schema: work_model::PLANNING_CONTEXT_SCHEMA.to_owned(),
            discussion_refs: vec![all_scope("d1", 2)],
            preview_id: None,
        },
    )
    .unwrap();
    assert_eq!(
        context.discussions[0].corrections[0].id,
        id("discussion-fix")
    );
    assert!(context.discussions[0].acceptance.is_none());
    assert_eq!(context.tasks[0].specification, request.specification);
    assert_eq!(context.tasks[0].coverage[0].requirement_ids, vec!["R01"]);
    assert_eq!(context.tasks[0].corrections[0].id, id("discussion-fix"));
}

#[test]
fn revised_prerequisite_reconfirms_only_conclusions_that_cite_its_result() {
    let store = fixture_store();
    create_task(&store, task("upstream", &[])).unwrap();
    let mut downstream = task("downstream", &[]);
    downstream.specification.dependencies.push(id("upstream"));
    create_task(&store, downstream).unwrap();

    record_task_acceptance(
        &store,
        judge(
            "up-acc",
            "upstream",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("upstream", 1)).unwrap();

    let mut accepted = judge(
        "down-acc",
        "downstream",
        1,
        None,
        &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
    );
    accepted.conclusions[0]
        .dependency_refs
        .push(task_ref("upstream", 2));
    record_task_acceptance(&store, accepted).unwrap();
    assert!(task_context(&store, &id("downstream")).unwrap().completable);

    let mut change = revise("upstream", 2);
    change.changes.deliverables.update.push(Item {
        id: "dl1".to_owned(),
        text: "changed CSV".to_owned(),
    });
    revise_task(&store, change).unwrap();
    let context = task_context(&store, &id("downstream")).unwrap();
    assert_eq!(
        statuses(&store, "downstream"),
        [CriterionStatus::NeedsReconfirm, CriterionStatus::Passed]
    );
    assert!(!context.execution_blockers.is_empty());
    assert_eq!(
        reason(record_execution(
            &store,
            attempt("e1", "downstream", None, "a1")
        )),
        Reason::RuleViolation
    );
    record_task_acceptance(
        &store,
        judge("up-acc", "upstream", 3, Some(1), &[("c1", Verdict::Passed)]),
    )
    .unwrap();
    complete_task(&store, complete("upstream", 3)).unwrap();
    let context = task_context(&store, &id("downstream")).unwrap();
    assert!(context.execution_blockers.is_empty());
    assert!(!context.completable);
    assert_eq!(
        reason(complete_task(&store, complete("downstream", 1))),
        Reason::RuleViolation
    );

    let mut reconfirm = judge(
        "down-acc",
        "downstream",
        1,
        Some(1),
        &[("c1", Verdict::Passed)],
    );
    reconfirm.conclusions[0]
        .dependency_refs
        .push(task_ref("upstream", 2));
    assert_eq!(
        reason(record_task_acceptance(&store, reconfirm.clone())),
        Reason::RuleViolation
    );
    reconfirm.conclusions[0].dependency_refs[0] = task_ref("upstream", 4);
    record_task_acceptance(&store, reconfirm).unwrap();
    assert_eq!(
        statuses(&store, "downstream"),
        [CriterionStatus::Passed, CriterionStatus::Passed]
    );
    complete_task(&store, complete("downstream", 1)).unwrap();
}

#[test]
fn conclusion_cannot_cite_an_unrelated_task_as_a_prerequisite() {
    let store = fixture_store();
    create_task(&store, task("unrelated", &[])).unwrap();
    create_task(&store, task("own", &[])).unwrap();
    let mut accepted = judge("own-acc", "own", 1, None, &[("c1", Verdict::Passed)]);
    accepted.conclusions[0]
        .dependency_refs
        .push(task_ref("unrelated", 1));
    assert_eq!(
        reason(record_task_acceptance(&store, accepted)),
        Reason::RuleViolation
    );
}

#[test]
fn changed_referenced_constraint_blocks_current_execution_and_completion() {
    let store = fixture_store();
    add_requirement(&store, "d1", "CSV");
    let mut change = crate::memory::round("d1", 2);
    change.changes.constraints.add.push(Item {
        id: "C01".to_owned(),
        text: "local".to_owned(),
    });
    change.round_evidence.push(work_model::RoundEvidence {
        target: work_model::StateTarget::Constraint {
            id: "C01".to_owned(),
        },
        confirmed_by: vec![work_model::EvidenceRef::Request {
            id: "request-1".to_owned(),
        }],
    });
    discussion_round(&store, change).unwrap();
    let mut request = task("t1", &["d1"]);
    request.specification.discussion_refs[0].version = 3;
    request.specification.discussion_refs[0]
        .requirements
        .push("R01".to_owned());
    request.specification.discussion_refs[0]
        .constraints
        .push("C01".to_owned());
    create_task(&store, request).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "a1",
            "t1",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    let mut change = crate::memory::round("d1", 3);
    change.changes.constraints.update.push(Item {
        id: "C01".to_owned(),
        text: "offline".to_owned(),
    });
    change.round_evidence.push(work_model::RoundEvidence {
        target: work_model::StateTarget::Constraint {
            id: "C01".to_owned(),
        },
        confirmed_by: vec![work_model::EvidenceRef::Request {
            id: "request-1".to_owned(),
        }],
    });
    discussion_round(&store, change).unwrap();
    let view = task_context(&store, &id("t1")).unwrap();
    assert!(!view.execution_blockers.is_empty());
    assert!(!view.completable);
    assert_eq!(
        reason(record_execution(&store, attempt("e1", "t1", None, "at1"))),
        Reason::RuleViolation
    );
    assert_eq!(
        reason(complete_task(&store, complete("t1", 1))),
        Reason::RuleViolation
    );
}

#[test]
fn reconfirmed_prerequisite_correction_still_needs_review_by_its_consuming_criterion() {
    let store = fixture_store();
    create_discussion(&store, discussion("d-upstream")).unwrap();
    create_task(&store, task("upstream", &["d-upstream"])).unwrap();
    let mut downstream = task("downstream", &[]);
    downstream.specification.dependencies.push(id("upstream"));
    create_task(&store, downstream).unwrap();
    record_task_acceptance(
        &store,
        judge(
            "up-acc",
            "upstream",
            1,
            None,
            &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
        ),
    )
    .unwrap();
    complete_task(&store, complete("upstream", 1)).unwrap();
    let mut accepted = judge(
        "down-acc",
        "downstream",
        1,
        None,
        &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
    );
    accepted.conclusions[0]
        .dependency_refs
        .push(task_ref("upstream", 2));
    record_task_acceptance(&store, accepted).unwrap();
    let draft = work_model::CorrectionDraftRequest {
        schema: work_model::DRAFT_REQUEST_SCHEMA.to_owned(),
        id: id("upstream-fix"),
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id("d-upstream"),
            version: 1,
        },
        statement: "corrected evidence".to_owned(),
        reason: "incorrect original evidence".to_owned(),
        origin: origin(OriginSource::User),
    };
    let (candidate, version) = correction_preview(&store, draft.clone()).unwrap();
    let correction = correction_apply(
        &store,
        work_model::CorrectionApplyRequest {
            schema: work_model::APPLY_REQUEST_SCHEMA.to_owned(),
            draft,
            approved_candidate: candidate,
            reviewed_target_version: version,
        },
    )
    .unwrap();
    let mut upstream = judge(
        "up-acc",
        "upstream",
        2,
        Some(1),
        &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
    );
    for item in &mut upstream.conclusions {
        item.correction_refs.push(correction.clone());
    }
    record_task_acceptance(&store, upstream).unwrap();
    assert_eq!(
        statuses(&store, "upstream"),
        [CriterionStatus::Passed, CriterionStatus::Passed]
    );
    assert_eq!(
        statuses(&store, "downstream"),
        [CriterionStatus::NeedsReconfirm, CriterionStatus::Passed]
    );
    let mut downstream = judge(
        "down-acc",
        "downstream",
        1,
        Some(1),
        &[("c1", Verdict::Passed)],
    );
    downstream.conclusions[0]
        .dependency_refs
        .push(task_ref("upstream", 2));
    assert_eq!(
        reason(record_task_acceptance(&store, downstream.clone())),
        Reason::RuleViolation
    );
    downstream.conclusions[0].correction_refs.push(correction);
    record_task_acceptance(&store, downstream).unwrap();
    assert!(task_context(&store, &id("downstream")).unwrap().completable);
}
