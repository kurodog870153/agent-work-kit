use super::*;
use work_model::{
    AttemptInput, AttemptResult, Criterion, DiscussionRef, Origin, OriginSource, RecordKind,
    RecordRef, TaskChanges,
};

#[test]
fn completion_rejects_a_successor_past_the_last_representable_version() {
    let mut record = new_task(create()).unwrap();
    record.specification.criteria.clear();
    record.version = u32::MAX - 1;
    assert_eq!(
        complete_task(&record, u32::MAX - 1, &[]).unwrap().version,
        u32::MAX
    );
    record.version = u32::MAX;
    let error = complete_task(&record, u32::MAX, &[]).unwrap_err();
    assert_eq!(error.reason, Reason::RuleViolation);
    assert_eq!(error.message, "version overflow");
}

fn id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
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

fn create() -> TaskCreateRequest {
    TaskCreateRequest {
        schema: String::new(),
        id: id("t1"),
        specification: TaskSpecification {
            title: "Export".to_owned(),
            goal: "Add export".to_owned(),
            deliverables: vec![Item {
                id: "dl1".to_owned(),
                text: "CSV".to_owned(),
            }],
            constraints: Vec::new(),
            decisions: Vec::new(),
            criteria: vec![criterion("c1", "csv works"), criterion("c2", "docs")],
            discussion_refs: vec![DiscussionRef {
                id: id("d1"),
                version: 1,
                requirements: Vec::new(),
                constraints: Vec::new(),
                decisions: Vec::new(),
            }],
            dependencies: Vec::new(),
        },
    }
}

fn revise(version: u32) -> TaskReviseRequest {
    TaskReviseRequest {
        schema: String::new(),
        id: id("t1"),
        expected_version: version,
        reason: "scope moved".to_owned(),
        changes: TaskChanges::default(),
        reconfirm_criteria: Vec::new(),
        reconfirm_requirements: Vec::new(),
    }
}

fn origin() -> Origin {
    Origin {
        source: OriginSource::Host,
        reference: None,
    }
}

fn conclusion(criterion: &str, verdict: Verdict) -> ConclusionInput {
    ConclusionInput {
        criterion_id: criterion.to_owned(),
        verdict,
        evidence: "ran it".to_owned(),
        origin: origin(),
        correction_refs: Vec::new(),
        dependency_refs: Vec::new(),
    }
}

fn accepted(task: &TaskRecord, items: Vec<ConclusionInput>) -> TaskAcceptanceRecord {
    new_task_acceptance(
        TaskAcceptanceRecordRequest {
            schema: String::new(),
            id: id("a1"),
            task_id: task.id.clone(),
            task_version: task.version,
            expected_version: None,
            conclusions: items,
        },
        task,
    )
    .unwrap()
}

fn states(history: &[TaskRecord], acceptance: &TaskAcceptanceRecord) -> Vec<AcceptanceStatus> {
    criterion_states(history, Some(acceptance))
        .into_iter()
        .map(|state| state.status)
        .collect()
}

#[test]
fn a_task_needs_core_content() {
    assert!(new_task(create()).is_ok());
    for mutate in [
        (|r: &mut TaskCreateRequest| r.specification.goal = " ".to_owned()) as fn(&mut _),
        |r| r.specification.discussion_refs.clear(),
        |r| r.specification.discussion_refs[0].version = 0,
        |r| r.specification.deliverables.clear(),
        |r| r.specification.criteria.clear(),
        |r| r.specification.criteria[1].id = "c1".to_owned(),
        |r| r.specification.criteria[0].text = String::new(),
        |r| {
            r.specification.discussion_refs = vec![
                DiscussionRef {
                    id: id("d"),
                    version: 1,
                    requirements: Vec::new(),
                    constraints: Vec::new(),
                    decisions: Vec::new()
                };
                2
            ]
        },
    ] {
        let mut request = create();
        mutate(&mut request);
        assert!(new_task(request).is_err());
    }
}

#[test]
fn completion_requires_all_criteria_to_pass() {
    let task = new_task(create()).unwrap();
    let none = criterion_states(std::slice::from_ref(&task), None);
    assert_eq!(
        complete_task(&task, 1, &none).unwrap_err().reason,
        Reason::RuleViolation
    );

    let failed = accepted(&task, vec![conclusion("c1", Verdict::Failed)]);
    let current = criterion_states(std::slice::from_ref(&task), Some(&failed));
    assert_eq!(
        complete_task(&task, 1, &current).unwrap_err().reason,
        Reason::RuleViolation
    );

    let only_first = accepted(&task, vec![conclusion("c1", Verdict::Passed)]);
    assert_eq!(
        complete_task(
            &task,
            1,
            &criterion_states(std::slice::from_ref(&task), Some(&only_first))
        )
        .unwrap_err()
        .reason,
        Reason::RuleViolation
    );
    let passed = accepted(
        &task,
        vec![
            conclusion("c1", Verdict::Passed),
            conclusion("c2", Verdict::Passed),
        ],
    );
    let current = criterion_states(std::slice::from_ref(&task), Some(&passed));
    let done = complete_task(&task, 1, &current).unwrap();
    assert_eq!((done.version, done.status), (2, TaskStatus::Completed));
    assert_eq!(
        complete_task(&done, 2, &current).unwrap_err().reason,
        Reason::RuleViolation
    );
    assert_eq!(
        complete_task(&task, 5, &current).unwrap_err().reason,
        Reason::VersionConflict
    );
}

#[test]
fn a_later_conclusion_replaces_an_earlier_one() {
    let task = new_task(create()).unwrap();
    let mut record = accepted(&task, vec![conclusion("c1", Verdict::Failed)]);
    record = append_task_acceptance(
        &record,
        TaskAcceptanceRecordRequest {
            schema: String::new(),
            id: id("a1"),
            task_id: id("t1"),
            task_version: 1,
            expected_version: Some(1),
            conclusions: vec![conclusion("c1", Verdict::Passed)],
        },
        1,
        &task,
    )
    .unwrap();
    assert_eq!(
        states(std::slice::from_ref(&task), &record),
        [AcceptanceStatus::Passed, AcceptanceStatus::Missing]
    );
}

#[test]
fn revision_reopens_and_only_affected_criteria_need_reconfirmation() {
    let task = new_task(create()).unwrap();
    let record = accepted(
        &task,
        vec![
            conclusion("c1", Verdict::Passed),
            conclusion("c2", Verdict::Passed),
        ],
    );
    let done = complete_task(
        &task,
        1,
        &criterion_states(std::slice::from_ref(&task), Some(&record)),
    )
    .unwrap();

    let mut change = revise(2);
    change
        .changes
        .criteria
        .update
        .push(criterion("c2", "docs and examples"));
    change
        .changes
        .criteria
        .add
        .push(criterion("c3", "pdf works"));
    let next = revise_task(&done, change, &[]).unwrap();
    let revision = next.revision.clone().unwrap();
    assert_eq!(revision.affected_criteria, ["c2", "c3"]);
    assert_eq!((next.version, next.status), (3, TaskStatus::Open));

    let history = [task, done, next];
    assert_eq!(
        states(&history, &record),
        [
            AcceptanceStatus::Passed,
            AcceptanceStatus::NeedsReconfirm,
            AcceptanceStatus::Missing
        ]
    );
}

#[test]
fn unchanged_criteria_can_be_forced_back_into_review() {
    let task = new_task(create()).unwrap();
    let record = accepted(&task, vec![conclusion("c1", Verdict::Passed)]);
    let mut change = revise(1);
    change.reconfirm_criteria = vec!["c1".to_owned()];
    let next = revise_task(&task, change, &[]).unwrap();
    assert_eq!(
        states(&[task.clone(), next.clone()], &record)[0],
        AcceptanceStatus::NeedsReconfirm
    );
    let mut unknown = revise(1);
    unknown.reconfirm_criteria = vec!["zz".to_owned()];
    assert!(revise_task(&task, unknown, &[]).is_err());
    assert_eq!(
        revise_task(&task, revise(1), &[]).unwrap_err().reason,
        Reason::InvalidRequest
    );
    assert_eq!(
        revise_task(&task, revise(9), &[]).unwrap_err().reason,
        Reason::VersionConflict
    );
}

#[test]
fn conclusions_must_name_known_criteria_on_the_latest_version() {
    let task = new_task(create()).unwrap();
    let request = |version: u32, items: Vec<ConclusionInput>| TaskAcceptanceRecordRequest {
        schema: String::new(),
        id: id("a1"),
        task_id: id("t1"),
        task_version: version,
        expected_version: None,
        conclusions: items,
    };
    assert!(
        new_task_acceptance(request(1, vec![conclusion("zz", Verdict::Passed)]), &task).is_err()
    );
    assert!(new_task_acceptance(request(1, Vec::new()), &task).is_err());
    assert!(
        new_task_acceptance(
            request(
                1,
                vec![
                    conclusion("c1", Verdict::Passed),
                    conclusion("c1", Verdict::Failed)
                ]
            ),
            &task
        )
        .is_err()
    );
    assert_eq!(
        new_task_acceptance(request(2, vec![conclusion("c1", Verdict::Passed)]), &task)
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    let mut blank = conclusion("c1", Verdict::Passed);
    blank.evidence = " ".to_owned();
    assert!(new_task_acceptance(request(1, vec![blank]), &task).is_err());
}

fn execution_request(attempt: &str) -> ExecutionRecordRequest {
    ExecutionRecordRequest {
        schema: String::new(),
        id: id("e1"),
        task_id: id("t1"),
        task_version: if attempt == "a1" || attempt == " " {
            1
        } else {
            2
        },
        expected_version: None,
        attempt: AttemptInput {
            id: attempt.to_owned(),
            result: AttemptResult::Failed,
            changes: vec!["edited exporter".to_owned()],
            anomalies: vec!["timeout".to_owned()],
            verification: Vec::new(),
            evidence: Vec::new(),
        },
    }
}

#[test]
fn attempts_accumulate_without_touching_earlier_ones() {
    let first = new_execution(execution_request("a1"), 1).unwrap();
    let second = add_attempt(&first, execution_request("a2"), 1, 2).unwrap();
    assert_eq!(second.version, 2);
    assert_eq!(second.attempts[0], first.attempts[0]);
    assert_eq!(second.attempts[1].task_version, 2);
    assert_eq!(
        add_attempt(&second, execution_request("a2"), 2, 2)
            .unwrap_err()
            .reason,
        Reason::RuleViolation
    );
    assert_eq!(
        add_attempt(&second, execution_request("a3"), 1, 2)
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    let mut other = execution_request("a3");
    other.task_id = id("t2");
    assert_eq!(
        add_attempt(&second, other, 2, 2).unwrap_err().reason,
        Reason::RuleViolation
    );
    assert!(new_execution(execution_request(" "), 1).is_err());
}

fn requirement(verdict: Verdict, refs: Vec<RecordRef>) -> RequirementAcceptanceRecordRequest {
    RequirementAcceptanceRecordRequest {
        schema: String::new(),
        id: id("r1"),
        discussion_id: id("d1"),
        discussion_version: 2,
        scope: RequirementScope::Discussion,
        correction_refs: Vec::new(),
        expected_version: None,
        verdict,
        evidence: "user confirmed".to_owned(),
        origin: Origin {
            source: OriginSource::User,
            reference: None,
        },
        task_refs: refs,
    }
}

fn task_ref(version: u32) -> RecordRef {
    RecordRef {
        kind: RecordKind::Task,
        id: id("t1"),
        version,
    }
}

#[test]
fn requirement_state_ignores_task_completion_and_follows_revisions() {
    let task = new_task(create()).unwrap();
    // No conclusion: completed tasks do not make the requirement pass.
    assert_eq!(
        requirement_state(None, &[vec![task.clone()]]),
        RequirementState {
            verdict: None,
            needs_reconfirm: false
        }
    );
    let record =
        new_requirement_acceptance(requirement(Verdict::Passed, vec![task_ref(1)]), 2).unwrap();
    assert_eq!(record.conclusions[0].discussion_version, 2);
    assert!(!requirement_state(Some(&record), &[vec![task.clone()]]).needs_reconfirm);

    let mut change = revise(1);
    change.changes.goal = Some("bigger goal".to_owned());
    change
        .reconfirm_requirements
        .push(work_model::RequirementImpact {
            discussion_id: id("d1"),
            scope: RequirementScope::Discussion,
        });
    let next = revise_task(&task, change, &[]).unwrap();
    let history = vec![task, next];
    let state = requirement_state(Some(&record), std::slice::from_ref(&history));
    assert_eq!(state.verdict, Some(Verdict::Passed));
    assert!(state.needs_reconfirm);

    let again = append_requirement_acceptance(
        &record,
        requirement(Verdict::Passed, vec![task_ref(2)]),
        1,
        2,
    )
    .unwrap();
    assert!(!requirement_state(Some(&again), std::slice::from_ref(&history)).needs_reconfirm);
    assert_eq!(
        append_requirement_acceptance(&record, requirement(Verdict::Failed, Vec::new()), 7, 2)
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    assert!(
        new_requirement_acceptance(
            requirement(Verdict::Passed, vec![task_ref(1), task_ref(1)]),
            2
        )
        .is_err()
    );
}

#[test]
fn changed_deliverable_reconfirms_only_its_mapped_criteria_and_retire_is_terminal() {
    let task = new_task(create()).unwrap();
    let mut change = revise(1);
    change.changes.deliverables.update.push(Item {
        id: "dl1".to_owned(),
        text: "PDF and CSV".to_owned(),
    });
    let revised = revise_task(&task, change, &[]).unwrap();
    assert_eq!(revised.revision.as_ref().unwrap().affected_criteria, ["c1"]);
    let retired = retire_task(
        &revised,
        TaskRetireRequest {
            schema: String::new(),
            id: id("t1"),
            expected_version: 2,
            reason: "cancelled".to_owned(),
        },
    )
    .unwrap();
    assert_eq!(retired.status, TaskStatus::Retired);
    assert_eq!(retired.specification, revised.specification);
    assert!(revise_task(&retired, revise(3), &[]).is_err());
    assert!(complete_task(&retired, 3, &[]).is_err());
}

#[test]
fn dependency_graph_rejects_missing_cycles_and_retired_prerequisites() {
    let mut upstream = new_task(create()).unwrap();
    let mut request = create();
    request.id = id("t2");
    request.specification.dependencies = vec![id("t1")];
    let downstream = new_task(request).unwrap();
    assert!(validate_task_graph(std::slice::from_ref(&downstream)).is_err());
    assert!(validate_task_graph(&[upstream.clone(), downstream.clone()]).is_ok());
    upstream.specification.dependencies = vec![id("t2")];
    assert!(validate_task_graph(&[upstream.clone(), downstream.clone()]).is_err());
    upstream.specification.dependencies.clear();
    upstream.status = TaskStatus::Retired;
    assert!(validate_task_graph(&[upstream, downstream]).is_err());
}

#[test]
fn acceptance_scopes_do_not_overwrite_each_other() {
    let mut individual = requirement(Verdict::Passed, Vec::new());
    individual.scope = RequirementScope::Requirement {
        requirement_id: "R01".into(),
    };
    let scope = individual.scope.clone();
    let first = new_requirement_acceptance(individual, 2).unwrap();
    let second =
        append_requirement_acceptance(&first, requirement(Verdict::Failed, Vec::new()), 1, 2)
            .unwrap();
    assert_eq!(
        scoped_requirement_state(Some(&second), &[], &scope, &[]).verdict,
        Some(Verdict::Passed)
    );
    assert_eq!(
        requirement_state(Some(&second), &[]).verdict,
        Some(Verdict::Failed)
    );
}

#[test]
fn deliverable_coverage_is_many_to_many_and_task_level_does_not_replace_it() {
    let mut request = create();
    request.specification.deliverables.push(Item {
        id: "dl2".to_owned(),
        text: "PDF".to_owned(),
    });
    assert!(new_task(request.clone()).is_err());
    request.specification.criteria[0]
        .deliverable_ids
        .push("dl2".to_owned());
    request.specification.criteria[1].deliverable_ids = vec!["dl1".to_owned()];
    assert!(new_task(request.clone()).is_ok());
    request.specification.criteria[1]
        .deliverable_ids
        .push("missing".to_owned());
    assert!(new_task(request).is_err());
}

#[test]
fn removed_task_item_ids_cannot_be_reused() {
    let mut request = create();
    request.specification.constraints.push(Item {
        id: "C01".to_owned(),
        text: "original".to_owned(),
    });
    let first = new_task(request).unwrap();
    let mut remove = revise(1);
    remove.changes.constraints.remove.push("C01".to_owned());
    let second = revise_task(&first, remove, std::slice::from_ref(&first)).unwrap();
    let mut add = revise(2);
    add.changes.constraints.add.push(Item {
        id: "C01".to_owned(),
        text: "different".to_owned(),
    });
    assert!(revise_task(&second, add, &[first]).is_err());
}

#[test]
fn revision_cannot_remove_last_discussion_reference() {
    let task = new_task(create()).unwrap();
    let mut request = revise(1);
    request.changes.discussion_refs.remove.push("d1".to_owned());
    assert_eq!(
        revise_task(&task, request, &[]).unwrap_err().reason,
        Reason::RuleViolation
    );
}

#[test]
fn acceptance_write_rules_share_reference_and_version_order_validation() {
    let task = new_task(create()).unwrap();
    let mut item = conclusion("c1", Verdict::Passed);
    item.correction_refs.push(RecordRef {
        kind: RecordKind::Correction,
        id: id("cor1"),
        version: 2,
    });
    let mut request = TaskAcceptanceRecordRequest {
        schema: String::new(),
        id: id("a1"),
        task_id: task.id.clone(),
        task_version: task.version,
        expected_version: None,
        conclusions: vec![item],
    };
    assert!(new_task_acceptance(request.clone(), &task).is_err());
    request.conclusions[0].correction_refs[0].version = 1;
    request.conclusions[0].dependency_refs.push(RecordRef {
        kind: RecordKind::Task,
        id: task.id.clone(),
        version: 1,
    });
    assert!(new_task_acceptance(request.clone(), &task).is_err());
    request.conclusions[0].dependency_refs[0].id = id("other-task");
    request.conclusions[0].dependency_refs[0].version = 0;
    assert!(new_task_acceptance(request.clone(), &task).is_err());
    request.conclusions[0].dependency_refs[0].version = 1;
    let mut record = new_task_acceptance(request.clone(), &task).unwrap();

    request.expected_version = Some(1);
    let repeated = append_task_acceptance(&record, request.clone(), 1, &task).unwrap();
    assert_eq!(repeated.conclusions.len(), 2);

    let mut revision = revise(1);
    revision.changes.goal = Some("updated goal".to_owned());
    let newer = revise_task(&task, revision, std::slice::from_ref(&task)).unwrap();
    request.task_version = newer.version;
    record = append_task_acceptance(&record, request.clone(), 1, &newer).unwrap();
    request.expected_version = Some(2);
    request.task_version = task.version;
    assert!(append_task_acceptance(&record, request, 2, &task).is_err());
}
