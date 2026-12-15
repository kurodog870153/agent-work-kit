use super::*;
use crate::memory::{MemoryStore, discussion, id};
use crate::{create_discussion, discussion_round, task_preview_apply, task_preview_save};

fn draft(name: &str) -> TaskDraft {
    TaskDraft::Create(TaskCreateRequest {
        schema: TASK_CREATE_SCHEMA.to_owned(),
        id: id(name),
        specification: TaskSpecification {
            title: "Export".to_owned(),
            goal: "CSV".to_owned(),
            discussion_refs: vec![DiscussionRef {
                id: id("d"),
                version: 1,
                requirements: vec![],
                constraints: vec![],
                decisions: vec![],
            }],
            deliverables: vec![Item {
                id: "dl".to_owned(),
                text: "CSV".to_owned(),
            }],
            constraints: vec![],
            decisions: vec![],
            dependencies: vec![],
            criteria: vec![Criterion {
                id: "c".to_owned(),
                text: "CSV exports".to_owned(),
                deliverable_ids: vec!["dl".to_owned()],
            }],
        },
    })
}

fn request(name: &str, drafts: Vec<TaskDraft>) -> TaskPreviewSaveRequest {
    TaskPreviewSaveRequest {
        schema: TASK_PREVIEW_SAVE_SCHEMA.to_owned(),
        id: id(name),
        drafts,
        discussion_refs: vec![],
        requirement_resolutions: vec![],
        expected_digest: None,
    }
}

fn get(store: &MemoryStore, ids: &str, fields: &str) -> Result<TaskPreviewGetData, WorkError> {
    task_preview_get(store, TaskPreviewGetRequest::parse(ids, fields)?)
}

fn fixture() -> MemoryStore {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d")).unwrap();
    store
}

#[test]
fn preview_get_selects_literal_all_and_deduplicates_exact_ids() {
    let store = fixture();
    for name in ["all", "p", "unselected"] {
        task_preview_save(&store, request(name, vec![draft(name)])).unwrap();
    }
    for (ids, expected) in [
        ("all", &["all"][..]),
        ("all,all", &["all"][..]),
        ("p,all", &["all", "p"][..]),
    ] {
        let records = get(&store, ids, "all").unwrap().records;
        assert_eq!(
            records
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(records.iter().all(|record| record.derived.is_none()));
    }
    assert!(matches!(
        get(&store, "all,missing", "all"),
        Err(WorkError {
            reason: Reason::NotFound,
            ..
        })
    ));
}

#[test]
fn duplicate_and_invalid_candidates_identify_the_affected_task_without_publication() {
    for duplicate in [true, false] {
        let store = fixture();
        let saved = task_preview_save(&store, request("p", vec![draft("t")])).unwrap();
        let mut preview = saved.preview;
        if duplicate {
            preview.tasks.push(preview.tasks[0].clone());
        } else if let TaskPlanItem::Create { candidate } = &mut preview.tasks[0] {
            candidate.version = 2;
        } else {
            panic!("expected a Create candidate");
        }
        let saved = store.save_preview(&preview, Some(&saved.digest)).unwrap();
        assert!(
            get(&store, "p", "all").unwrap().records[0]
                .derived
                .is_none()
        );
        let derived = get(&store, "p", "derived")
            .unwrap()
            .records
            .remove(0)
            .derived
            .unwrap();
        let conflict = derived.conflict.unwrap();
        assert_eq!(conflict.reason, Reason::RuleViolation);
        assert_eq!(
            conflict.records,
            [ConflictRecord {
                kind: RecordKind::Task,
                id: id("t")
            }]
        );
        let error = task_preview_apply(
            &store,
            TaskPreviewApplyRequest {
                schema: TASK_PREVIEW_APPLY_SCHEMA.to_owned(),
                id: id("p"),
                approved_digest: saved.digest.clone(),
            },
        )
        .unwrap_err();
        assert_eq!(error.reason, conflict.reason);
        assert_eq!(error.records, conflict.records);
        assert!(store.ids(RecordKind::Task).unwrap().is_empty());
        assert_eq!(store.read_preview(&id("p")).unwrap(), Some(saved));
    }
}

#[test]
fn preview_business_conflict_identifies_a_missing_discussion_relation() {
    let store = fixture();
    let saved = task_preview_save(&store, request("p", vec![draft("t")])).unwrap();
    let mut preview = saved.preview;
    let TaskPlanItem::Create { candidate } = &mut preview.tasks[0] else {
        panic!("expected a Create candidate");
    };
    candidate.specification.discussion_refs[0]
        .requirements
        .push("missing".to_owned());
    let saved = store.save_preview(&preview, Some(&saved.digest)).unwrap();
    let view = get(&store, "p", "derived").unwrap();
    let conflict = view.records[0]
        .derived
        .as_ref()
        .unwrap()
        .conflict
        .as_ref()
        .unwrap();
    assert_eq!(conflict.reason, Reason::RuleViolation);
    assert_eq!(
        conflict.records,
        [
            ConflictRecord {
                kind: RecordKind::Discussion,
                id: id("d")
            },
            ConflictRecord {
                kind: RecordKind::Task,
                id: id("t")
            },
        ]
    );
    assert_eq!(store.read_preview(&id("p")).unwrap(), Some(saved));
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());
}

#[test]
fn preview_queries_are_lazy_and_technical_failures_are_not_conflicts() {
    let store = fixture();
    let saved = task_preview_save(&store, request("p", vec![draft("t")])).unwrap();
    *store.fail_read.borrow_mut() = true;
    assert_eq!(task_preview_list(&store).unwrap().ids, [id("p")]);
    let stored = get(&store, "p", "all").unwrap();
    assert!(stored.records[0].derived.is_none());
    assert!(matches!(
        get(&store, "p", "derived"),
        Err(WorkError {
            reason: Reason::StorageFailure,
            ..
        })
    ));
    assert_eq!(store.read_preview(&id("p")).unwrap(), Some(saved));
    *store.fail_read.borrow_mut() = false;
    let mut change = crate::memory::round("d", 1);
    change.add_pending.push(NewPending {
        id: "pending".to_owned(),
        text: "check".to_owned(),
    });
    discussion_round(&store, change).unwrap();
    let view = get(&store, "p", "derived").unwrap();
    let conflict = view.records[0]
        .derived
        .as_ref()
        .unwrap()
        .conflict
        .as_ref()
        .unwrap();
    assert_eq!(conflict.reason, Reason::VersionConflict);
    assert_eq!(
        conflict.records,
        [ConflictRecord {
            kind: RecordKind::Discussion,
            id: id("d")
        }]
    );
    assert!(store.ids(RecordKind::Task).unwrap().is_empty());
}

#[test]
fn preview_changes_use_exact_before_even_after_the_candidate_was_published() {
    let store = fixture();
    let first = task_preview_save(&store, request("p", vec![draft("t")])).unwrap();
    task_preview_apply(
        &store,
        TaskPreviewApplyRequest {
            schema: TASK_PREVIEW_APPLY_SCHEMA.to_owned(),
            id: id("p"),
            approved_digest: first.digest,
        },
    )
    .unwrap();
    let revision = TaskReviseRequest {
        schema: TASK_REVISE_SCHEMA.to_owned(),
        id: id("t"),
        expected_version: 1,
        reason: "PDF".to_owned(),
        changes: TaskChanges {
            goal: Some("PDF".to_owned()),
            ..Default::default()
        },
        reconfirm_criteria: vec![],
        reconfirm_requirements: vec![],
    };
    let saved = task_preview_save(
        &store,
        request(
            "p",
            vec![TaskDraft::Revise(Box::new(revision)), draft("other")],
        ),
    )
    .unwrap();
    let item = saved.preview.tasks[0].candidate().unwrap();
    store
        .write_approved(
            &id("p"),
            &saved.digest,
            &saved.preview.reviewed_dependencies,
            &StoredRecord::Task(item.clone()),
        )
        .unwrap();
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t")).unwrap(),
        Some(2)
    );
    let selected = get(&store, "p", "preview,derived").unwrap();
    assert_eq!(selected.records[0].envelope.preview, saved.preview);
    let changes = &selected.records[0].derived.as_ref().unwrap().changes;
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].task_id, id("t"));
    assert_eq!(
        changes[0].fields,
        [TaskChangedField::Goal, TaskChangedField::Revision]
    );
    *store.fail_read.borrow_mut() = true;
    assert!(get(&store, "p", "preview").is_ok());
    assert!(matches!(
        get(&store, "p", "derived"),
        Err(WorkError {
            reason: Reason::StorageFailure,
            ..
        })
    ));
    *store.fail_read.borrow_mut() = false;
    // Conflict uses the same resumable preflight, recognizing the exact published candidate.
    assert!(
        get(&store, "p", "derived").unwrap().records[0]
            .derived
            .as_ref()
            .unwrap()
            .conflict
            .is_none()
    );
    task_preview_apply(
        &store,
        TaskPreviewApplyRequest {
            schema: TASK_PREVIEW_APPLY_SCHEMA.to_owned(),
            id: id("p"),
            approved_digest: saved.digest,
        },
    )
    .unwrap();
    assert_eq!(
        store.latest_version(RecordKind::Task, &id("t")).unwrap(),
        Some(2)
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Task, &id("other"))
            .unwrap(),
        Some(1)
    );
    assert!(store.preview_ids().unwrap().is_empty());
}

#[test]
fn preview_query_ids_are_stable_and_a_missing_preview_fails_the_whole_query() {
    let store = fixture();
    assert!(task_preview_list(&store).unwrap().ids.is_empty());
    assert!(matches!(
        get(&store, "all", "derived"),
        Err(WorkError {
            reason: Reason::NotFound,
            ..
        })
    ));
    task_preview_save(&store, request("z", vec![draft("tz")])).unwrap();
    task_preview_save(&store, request("a", vec![draft("ta")])).unwrap();
    assert_eq!(task_preview_list(&store).unwrap().ids, [id("a"), id("z")]);
    assert_eq!(
        get(&store, "z,a,z", "id")
            .unwrap()
            .records
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        [id("a"), id("z")]
    );
    assert!(matches!(
        get(&store, "a,missing", "all"),
        Err(WorkError {
            reason: Reason::NotFound,
            ..
        })
    ));
    assert!(get(&store, "all", "preview.tasks").is_err());
}
