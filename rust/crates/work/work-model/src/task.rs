//! TASK, Execution/Attempt and the two Acceptance layers: record shapes, the
//! caller-constructible requests and the typed responses.

use serde::{Deserialize, Serialize};

use crate::{CorrectionRecord, Item, ItemChanges, Origin, RecordId, RecordRef};

pub const TASK_SCHEMA: &str = "work-task";
pub const EXECUTION_SCHEMA: &str = "work-execution";
pub const TASK_ACCEPTANCE_SCHEMA: &str = "work-task-acceptance";
pub const REQUIREMENT_ACCEPTANCE_SCHEMA: &str = "work-requirement-acceptance";

pub const TASK_CREATE_SCHEMA: &str = "work-task-create-request";
pub const TASK_REVISE_SCHEMA: &str = "work-task-revise-request";
pub const TASK_RETIRE_SCHEMA: &str = "work-task-retire-request";
pub const TASK_PREVIEW_SCHEMA: &str = "work-task-preview-request";
pub const TASK_APPLY_SCHEMA: &str = "work-task-apply-request";
pub const TASK_PREVIEW_RESPONSE: &str = "work-task-preview-response";
pub const TASK_COMPLETE_SCHEMA: &str = "work-task-complete-request";
pub const EXECUTION_RECORD_SCHEMA: &str = "work-execution-record-request";
pub const TASK_ACCEPTANCE_RECORD_SCHEMA: &str = "work-task-acceptance-record-request";
pub const REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA: &str = "work-requirement-acceptance-record-request";

pub const TASK_RESPONSE: &str = "work-task-response";
pub const EXECUTION_RESPONSE: &str = "work-execution-response";
pub const TASK_ACCEPTANCE_RESPONSE: &str = "work-task-acceptance-response";
pub const REQUIREMENT_ACCEPTANCE_RESPONSE: &str = "work-requirement-acceptance-response";
pub const TRACE_RESPONSE: &str = "work-trace-response";

/// Every formal criterion gates completion. Empty deliverable_ids means TASK-wide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub text: String,
    pub deliverable_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Completed,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub reason: String,
    pub affected_criteria: Vec<String>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retirement {
    pub reason: String,
}

/// A scoped reference to an exact Discussion snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscussionRef {
    pub id: RecordId,
    pub version: u32,
    pub requirements: Vec<String>,
    pub constraints: Vec<String>,
    pub decisions: Vec<String>,
}

/// Shared delivery specification with at least one Discussion reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpecification {
    pub title: String,
    pub goal: String,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub discussion_refs: Vec<DiscussionRef>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub deliverables: Vec<Item>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub constraints: Vec<Item>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub decisions: Vec<Item>,
    #[serde(default)]
    pub dependencies: Vec<RecordId>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub criteria: Vec<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub specification: TaskSpecification,
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "crate::serde_object::optional")]
    pub revision: Option<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "crate::serde_object::optional")]
    pub retirement: Option<Retirement>,
}

impl TaskRecord {
    pub fn references_discussion(&self, id: &RecordId) -> bool {
        self.specification
            .discussion_refs
            .iter()
            .any(|reference| &reference.id == id)
    }

    pub fn discussion_ids(&self) -> Vec<RecordId> {
        self.specification
            .discussion_refs
            .iter()
            .map(|reference| reference.id.clone())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptResult {
    Succeeded,
    Failed,
    Interrupted,
}

/// What the caller reports for one attempt; the store adds the TASK version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptInput {
    pub id: String,
    pub result: AttemptResult,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub anomalies: Vec<String>,
    #[serde(default)]
    pub verification: Vec<String>,
    #[serde(default)]
    pub evidence: Vec<String>,
}

/// One execution attempt; retries are further attempts of the same Execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub id: String,
    pub task_version: u32,
    pub result: AttemptResult,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub anomalies: Vec<String>,
    #[serde(default)]
    pub verification: Vec<String>,
    #[serde(default)]
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub task_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub attempts: Vec<Attempt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failed,
}

/// Conclusion about one criterion as the caller reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConclusionInput {
    pub criterion_id: String,
    pub verdict: Verdict,
    pub evidence: String,
    pub origin: Origin,
    #[serde(default)]
    pub correction_refs: Vec<RecordRef>,
    /// Exact prerequisite results this individual conclusion relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_refs: Vec<RecordRef>,
}

/// Stored conclusion; `task_version` is the TASK version it was judged on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskConclusion {
    pub criterion_id: String,
    pub task_version: u32,
    pub verdict: Verdict,
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub origin: Origin,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub correction_refs: Vec<RecordRef>,
    /// Exact prerequisite results this individual conclusion relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub dependency_refs: Vec<RecordRef>,
}

/// All conclusions of one TASK, oldest first; later versions only append.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskAcceptanceRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub task_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub conclusions: Vec<TaskConclusion>,
}

/// Independent acceptance scope, relative to the owner Discussion.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RequirementScope {
    Discussion,
    Requirement { requirement_id: String },
}

/// Explicit semantic impact selected by the Host when revising a TASK.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementImpact {
    pub discussion_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub scope: RequirementScope,
}

/// A conclusion on one exact Discussion version and acceptance scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementConclusion {
    pub discussion_version: u32,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub scope: RequirementScope,
    pub verdict: Verdict,
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub origin: Origin,
    /// TASK versions the conclusion was judged against.
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub task_refs: Vec<RecordRef>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub correction_refs: Vec<RecordRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementAcceptanceRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub discussion_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub conclusions: Vec<RequirementConclusion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCreateRequest {
    pub schema: String,
    pub id: RecordId,
    pub specification: TaskSpecification,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReferenceChanges {
    pub add: Vec<RecordId>,
    pub remove: Vec<RecordId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskChanges {
    pub title: Option<String>,
    pub goal: Option<String>,
    pub discussion_refs: ItemChanges<DiscussionRef>,
    pub deliverables: ItemChanges<Item>,
    pub constraints: ItemChanges<Item>,
    pub decisions: ItemChanges<Item>,
    pub dependencies: ReferenceChanges,
    pub criteria: ItemChanges<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskReviseRequest {
    pub schema: String,
    pub id: RecordId,
    pub expected_version: u32,
    pub reason: String,
    #[serde(default)]
    pub changes: TaskChanges,
    #[serde(default)]
    pub reconfirm_criteria: Vec<String>,
    #[serde(default)]
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskRetireRequest {
    pub schema: String,
    pub id: RecordId,
    pub expected_version: u32,
    pub reason: String,
}

/// A proposed creation, revision or retirement, never directly published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", content = "request", rename_all = "snake_case")]
pub enum TaskDraft {
    Create(TaskCreateRequest),
    Revise(Box<TaskReviseRequest>),
    Retire(TaskRetireRequest),
    Keep(RecordRef),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCompleteRequest {
    pub schema: String,
    pub id: RecordId,
    pub expected_version: u32,
}

/// Create an Execution (`expected_version` absent) or add an attempt to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecordRequest {
    pub schema: String,
    pub id: RecordId,
    pub task_id: RecordId,
    pub task_version: u32,
    #[serde(default)]
    pub expected_version: Option<u32>,
    pub attempt: AttemptInput,
}

/// Create the TASK's acceptance (`expected_version` absent) or append to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskAcceptanceRecordRequest {
    pub schema: String,
    pub id: RecordId,
    pub task_id: RecordId,
    pub task_version: u32,
    #[serde(default)]
    pub expected_version: Option<u32>,
    pub conclusions: Vec<ConclusionInput>,
}

/// Create the requirement's acceptance (`expected_version` absent) or append.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementAcceptanceRecordRequest {
    pub schema: String,
    pub id: RecordId,
    pub discussion_id: RecordId,
    pub discussion_version: u32,
    pub scope: RequirementScope,
    #[serde(default)]
    pub expected_version: Option<u32>,
    pub verdict: Verdict,
    pub evidence: String,
    pub origin: Origin,
    #[serde(default)]
    pub task_refs: Vec<RecordRef>,
    #[serde(default)]
    pub correction_refs: Vec<RecordRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CriterionStatus {
    Passed,
    Failed,
    /// No conclusion was ever recorded.
    Missing,
    /// Only conclusions older than the latest revision of the criterion exist.
    NeedsReconfirm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CriterionState {
    pub criterion_id: String,
    pub status: CriterionStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskData {
    pub schema: &'static str,
    pub record: TaskRecord,
    pub latest_version: u32,
    pub criteria: Vec<CriterionState>,
    pub completable: bool,
    pub executions: Vec<RecordId>,
    pub acceptance: Option<RecordId>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecutionData {
    pub schema: &'static str,
    pub record: ExecutionRecord,
    pub latest_version: u32,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskAcceptanceData {
    pub schema: &'static str,
    pub record: TaskAcceptanceRecord,
    pub latest_version: u32,
    pub criteria: Vec<CriterionState>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementState {
    /// Verdict of the newest conclusion, `None` when none was recorded.
    pub verdict: Option<Verdict>,
    /// A TASK revision asked for reconfirmation after that conclusion.
    pub needs_reconfirm: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementItemState {
    pub requirement_id: String,
    pub state: RequirementState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementAcceptanceData {
    pub schema: &'static str,
    pub record: RequirementAcceptanceRecord,
    pub latest_version: u32,
    pub state: RequirementState,
    pub requirements: Vec<RequirementItemState>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecutionTrace {
    pub id: RecordId,
    pub attempts: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskTrace {
    pub id: RecordId,
    pub version: u32,
    pub status: TaskStatus,
    pub discussions: Vec<RecordId>,
    pub executions: Vec<ExecutionTrace>,
    pub acceptance: Option<RecordId>,
    pub criteria: Vec<CriterionState>,
}

/// Discussion → TASK → Execution → Acceptance links around one record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TraceData {
    pub schema: &'static str,
    pub root: RecordRef,
    pub discussions: Vec<RecordId>,
    pub tasks: Vec<TaskTrace>,
    pub requirement_acceptances: Vec<RecordId>,
    pub corrections: Vec<RecordRef>,
}
