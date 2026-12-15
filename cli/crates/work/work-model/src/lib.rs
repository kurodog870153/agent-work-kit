//! Work domain model: formal record types, public request/response shapes and
//! their basic invariants.
//!
//! The model owns data shapes only. Cross-field rules belong to
//! `work-operations`, business decisions to `work-feature`.

use serde::{Deserialize, Serialize};

mod derived;
mod description;
mod error;
mod preview;
mod preview_query;
pub use preview_query::*;
mod query;
mod record;
mod repair;
mod request;
mod response;
use contract_core::serde_object;
mod stored_record;
mod task;

pub use derived::*;
pub use query::*;
pub use repair::*;
pub use stored_record::{StoredRecord, StoredRecordSchema};

pub use description::{DOMAIN, ERROR_RESPONSE, artifact_and_draft_contracts};
pub use error::{Reason, WorkError};
pub use preview::{
    PlanningDiscussionRef, PlanningScope, RequirementResolution, Resolution, ReviewedDependencies,
    TASK_PREVIEW_APPLY_RESPONSE, TASK_PREVIEW_FILE_SCHEMA, TaskPlanItem, TaskPreview,
    TaskPreviewApplyData, TaskPreviewApplyRequest, TaskPreviewEnvelope, TaskPreviewSaveData,
    TaskPreviewSaveRequest,
};
pub use record::{
    Answer, CORRECTION_SCHEMA, CollectionPrecondition, CollectionScope, CorrectionRecord,
    CurrentState, DISCUSSION_SCHEMA, Decision, DiscussionRecord, DiscussionStatus, EvidenceKind,
    EvidenceRef, Item, Pending, Precondition, Question, QuestionOption, RecordKind, RecordRef,
    RequirementInput, RoundEvidence, StateTarget,
};
pub use request::{
    APPLY_REQUEST_SCHEMA, AnswerRequest, CorrectionApplyRequest, CorrectionDraftRequest,
    DISCUSSION_CREATE_SCHEMA, DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA,
    DiscussionCreateRequest, DiscussionRoundRequest, ItemChanges, NewPending, StateChanges,
};
pub use response::{
    CORRECTION_PREVIEW_RESPONSE, CorrectionPreviewData, CountedRecordStatistics, ErrorData,
    STATUS_RESPONSE, StatusCount, StatusData, WRITE_RESPONSE, WorkStatistics, WriteData,
};
pub use task::{
    AcceptanceStatus, Attempt, AttemptInput, AttemptResult, ConclusionInput, Criterion,
    CriterionState, DiscussionRef, EXECUTION_RECORD_SCHEMA, EXECUTION_SCHEMA, ExecutionRecord,
    ExecutionRecordRequest, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, REQUIREMENT_ACCEPTANCE_SCHEMA,
    ReferenceChanges, RequirementAcceptanceRecord, RequirementAcceptanceRecordRequest,
    RequirementConclusion, RequirementImpact, RequirementScope, RequirementState, Retirement,
    Revision, TASK_ACCEPTANCE_RECORD_SCHEMA, TASK_ACCEPTANCE_SCHEMA, TASK_COMPLETE_SCHEMA,
    TASK_CREATE_SCHEMA, TASK_KEEP_SCHEMA, TASK_PREVIEW_APPLY_SCHEMA, TASK_PREVIEW_SAVE_RESPONSE,
    TASK_PREVIEW_SAVE_SCHEMA, TASK_RETIRE_SCHEMA, TASK_REVISE_SCHEMA, TASK_SCHEMA,
    TaskAcceptanceRecord, TaskAcceptanceRecordRequest, TaskChanges, TaskCompleteRequest,
    TaskConclusion, TaskCreateRequest, TaskDraft, TaskKeepRequest, TaskRecord, TaskRetireRequest,
    TaskReviseRequest, TaskSpecification, TaskStatus, Verdict,
};

/// Stored form of one published version: the record and the integrity digest
/// of its canonical text. The model fixes the shape only; the digest algorithm
/// is computed by shared pure operations and verified by the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordEnvelope<T> {
    /// SHA-256 integrity digest of the canonical formal record.
    pub digest: String,
    /// Formal record bound to this integrity digest.
    pub record: T,
}

/// Stable identity of a formal record.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(!try_from, !into)]
pub struct RecordId(#[schemars(regex(pattern = "^[A-Za-z0-9_-]+$"))] String);

impl RecordId {
    /// Accept a non-empty identifier of stable path-safe characters.
    pub fn parse(value: &str) -> Result<Self, ModelError> {
        if value.is_empty() {
            return Err(ModelError::EmptyId);
        }
        if !value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
        {
            return Err(ModelError::InvalidId(value.to_owned()));
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RecordId {
    type Error = ModelError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<RecordId> for String {
    fn from(value: RecordId) -> Self {
        value.0
    }
}

/// Type-level failure of a formal record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    EmptyId,
    InvalidId(String),
    EmptyText(&'static str),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyId => formatter.write_str("record ID must not be empty"),
            Self::InvalidId(_) => formatter.write_str(
                "invalid record ID: expected non-empty ASCII letters, digits, hyphen or underscore",
            ),
            Self::EmptyText(field) => write!(formatter, "required text is empty: {field}"),
        }
    }
}

impl std::error::Error for ModelError {}

/// Text that must be present when a record is created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct RequiredText(String);

impl RequiredText {
    pub fn parse(field: &'static str, value: &str) -> Result<Self, ModelError> {
        if value.trim().is_empty() {
            return Err(ModelError::EmptyText(field));
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Origin of a formal record: who produced it and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub source: OriginSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Reference identifying the declared origin, when available.
    pub reference: Option<String>,
}

/// Declared origin kinds. Acceptance conclusions must name their source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OriginSource {
    User,
    Host,
    Ai,
    External,
}

#[cfg(test)]
mod tests;

impl<T: schemars::JsonSchema> contract_core::schema::ContractSchema for RecordEnvelope<T> {}
