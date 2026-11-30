//! In-memory store and use-case tests. The store only models the port contract:
//! preconditions are re-checked before publishing a single record.

use std::cell::RefCell;
use std::collections::BTreeMap;

use work_model::{
    APPLY_REQUEST_SCHEMA, AnswerRequest, CollectionPrecondition, CollectionScope,
    CorrectionApplyRequest, CorrectionDraftRequest, DISCUSSION_CREATE_SCHEMA,
    DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA, DiscussionCreateRequest, DiscussionRoundRequest,
    Origin, OriginSource, Question, QuestionOption, Reason, RecordId, RecordKind, RecordRef,
    RequirementInput, ReviewedDependencies, SOURCE_CREATE_SCHEMA, SourceContent,
    SourceCreateRequest, StateChanges, TASK_PREVIEW_FILE_SCHEMA, TaskPreview, TaskPreviewEnvelope,
    WorkError,
};

use crate::*;

#[derive(Default)]
pub(crate) struct MemoryStore {
    records: RefCell<BTreeMap<(RecordKind, RecordId), Vec<StoredRecord>>>,
    previews: RefCell<BTreeMap<RecordId, TaskPreviewEnvelope>>,
    pub(crate) fail_commit: RefCell<bool>,
    pub(crate) fail_after_commit: RefCell<bool>,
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

    fn read_preview(&self, id: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError> {
        Ok(self.previews.borrow().get(id).cloned())
    }

    fn save_preview(
        &self,
        preview: &TaskPreview,
        expected_digest: Option<&str>,
    ) -> Result<TaskPreviewEnvelope, WorkError> {
        let mut previews = self.previews.borrow_mut();
        if previews.get(&preview.id).map(|value| value.digest.as_str()) != expected_digest {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        self.check_dependencies(
            &preview.reviewed_dependencies.records,
            &preview.reviewed_dependencies.collections,
        )?;
        let envelope = TaskPreviewEnvelope {
            schema: TASK_PREVIEW_FILE_SCHEMA.to_owned(),
            digest: work_operations::approval_digest(preview)?,
            preview: preview.clone(),
        };
        previews.insert(preview.id.clone(), envelope.clone());
        Ok(envelope)
    }

    fn remove_preview(&self, id: &RecordId, expected_digest: &str) -> Result<(), WorkError> {
        let mut previews = self.previews.borrow_mut();
        if previews.get(id).map(|value| value.digest.as_str()) != Some(expected_digest) {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        previews.remove(id);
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
                return Err(WorkError::new(reason, "precondition"));
            }
        }
        for condition in collections {
            if self.related_refs(&condition.scope)? != condition.expected {
                return Err(WorkError::new(
                    Reason::VersionConflict,
                    "collection precondition",
                ));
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

pub(crate) fn source(name: &str) -> SourceCreateRequest {
    SourceCreateRequest {
        schema: SOURCE_CREATE_SCHEMA.to_owned(),
        id: id(name),
        title: "Issue".to_owned(),
        locator: "https://example.test".to_owned(),
        content: Some(SourceContent::Text {
            text: "body\r\n".to_owned(),
        }),
        origin: origin(),
    }
}

pub(crate) fn discussion(name: &str, sources: &[&str]) -> DiscussionCreateRequest {
    DiscussionCreateRequest {
        schema: DISCUSSION_CREATE_SCHEMA.to_owned(),
        id: id(name),
        requests: vec![RequirementInput {
            id: "request-1".to_owned(),
            text: "build it".to_owned(),
        }],
        source_ids: sources.iter().map(|value| id(value)).collect(),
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
        link_sources: Vec::new(),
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
            kind: RecordKind::Source,
            id: id("src-1"),
            version: 1,
        },
        statement: statement.to_owned(),
        reason: "typo".to_owned(),
        origin: origin(),
    }
}

#[test]
fn a_source_is_created_once_and_never_overwritten() {
    let store = MemoryStore::default();
    assert_eq!(create_source(&store, source("src-1")).unwrap().version, 1);
    assert_eq!(
        create_source(&store, source("src-1")).unwrap_err().reason,
        Reason::AlreadyExists
    );
    let (record, linked, corrections) = show_source(&store, &id("src-1"), None).unwrap();
    assert_eq!(
        record.content,
        SourceContent::Text {
            text: "body\r\n".to_owned()
        }
    );
    assert!(linked.is_empty() && corrections.is_empty());
    assert_eq!(
        show_source(&store, &id("ghost"), None).unwrap_err().reason,
        Reason::NotFound
    );
}

#[test]
fn wrong_schema_is_rejected_before_any_write() {
    let store = MemoryStore::default();
    let mut request = source("src-1");
    request.schema = "other".to_owned();
    assert_eq!(
        create_source(&store, request).unwrap_err().reason,
        Reason::InvalidRequest
    );
    assert!(status(&store).unwrap().is_empty());
}

#[test]
fn discussions_link_sources_and_resume_across_sessions() {
    let store = MemoryStore::default();
    assert_eq!(
        create_discussion(&store, discussion("d1", &["src-1"]))
            .unwrap_err()
            .reason,
        Reason::NotFound
    );
    create_source(&store, source("src-1")).unwrap();
    create_discussion(&store, discussion("d1", &["src-1"])).unwrap();

    let mut ask = round("d1", 1);
    ask.ask = Some(question());
    discussion_round(&store, ask).unwrap();

    // A new "session" restores the question and answer state from the store.
    let progress = show_progress(&store, &id("d1")).unwrap();
    assert_eq!(progress.outstanding_question.unwrap().id, "q1");
    assert_eq!(progress.answered, 0);
    assert_eq!(progress.open_requests.len(), 1);

    let mut answer = round("d1", 2);
    answer.answer = Some(AnswerRequest {
        question_id: "q1".to_owned(),
        option_id: Some("2".to_owned()),
        text: None,
        request_id: None,
    });
    discussion_round(&store, answer).unwrap();

    let (record, newest, _) = show_discussion(&store, &id("d1"), Some(2)).unwrap();
    assert_eq!(newest, 3);
    assert!(record.questions[0].answer.is_none());
    let (latest, _, _) = show_discussion(&store, &id("d1"), None).unwrap();
    assert_eq!(
        latest.questions[0]
            .answer
            .as_ref()
            .unwrap()
            .option_id
            .as_deref(),
        Some("2")
    );
    let history = discussion_history(&store, &id("d1")).unwrap();
    assert_eq!(history.len(), 3);
    assert_eq!(history[2].answers, 1);

    let (_, referenced_by, _) = show_source(&store, &id("src-1"), None).unwrap();
    assert_eq!(referenced_by, vec![id("d1")]);
}

#[test]
fn stale_rounds_and_missing_links_are_rejected() {
    let store = MemoryStore::default();
    create_discussion(&store, discussion("d1", &[])).unwrap();
    let mut first = round("d1", 1);
    first.ask = Some(question());
    discussion_round(&store, first.clone()).unwrap();
    assert_eq!(
        discussion_round(&store, first).unwrap_err().reason,
        Reason::VersionConflict
    );
    let mut link = round("d1", 2);
    link.link_sources = vec![id("ghost")];
    assert_eq!(
        discussion_round(&store, link).unwrap_err().reason,
        Reason::NotFound
    );
    assert_eq!(discussion_history(&store, &id("d1")).unwrap().len(), 2);
}

#[test]
fn a_failed_commit_leaves_no_record() {
    let store = MemoryStore::default();
    *store.fail_commit.borrow_mut() = true;
    assert_eq!(
        create_source(&store, source("src-1")).unwrap_err().reason,
        Reason::StorageFailure
    );
    assert!(status(&store).unwrap().is_empty());
}

#[test]
fn correction_needs_the_exact_reviewed_candidate_and_leaves_history_intact() {
    let store = MemoryStore::default();
    create_source(&store, source("src-1")).unwrap();
    let (candidate, reviewed) = correction_preview(&store, draft("fixed")).unwrap();
    assert_eq!(reviewed, 1);
    assert!(
        status(&store)
            .unwrap()
            .iter()
            .all(|r| r.kind == RecordKind::Source)
    );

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

    let (record, _, corrections) = show_source(&store, &id("src-1"), None).unwrap();
    assert_eq!(
        record.content,
        SourceContent::Text {
            text: "body\r\n".to_owned()
        }
    );
    assert_eq!(corrections.len(), 1);
    assert_eq!(corrections[0].statement, "fixed");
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
    create_source(&store, source("src-1")).unwrap();
    let mut far = draft("x");
    far.target.version = 5;
    assert_eq!(
        correction_preview(&store, far).unwrap_err().reason,
        Reason::NotFound
    );
}

#[test]
fn source_creation_preserves_exact_content_digest() {
    let store = MemoryStore::default();
    create_source(&store, source("text")).unwrap();
    let (record, _, _) = show_source(&store, &id("text"), None).unwrap();
    assert_eq!(record.content_digest, work_operations::digest(b"body\r\n"));
    let mut request = source("binary");
    request.content = Some(SourceContent::Binary {
        bytes: vec![0, 255, 13, 10],
    });
    create_source(&store, request).unwrap();
    let (record, _, _) = show_source(&store, &id("binary"), None).unwrap();
    assert_eq!(
        record.content_digest,
        work_operations::digest(&[0, 255, 13, 10])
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
