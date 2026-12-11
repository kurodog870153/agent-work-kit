//! Typed response shapes of the Work CLI.

use serde::{Deserialize, Serialize};

use crate::{AttemptResult, DiscussionStatus, RecordId, RecordKind, RecordStatistics, TaskStatus};

/// Public error fields; the CLI owns conversion from domain and contract errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ErrorData {
    #[serde(flatten)]
    pub common: contract_core::schema::ErrorFields,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Box<contract_core::error::Diagnostic>>,
}

impl contract_core::schema::ContractSchema for ErrorData {}

pub const WRITE_RESPONSE: &str = "work-write-response";
pub const STATUS_RESPONSE: &str = "work-status-response";
pub const CORRECTION_PREVIEW_RESPONSE: &str = "work-correction-preview-response";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Identity and version of the record published by the operation.
pub struct WriteData {
    /// Kind of formal record that was published.
    pub kind: RecordKind,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Bounded counts of the current versions of all formal record kinds.
pub struct StatusData {
    #[serde(flatten)]
    pub statistics: WorkStatistics,
}

/// Current record statistics across all six formal record kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkStatistics {
    /// Latest discussion counts grouped by discussion status.
    pub discussion: CountedRecordStatistics<DiscussionStatus>,
    /// Count of current corrections.
    pub correction: RecordStatistics,
    /// Latest task counts grouped by status.
    pub task: CountedRecordStatistics<TaskStatus>,
    /// Latest execution counts grouped by last attempt result.
    pub execution: CountedRecordStatistics<AttemptResult>,
    /// Count of current task acceptance records.
    pub task_acceptance: RecordStatistics,
    /// Count of current requirement acceptance records.
    pub requirement_acceptance: RecordStatistics,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Bounded count of current records and counts for every legal status.
pub struct CountedRecordStatistics<S> {
    /// Whether at least one current record exists.
    pub exists: bool,
    /// Number of current records of this kind.
    pub total: u64,
    /// Every legal status appears exactly once, including statuses with zero records.
    pub counts: Vec<StatusCount<S>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Count at one legal status, including zero when no records match.
pub struct StatusCount<S> {
    /// One legal status for this record kind.
    pub status: S,
    /// Number of current records in this status.
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Correction candidate and target version to review before approval.
pub struct CorrectionPreviewData {
    /// Exact candidate to submit after independent approval.
    pub candidate: String,
    #[schemars(range(min = 1))]
    /// Use the version returned by Correction Preview.
    pub reviewed_target_version: u32,
}
