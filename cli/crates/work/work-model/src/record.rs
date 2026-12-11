//! Formal record shapes. Each stored version is an immutable snapshot.

use serde::{Deserialize, Serialize};

use crate::{Origin, RecordId};

pub const DISCUSSION_SCHEMA: &str = "work-discussion";
pub const CORRECTION_SCHEMA: &str = "work-correction";

/// Kind of a stored formal record; the code is also the storage directory name.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Discussion,
    Correction,
    Task,
    Execution,
    TaskAcceptance,
    RequirementAcceptance,
}

impl RecordKind {
    pub const ALL: [Self; 6] = [
        Self::Discussion,
        Self::Correction,
        Self::Task,
        Self::Execution,
        Self::TaskAcceptance,
        Self::RequirementAcceptance,
    ];

    pub fn parse(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Discussion => "discussion",
            Self::Correction => "correction",
            Self::Task => "task",
            Self::Execution => "execution",
            Self::TaskAcceptance => "task_acceptance",
            Self::RequirementAcceptance => "requirement_acceptance",
        }
    }
}

/// Reference to one published version of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// An exact published record reference. Use the actual kind, identifier and positive version.
pub struct RecordRef {
    /// Formal record kind of the referenced version.
    pub kind: RecordKind,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
}

/// An exact latest version, or an explicit assertion that a record is absent.
/// The latest field is required even when its JSON value is null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Precondition {
    pub kind: RecordKind,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[serde(deserialize_with = "deserialize_latest")]
    /// Latest version observed at review, or absence if no version existed.
    pub latest: Option<u32>,
}

fn deserialize_latest<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u32>, D::Error> {
    Option::<u32>::deserialize(deserializer)
}

/// A collection whose membership may affect a reviewed decision.
/// These are structured associations, not global record-kind counters.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CollectionScope {
    TasksForDiscussion {
        discussion_id: RecordId,
    },
    TasksDependingOnTask {
        task_id: RecordId,
    },
    TaskAcceptanceForTask {
        task_id: RecordId,
    },
    ExecutionsForTask {
        task_id: RecordId,
    },
    RequirementAcceptanceForDiscussion {
        discussion_id: RecordId,
    },
    CorrectionsForRecord {
        target_kind: RecordKind,
        target_id: RecordId,
    },
}

impl CollectionScope {
    /// Formal subject whose related membership is protected by this scope.
    pub fn subject(&self) -> crate::ConflictRecord {
        let (kind, id) = match self {
            Self::TasksForDiscussion { discussion_id }
            | Self::RequirementAcceptanceForDiscussion { discussion_id } => {
                (RecordKind::Discussion, discussion_id)
            }
            Self::TasksDependingOnTask { task_id }
            | Self::TaskAcceptanceForTask { task_id }
            | Self::ExecutionsForTask { task_id } => (RecordKind::Task, task_id),
            Self::CorrectionsForRecord {
                target_kind,
                target_id,
            } => (*target_kind, target_id),
        };
        crate::ConflictRecord {
            kind,
            id: id.clone(),
        }
    }

    pub fn record_kind(&self) -> RecordKind {
        match self {
            Self::TasksForDiscussion { .. } | Self::TasksDependingOnTask { .. } => RecordKind::Task,
            Self::TaskAcceptanceForTask { .. } => RecordKind::TaskAcceptance,
            Self::ExecutionsForTask { .. } => RecordKind::Execution,
            Self::RequirementAcceptanceForDiscussion { .. } => RecordKind::RequirementAcceptance,
            Self::CorrectionsForRecord { .. } => RecordKind::Correction,
        }
    }
}

/// Exact latest members of a reviewed collection, in stable identifier order.
/// An empty list explicitly asserts that no related record exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollectionPrecondition {
    pub scope: CollectionScope,
    /// Exact collection membership observed during review.
    pub expected: Vec<RecordRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiscussionStatus {
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// One proposed response to a discussion question.
pub struct QuestionOption {
    /// Formal identifier within this collection.
    pub id: String,
    /// Option shown to the user as a possible answer.
    pub text: String,
}

/// Original user input, preserved once and in its original order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Use a unique request ID within the Discussion and preserve the original user request verbatim.
pub struct RequirementInput {
    /// Formal identifier within this collection.
    pub id: String,
    /// Requested behavior or outcome for this requirement.
    pub text: String,
}

/// A stable item in the effective state or a TASK-local specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Formal identifier within this collection.
    pub id: String,
    /// Text of the identified item.
    pub text: String,
}

/// One question asked of the user, with its optional answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Use an actual question ID and optional declared choices. Recommendation and reason describe advice, not a user answer.
pub struct Question {
    /// Formal identifier within this collection.
    pub id: String,
    /// Question presented to the user.
    pub text: String,
    #[serde(default)]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub options: Vec<QuestionOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Recommended option and the reason for preferring it.
    pub recommendation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Why this question needs a decision.
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "crate::serde_object::optional")]
    /// Stored user response when the question has been answered.
    pub answer: Option<Answer>,
}

/// The question owns its answer. Mixed input refers to the original Request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Selected option from the referenced question.
    pub option_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Free-text answer to the question.
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Original request cited as the answer.
    pub request_id: Option<String>,
}

/// An effective decision can defer existing requirements without passing them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Formal identifier within this collection.
    pub id: String,
    /// Confirmed decision recorded in the discussion.
    pub text: String,
    #[serde(default)]
    /// Requirements intentionally deferred by this decision.
    pub deferred_requirement_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Current goal and confirmed discussion content.
pub struct CurrentState {
    /// Current goal agreed in the discussion, when established.
    pub goal: String,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub requirements: Vec<Item>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub constraints: Vec<Item>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub decisions: Vec<Decision>,
}

/// Evidence refers to a changed item even when it was removed this round.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StateTarget {
    Goal,
    Requirement {
        /// Identifier of the targeted discussion item.
        id: String,
    },
    Constraint {
        /// Identifier of the targeted discussion item.
        id: String,
    },
    Decision {
        /// Identifier of the targeted discussion item.
        id: String,
    },
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
/// Reference to a discussion request or answer used as evidence.
pub struct EvidenceRef {
    /// Whether the evidence refers to an original request or a confirmed answer.
    pub kind: EvidenceKind,
    /// Identifier of the request or answer providing the evidence.
    pub id: String,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Request,
    Answer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Exact evidence confirming this target in this immutable Discussion round; never replace the original source.
pub struct RoundEvidence {
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub target: StateTarget,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last is not supported.
    pub confirmed_by: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Discussion item tracked until it is resolved.
pub struct Pending {
    /// Formal identifier within this collection.
    pub id: String,
    /// Open point to resolve during the discussion.
    pub text: String,
    #[serde(default)]
    /// Whether the pending item has been resolved.
    pub resolved: bool,
}

/// Full immutable snapshot after a round. Round evidence belongs to this version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscussionRecord {
    #[schemars(schema_with = "crate::description::schema_discussion_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    /// Current open or closed state of the discussion.
    pub status: DiscussionStatus,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Original user requests preserved verbatim, in their stored order.
    /// Select by id; last uses stored order.
    pub requests: Vec<RequirementInput>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub current_state: CurrentState,
    /// Original requests that are still unresolved.
    pub open_request_ids: Vec<String>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last uses stored order.
    pub questions: Vec<Question>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by id; last uses stored order.
    pub pending: Vec<Pending>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Select by target.id or target.kind; last is not supported.
    pub round_evidence: Vec<RoundEvidence>,
}

/// Additive fix for a published record; the corrected version is never touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectionRecord {
    #[schemars(schema_with = "crate::description::schema_correction_record")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Immutable published version of this formal record.
    pub version: u32,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub target: RecordRef,
    /// Additive correction applied to the target record.
    pub statement: String,
    /// Why the original published information requires correction.
    pub reason: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
}
