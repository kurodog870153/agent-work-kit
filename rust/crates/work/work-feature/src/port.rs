//! Port to the formal record store. Implemented by `work-infrastructure`.

use work_model::{
    CollectionPrecondition, CollectionScope, CorrectionRecord, DiscussionRecord, ExecutionRecord,
    RecordId, RecordKind, RecordRef, RequirementAcceptanceRecord, ReviewedDependencies,
    SourceRecord, TaskAcceptanceRecord, TaskPreview, TaskPreviewEnvelope, TaskRecord, WorkError,
};

/// One published version of a record, typed by kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredRecord {
    Source(SourceRecord),
    Discussion(DiscussionRecord),
    Correction(CorrectionRecord),
    Task(TaskRecord),
    Execution(ExecutionRecord),
    TaskAcceptance(TaskAcceptanceRecord),
    RequirementAcceptance(RequirementAcceptanceRecord),
}

macro_rules! each_record {
    ($value:expr, $record:ident => $body:expr) => {
        match $value {
            StoredRecord::Source($record) => $body,
            StoredRecord::Discussion($record) => $body,
            StoredRecord::Correction($record) => $body,
            StoredRecord::Task($record) => $body,
            StoredRecord::Execution($record) => $body,
            StoredRecord::TaskAcceptance($record) => $body,
            StoredRecord::RequirementAcceptance($record) => $body,
        }
    };
}

impl StoredRecord {
    pub fn kind(&self) -> RecordKind {
        match self {
            Self::Source(_) => RecordKind::Source,
            Self::Discussion(_) => RecordKind::Discussion,
            Self::Correction(_) => RecordKind::Correction,
            Self::Task(_) => RecordKind::Task,
            Self::Execution(_) => RecordKind::Execution,
            Self::TaskAcceptance(_) => RecordKind::TaskAcceptance,
            Self::RequirementAcceptance(_) => RecordKind::RequirementAcceptance,
        }
    }

    pub fn id(&self) -> &RecordId {
        each_record!(self, record => &record.id)
    }

    pub fn version(&self) -> u32 {
        each_record!(self, record => record.version)
    }

    pub fn schema(&self) -> &str {
        each_record!(self, record => &record.schema)
    }

    /// Match only the structured association selected by the feature.
    pub fn belongs_to(&self, scope: &CollectionScope) -> bool {
        match (self, scope) {
            (Self::Task(record), CollectionScope::TasksForDiscussion { discussion_id }) => {
                record.references_discussion(discussion_id)
            }
            (Self::Task(record), CollectionScope::TasksDependingOnTask { task_id }) => {
                record.specification.dependencies.contains(task_id)
            }
            (Self::Execution(record), CollectionScope::ExecutionsForTask { task_id }) => {
                &record.task_id == task_id
            }
            (Self::TaskAcceptance(record), CollectionScope::TaskAcceptanceForTask { task_id }) => {
                &record.task_id == task_id
            }
            (
                Self::RequirementAcceptance(record),
                CollectionScope::RequirementAcceptanceForDiscussion { discussion_id },
            ) => &record.discussion_id == discussion_id,
            (
                Self::Correction(record),
                CollectionScope::CorrectionsForRecord {
                    target_kind,
                    target_id,
                },
            ) => record.target.kind == *target_kind && &record.target.id == target_id,
            _ => false,
        }
    }

    pub fn reference(&self) -> RecordRef {
        RecordRef {
            kind: self.kind(),
            id: self.id().clone(),
            version: self.version(),
        }
    }
}

pub use work_model::Precondition;

pub trait RecordStore {
    /// Latest published version, or `None` when the record does not exist.
    fn latest_version(&self, kind: RecordKind, id: &RecordId) -> Result<Option<u32>, WorkError>;

    /// Read one published version; a missing version is `NotFound`.
    fn read(
        &self,
        kind: RecordKind,
        id: &RecordId,
        version: u32,
    ) -> Result<StoredRecord, WorkError>;

    /// Identifiers of every existing record of one kind, in stable order.
    fn ids(&self, kind: RecordKind) -> Result<Vec<RecordId>, WorkError>;

    /// Latest related records, including their actual versions, in stable ID order.
    fn related_refs(&self, scope: &CollectionScope) -> Result<Vec<RecordRef>, WorkError>;

    /// Read the current non-formal plan, verifying its identity and digest.
    fn read_preview(&self, id: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError>;

    /// Replace a reviewed working file atomically, or create it when absent.
    fn save_preview(
        &self,
        preview: &TaskPreview,
        expected_digest: Option<&str>,
    ) -> Result<TaskPreviewEnvelope, WorkError>;

    /// Remove only the exact working file selected for cleanup.
    fn remove_preview(&self, id: &RecordId, expected_digest: &str) -> Result<(), WorkError>;

    /// Recheck the approved plan and its dependencies in one lock boundary.
    fn check_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError>;

    /// Publish one record under the same lock as the approval/dependency checks.
    fn write_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
        record: &StoredRecord,
    ) -> Result<(), WorkError>;

    /// Recheck the formal results and the exact plan before cleanup.
    fn remove_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError>;

    /// Publish one new version atomically. A failure after publication does not
    /// undo the published version.
    fn write(
        &self,
        record: &StoredRecord,
        preconditions: &[Precondition],
    ) -> Result<(), WorkError> {
        self.write_with_collections(record, preconditions, &[])
    }

    /// Check record versions and exact related collections under the same lock
    /// as publication and readback. Do not publish if any condition changed.
    fn write_with_collections(
        &self,
        record: &StoredRecord,
        preconditions: &[Precondition],
        collections: &[CollectionPrecondition],
    ) -> Result<(), WorkError>;
}
