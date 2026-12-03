use super::*;
use crate::get_records;
use crate::memory::MemoryStore;
use work_model::*;

fn id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
}
fn origin() -> Origin {
    Origin {
        source: OriginSource::Host,
        reference: None,
    }
}

fn discussion(version: u32) -> DiscussionRecord {
    DiscussionRecord {
        schema: DISCUSSION_SCHEMA.into(),
        id: id("D01"),
        version,
        status: DiscussionStatus::Open,
        requests: vec![RequirementInput {
            id: "U01".into(),
            text: "Original request".into(),
        }],
        current_state: CurrentState {
            goal: "Goal".into(),
            requirements: vec![
                Item {
                    id: "R01".into(),
                    text: "First".into(),
                },
                Item {
                    id: "R02".into(),
                    text: "Second".into(),
                },
            ],
            constraints: vec![],
            decisions: vec![],
        },
        open_request_ids: vec!["U01".into()],
        questions: vec![],
        pending: vec![],
        round_evidence: vec![],
    }
}

fn task(name: &str, requirement: &str) -> TaskRecord {
    TaskRecord {
        schema: TASK_SCHEMA.into(),
        id: id(name),
        version: 1,
        specification: TaskSpecification {
            title: name.into(),
            goal: "Goal".into(),
            discussion_refs: vec![DiscussionRef {
                id: id("D01"),
                version: 1,
                requirements: vec![requirement.into()],
                constraints: vec![],
                decisions: vec![],
            }],
            deliverables: vec![Item {
                id: "DL01".into(),
                text: "Output".into(),
            }],
            constraints: vec![],
            decisions: vec![],
            dependencies: vec![],
            criteria: vec![Criterion {
                id: "C01".into(),
                text: "Works".into(),
                deliverable_ids: vec!["DL01".into()],
            }],
        },
        status: TaskStatus::Open,
        revision: None,
        retirement: None,
    }
}

fn put(store: &MemoryStore, record: StoredRecord) {
    store.write(&record, &[]).unwrap();
}
fn store() -> MemoryStore {
    let store = MemoryStore::default();
    put(&store, StoredRecord::Discussion(discussion(1)));
    store
}
fn task_fields(store: &MemoryStore, name: &str, fields: &str) -> TaskDerived {
    let request = RecordGetRequest::parse(RecordKind::Task, name, "latest", fields).unwrap();
    match get_records(store, &request).unwrap().remove(0) {
        QueryRecord::Task(view) => view.derived.unwrap(),
        _ => panic!("TASK query"),
    }
}
fn discussion_fields(store: &MemoryStore, fields: &str) -> DiscussionDerived {
    let request = RecordGetRequest::parse(RecordKind::Discussion, "D01", "latest", fields).unwrap();
    match get_records(store, &request).unwrap().remove(0) {
        QueryRecord::Discussion(view) => view.derived.unwrap(),
        _ => panic!("Discussion query"),
    }
}
fn acceptance(task: &str, version: u32, verdicts: &[Verdict]) -> TaskAcceptanceRecord {
    TaskAcceptanceRecord {
        schema: TASK_ACCEPTANCE_SCHEMA.into(),
        id: id(&format!("A{task}")),
        version,
        task_id: id(task),
        conclusions: verdicts
            .iter()
            .map(|verdict| TaskConclusion {
                criterion_id: "C01".into(),
                task_version: 1,
                verdict: *verdict,
                evidence: "Observed".into(),
                origin: origin(),
                correction_refs: vec![],
                dependency_refs: vec![],
            })
            .collect(),
    }
}

#[test]
fn criteria_share_all_four_acceptance_states_without_changing_formal_verdicts() {
    let store = store();
    let mut task = task("T01", "R01");
    put(&store, StoredRecord::Task(task.clone()));
    let status = |store: &MemoryStore| {
        task_fields(store, "T01", "derived.criteria")
            .criteria
            .unwrap()[0]
            .status
    };
    assert_eq!(status(&store), AcceptanceStatus::Missing);
    put(
        &store,
        StoredRecord::TaskAcceptance(acceptance("T01", 1, &[Verdict::Failed])),
    );
    assert_eq!(status(&store), AcceptanceStatus::Failed);
    assert!(
        task_fields(&store, "T01", "derived.execution_blockers")
            .execution_blockers
            .unwrap()
            .is_empty(),
        "own failed criteria are a Completion rule, not an Execution blocker"
    );
    put(
        &store,
        StoredRecord::TaskAcceptance(acceptance("T01", 2, &[Verdict::Failed, Verdict::Passed])),
    );
    assert_eq!(status(&store), AcceptanceStatus::Passed);
    task.version = 2;
    task.revision = Some(Revision {
        reason: "Recheck".into(),
        affected_criteria: vec!["C01".into()],
        reconfirm_requirements: vec![],
    });
    put(&store, StoredRecord::Task(task));
    assert_eq!(status(&store), AcceptanceStatus::NeedsReconfirm);
    let StoredRecord::TaskAcceptance(record) = store
        .read(RecordKind::TaskAcceptance, &id("AT01"), 2)
        .unwrap()
    else {
        panic!("acceptance");
    };
    assert_eq!(record.conclusions[1].verdict, Verdict::Passed);
}

#[test]
fn coverage_preserves_uncovered_rows_and_excludes_retired_or_stale_references() {
    let store = store();
    put(&store, StoredRecord::Task(task("T01", "R01")));
    put(&store, StoredRecord::Task(task("T02", "R01")));
    let mut retired = task("T03", "R02");
    retired.status = TaskStatus::Retired;
    retired.retirement = Some(Retirement {
        reason: "Retired".into(),
    });
    put(&store, StoredRecord::Task(retired));
    let coverage = discussion_fields(&store, "derived.coverage")
        .coverage
        .unwrap();
    assert_eq!(coverage[0].task_ids, [id("T01"), id("T02")]);
    assert!(coverage[1].task_ids.is_empty());
    let mut changed = discussion(2);
    changed.current_state.requirements[0].text = "Changed".into();
    put(&store, StoredRecord::Discussion(changed));
    let mut current = task("T04", "R01");
    current.specification.discussion_refs[0].version = 2;
    put(&store, StoredRecord::Task(current));
    let coverage = discussion_fields(&store, "derived.coverage")
        .coverage
        .unwrap();
    assert_eq!(coverage[0].task_ids, [id("T04")]);
    assert!(coverage[1].task_ids.is_empty());
}

#[test]
fn reverted_direct_changes_block_execution_but_unrelated_changes_are_separate() {
    let store = store();
    put(&store, StoredRecord::Task(task("T01", "R01")));
    let mut changed = discussion(2);
    changed.current_state.requirements[0].text = "Changed".into();
    changed.current_state.requirements[1].text = "Other".into();
    put(&store, StoredRecord::Discussion(changed));
    put(&store, StoredRecord::Discussion(discussion(3)));
    let result = task_fields(
        &store,
        "T01",
        "derived.execution_blockers,derived.other_changes",
    );
    assert!(result.criteria.is_none());
    let blockers = result.execution_blockers.unwrap();
    assert_eq!(blockers.len(), 1);
    assert_eq!(blockers[0].kind, RecordKind::Discussion);
    assert_eq!(blockers[0].id, id("D01"));
    assert_eq!(
        blockers[0].reason,
        ExecutionBlockerReason::ReferencedStateChanged
    );
    assert_eq!(
        blockers[0].targets.as_ref().unwrap(),
        &[StateTarget::Requirement { id: "R01".into() }]
    );
    assert_eq!(
        result.other_changes.unwrap()[0].targets,
        [StateTarget::Requirement { id: "R02".into() }]
    );
}

#[test]
fn blockers_include_direct_and_indirect_unaccepted_prerequisites() {
    let store = store();
    let base = task("T01", "R01");
    put(&store, StoredRecord::Task(base));
    let mut middle = task("T02", "R01");
    middle.specification.dependencies = vec![id("T01")];
    middle.status = TaskStatus::Completed;
    put(&store, StoredRecord::Task(middle));
    put(
        &store,
        StoredRecord::TaskAcceptance(acceptance("T02", 1, &[Verdict::Passed])),
    );
    let mut leaf = task("T03", "R01");
    leaf.specification.dependencies = vec![id("T02")];
    put(&store, StoredRecord::Task(leaf));
    let blockers = task_fields(&store, "T03", "derived.execution_blockers")
        .execution_blockers
        .unwrap();
    assert_eq!(
        blockers.iter().map(|b| b.id.clone()).collect::<Vec<_>>(),
        [id("T01"), id("T02")]
    );
    assert!(
        blockers
            .iter()
            .all(|b| b.reason == ExecutionBlockerReason::PrerequisiteNotAccepted)
    );
}

#[test]
fn discussion_effective_status_is_distinct_from_coverage_and_reconfirmation_has_priority() {
    let store = store();
    assert_eq!(
        discussion_fields(&store, "derived.overall").overall,
        Some(AcceptanceStatus::Missing)
    );
    let mut record = RequirementAcceptanceRecord {
        schema: REQUIREMENT_ACCEPTANCE_SCHEMA.into(),
        id: id("RA01"),
        version: 1,
        discussion_id: id("D01"),
        conclusions: vec![RequirementConclusion {
            discussion_version: 1,
            scope: RequirementScope::Discussion,
            verdict: Verdict::Passed,
            evidence: "Confirmed".into(),
            origin: origin(),
            task_refs: vec![],
            correction_refs: vec![],
        }],
    };
    put(&store, StoredRecord::RequirementAcceptance(record.clone()));
    assert_eq!(
        discussion_fields(&store, "derived.overall").overall,
        Some(AcceptanceStatus::Passed)
    );
    record.version = 2;
    record.conclusions.push(RequirementConclusion {
        discussion_version: 1,
        scope: RequirementScope::Requirement {
            requirement_id: "R01".into(),
        },
        verdict: Verdict::Failed,
        evidence: "Failed".into(),
        origin: origin(),
        task_refs: vec![],
        correction_refs: vec![],
    });
    put(&store, StoredRecord::RequirementAcceptance(record));
    let result = discussion_fields(&store, "derived.overall,derived.requirements");
    assert!(result.coverage.is_none());
    assert_eq!(result.overall, Some(AcceptanceStatus::NeedsReconfirm));
    let requirements = result.requirements.unwrap();
    assert_eq!(requirements[0].status, AcceptanceStatus::Failed);
    assert_eq!(requirements[1].status, AcceptanceStatus::Missing);
    put(
        &store,
        StoredRecord::Correction(CorrectionRecord {
            schema: CORRECTION_SCHEMA.into(),
            id: id("COR01"),
            version: 1,
            target: RecordRef {
                kind: RecordKind::Discussion,
                id: id("D01"),
                version: 1,
            },
            statement: "Correction".into(),
            reason: "Reviewed".into(),
            origin: origin(),
        }),
    );
    assert_eq!(
        discussion_fields(&store, "derived.requirements")
            .requirements
            .unwrap()[0]
            .status,
        AcceptanceStatus::NeedsReconfirm
    );
}

#[test]
fn derived_is_latest_only_and_all_never_requests_computation() {
    let store = store();
    let mut task = task("T01", "R01");
    put(&store, StoredRecord::Task(task.clone()));
    task.version = 2;
    task.status = TaskStatus::Completed;
    put(&store, StoredRecord::Task(task));
    assert!(RecordGetRequest::parse(RecordKind::Task, "T01", "all", "derived.criteria").is_err());
    let history =
        RecordGetRequest::parse(RecordKind::Task, "T01", "1", "derived.criteria").unwrap();
    assert_eq!(
        get_records(&store, &history).unwrap_err().reason,
        Reason::InvalidRequest
    );
    let latest =
        RecordGetRequest::parse(RecordKind::Task, "T01", "2", "derived.execution_blockers")
            .unwrap();
    let QueryRecord::Task(view) = get_records(&store, &latest).unwrap().remove(0) else {
        panic!("TASK");
    };
    assert_eq!(
        view.derived.unwrap().execution_blockers.unwrap()[0].reason,
        ExecutionBlockerReason::TaskNotOpen
    );
    let all = RecordGetRequest::parse(RecordKind::Task, "T01", "all", "all").unwrap();
    assert!(
        get_records(&store, &all)
            .unwrap()
            .iter()
            .all(|record| matches!(record,QueryRecord::Task(view) if view.derived.is_none()))
    );
    for kind in [
        RecordKind::Correction,
        RecordKind::Execution,
        RecordKind::TaskAcceptance,
        RecordKind::RequirementAcceptance,
    ] {
        assert!(RecordGetRequest::parse(kind, "A01", "latest", "derived").is_err());
    }
}

#[test]
fn prerequisite_cycles_are_integrity_errors_instead_of_business_blockers() {
    let store = store();
    let mut first = task("T01", "R01");
    first.specification.dependencies = vec![id("T02")];
    let mut second = task("T02", "R01");
    second.specification.dependencies = vec![id("T01")];
    let mut subject = task("T03", "R01");
    subject.specification.dependencies = vec![id("T02")];
    for task in [first, second, subject] {
        put(&store, StoredRecord::Task(task));
    }
    let request = RecordGetRequest::parse(
        RecordKind::Task,
        "T03",
        "latest",
        "derived.execution_blockers",
    )
    .unwrap();
    assert_eq!(
        get_records(&store, &request).unwrap_err().reason,
        Reason::InvalidRecord
    );
}
