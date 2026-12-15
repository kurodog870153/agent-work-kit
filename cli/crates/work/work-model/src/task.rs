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
pub const TASK_KEEP_SCHEMA: &str = "work-task-keep-request";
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
    /// Condition that must pass before the TASK can complete.
    pub text: String,
    /// Deliverables governed by this criterion. Empty means TASK-wide.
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
/// Information preserved when a task specification is revised.
pub struct Revision {
    /// Reason this version revised the TASK.
    pub reason: String,
    /// Criteria whose acceptance requires reconfirmation after the revision.
    pub affected_criteria: Vec<String>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Related Discussion scopes that require explicit acceptance reconfirmation.
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Information preserved when a task is retired.
pub struct Retirement {
    /// Reason the TASK was permanently retired.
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
    /// Requirement IDs used from this Discussion version.
    pub requirements: Vec<String>,
    /// Constraint IDs used from this Discussion version.
    pub constraints: Vec<String>,
    /// Decision IDs used from this Discussion version.
    pub decisions: Vec<String>,
}

/// Shared delivery specification with at least one Discussion reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskSpecification {
    /// Task title.
    pub title: String,
    /// Outcome the TASK must achieve.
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
    /// IDs of prerequisite TASKs.
    pub dependencies: Vec<RecordId>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub criteria: Vec<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Published task definition and its current lifecycle state.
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
    /// Current lifecycle state in this version.
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "crate::serde_object::optional")]
    /// Changes that require reconfirmation for a revised TASK.
    pub revision: Option<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "crate::serde_object::optional")]
    /// Retirement details recorded for a retired TASK.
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
    /// Recorded outcome of this attempt.
    pub result: AttemptResult,
    #[serde(default)]
    /// Changes actually made during the attempt.
    pub changes: Vec<String>,
    #[serde(default)]
    /// Unexpected events observed during the attempt.
    pub anomalies: Vec<String>,
    #[serde(default)]
    /// Verification performed and its results.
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
    /// Recorded outcome of this attempt.
    pub result: AttemptResult,
    #[serde(default)]
    /// Changes actually made during the attempt.
    pub changes: Vec<String>,
    #[serde(default)]
    /// Unexpected events observed during the attempt.
    pub anomalies: Vec<String>,
    #[serde(default)]
    /// Verification performed and its results.
    pub verification: Vec<String>,
    #[serde(default)]
    /// Use actual evidence; never invent a passing result.
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Published execution record and its immutable attempt history.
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
    /// Criterion addressed by this conclusion.
    pub criterion_id: String,
    /// Passing or failing conclusion for the named criterion.
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Published corrections considered in this conclusion.
    pub correction_refs: Vec<RecordRef>,
    /// Exact prerequisite results this individual conclusion relies on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::serde_object::list")]
    pub dependency_refs: Vec<RecordRef>,
}

/// Stored conclusion; `task_version` is the TASK version it was judged on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskConclusion {
    /// Existing task criterion evaluated by this conclusion.
    pub criterion_id: String,
    #[schemars(range(min = 1))]
    /// Exact formal TASK version being executed or accepted.
    pub task_version: u32,
    /// Passing or failing result of the recorded criterion evaluation.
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
    Requirement {
        /// ID of the requirement within the owning Discussion.
        requirement_id: String,
    },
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
    /// Exact scope within the referenced Discussion.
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
    /// Exact scope within the referenced Discussion.
    pub scope: RequirementScope,
    /// Passing or failing result of the recorded conclusion.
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
/// Published acceptance conclusion and evidence for a discussion requirement scope.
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
/// Create a new task definition inside a preview.
pub struct TaskCreateRequest {
    #[schemars(schema_with = "crate::description::schema_task_create_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub specification: TaskSpecification,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
/// Additions and removals of references in the task specification.
pub struct ReferenceChanges {
    /// References to add to the existing set.
    pub add: Vec<RecordId>,
    /// References to remove from the existing set.
    pub remove: Vec<RecordId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
/// Changes to apply to the existing task specification.
pub struct TaskChanges {
    /// New title when the revision changes the title.
    pub title: Option<String>,
    /// New goal text when the revision changes the goal.
    pub goal: Option<String>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub discussion_refs: ItemChanges<DiscussionRef>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub deliverables: ItemChanges<Item>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub constraints: ItemChanges<Item>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub decisions: ItemChanges<Item>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Dependency references to add or remove.
    pub dependencies: ReferenceChanges,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub criteria: ItemChanges<Criterion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Revise an existing task at its exact current version through a preview.
pub struct TaskReviseRequest {
    #[schemars(schema_with = "crate::description::schema_task_revise_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: u32,
    /// Reason the existing task specification requires revision.
    pub reason: String,
    #[serde(default, deserialize_with = "crate::serde_object::one")]
    /// Specification edits that the revision proposes.
    pub changes: TaskChanges,
    #[serde(default)]
    /// Existing criteria that require a new acceptance conclusion.
    pub reconfirm_criteria: Vec<String>,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Related Discussion scopes that require explicit acceptance reconfirmation.
    pub reconfirm_requirements: Vec<RequirementImpact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Retire the exact current task version through a preview.
pub struct TaskRetireRequest {
    #[schemars(schema_with = "crate::description::schema_task_retire_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: u32,
    /// Reason for retiring the task instead of continuing it.
    pub reason: String,
}

/// Retain the current formal TASK in an otherwise approved plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskKeepRequest {
    #[schemars(schema_with = "crate::description::schema_task_keep_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier of the existing TASK.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version.
    pub expected_version: u32,
}

macro_rules! task_drafts {
    ($($variant:ident($request:ty => $stored:ty)),+ $(,)?) => {
        /// A task proposal selected by the actual request schema.
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
        #[serde(untagged)]
        pub enum TaskDraft {
            $($variant($stored)),+
        }

        impl TaskDraft {
            fn decode<E: serde::de::Error>(schema: &str, raw: &str) -> Result<Self, E> {
                use contract_core::model::PublicContract;
                match schema {
                    $(
                        <$request>::ID => crate::serde_object::from_str::<$request>(raw)
                            .map(<$stored>::from)
                            .map(Self::$variant)
                            .map_err(E::custom),
                    )+
                    _ => Err(E::unknown_variant(schema, &[$(<$request>::ID),+])),
                }
            }

            pub(crate) fn request_contracts() -> contract_core::ContractResult<Vec<contract_core::model::ContractRecord>> {
                use contract_core::model::PublicContract;
                Ok(vec![$(<$request>::contract()?),+])
            }
        }
    }
}

task_drafts! {
    Create(TaskCreateRequest => TaskCreateRequest),
    Revise(TaskReviseRequest => Box<TaskReviseRequest>),
    Retire(TaskRetireRequest => TaskRetireRequest),
    Keep(TaskKeepRequest => TaskKeepRequest),
}

impl<'de> Deserialize<'de> for TaskDraft {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;

        #[derive(Deserialize)]
        struct SchemaField {
            schema: String,
        }

        // Keep the original JSON so the selected Request can reject duplicate keys.
        let raw = Box::<serde_json::value::RawValue>::deserialize(deserializer)?;
        let mut parser = serde_json::Deserializer::from_str(raw.get());
        let SchemaField { schema } =
            crate::serde_object::one(&mut parser).map_err(D::Error::custom)?;

        let draft = Self::decode::<D::Error>(&schema, raw.get())?;
        let version = match &draft {
            Self::Create(_) => return Ok(draft),
            Self::Revise(request) => request.expected_version,
            Self::Retire(request) => request.expected_version,
            Self::Keep(request) => request.expected_version,
        };
        if version == 0 {
            return Err(D::Error::custom("expected_version must be positive"));
        }
        Ok(draft)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Complete an existing task at its exact current version.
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
    #[serde(deserialize_with = "crate::serde_object::one")]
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
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Distinct conclusions for the task's existing criteria.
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
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Exact scope within the referenced Discussion.
    pub scope: RequirementScope,
    #[serde(default)]
    /// Use the actual current published version, or absence where permitted; do not guess.
    pub expected_version: Option<u32>,
    /// Passing or failing conclusion for the stated scope.
    pub verdict: Verdict,
    /// Use actual evidence; never invent a passing result.
    pub evidence: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Exact task versions relied on as evidence.
    pub task_refs: Vec<RecordRef>,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Published corrections considered in the conclusion.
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
/// Effective acceptance state of one current task criterion.
pub struct CriterionState {
    /// Criterion identifier within the task.
    pub criterion_id: String,
    /// Effective acceptance status of this criterion.
    pub status: AcceptanceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct RequirementState {
    /// Verdict of the newest conclusion, `None` when none was recorded.
    pub verdict: Option<Verdict>,
    /// A TASK revision asked for reconfirmation after that conclusion.
    pub needs_reconfirm: bool,
}
