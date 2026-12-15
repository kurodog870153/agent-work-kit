//! Use-case tests of TASK, Execution, Acceptance, Revise and record queries on
//! the in-memory store.

use work_model::{
    AcceptanceStatus, AttemptInput, AttemptResult, ConclusionInput, Criterion, DiscussionDerived,
    DiscussionRef, EXECUTION_RECORD_SCHEMA, ExecutionRecord, ExecutionRecordRequest, Item, Origin,
    OriginSource, QueryRecord, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, Reason, RecordGetRequest,
    RecordKind, RecordListFilters, RecordListRequest, RecordRef,
    RequirementAcceptanceRecordRequest, RequirementScope, TASK_ACCEPTANCE_RECORD_SCHEMA,
    TASK_COMPLETE_SCHEMA, TASK_CREATE_SCHEMA, TASK_PREVIEW_APPLY_SCHEMA, TASK_PREVIEW_SAVE_SCHEMA,
    TASK_REVISE_SCHEMA, TaskAcceptanceRecordRequest, TaskChanges, TaskCompleteRequest,
    TaskCreateRequest, TaskDerived, TaskDraft, TaskPreviewApplyRequest, TaskPreviewSaveRequest,
    TaskRecord, TaskReviseRequest, TaskSpecification, TaskStatus, Verdict,
};

use crate::memory::{MemoryStore, discussion, id};
use crate::*;

// Test helpers exercise the same mandatory review-and-approval path as the CLI.
fn fixture_store() -> MemoryStore {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d0")).unwrap();
    store
}

fn plan(drafts: Vec<TaskDraft>) -> TaskPreviewSaveRequest {
    TaskPreviewSaveRequest {
        schema: TASK_PREVIEW_SAVE_SCHEMA.to_owned(),
        expected_digest: None,
        id: id("plan-1"),
        discussion_refs: Vec::new(),
        drafts,
        requirement_resolutions: Vec::new(),
    }
}

fn preview(
    store: &MemoryStore,
    input: TaskPreviewSaveRequest,
    expected_digest: Option<String>,
) -> Result<work_model::TaskPreviewEnvelope, work_model::WorkError> {
    let mut input = input;
    input.expected_digest = expected_digest;
    task_preview_save(store, input)
}

fn preview_view(store: &MemoryStore) -> work_model::TaskPreviewQueryRecord {
    task_preview_get(
        store,
        work_model::TaskPreviewGetRequest::parse("plan-1", "derived").unwrap(),
    )
    .unwrap()
    .records
    .remove(0)
}

fn apply(store: &MemoryStore, digest: String) -> Result<Vec<RecordRef>, work_model::WorkError> {
    task_preview_apply(
        store,
        TaskPreviewApplyRequest {
            schema: TASK_PREVIEW_APPLY_SCHEMA.to_owned(),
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

fn keep_draft(name: &str, expected_version: u32) -> TaskDraft {
    TaskDraft::Keep(work_model::TaskKeepRequest {
        schema: work_model::TASK_KEEP_SCHEMA.to_owned(),
        id: task_ref(name, expected_version).id,
        expected_version,
    })
}

fn task_ref(name: &str, version: u32) -> RecordRef {
    RecordRef {
        kind: RecordKind::Task,
        id: id(name),
        version,
    }
}

fn queried(
    store: &MemoryStore,
    kind: RecordKind,
    name: &str,
    version: &str,
    fields: &str,
) -> Result<QueryRecord, work_model::WorkError> {
    let request = RecordGetRequest::parse(kind, name, version, fields)?;
    Ok(get_records(store, &request)?.remove(0))
}

fn task_at(
    store: &MemoryStore,
    name: &str,
    version: &str,
) -> Result<TaskRecord, work_model::WorkError> {
    match queried(store, RecordKind::Task, name, version, "all")? {
        QueryRecord::Task(view) => Ok(view.record),
        _ => panic!("TASK query"),
    }
}

fn task_fields(store: &MemoryStore, name: &str, fields: &str) -> TaskDerived {
    match queried(store, RecordKind::Task, name, "latest", fields).unwrap() {
        QueryRecord::Task(view) => view.derived.unwrap(),
        _ => panic!("TASK query"),
    }
}

fn discussion_fields(store: &MemoryStore, name: &str, fields: &str) -> DiscussionDerived {
    match queried(store, RecordKind::Discussion, name, "latest", fields).unwrap() {
        QueryRecord::Discussion(view) => view.derived.unwrap(),
        _ => panic!("Discussion query"),
    }
}

fn execution_at(store: &MemoryStore, name: &str, version: &str) -> ExecutionRecord {
    match queried(store, RecordKind::Execution, name, version, "all").unwrap() {
        QueryRecord::Other(StoredRecord::Execution(record)) => record,
        _ => panic!("Execution query"),
    }
}

fn related_ids(
    store: &MemoryStore,
    kind: RecordKind,
    filters: RecordListFilters<'_>,
) -> Vec<work_model::RecordId> {
    let request = RecordListRequest::parse(kind, None)
        .unwrap()
        .with_filters(filters)
        .unwrap();
    list_record_ids(store, &request).unwrap()
}

// Exercise the actual formal completion rule without changing the scenario's store.
fn can_complete(store: &MemoryStore, name: &str) -> bool {
    let current = task_at(store, name, "latest").unwrap();
    let isolated = (*store).clone();
    match complete_task(&isolated, complete(name, current.version)) {
        Ok(_) => true,
        Err(error) if error.reason == Reason::RuleViolation => false,
        Err(error) => panic!("Unexpected completion failure: {error:?}"),
    }
}

fn statuses(store: &MemoryStore, name: &str) -> Vec<AcceptanceStatus> {
    task_fields(store, name, "derived")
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
    assert_eq!(
        task_at(&store, "t1", "latest").unwrap().status,
        TaskStatus::Open
    );
    assert!(!can_complete(&store, "t1"));
}

#[test]
fn reachable_task_cycles_reject_current_execution_completion_and_derived() {
    for (last_dependencies, cyclic_id) in [(&["root"][..], "root"), (&["a"][..], "a")] {
        let store = fixture_store();
        for (name, dependencies) in [
            ("root", &["a"][..]),
            ("a", &["b"][..]),
            ("b", last_dependencies),
        ] {
            let mut request = task(name, &[]);
            request.specification.dependencies = dependencies.iter().map(|name| id(name)).collect();
            let record = work_operations::new_task(request).unwrap();
            store
                .write(&work_model::StoredRecord::Task(record), &[])
                .unwrap();
        }
        record_task_acceptance(
            &store,
            judge(
                "root-acceptance",
                "root",
                1,
                None,
                &[("c1", Verdict::Passed), ("c2", Verdict::Passed)],
            ),
        )
        .unwrap();
        let check = |error: work_model::WorkError| {
            assert_eq!(error.reason, Reason::InvalidRecord);
            assert_eq!(error.records[0].id, id(cyclic_id));
        };
        check(record_execution(&store, attempt("e1", "root", None, "first")).unwrap_err());
        check(complete_task(&store, complete("root", 1)).unwrap_err());
        let request =
            RecordGetRequest::parse(RecordKind::Task, "root", "latest", "derived").unwrap();
        check(get_records(&store, &request).unwrap_err());
        assert_eq!(
            store.latest_version(RecordKind::Task, &id("root")).unwrap(),
            Some(1)
        );
        assert_eq!(
            store
                .latest_version(RecordKind::Execution, &id("e1"))
                .unwrap(),
            None
        );
    }
}

#[test]
fn dependency_histories_accept_a_diamond_with_a_shared_prerequisite() {
    let store = fixture_store();
    for (name, dependencies) in [
        ("bottom", &[][..]),
        ("left", &["bottom"][..]),
        ("right", &["bottom"][..]),
        ("root", &["left", "right"][..]),
    ] {
        let mut request = task(name, &[]);
        request.specification.dependencies = dependencies.iter().map(|name| id(name)).collect();
        create_task(&store, request).unwrap();
    }
    let request = RecordGetRequest::parse(RecordKind::Task, "root", "latest", "derived").unwrap();
    assert_eq!(get_records(&store, &request).unwrap().len(), 1);
}

#[test]
fn a_task_completes_only_after_all_criteria_pass() {
    let store = fixture_store();
    create_task(&store, task("t1", &[])).unwrap();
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
        [AcceptanceStatus::Passed, AcceptanceStatus::Missing]
    );

    assert_eq!(
        task_at(&store, "t1", "latest").unwrap().version,
        1,
        "rejected completion must not publish a version"
    );
    record_task_acceptance(
        &store,
        judge("a1", "t1", 1, Some(1), &[("c2", Verdict::Passed)]),
    )
    .unwrap();
    assert!(can_complete(&store, "t1"));

    complete_task(&store, complete("t1", 1)).unwrap();
    let view = task_at(&store, "t1", "latest").unwrap();
    assert_eq!((view.version, view.status), (2, TaskStatus::Completed));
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
    assert!(status(&store).unwrap().requirement_acceptance.total == 0);
    record_requirement_acceptance(
        &store,
        requirement("r1", "d1", None, vec![task_ref("t1", 2)]),
    )
    .unwrap();
    assert_eq!(
        discussion_fields(&store, "d1", "derived").overall,
        AcceptanceStatus::Passed
    );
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

    let view = task_at(&store, "t1", "latest").unwrap();
    assert_eq!((view.version, view.status), (3, TaskStatus::Open));
    assert!(!can_complete(&store, "t1"));
    assert_eq!(
        discussion_fields(&store, "d1", "derived").overall,
        AcceptanceStatus::NeedsReconfirm
    );

    // Published versions stay readable exactly as they were.
    let old = task_at(&store, "t1", "2").unwrap();
    assert_eq!(old.specification.criteria[1].text, "pdf");
    assert_eq!(old.status, TaskStatus::Completed);
    let QueryRecord::Other(StoredRecord::TaskAcceptance(old_acceptance)) =
        queried(&store, RecordKind::TaskAcceptance, "a1", "1", "all").unwrap()
    else {
        panic!("historical acceptance query")
    };
    assert!(old_acceptance.conclusions.iter().any(|item| {
        item.criterion_id == "c2"
            && item.task_version <= old.version
            && item.verdict == Verdict::Passed
    }));
    assert!(task_at(&store, "t1", "9").is_err());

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
    assert_eq!(
        discussion_fields(&store, "d1", "derived").overall,
        AcceptanceStatus::Passed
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
        task_at(&store, "t1", "latest").unwrap().status,
        TaskStatus::Completed
    );
    assert_eq!(
        statuses(&store, "t2"),
        [AcceptanceStatus::Missing, AcceptanceStatus::Missing]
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
    record_execution(&store, attempt("e1", "t1", None, "a1")).unwrap();
    let mut failed = attempt("e1", "t1", Some(1), "a2");
    failed.attempt.result = AttemptResult::Failed;
    failed.attempt.anomalies = vec!["timeout".to_owned()];
    record_execution(&store, failed).unwrap();

    let record = execution_at(&store, "e1", "latest");
    assert_eq!((record.version, record.attempts.len()), (2, 2));
    assert_eq!(execution_at(&store, "e1", "1").attempts.len(), 1);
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
        related_ids(
            &store,
            RecordKind::TaskAcceptance,
            RecordListFilters {
                task_ids: Some("t1"),
                ..Default::default()
            }
        )
        .is_empty()
    );
    assert_eq!(
        statuses(&store, "t1"),
        [AcceptanceStatus::Missing, AcceptanceStatus::Missing]
    );
}

#[test]
fn record_queries_link_discussion_task_execution_and_acceptance() {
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

    assert_eq!(
        related_ids(
            &store,
            RecordKind::Task,
            RecordListFilters {
                discussion_ids: Some("d1"),
                ..Default::default()
            }
        ),
        [id("t1"), id("t2")]
    );
    assert_eq!(
        related_ids(
            &store,
            RecordKind::RequirementAcceptance,
            RecordListFilters {
                discussion_ids: Some("d1"),
                ..Default::default()
            }
        ),
        [id("r1")]
    );
    assert_eq!(
        related_ids(
            &store,
            RecordKind::Execution,
            RecordListFilters {
                task_ids: Some("t1"),
                ..Default::default()
            }
        ),
        [id("e1")]
    );
    assert_eq!(
        related_ids(
            &store,
            RecordKind::TaskAcceptance,
            RecordListFilters {
                task_ids: Some("t1"),
                ..Default::default()
            }
        ),
        [id("a1")]
    );
    assert_eq!(execution_at(&store, "e1", "latest").attempts.len(), 1);
    assert_eq!(statuses(&store, "t1")[0], AcceptanceStatus::Passed);
    let QueryRecord::Other(StoredRecord::TaskAcceptance(acceptance)) = queried(
        &store,
        RecordKind::TaskAcceptance,
        "a1",
        "latest",
        "task_id",
    )
    .unwrap() else {
        panic!("Task Acceptance query")
    };
    assert_eq!(acceptance.task_id, id("t1"));
    assert_eq!(execution_at(&store, "e1", "latest").task_id, id("t1"));
    assert_eq!(
        task_at(&store, "t1", "latest")
            .unwrap()
            .specification
            .discussion_refs[0]
            .id,
        id("d1")
    );
    let QueryRecord::Other(StoredRecord::RequirementAcceptance(acceptance)) = queried(
        &store,
        RecordKind::RequirementAcceptance,
        "r1",
        "latest",
        "discussion_id",
    )
    .unwrap() else {
        panic!("Requirement Acceptance query")
    };
    assert_eq!(acceptance.discussion_id, id("d1"));
    assert_eq!(
        reason(queried(&store, RecordKind::Task, "ghost", "latest", "all")),
        Reason::NotFound
    );
    assert_eq!(
        reason(queried(
            &store,
            RecordKind::Correction,
            "x",
            "latest",
            "all"
        )),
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
        reason(super::plan::build_preview(
            &store,
            plan(vec![TaskDraft::Create(a), TaskDraft::Create(b)])
        )),
        Reason::RuleViolation
    );
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());
}

#[test]
fn queries_survive_preview_cleanup_and_correction_invalidates_old_evidence() {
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
    assert!(can_complete(&store, "t1"));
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
    assert!(!can_complete(&store, "t1"));
    assert_eq!(statuses(&store, "t1")[0], AcceptanceStatus::NeedsReconfirm);
    assert_eq!(
        related_ids(
            &store,
            RecordKind::Correction,
            RecordListFilters {
                target_kind: Some(RecordKind::Discussion),
                target_ids: Some("d0"),
                ..Default::default()
            }
        )
        .as_slice(),
        std::slice::from_ref(&correction.id)
    );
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
    assert!(can_complete(&store, "t1"));
}

#[test]
fn preview_query_preserves_candidate_and_reports_no_conflict() {
    let store = fixture_store();
    create_discussion(&store, discussion("d1")).unwrap();
    let envelope = preview(
        &store,
        plan(vec![TaskDraft::Create(task("t1", &["d1"]))]),
        None,
    )
    .unwrap();
    let context = preview_view(&store);
    assert!(context.derived.as_ref().unwrap().conflict.is_none());
    assert_eq!(context.envelope, envelope);
    assert_eq!(
        context.envelope.preview.tasks[0]
            .candidate()
            .unwrap()
            .specification
            .discussion_refs[0]
            .version,
        1
    );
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
        confirmed_by: vec![work_model::EvidenceRef {
            kind: work_model::EvidenceKind::Request,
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
    let view = discussion_fields(&store, "d1", "derived");
    assert_eq!(view.overall, AcceptanceStatus::NeedsReconfirm);
    assert_eq!(view.requirements[0].status, AcceptanceStatus::Failed);

    overall.expected_version = Some(2);
    assert_eq!(
        reason(record_requirement_acceptance(&store, overall.clone())),
        Reason::RuleViolation
    );
    record_requirement_acceptance(&store, scoped_request("d1", Some(2), Verdict::Passed)).unwrap();
    overall.expected_version = Some(3);
    record_requirement_acceptance(&store, overall).unwrap();
    assert_eq!(
        discussion_fields(&store, "d1", "derived").overall,
        AcceptanceStatus::Passed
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
            confirmed_by: vec![work_model::EvidenceRef {
                kind: work_model::EvidenceKind::Request,
                id: "request-1".to_owned(),
            }],
        });
        discussion_round(&store, change).unwrap();
    }
    let mut keep = plan(vec![keep_draft("combined", 1)]);
    keep.discussion_refs = vec![all_scope("d2", 2)];
    assert!(super::plan::build_preview(&store, keep.clone()).is_ok());
    keep.discussion_refs.push(all_scope("d1", 4));
    assert_eq!(
        reason(super::plan::build_preview(&store, keep)),
        Reason::RuleViolation
    );

    let mut change = revise("combined", 1);
    let mut reference = request.specification.discussion_refs[0].clone();
    reference.version = 4;
    change.changes.discussion_refs.update.push(reference);
    let mut proposal = plan(vec![TaskDraft::Revise(Box::new(change))]);
    proposal.discussion_refs = vec![all_scope("d1", 4), all_scope("d2", 2)];
    let saved = preview(&store, proposal, None).unwrap();
    apply(&store, saved.digest).unwrap();
    let record = task_at(&store, "combined", "latest").unwrap();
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
    assert!(super::plan::build_preview(&store, proposal.clone()).is_ok());
    proposal
        .drafts
        .push(TaskDraft::Retire(work_model::TaskRetireRequest {
            schema: work_model::TASK_RETIRE_SCHEMA.to_owned(),
            id: id("evidence"),
            expected_version: 1,
            reason: "cancelled".to_owned(),
        }));
    assert_eq!(
        reason(super::plan::build_preview(&store, proposal)),
        Reason::RuleViolation
    );
}

#[test]
fn apply_revalidates_canonical_candidates_and_required_dependency_sets() {
    let store = fixture_store();
    let plan =
        super::plan::build_preview(&store, plan(vec![TaskDraft::Create(task("t1", &[]))])).unwrap();
    let mut invalid = plan.clone();
    let work_model::TaskPlanItem::Create { candidate } = &mut invalid.tasks[0] else {
        panic!("expected create");
    };
    candidate.status = TaskStatus::Completed;
    let saved = store.save_preview(&invalid, None).unwrap();
    assert!(preview_view(&store).derived.unwrap().conflict.is_some());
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
    assert!(preview_view(&store).derived.unwrap().conflict.is_some());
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
        let view = preview_view(&store);
        assert_eq!(
            view.derived.unwrap().conflict.is_none(),
            target == "d-other"
        );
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
        task_fields(&store, "downstream", "derived")
            .execution_blockers
            .is_empty()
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
        task_at(&store, "upstream", "latest").unwrap().status,
        TaskStatus::Completed
    );
    assert!(
        task_fields(&store, "downstream", "derived")
            .execution_blockers
            .iter()
            .any(|item| {
                item.id == id("upstream")
                    && item.reason == work_model::ExecutionBlockerReason::PrerequisiteNotAccepted
            })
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
fn keep_requires_a_current_task_and_preserves_the_approved_reference() {
    let store = fixture_store();
    assert_eq!(
        super::plan::build_preview(&store, plan(vec![keep_draft("t1", 1)]))
            .unwrap_err()
            .reason,
        Reason::NotFound
    );
    create_task(&store, task("t1", &[])).unwrap();
    let mut change = revise("t1", 1);
    change.changes.goal = Some("Revised goal".into());
    revise_task(&store, change).unwrap();
    assert_eq!(
        super::plan::build_preview(&store, plan(vec![keep_draft("t1", 1)]))
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    let saved = super::plan::build_preview(&store, plan(vec![keep_draft("t1", 2)])).unwrap();
    assert_eq!(
        saved.tasks,
        [work_model::TaskPlanItem::Keep {
            task_ref: task_ref("t1", 2)
        }]
    );
}

#[test]
fn preview_changes_identify_exact_before_fields_and_keep_reference() {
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
            keep_draft("t2", 1),
        ]),
        None,
    )
    .unwrap();
    let view = preview_view(&store);
    assert_eq!(view.envelope, saved);
    let changes = view.derived.unwrap().changes;
    assert_eq!(changes[0].task_id, id("t1"));
    assert!(
        changes[0]
            .fields
            .contains(&work_model::TaskChangedField::Goal)
    );
    assert!(
        changes[0]
            .fields
            .contains(&work_model::TaskChangedField::Deliverables)
    );
    assert!(changes[1].fields.is_empty());
    assert!(
        matches!(&view.envelope.preview.tasks[1], work_model::TaskPlanItem::Keep { task_ref } if task_ref.id == id("t2"))
    );
}

#[test]
fn planning_queries_resolve_scope_coverage_and_discussion_corrections_without_acceptance() {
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
    let derived = discussion_fields(&store, "d1", "derived");
    assert_eq!(derived.overall, AcceptanceStatus::Missing);
    let coverage = derived.coverage;
    assert_eq!(coverage[0].requirement_id, "R01");
    assert_eq!(coverage[0].task_ids, [id("t1")]);
    assert_eq!(
        task_at(&store, "t1", "latest").unwrap().specification,
        request.specification
    );
    assert_eq!(
        related_ids(
            &store,
            RecordKind::Task,
            RecordListFilters {
                discussion_ids: Some("d1"),
                ..Default::default()
            }
        ),
        [id("t1")]
    );
    assert!(
        related_ids(
            &store,
            RecordKind::RequirementAcceptance,
            RecordListFilters {
                discussion_ids: Some("d1"),
                ..Default::default()
            }
        )
        .is_empty()
    );
    assert_eq!(
        related_ids(
            &store,
            RecordKind::Correction,
            RecordListFilters {
                target_kind: Some(RecordKind::Discussion),
                target_ids: Some("d1"),
                ..Default::default()
            }
        ),
        [id("discussion-fix")]
    );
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
    assert!(can_complete(&store, "downstream"));

    let mut change = revise("upstream", 2);
    change.changes.deliverables.update.push(Item {
        id: "dl1".to_owned(),
        text: "changed CSV".to_owned(),
    });
    revise_task(&store, change).unwrap();
    let blockers = task_fields(&store, "downstream", "derived").execution_blockers;
    assert_eq!(
        statuses(&store, "downstream"),
        [AcceptanceStatus::NeedsReconfirm, AcceptanceStatus::Passed]
    );
    assert!(!blockers.is_empty());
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
    let blockers = task_fields(&store, "downstream", "derived").execution_blockers;
    assert!(blockers.is_empty());
    assert!(!can_complete(&store, "downstream"));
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
        [AcceptanceStatus::Passed, AcceptanceStatus::Passed]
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
        confirmed_by: vec![work_model::EvidenceRef {
            kind: work_model::EvidenceKind::Request,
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
        confirmed_by: vec![work_model::EvidenceRef {
            kind: work_model::EvidenceKind::Request,
            id: "request-1".to_owned(),
        }],
    });
    discussion_round(&store, change).unwrap();
    let blockers = task_fields(&store, "t1", "derived").execution_blockers;
    assert!(
        blockers
            .iter()
            .any(|item| item.reason == work_model::ExecutionBlockerReason::ReferencedStateChanged)
    );
    assert!(!can_complete(&store, "t1"));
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
        [AcceptanceStatus::Passed, AcceptanceStatus::Passed]
    );
    assert_eq!(
        statuses(&store, "downstream"),
        [AcceptanceStatus::NeedsReconfirm, AcceptanceStatus::Passed]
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
    assert!(can_complete(&store, "downstream"));
}
