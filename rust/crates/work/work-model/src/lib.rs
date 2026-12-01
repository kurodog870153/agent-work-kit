//! Work domain model: formal record types, public request/response shapes and
//! their basic invariants.
//!
//! The model owns data shapes only. Cross-field rules belong to
//! `work-operations`, business decisions to `work-feature`.

use serde::{Deserialize, Serialize};

mod context;
mod description;
mod error;
mod example;
mod preview;
mod record;
mod request;
mod response;
mod task;

pub use context::*;
pub use description::{DOMAIN, contract_records};
pub use error::{Reason, WorkError};
pub use example::contract_examples;
pub use preview::{
    PlanningDiscussionRef, PlanningScope, RequirementResolution, Resolution, ReviewedDependencies,
    TASK_APPLY_RESPONSE, TASK_PLAN_RESPONSE, TASK_PLAN_SCHEMA, TASK_PREVIEW_FILE_SCHEMA,
    TaskApplyData, TaskApplyRequest, TaskPlanData, TaskPlanItem, TaskPlanRequest, TaskPreview,
    TaskPreviewData, TaskPreviewEnvelope, TaskPreviewRequest,
};
pub use record::{
    Answer, CORRECTION_SCHEMA, CollectionPrecondition, CollectionScope, CorrectionRecord,
    CurrentState, DISCUSSION_SCHEMA, Decision, DiscussionRecord, DiscussionStatus, EvidenceRef,
    Item, Pending, Precondition, Question, QuestionOption, RecordKind, RecordRef, RequirementInput,
    RoundEvidence, SOURCE_SCHEMA, SourceContent, SourceRecord, StateTarget,
};
pub use request::{
    APPLY_REQUEST_SCHEMA, AnswerRequest, CorrectionApplyRequest, CorrectionDraftRequest,
    DISCUSSION_CREATE_SCHEMA, DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA,
    DiscussionCreateRequest, DiscussionRoundRequest, ItemChanges, NewPending, SOURCE_CREATE_SCHEMA,
    SourceCreateRequest, StateChanges,
};
pub use response::{
    CORRECTION_LIST_RESPONSE, CORRECTION_PREVIEW_RESPONSE, CorrectionListData,
    CorrectionPreviewData, DISCUSSION_RESPONSE, DiscussionData, Envelope, ErrorData,
    HISTORY_RESPONSE, HistoryData, PROGRESS_RESPONSE, ProgressData, RecordSummary, SOURCE_RESPONSE,
    STATUS_RESPONSE, SourceData, StatusData, VersionSummary, WRITE_RESPONSE, WriteData,
};
pub use task::{
    Attempt, AttemptInput, AttemptResult, ConclusionInput, Criterion, CriterionState,
    CriterionStatus, DiscussionRef, EXECUTION_RECORD_SCHEMA, EXECUTION_RESPONSE, EXECUTION_SCHEMA,
    ExecutionData, ExecutionRecord, ExecutionRecordRequest, ExecutionTrace,
    REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, REQUIREMENT_ACCEPTANCE_RESPONSE,
    REQUIREMENT_ACCEPTANCE_SCHEMA, ReferenceChanges, RequirementAcceptanceData,
    RequirementAcceptanceRecord, RequirementAcceptanceRecordRequest, RequirementConclusion,
    RequirementImpact, RequirementItemState, RequirementScope, RequirementState, Retirement,
    Revision, TASK_ACCEPTANCE_RECORD_SCHEMA, TASK_ACCEPTANCE_RESPONSE, TASK_ACCEPTANCE_SCHEMA,
    TASK_APPLY_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_CREATE_SCHEMA, TASK_PREVIEW_RESPONSE,
    TASK_PREVIEW_SCHEMA, TASK_RESPONSE, TASK_RETIRE_SCHEMA, TASK_REVISE_SCHEMA, TASK_SCHEMA,
    TRACE_RESPONSE, TaskAcceptanceData, TaskAcceptanceRecord, TaskAcceptanceRecordRequest,
    TaskChanges, TaskCompleteRequest, TaskConclusion, TaskCreateRequest, TaskData, TaskDraft,
    TaskRecord, TaskRetireRequest, TaskReviseRequest, TaskSpecification, TaskStatus, TaskTrace,
    TraceData, Verdict,
};

/// Stored form of one published version: the record and the integrity digest
/// of its canonical text. The model fixes the shape only; the digest algorithm
/// is chosen, computed and verified by the infrastructure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordEnvelope<T> {
    pub digest: String,
    pub record: T,
}

/// Stable identity of a formal record.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RecordId(String);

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub source: OriginSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// Declared origin kinds. Acceptance conclusions must name their source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginSource {
    User,
    Host,
    Ai,
    External,
}

#[cfg(test)]
mod tests;
