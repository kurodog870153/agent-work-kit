//! Port to the formal record store. Implemented by `work-infrastructure`.

pub use work_model::StoredRecord;
use work_model::{
    CollectionPrecondition, CollectionScope, RecordId, RecordKind, RecordRef, ReviewedDependencies,
    TaskPreview, TaskPreviewEnvelope, WorkError,
};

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

    /// Stable IDs from the physical task-preview source; validate every entry.
    fn preview_ids(&self) -> Result<Vec<RecordId>, WorkError>;

    /// Read the current non-formal plan, verifying its identity and digest.
    fn read_preview(&self, id: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError>;

    /// Validate the current Preview, expected content digest (or absence), and dependencies.
    /// Return the existing envelope for identical canonical content; otherwise publish atomically.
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
