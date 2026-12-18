//! Non-formal, typed TASK planning file and the exact reviewed dependencies.

use serde::{Deserialize, Serialize};

use crate::{CollectionPrecondition, Precondition, RecordId, RecordRef, TaskDraft, TaskRecord};

pub const TASK_PREVIEW_FILE_SCHEMA: &str = "work-task-preview-file-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
/// Scope of discussion requirements included in the plan.
pub enum PlanningScope {
    All,
    Requirements {
        /// Explicit requirements included in the planning scope.
        requirement_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Exact discussion version and requirement scope used for planning.
pub struct PlanningDiscussionRef {
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    pub scope: PlanningScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
/// Planning outcome used to account for one requirement.
pub enum Resolution {
    AlreadySatisfied {
        #[serde(deserialize_with = "crate::serde_object::one")]
        acceptance_ref: RecordRef,
    },
    Deferred {
        /// Discussion decision justifying deferral of this requirement.
        decision_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Planning disposition of one requirement in a pinned discussion.
pub struct RequirementResolution {
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub discussion_ref: RecordRef,
    /// Identifier of the requirement being resolved.
    pub requirement_id: String,
    /// Whether the plan covers the requirement or defers it by decision.
    pub resolution: Resolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
/// A canonical TASK candidate or a reference to retain in the reviewed plan.
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskPlanItem {
    Create {
        /// Complete TASK record proposed for publication.
        candidate: TaskRecord,
    },
    Revise {
        /// Exact current TASK version reviewed before approval.
        expected_version: u32,
        /// Complete TASK record proposed for publication.
        candidate: TaskRecord,
    },
    Keep {
        /// Exact version of the existing TASK to retain.
        task_ref: RecordRef,
    },
    Retire {
        /// Exact current TASK version reviewed before approval.
        expected_version: u32,
        /// Complete TASK record proposed for publication.
        candidate: TaskRecord,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Exact record versions and collections reviewed for the candidate.
pub struct ReviewedDependencies {
    /// Reviewed record versions or known absence required during publication.
    pub records: Vec<Precondition>,
    /// Reviewed collection snapshots required during publication.
    pub collections: Vec<CollectionPrecondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Canonical task plan candidate awaiting independent approval.
pub struct TaskPreview {
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Select by id; last is not supported.
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    /// Select Create/Revise/Retire by candidate.id or Keep by task_ref.id;
    /// last is not supported. Only one identity selector is allowed for tasks.
    pub tasks: Vec<TaskPlanItem>,
    /// Planning disposition of the requirements in scope.
    pub requirement_resolutions: Vec<RequirementResolution>,
    /// Actual state read while generating the plan.
    pub reviewed_dependencies: ReviewedDependencies,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Persisted preview and digest covering its canonical candidate.
pub struct TaskPreviewEnvelope {
    #[schemars(schema_with = "crate::description::schema_task_preview_envelope")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Approval digest binding review to this exact preview.
    pub digest: String,
    /// Canonical candidate to inspect before requesting approval.
    pub preview: TaskPreview,
}

pub const TASK_PREVIEW_APPLY_RESPONSE: &str = "work-task-preview-apply-response";

/// Generate, validate and atomically save a non-formal candidate for review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskPreviewSaveRequest {
    #[schemars(schema_with = "crate::description::schema_task_preview_save_request")]
    /// Required identifier for the preview save request.
    pub schema: String,
    pub id: RecordId,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Pinned discussions and requirement scopes used for the plan.
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    /// Typed task operations to evaluate and save as a candidate.
    pub drafts: Vec<TaskDraft>,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Planning dispositions for the scoped requirements.
    pub requirement_resolutions: Vec<RequirementResolution>,
    /// Exact prior Preview digest for one replacement, or null for expected absence.
    /// Identical canonical content retains its digest. Approval is obtained independently.
    pub expected_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Publish a saved task preview after exact-digest approval.
pub struct TaskPreviewApplyRequest {
    #[schemars(schema_with = "crate::description::schema_task_preview_apply_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Exact digest of the saved, independently approved Preview; never infer approval.
    pub approved_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Saved canonical preview ready for review and independent approval.
pub struct TaskPreviewSaveData {
    /// Persisted preview and its exact approval digest.
    pub envelope: TaskPreviewEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
/// Records published by applying the independently approved preview.
pub struct TaskPreviewApplyData {
    /// Exact versions that the operation published or verified.
    pub records: Vec<RecordRef>,
}

impl TaskPlanItem {
    pub fn id(&self) -> &RecordId {
        match self {
            Self::Create { candidate }
            | Self::Revise { candidate, .. }
            | Self::Retire { candidate, .. } => &candidate.id,
            Self::Keep { task_ref } => &task_ref.id,
        }
    }

    pub fn candidate(&self) -> Option<&TaskRecord> {
        match self {
            Self::Create { candidate }
            | Self::Revise { candidate, .. }
            | Self::Retire { candidate, .. } => Some(candidate),
            Self::Keep { .. } => None,
        }
    }

    pub fn before(&self) -> Option<u32> {
        match self {
            Self::Create { .. } => None,
            Self::Revise {
                expected_version, ..
            }
            | Self::Retire {
                expected_version, ..
            } => Some(*expected_version),
            Self::Keep { task_ref } => Some(task_ref.version),
        }
    }
}
