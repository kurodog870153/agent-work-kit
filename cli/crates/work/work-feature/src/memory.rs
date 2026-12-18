//! In-memory store and use-case tests. The store only models the port contract:
//! preconditions are re-checked before publishing a single record.

use std::cell::RefCell;
use std::collections::BTreeMap;

use work_model::{
    APPLY_REQUEST_SCHEMA, AnswerRequest, CollectionPrecondition, CollectionScope,
    CorrectionApplyRequest, CorrectionDraftRequest, DISCUSSION_CREATE_SCHEMA,
    DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA, DiscussionCreateRequest, DiscussionRoundRequest,
    Origin, OriginSource, Question, QuestionOption, Reason, RecordId, RecordKind, RecordRef,
    RequirementInput, ReviewedDependencies, StateChanges, TASK_PREVIEW_FILE_SCHEMA, TaskPreview,
    TaskPreviewEnvelope, WorkError,
};

use crate::*;

#[derive(Clone, Default)]
pub(crate) struct MemoryStore {
    records: RefCell<BTreeMap<(RecordKind, RecordId), Vec<StoredRecord>>>,
    previews: RefCell<BTreeMap<RecordId, TaskPreviewEnvelope>>,
    pub(crate) fail_commit: RefCell<bool>,
    pub(crate) fail_after_commit: RefCell<bool>,
    pub(crate) fail_read: RefCell<bool>,
}

impl RecordStore for MemoryStore {
    fn latest_version(&self, kind: RecordKind, id: &RecordId) -> Result<Option<u32>, WorkError> {
        Ok(self
            .records
            .borrow()
            .get(&(kind, id.clone()))
            .map(|versions| versions.len() as u32))
    }

    fn read(
        &self,
        kind: RecordKind,
        id: &RecordId,
        version: u32,
    ) -> Result<StoredRecord, WorkError> {
        if *self.fail_read.borrow() {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "injected formal read failure",
            ));
        }
        self.records
            .borrow()
            .get(&(kind, id.clone()))
            .and_then(|versions| versions.get((version as usize).checked_sub(1)?))
            .cloned()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "missing version"))
    }

    fn ids(&self, kind: RecordKind) -> Result<Vec<RecordId>, WorkError> {
        Ok(self
            .records
            .borrow()
            .keys()
            .filter(|(candidate, _)| *candidate == kind)
            .map(|(_, id)| id.clone())
            .collect())
    }

    fn related_refs(&self, scope: &CollectionScope) -> Result<Vec<RecordRef>, WorkError> {
        Ok(self
            .records
            .borrow()
            .values()
            .filter_map(|versions| versions.last())
            .filter(|record| record.belongs_to(scope))
            .map(StoredRecord::reference)
            .collect())
    }

    fn preview_ids(&self) -> Result<Vec<RecordId>, WorkError> {
        let ids = self.previews.borrow().keys().cloned().collect::<Vec<_>>();
        for id in &ids {
            self.read_preview(id)?;
        }
        Ok(ids)
    }

    fn read_preview(&self, id: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError> {
        let envelope = self.previews.borrow().get(id).cloned();
        if let Some(value) = &envelope
            && (value.schema != TASK_PREVIEW_FILE_SCHEMA
                || &value.preview.id != id
                || work_operations::approval_digest(&value.preview)? != value.digest)
        {
            return Err(WorkError::new(
                Reason::InvalidRecord,
                "invalid Preview identity or digest",
            ));
        }
        Ok(envelope)
    }

    fn save_preview(
        &self,
        preview: &TaskPreview,
        expected_digest: Option<&str>,
    ) -> Result<TaskPreviewEnvelope, WorkError> {
        let current = self.read_preview(&preview.id)?;
        if current.as_ref().map(|value| value.digest.as_str()) != expected_digest {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        self.check_dependencies(
            &preview.reviewed_dependencies.records,
            &preview.reviewed_dependencies.collections,
        )?;
        let digest = work_operations::approval_digest(preview)?;
        if let Some(existing) = current
            && existing.digest == digest
        {
            return Ok(existing);
        }
        let envelope = TaskPreviewEnvelope {
            schema: TASK_PREVIEW_FILE_SCHEMA.to_owned(),
            digest,
            preview: preview.clone(),
        };
        self.previews
            .borrow_mut()
            .insert(preview.id.clone(), envelope.clone());
        Ok(envelope)
    }

    fn remove_preview(&self, id: &RecordId, expected_digest: &str) -> Result<(), WorkError> {
        let current = self.read_preview(id)?;
        if current.as_ref().map(|value| value.digest.as_str()) != Some(expected_digest) {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        self.previews.borrow_mut().remove(id);
        Ok(())
    }

    fn check_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        let current = self
            .read_preview(id)?
            .ok_or_else(|| WorkError::new(Reason::NotFound, "working Preview not found"))?;
        if current.digest != digest {
            return Err(WorkError::new(
                Reason::ApprovalMismatch,
                "approved Preview digest differs",
            ));
        }
        self.check_dependencies(&expected.records, &expected.collections)
    }

    fn write_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
        record: &StoredRecord,
    ) -> Result<(), WorkError> {
        self.check_approved(id, digest, expected)?;
        self.write_with_collections(record, &expected.records, &expected.collections)
    }

    fn remove_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        self.check_approved(id, digest, expected)?;
        self.remove_preview(id, digest)
    }

    fn write_with_collections(
        &self,
        record: &StoredRecord,
        preconditions: &[Precondition],
        collections: &[CollectionPrecondition],
    ) -> Result<(), WorkError> {
        if *self.fail_commit.borrow() {
            return Err(WorkError::new(Reason::StorageFailure, "injected"));
        }
        self.check_dependencies(preconditions, collections)?;
        let latest = self
            .latest_version(record.kind(), record.id())?
            .unwrap_or(0);
        if latest.checked_add(1) != Some(record.version()) {
            return Err(WorkError::new(
                Reason::AlreadyExists,
                "published history is immutable",
            ));
        }
        self.records
            .borrow_mut()
            .entry((record.kind(), record.id().clone()))
            .or_default()
            .push(record.clone());
        if *self.fail_after_commit.borrow() {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "injected after publication",
            ));
        }
        Ok(())
    }
}

impl MemoryStore {
    fn check_dependencies(
        &self,
        preconditions: &[Precondition],
        collections: &[CollectionPrecondition],
    ) -> Result<(), WorkError> {
        for condition in preconditions {
            let actual = self.latest_version(condition.kind, &condition.id)?;
            if actual != condition.latest {
                let reason = if condition.latest.is_none() {
                    Reason::AlreadyExists
                } else if actual.is_none() {
                    Reason::NotFound
                } else {
                    Reason::VersionConflict
                };
                return Err(WorkError::new(reason, "precondition")
                    .with_record(condition.kind, &condition.id));
            }
        }
        for condition in collections {
            if self.related_refs(&condition.scope)? != condition.expected {
                let subject = condition.scope.subject();
                return Err(
                    WorkError::new(Reason::VersionConflict, "collection precondition")
                        .with_record(subject.kind, &subject.id),
                );
            }
        }
        Ok(())
    }
}

pub(crate) fn id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
}

pub(crate) fn origin() -> Origin {
    Origin {
        source: OriginSource::External,
        reference: Some("issue".to_owned()),
    }
}

pub(crate) fn discussion(name: &str) -> DiscussionCreateRequest {
    DiscussionCreateRequest {
        schema: DISCUSSION_CREATE_SCHEMA.to_owned(),
        id: id(name),
        requests: vec![RequirementInput {
            id: "request-1".to_owned(),
            text: "build it".to_owned(),
        }],
    }
}

pub(crate) fn round(name: &str, version: u32) -> DiscussionRoundRequest {
    DiscussionRoundRequest {
        schema: DISCUSSION_ROUND_SCHEMA.to_owned(),
        id: id(name),
        expected_version: version,
        add_requests: Vec::new(),
        resolve_requests: Vec::new(),
        answer: None,
        changes: StateChanges::default(),
        round_evidence: Vec::new(),
        add_pending: Vec::new(),
        resolve_pending: Vec::new(),
        ask: None,
        reopen: false,
        close: false,
    }
}

pub(crate) fn question() -> Question {
    Question {
        id: "q1".to_owned(),
        text: "which?".to_owned(),
        options: vec![
            QuestionOption {
                id: "1".to_owned(),
                text: "one".to_owned(),
            },
            QuestionOption {
                id: "2".to_owned(),
                text: "two".to_owned(),
            },
        ],
        recommendation: Some("1".to_owned()),
        reason: Some("simpler".to_owned()),
        answer: None,
    }
}

fn draft(statement: &str) -> CorrectionDraftRequest {
    CorrectionDraftRequest {
        schema: DRAFT_REQUEST_SCHEMA.to_owned(),
        id: id("cor-1"),
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id("d1"),
            version: 1,
        },
        statement: statement.to_owned(),
        reason: "typo".to_owned(),
        origin: origin(),
    }
}

fn record_totals(store: &MemoryStore) -> [u64; 6] {
    let summary = status(store).unwrap();
    [
        summary.discussion.total,
        summary.correction.total,
        summary.task.total,
        summary.execution.total,
        summary.task_acceptance.total,
        summary.requirement_acceptance.total,
    ]
}

#[test]
fn wrong_schema_is_rejected_before_any_write() {
    let store = MemoryStore::default();
    let mut request = discussion("d1");
    request.schema = "other".to_owned();
    assert_eq!(
        create_discussion(&store, request).unwrap_err().reason,
        Reason::InvalidRequest
    );
    assert_eq!(record_totals(&store), [0; 6]);
}

fn discussion_versions(
    store: &MemoryStore,
    name: &str,
    version: &str,
) -> Vec<work_model::DiscussionRecord> {
    let request =
        work_model::RecordGetRequest::parse(RecordKind::Discussion, name, version, "all").unwrap();
    get_records(store, &request)
        .unwrap()
        .into_iter()
        .map(|record| match record {
            work_model::QueryRecord::Discussion(view) => view.record,
            _ => panic!("Discussion query"),
        })
        .collect()
}

#[test]
fn discussions_resume_across_sessions() {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d1")).unwrap();

    let mut ask = round("d1", 1);
    ask.ask = Some(question());
    discussion_round(&store, ask).unwrap();

    // A new "session" restores the question and answer state from the store.
    let progress = discussion_versions(&store, "d1", "latest").remove(0);
    assert_eq!(progress.questions[0].id, "q1");
    assert!(progress.questions[0].answer.is_none());
    assert_eq!(progress.open_request_ids.len(), 1);

    let mut answer = round("d1", 2);
    answer.answer = Some(AnswerRequest {
        question_id: "q1".to_owned(),
        option_id: Some("2".to_owned()),
        text: None,
        request_id: None,
    });
    discussion_round(&store, answer).unwrap();

    let record = discussion_versions(&store, "d1", "2").remove(0);
    assert_eq!(record.version, 2);
    assert!(record.questions[0].answer.is_none());
    let latest = discussion_versions(&store, "d1", "latest").remove(0);
    assert_eq!(latest.version, 3);
    assert_eq!(
        latest.questions[0]
            .answer
            .as_ref()
            .unwrap()
            .option_id
            .as_deref(),
        Some("2")
    );
    let history = discussion_versions(&store, "d1", "all");
    assert_eq!(
        history
            .iter()
            .map(|record| record.version)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(
        history[2]
            .questions
            .iter()
            .filter(|item| item.answer.is_some())
            .count(),
        1
    );

    assert_eq!(latest.requests[0].text, "build it");
}

#[test]
fn stale_rounds_are_rejected() {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d1")).unwrap();
    let mut first = round("d1", 1);
    first.ask = Some(question());
    discussion_round(&store, first.clone()).unwrap();
    assert_eq!(
        discussion_round(&store, first).unwrap_err().reason,
        Reason::VersionConflict
    );
    assert_eq!(discussion_versions(&store, "d1", "all").len(), 2);
}

#[test]
fn a_failed_commit_leaves_no_record() {
    let store = MemoryStore::default();
    *store.fail_commit.borrow_mut() = true;
    assert_eq!(
        create_discussion(&store, discussion("d1"))
            .unwrap_err()
            .reason,
        Reason::StorageFailure
    );
    assert_eq!(record_totals(&store), [0; 6]);
}

#[test]
fn correction_needs_the_exact_reviewed_candidate_and_leaves_history_intact() {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d1")).unwrap();
    let (candidate, reviewed) = correction_preview(&store, draft("fixed")).unwrap();
    assert_eq!(reviewed, 1);
    assert_eq!(record_totals(&store), [1, 0, 0, 0, 0, 0]);

    let apply = |text: &str, version: u32, statement: &str| {
        correction_apply(
            &store,
            CorrectionApplyRequest {
                schema: APPLY_REQUEST_SCHEMA.to_owned(),
                draft: draft(statement),
                approved_candidate: text.to_owned(),
                reviewed_target_version: version,
            },
        )
    };
    assert_eq!(
        apply(&candidate, 1, "changed after review")
            .unwrap_err()
            .reason,
        Reason::ApprovalMismatch
    );
    assert_eq!(
        apply("", 1, "fixed").unwrap_err().reason,
        Reason::ApprovalMismatch
    );
    assert_eq!(
        apply(&candidate, 9, "fixed").unwrap_err().reason,
        Reason::VersionConflict
    );
    apply(&candidate, 1, "fixed").unwrap();

    let record = discussion_versions(&store, "d1", "latest").remove(0);
    assert_eq!(record.requests[0].text, "build it");
    let filter = work_model::RecordListRequest::parse(RecordKind::Correction, None)
        .unwrap()
        .with_filters(work_model::RecordListFilters {
            target_kind: Some(RecordKind::Discussion),
            target_ids: Some("d1"),
            ..Default::default()
        })
        .unwrap();
    let corrections = list_record_ids(&store, &filter).unwrap();
    assert_eq!(corrections.len(), 1);
    let request = work_model::RecordGetRequest::parse(
        RecordKind::Correction,
        corrections[0].as_str(),
        "latest",
        "all",
    )
    .unwrap();
    let work_model::QueryRecord::Other(StoredRecord::Correction(correction)) =
        get_records(&store, &request).unwrap().remove(0)
    else {
        panic!("Correction query")
    };
    assert_eq!(correction.statement, "fixed");
    assert_eq!(
        correction_preview(&store, draft("fixed"))
            .unwrap_err()
            .reason,
        Reason::AlreadyExists
    );
}

#[test]
fn correction_targets_must_exist() {
    let store = MemoryStore::default();
    assert_eq!(
        correction_preview(&store, draft("x")).unwrap_err().reason,
        Reason::NotFound
    );
    create_discussion(&store, discussion("d1")).unwrap();
    let mut far = draft("x");
    far.target.version = 5;
    assert_eq!(
        correction_preview(&store, far).unwrap_err().reason,
        Reason::NotFound
    );
}

#[test]
fn preview_update_and_cleanup_preserve_cas() {
    let store = MemoryStore::default();
    let mut plan = TaskPreview {
        id: id("plan"),
        discussion_refs: Vec::new(),
        tasks: Vec::new(),
        requirement_resolutions: Vec::new(),
        reviewed_dependencies: ReviewedDependencies {
            records: Vec::new(),
            collections: Vec::new(),
        },
    };
    let original = store.save_preview(&plan, None).unwrap();
    assert_eq!(
        original.digest,
        work_operations::approval_digest(&plan).unwrap()
    );
    assert_eq!(
        store.read_preview(&plan.id).unwrap(),
        Some(original.clone())
    );
    assert_eq!(
        store.save_preview(&plan, Some(&original.digest)).unwrap(),
        original
    );
    plan.discussion_refs
        .push(work_model::PlanningDiscussionRef {
            id: id("d"),
            version: 1,
            scope: work_model::PlanningScope::All,
        });
    let updated = store.save_preview(&plan, Some(&original.digest)).unwrap();
    assert_ne!(original.digest, updated.digest);
    assert_eq!(
        store
            .remove_preview(&plan.id, &original.digest)
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    store.remove_preview(&plan.id, &updated.digest).unwrap();
    assert!(store.read_preview(&plan.id).unwrap().is_none());
}

#[test]
fn identical_preview_save_checks_current_envelope_cas_and_dependencies() {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d1")).unwrap();
    let mut plan = TaskPreview {
        id: id("plan"),
        discussion_refs: Vec::new(),
        tasks: Vec::new(),
        requirement_resolutions: Vec::new(),
        reviewed_dependencies: ReviewedDependencies {
            records: vec![Precondition {
                kind: RecordKind::Discussion,
                id: id("d1"),
                latest: Some(1),
            }],
            collections: vec![CollectionPrecondition {
                scope: CollectionScope::CorrectionsForRecord {
                    target_kind: RecordKind::Discussion,
                    target_id: id("d1"),
                },
                expected: Vec::new(),
            }],
        },
    };
    let saved = store.save_preview(&plan, None).unwrap();
    let mut other = plan.clone();
    other.id = id("other");
    store.save_preview(&other, None).unwrap();
    let assert_rejected = |plan: &TaskPreview, expected: &str, reason| {
        let records = store.records.borrow().clone();
        let previews = store.previews.borrow().clone();
        assert_eq!(
            store.save_preview(plan, Some(expected)).unwrap_err().reason,
            reason
        );
        assert_eq!(*store.records.borrow(), records);
        assert_eq!(*store.previews.borrow(), previews);
    };

    let mut invalid = saved.clone();
    invalid.schema = "unexpected-schema".to_owned();
    store.previews.borrow_mut().insert(plan.id.clone(), invalid);
    assert_rejected(&plan, &saved.digest, Reason::InvalidRecord);
    store
        .previews
        .borrow_mut()
        .insert(plan.id.clone(), saved.clone());
    assert_rejected(&plan, "wrong digest", Reason::VersionConflict);

    let (candidate, version) = correction_preview(&store, draft("corrected")).unwrap();
    correction_apply(
        &store,
        CorrectionApplyRequest {
            schema: APPLY_REQUEST_SCHEMA.to_owned(),
            draft: draft("corrected"),
            approved_candidate: candidate,
            reviewed_target_version: version,
        },
    )
    .unwrap();
    assert_rejected(&plan, &saved.digest, Reason::VersionConflict);

    let collection = &mut plan.reviewed_dependencies.collections[0];
    collection.expected = store.related_refs(&collection.scope).unwrap();
    let refreshed = store.save_preview(&plan, Some(&saved.digest)).unwrap();
    let mut next = round("d1", 1);
    next.ask = Some(question());
    discussion_round(&store, next).unwrap();
    assert_rejected(&plan, &refreshed.digest, Reason::VersionConflict);
}
