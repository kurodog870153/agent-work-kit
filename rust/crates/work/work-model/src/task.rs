//! TASK, Execution/Attempt and the two Acceptance layers: record shapes, the
//! caller-constructible requests and the typed responses.

use serde::{Deserialize, Serialize};

use crate::{Item, ItemChanges, Origin, RecordId, RecordRef};

pub const TASK_SCHEMA: &str = "work-task";
pub const EXECUTION_SCHEMA: &str = "work-execution";
pub const TASK_ACCEPTANCE_SCHEMA: &str = "work-task-acceptance";
pub const REQUIREMENT_ACCEPTANCE_SCHEMA: &str = "work-requirement-acceptance";

pub const TASK_CREATE_SCHEMA: &str = "work-task-create-request";
pub const TASK_REVISE_SCHEMA: &str = "work-task-revise-request";
pub const TASK_RETIRE_SCHEMA: &str = "work-task-retire-request";
pub const TASK_PREVIEW_SAVE_SCHEMA: &str = "work-task-preview-save-request";
pub const TASK_PREVIEW_APPLY_SCHEMA: &str = "work-task-preview-apply-request";
pub const TASK_PREVIEW_SAVE_RESPONSE: &str = "work-task-preview-save-response";
pub const TASK_COMPLETE_SCHEMA: &str = "work-task-complete-request";
pub const EXECUTION_RECORD_SCHEMA: &str = "work-execution-record-request";
pub const TASK_ACCEPTANCE_RECORD_SCHEMA: &str = "work-task-acceptance-record-request";
pub const REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA: &str = "work-requirement-acceptance-record-request";

/// Every formal criterion gates completion. Empty deliverable_ids means TASK-wide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    /// Formal identifier within this collection.
    pub id: String,
    pub text: String,
    pub deliverable_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Completed,
    Retired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub reason: String,
    pub affected_criteria: Vec<String>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Retirement {
    pub reason: String,
}

/// A scoped reference to an exact Discussion snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Pin the actual Discussion version and explicitly identify the referenced requirement, constraint and decision IDs.
pub struct DiscussionRef {
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    pub requirements: Vec<String>,
    pub constraints: Vec<String>,
    pub decisions: Vec<String>,
}

/// Shared delivery specification with at least one Discussion reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskSpecification {
    /// Task title.
    pub title: String,
    pub goal: String,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub discussion_refs: Vec<DiscussionRef>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub deliverables: Vec<Item>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub constraints: Vec<Item>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub decisions: Vec<Item>,
    #[serde(default)]
    pub dependencies: Vec<RecordId>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub criteria: Vec<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskRecord {
    #[schemars(schema_with = "crate::description::schema_task_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttemptResult {
    Succeeded,
    Failed,
    Interrupted,
}

/// What the caller reports for one attempt; the store adds the TASK version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttemptInput {
    /// Formal identifier within this collection.
    pub id: String,
    pub result: AttemptResult,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub anomalies: Vec<String>,
    #[serde(default)]
    pub verification: Vec<String>,
    #[serde(default)]
    /// Use actual evidence; never invent a passing result.
    pub evidence: Vec<String>,
}

/// One execution attempt; retries are further attempts of the same Execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    /// Formal identifier within this collection.
    pub id: String,
    #[schemars(range(min = 1))]
    /// Exact formal TASK version being executed or accepted.
    pub task_version: u32,
    pub result: AttemptResult,
    #[serde(default)]
    pub changes: Vec<String>,
    #[serde(default)]
    pub anomalies: Vec<String>,
    #[serde(default)]
    pub verification: Vec<String>,
    #[serde(default)]
    /// Use actual evidence; never invent a passing result.
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecord {
    #[schemars(schema_with = "crate::description::schema_execution_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    /// Use the actual target TASK identifier.
    pub task_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last uses stored order.
    pub attempts: Vec<Attempt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Passed,
    Failed,
}

/// Conclusion about one criterion as the caller reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConclusionInput {
    pub criterion_id: String,
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    #[serde(default)]
    pub correction_refs: Vec<RecordRef>,
    /// Exact prerequisite results this individual conclusion relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_refs: Vec<RecordRef>,
}

/// Stored conclusion; `task_version` is the TASK version it was judged on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskConclusion {
    pub criterion_id: String,
    #[schemars(range(min = 1))]
    /// Exact formal TASK version being executed or accepted.
    pub task_version: u32,
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub correction_refs: Vec<RecordRef>,
    /// Exact prerequisite results this individual conclusion relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub dependency_refs: Vec<RecordRef>,
}

/// All conclusions of one TASK, oldest first; later versions only append.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskAcceptanceRecord {
    #[schemars(schema_with = "crate::description::schema_task_acceptance_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    /// Use the actual target TASK identifier.
    pub task_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by criterion_id; last uses stored order.
    pub conclusions: Vec<TaskConclusion>,
}

/// Independent acceptance scope, relative to the owner Discussion.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RequirementScope {
    Discussion,
    Requirement { requirement_id: String },
}

/// Explicit semantic impact selected by the Host when revising a TASK.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct RequirementImpact {
    /// Use the actual target Discussion identifier.
    pub discussion_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub scope: RequirementScope,
}

/// A conclusion on one exact Discussion version and acceptance scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequirementConclusion {
    #[schemars(range(min = 1))]
    /// Exact reviewed Discussion version.
    pub discussion_version: u32,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub scope: RequirementScope,
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    /// TASK versions the conclusion was judged against.
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub task_refs: Vec<RecordRef>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub correction_refs: Vec<RecordRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequirementAcceptanceRecord {
    #[schemars(schema_with = "crate::description::schema_requirement_acceptance_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    /// Use the actual target Discussion identifier.
    pub discussion_id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by scope.kind or scope.requirement_id; last uses stored order.
    pub conclusions: Vec<RequirementConclusion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskCreateRequest {
    #[schemars(schema_with = "crate::description::schema_task_create_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    pub specification: TaskSpecification,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ReferenceChanges {
    pub add: Vec<RecordId>,
    pub remove: Vec<RecordId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskReviseRequest {
    #[schemars(schema_with = "crate::description::schema_task_revise_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: u32,
    pub reason: String,
    #[serde(default)]
    pub changes: TaskChanges,
    #[serde(default)]
    pub reconfirm_criteria: Vec<String>,
    #[serde(default)]
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskRetireRequest {
    #[schemars(schema_with = "crate::description::schema_task_retire_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: u32,
    pub reason: String,
}

/// A proposed creation, revision or retirement, never directly published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "operation", content = "request", rename_all = "snake_case")]
pub enum TaskDraft {
    Create(TaskCreateRequest),
    Revise(Box<TaskReviseRequest>),
    Retire(TaskRetireRequest),
    Keep(RecordRef),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskCompleteRequest {
    #[schemars(schema_with = "crate::description::schema_task_complete_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: u32,
}

/// Create an Execution (`expected_version` absent) or add an attempt to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecordRequest {
    #[schemars(schema_with = "crate::description::schema_execution_record_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Use the actual target TASK identifier.
    pub task_id: RecordId,
    #[schemars(range(min = 1))]
    /// Exact formal TASK version being executed or accepted.
    pub task_version: u32,
    #[serde(default)]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: Option<u32>,
    pub attempt: AttemptInput,
}

/// Create the TASK's acceptance (`expected_version` absent) or append to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskAcceptanceRecordRequest {
    #[schemars(schema_with = "crate::description::schema_task_acceptance_record_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Use the actual target TASK identifier.
    pub task_id: RecordId,
    #[schemars(range(min = 1))]
    /// Exact formal TASK version being executed or accepted.
    pub task_version: u32,
    #[serde(default)]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: Option<u32>,
    pub conclusions: Vec<ConclusionInput>,
}

/// Create the requirement's acceptance (`expected_version` absent) or append.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequirementAcceptanceRecordRequest {
    #[schemars(schema_with = "crate::description::schema_requirement_acceptance_record_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Use the actual target Discussion identifier.
    pub discussion_id: RecordId,
    #[schemars(range(min = 1))]
    /// Exact reviewed Discussion version.
    pub discussion_version: u32,
    pub scope: RequirementScope,
    #[serde(default)]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: Option<u32>,
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    #[serde(default)]
    pub task_refs: Vec<RecordRef>,
    #[serde(default)]
    pub correction_refs: Vec<RecordRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AcceptanceStatus {
    Passed,
    Failed,
    /// No conclusion was ever recorded.
    Missing,
    /// Only conclusions older than the latest revision of the criterion exist.
    NeedsReconfirm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CriterionState {
    pub criterion_id: String,
    pub status: AcceptanceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RequirementState {
    /// Verdict of the newest conclusion, `None` when none was recorded.
    pub verdict: Option<Verdict>,
    /// A TASK revision asked for reconfirmation after that conclusion.
    pub needs_reconfirm: bool,
}
