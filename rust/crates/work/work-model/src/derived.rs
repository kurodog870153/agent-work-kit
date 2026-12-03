//! The six formal-record derived fields; these are never stored evidence.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AcceptanceStatus, CriterionState, DiscussionRecord, RecordId, RecordKind, RequirementState,
    StateTarget, StoredRecord, TaskRecord, Verdict,
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiscussionDerived {
    /// Effective overall acceptance, with reconfirmation taking priority.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overall: Option<AcceptanceStatus>,
    /// Effective status for each current requirement; select by requirement_id.
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by requirement_id; last is not supported.
    pub requirements: Option<Vec<RequirementStatus>>,
    /// Structural coverage for every requirement, including uncovered items;
    /// select by requirement_id. Coverage is independent of acceptance.
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by requirement_id; last is not supported.
    pub coverage: Option<Vec<RequirementTaskCoverage>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TaskDerived {
    /// Effective acceptance criterion states; select by criterion_id.
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by criterion_id; last is not supported.
    pub criteria: Option<Vec<CriterionState>>,
    /// Structural obstacles to executing the latest TASK. These do not replace
    /// the independent formal Completion rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by id; last is not supported.
    pub execution_blockers: Option<Vec<ExecutionBlocker>>,
    /// Discussion changes outside this TASK's pinned references, including
    /// reverted changes. These require Host review and are not execution blockers.
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by discussion_id; last is not supported.
    pub other_changes: Option<Vec<DiscussionChanges>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RequirementStatus {
    pub requirement_id: String,
    pub status: AcceptanceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RequirementTaskCoverage {
    pub requirement_id: String,
    pub task_ids: Vec<RecordId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiscussionChanges {
    pub discussion_id: RecordId,
    /// Select by id or kind; last is not supported.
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
pub struct ExecutionBlocker {
    pub kind: RecordKind,
    pub id: RecordId,
    pub reason: ExecutionBlockerReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    /// Select by id or kind; last is not supported.
    pub targets: Option<Vec<StateTarget>>,
}

/// Composition keeps generated stored and derived fields in one JSON object,
/// while the formal record and its canonical serialization remain unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordWithDerived<T, D> {
    #[serde(flatten)]
    pub record: T,
    #[serde(skip_serializing_if = "Option::is_none")]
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
