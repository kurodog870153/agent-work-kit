//! Typed, transient Context projections. No Context is a stored record.
use serde::{Deserialize, Serialize};

use crate::{
    Attempt, CorrectionRecord, CriterionState, CurrentState, Decision, DiscussionRef, Item,
    PlanningDiscussionRef, RecordId, RecordRef, RequirementConclusion, RequirementItemState,
    RequirementState, StateTarget, TaskConclusion, TaskPreviewEnvelope, TaskRecord, TaskStatus,
};

pub const PLANNING_CONTEXT_SCHEMA: &str = "work-planning-context-request";
pub const PLANNING_CONTEXT_RESPONSE: &str = "work-planning-context-response";
pub const PREVIEW_CONTEXT_RESPONSE: &str = "work-preview-context-response";
pub const TASK_CONTEXT_RESPONSE: &str = "work-task-context-response";
pub const REQUIREMENT_CONTEXT_RESPONSE: &str = "work-requirement-context-response";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanningContextRequest {
    pub schema: String,
    #[serde(default)]
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    #[serde(default)]
    pub preview_id: Option<RecordId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedDiscussion {
    pub reference: DiscussionRef,
    pub goal: String,
    pub requirements: Vec<Item>,
    pub constraints: Vec<Item>,
    pub decisions: Vec<Decision>,
    pub source_ids: Vec<RecordId>,
    pub latest_version: u32,
    pub direct_changes: Vec<StateTarget>,
    pub other_changes: Vec<StateTarget>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DependencyContext {
    pub reference: RecordRef,
    pub direct: bool,
    pub status: TaskStatus,
    pub criteria: Vec<CriterionState>,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExecutionContext {
    pub reference: RecordRef,
    pub attempts: usize,
    pub latest_attempt: Option<Attempt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskContextData {
    pub schema: &'static str,
    pub task: TaskRecord,
    pub discussions: Vec<ResolvedDiscussion>,
    pub criteria: Vec<CriterionState>,
    pub conclusions: Vec<TaskConclusion>,
    pub dependencies: Vec<DependencyContext>,
    pub executions: Vec<ExecutionContext>,
    pub corrections: Vec<CorrectionRecord>,
    pub execution_blockers: Vec<String>,
    pub completion_blockers: Vec<String>,
    pub completable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementContextData {
    pub schema: &'static str,
    pub discussion: RecordRef,
    pub current_state: CurrentState,
    pub source_ids: Vec<RecordId>,
    pub acceptance: Option<RecordRef>,
    pub overall: RequirementState,
    pub requirements: Vec<RequirementItemState>,
    pub conclusions: Vec<RequirementConclusion>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanningTask {
    pub reference: RecordRef,
    pub status: TaskStatus,
    pub specification: crate::TaskSpecification,
    pub criteria: Vec<CriterionState>,
    pub coverage: Vec<RequirementCoverage>,
    pub corrections: Vec<CorrectionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanningContextData {
    pub schema: &'static str,
    pub discussions: Vec<RequirementContextData>,
    pub tasks: Vec<PlanningTask>,
    pub working_preview: Option<TaskPreviewEnvelope>,
}

/// Structural coverage is not an Acceptance result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequirementCoverage {
    pub discussion: RecordRef,
    pub requirement_ids: Vec<String>,
}

/// Only changed previous values are returned; the approved after-values
/// are already present in the canonical candidate in the envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "field", content = "before", rename_all = "snake_case")]
pub enum TaskFieldBefore {
    Title(String),
    Goal(String),
    DiscussionRefs(Vec<DiscussionRef>),
    Deliverables(Vec<Item>),
    Constraints(Vec<Item>),
    Decisions(Vec<Item>),
    Dependencies(Vec<RecordId>),
    Criteria(Vec<crate::Criterion>),
    SourceIds(Vec<RecordId>),
    Status(TaskStatus),
    Revision(Option<crate::Revision>),
    Retirement(Option<crate::Retirement>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ResolutionEvidence {
    Deferred(Decision),
    AlreadySatisfied(RequirementConclusion),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolutionContext {
    pub discussion: RecordRef,
    pub requirement: Item,
    pub evidence: ResolutionEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CandidateContext {
    pub task_id: RecordId,
    pub before: Option<RecordRef>,
    pub changes: Vec<TaskFieldBefore>,
    /// Keep has no candidate in the envelope, so resolve its exact TASK here.
    pub kept_task: Option<TaskRecord>,
    pub discussions: Vec<ResolvedDiscussion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewContextData {
    pub schema: &'static str,
    pub envelope: TaskPreviewEnvelope,
    pub candidates: Vec<CandidateContext>,
    pub resolutions: Vec<ResolutionContext>,
    pub corrections: Vec<CorrectionRecord>,
    pub consistent: bool,
    pub conflict: Option<String>,
}

pub const DISCUSSION_ITEM_SCHEMA: &str = "work-discussion-item-request";
pub const DISCUSSION_ITEM_RESPONSE: &str = "work-discussion-item-response";

/// Select one item in one immutable Discussion snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DiscussionItemSelector {
    Goal,
    Request { id: String },
    Question { id: String },
    Requirement { id: String },
    Constraint { id: String },
    Decision { id: String },
    Pending { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscussionItemRequest {
    pub schema: String,
    pub id: RecordId,
    pub version: Option<u32>,
    pub selector: DiscussionItemSelector,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DiscussionItemValue {
    Goal(String),
    Request(crate::RequirementInput),
    Question(crate::Question),
    Requirement(Item),
    Constraint(Item),
    Decision(Decision),
    Pending(crate::Pending),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscussionItemData {
    pub schema: &'static str,
    pub reference: RecordRef,
    /// None only when this version records the removal of the selected item.
    pub item: Option<DiscussionItemValue>,
    pub round_evidence: Vec<crate::RoundEvidence>,
}
