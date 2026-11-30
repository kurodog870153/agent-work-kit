//! Non-formal, typed TASK planning file and the exact reviewed dependencies.

use serde::{Deserialize, Serialize};

use crate::{CollectionPrecondition, Precondition, RecordId, RecordRef, TaskDraft, TaskRecord};

pub const TASK_PREVIEW_FILE_SCHEMA: &str = "work-task-preview-file-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanningScope {
    All,
    Requirements { requirement_ids: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanningDiscussionRef {
    pub id: RecordId,
    pub version: u32,
    pub scope: PlanningScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Resolution {
    AlreadySatisfied { acceptance_ref: RecordRef },
    Deferred { decision_id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementResolution {
    pub discussion_ref: RecordRef,
    pub requirement_id: String,
    pub resolution: Resolution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewedDependencies {
    pub records: Vec<Precondition>,
    pub collections: Vec<CollectionPrecondition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPreview {
    pub id: RecordId,
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    pub tasks: Vec<TaskPlanItem>,
    pub requirement_resolutions: Vec<RequirementResolution>,
    pub reviewed_dependencies: ReviewedDependencies,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPreviewEnvelope {
    pub schema: String,
    pub digest: String,
    pub preview: TaskPreview,
}

pub const TASK_PLAN_SCHEMA: &str = "work-task-plan-request";
pub const TASK_PLAN_RESPONSE: &str = "work-task-plan-response";
pub const TASK_APPLY_RESPONSE: &str = "work-task-apply-response";

/// Non-persistent Host plan input. No ownership or planning mode is imposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPlanRequest {
    pub schema: String,
    pub id: RecordId,
    #[serde(default)]
    pub discussion_refs: Vec<PlanningDiscussionRef>,
    pub drafts: Vec<TaskDraft>,
    #[serde(default)]
    pub requirement_resolutions: Vec<RequirementResolution>,
}

/// The Host first reviews a read-only plan. Saving a working Preview requires
/// the exact dependencies that were reviewed, including explicit absence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPreviewRequest {
    pub schema: String,
    pub plan: TaskPlanRequest,
    pub expected_digest: Option<String>,
    pub reviewed_dependencies: ReviewedDependencies,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskApplyRequest {
    pub schema: String,
    pub id: RecordId,
    pub approved_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskPlanData {
    pub schema: &'static str,
    pub preview: TaskPreview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskPreviewData {
    pub schema: &'static str,
    pub envelope: TaskPreviewEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskApplyData {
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
