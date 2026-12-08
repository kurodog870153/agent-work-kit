//! The six formal-record derived fields; these are never stored evidence.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AcceptanceStatus, CriterionState, DiscussionRecord, RecordId, RecordKind, RequirementState,
    StateTarget, StoredRecord, TaskRecord, Verdict,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Latest discussion acceptance and structural task coverage.
pub struct DiscussionDerived {
    /// Effective overall acceptance, with reconfirmation taking priority.
    pub overall: AcceptanceStatus,
    /// Effective status for each current requirement.
    pub requirements: Vec<RequirementStatus>,
    /// Structural coverage for every requirement, including uncovered items.
    pub coverage: Vec<RequirementTaskCoverage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Latest task acceptance, execution blockers and other discussion changes.
pub struct TaskDerived {
    /// Effective acceptance criterion states.
    pub criteria: Vec<CriterionState>,
    /// Structural obstacles to executing the latest TASK. These do not replace
    /// the independent formal Completion rules.
    pub execution_blockers: Vec<ExecutionBlocker>,
    /// Discussion changes outside this TASK's pinned references, including
    /// reverted changes. These require Host review and are not execution blockers.
    pub other_changes: Vec<DiscussionChanges>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Effective acceptance status of one current requirement.
pub struct RequirementStatus {
    /// Requirement identifier within the discussion.
    pub requirement_id: String,
    /// Effective acceptance, including whether reconfirmation is required.
    pub status: AcceptanceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Structural coverage of one requirement by current tasks.
pub struct RequirementTaskCoverage {
    /// Requirement identifier within the discussion.
    pub requirement_id: String,
    /// Current formal tasks covering this requirement.
    pub task_ids: Vec<RecordId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Changed targets within one referenced discussion.
pub struct DiscussionChanges {
    /// Identifier of the discussion containing these changes.
    pub discussion_id: RecordId,
    /// Discussion targets whose stored content changed.
    pub targets: Vec<StateTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionBlockerReason {
    TaskNotOpen,
    #[serde(rename = "referenced_content_changed")]
    ReferencedStateChanged,
    PrerequisiteNotAccepted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
/// Structural condition blocking execution of the task.
pub struct ExecutionBlocker {
    /// Kind of record responsible for this blocker.
    pub kind: RecordKind,
    /// Identifier of the record responsible for this blocker.
    pub id: RecordId,
    /// Reason the task cannot currently be executed.
    pub reason: ExecutionBlockerReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Specific discussion targets implicated by the change.
    pub targets: Option<Vec<StateTarget>>,
}

/// Composition keeps generated stored and derived fields in one JSON object,
/// while the formal record and its canonical serialization remain unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordWithDerived<T, D> {
    #[serde(flatten)]
    pub record: T,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Latest-version information computed for a selected derived field.
    pub derived: Option<D>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum QueryRecord {
    Discussion(RecordWithDerived<DiscussionRecord, DiscussionDerived>),
    Task(RecordWithDerived<TaskRecord, TaskDerived>),
    Other(StoredRecord),
}

impl QueryRecord {
    pub fn id(&self) -> &RecordId {
        match self {
            Self::Discussion(view) => &view.record.id,
            Self::Task(view) => &view.record.id,
            Self::Other(record) => record.id(),
        }
    }
    pub fn version(&self) -> u32 {
        match self {
            Self::Discussion(view) => view.record.version,
            Self::Task(view) => view.record.version,
            Self::Other(record) => record.version(),
        }
    }
}

impl From<StoredRecord> for QueryRecord {
    fn from(record: StoredRecord) -> Self {
        match record {
            StoredRecord::Discussion(record) => Self::Discussion(RecordWithDerived {
                record,
                derived: None,
            }),
            StoredRecord::Task(record) => Self::Task(RecordWithDerived {
                record,
                derived: None,
            }),
            other => Self::Other(other),
        }
    }
}

pub fn acceptance_status(state: &RequirementState) -> AcceptanceStatus {
    if state.needs_reconfirm {
        return AcceptanceStatus::NeedsReconfirm;
    }
    match state.verdict {
        Some(Verdict::Passed) => AcceptanceStatus::Passed,
        Some(Verdict::Failed) => AcceptanceStatus::Failed,
        None => AcceptanceStatus::Missing,
    }
}
