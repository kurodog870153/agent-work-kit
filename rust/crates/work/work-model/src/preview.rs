//! Non-formal, typed TASK planning file and the exact reviewed dependencies.

use serde::{Deserialize, Serialize};

use crate::{CollectionPrecondition, Precondition, RecordId, RecordRef, TaskDraft, TaskRecord};

pub const TASK_PREVIEW_FILE_SCHEMA: &str = "work-task-preview-file-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanningScope {
    All,
    Requirements { requirement_ids: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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
pub enum Resolution {
    AlreadySatisfied { acceptance_ref: RecordRef },
    Deferred { decision_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequirementResolution {
    pub discussion_ref: RecordRef,
    pub requirement_id: String,
    pub resolution: Resolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TaskPlanItem {
    Create {
        candidate: TaskRecord,
    },
    Revise {
        expected_version: u32,
        candidate: TaskRecord,
    },
    Keep {
        task_ref: RecordRef,
    },
    Retire {
        expected_version: u32,
        candidate: TaskRecord,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewedDependencies {
    pub records: Vec<Precondition>,
    pub collections: Vec<CollectionPrecondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskPreview {
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    /// Select by id; last is not supported.
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    /// Select Create/Revise/Retire by candidate.id or Keep by task_ref.id;
    /// last is not supported. Only one identity selector is allowed for tasks.
    pub tasks: Vec<TaskPlanItem>,
    pub requirement_resolutions: Vec<RequirementResolution>,
    pub reviewed_dependencies: ReviewedDependencies,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskPreviewEnvelope {
    #[schemars(schema_with = "crate::description::schema_task_preview_envelope")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    pub digest: String,
    pub preview: TaskPreview,
}

pub const TASK_PREVIEW_APPLY_RESPONSE: &str = "work-task-preview-apply-response";

/// Generate, validate and atomically save a non-formal candidate for review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskPreviewSaveRequest {
    #[schemars(schema_with = "crate::description::schema_task_preview_save_request")]
    pub schema: String,
    pub id: RecordId,
    #[serde(default)]
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    pub drafts: Vec<TaskDraft>,
    #[serde(default)]
    pub requirement_resolutions: Vec<RequirementResolution>,
    /// Exact prior Preview digest, or null for expected absence. Not approval.
    pub expected_digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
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
pub struct TaskPreviewSaveData {
    #[schemars(schema_with = "crate::description::schema_task_preview_save_data")]
    pub schema: &'static str,
    pub envelope: TaskPreviewEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct TaskPreviewApplyData {
    #[schemars(schema_with = "crate::description::schema_task_preview_apply_data")]
    /// Current contract identifier; use the declared constant.
    pub schema: &'static str,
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
