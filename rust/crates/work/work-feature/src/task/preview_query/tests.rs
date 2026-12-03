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

fn get(
    store: &MemoryStore,
    ids: &str,
    fields: &str,
    selectors: &[&str],
) -> Result<TaskPreviewGetData, WorkError> {
    task_preview_get(
        store,
        TaskPreviewGetRequest::parse(
            ids,
            fields,
            &selectors
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<_>>(),
        )?,
    )
}

fn fixture() -> MemoryStore {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d")).unwrap();
    store
}

#[test]
fn preview_queries_are_lazy_and_technical_failures_are_not_conflicts() {
    let store = fixture();
    let saved = task_preview_save(&store, request("p", vec![draft("t")])).unwrap();
    *store.fail_read.borrow_mut() = true;
    assert_eq!(task_preview_list(&store).unwrap().ids, [id("p")]);
    let stored = get(&store, "p", "all", &[]).unwrap();
    assert!(stored.records[0].derived.is_none());
    // Create has no before record: changes must not invoke Apply preflight.
    assert!(
        get(&store, "p", "derived.changes", &[]).unwrap().records[0]
            .derived
            .as_ref()
            .unwrap()
            .changes
            .as_ref()
            .unwrap()[0]
            .fields
            .is_empty()
    );
    assert!(matches!(
        get(&store, "p", "derived.conflict", &[]),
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
    let view = get(&store, "p", "derived.conflict", &[]).unwrap();
    let conflict = view.records[0]
        .derived
        .as_ref()
        .unwrap()
        .conflict
        .as_ref()
        .unwrap()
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
    let selected = get(
        &store,
        "p",
        "preview.tasks,derived.changes",
        &[
            "preview.tasks.candidate.id=missing",
            "derived.changes.task_id=t",
        ],
    )
    .unwrap();
    assert!(selected.records[0].envelope.preview.tasks.is_empty());
    let changes = selected.records[0]
        .derived
        .as_ref()
        .unwrap()
        .changes
        .as_ref()
        .unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].task_id, id("t"));
    assert_eq!(
        changes[0].fields,
        [TaskChangedField::Goal, TaskChangedField::Revision]
    );
    *store.fail_read.borrow_mut() = true;
    assert!(get(&store, "p", "preview.tasks", &[]).is_ok());
    assert!(matches!(
        get(&store, "p", "derived.changes", &[]),
        Err(WorkError {
            reason: Reason::StorageFailure,
            ..
        })
    ));
    *store.fail_read.borrow_mut() = false;
    // Conflict uses the same resumable preflight, recognizing the exact published candidate.
    assert!(
        get(&store, "p", "derived.conflict", &[]).unwrap().records[0]
            .derived
            .as_ref()
            .unwrap()
            .conflict
            .as_ref()
            .unwrap()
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
    assert!(
        get(&store, "all", "derived", &[])
            .unwrap()
            .records
            .is_empty()
    );
    task_preview_save(&store, request("z", vec![draft("tz")])).unwrap();
    task_preview_save(&store, request("a", vec![draft("ta")])).unwrap();
    assert_eq!(task_preview_list(&store).unwrap().ids, [id("a"), id("z")]);
    assert_eq!(
        get(&store, "z,a,z", "id", &[])
            .unwrap()
            .records
            .iter()
            .map(|r| r.id.clone())
            .collect::<Vec<_>>(),
        [id("a"), id("z")]
    );
    assert!(matches!(
        get(&store, "a,missing", "all", &[]),
        Err(WorkError {
            reason: Reason::NotFound,
            ..
        })
    ));
    assert!(get(&store, "all", "digest", &["preview.tasks.candidate.id=t"]).is_err());
}
