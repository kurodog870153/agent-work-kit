//! Formal record shapes. Each stored version is an immutable snapshot.

use serde::{Deserialize, Serialize};

use crate::{Origin, RecordId};

pub const SOURCE_SCHEMA: &str = "work-source";
pub const DISCUSSION_SCHEMA: &str = "work-discussion";
pub const CORRECTION_SCHEMA: &str = "work-correction";

/// Kind of a stored formal record; the code is also the storage directory name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    Source,
    Discussion,
    Correction,
    Task,
    Execution,
    TaskAcceptance,
    RequirementAcceptance,
}

impl RecordKind {
    pub const ALL: [Self; 7] = [
        Self::Source,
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
            Self::Source => "source",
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordRef {
    pub kind: RecordKind,
    pub id: RecordId,
    pub version: u32,
}

/// An exact latest version, or an explicit assertion that a record is absent.
/// The latest field is required even when its JSON value is null.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Precondition {
    pub kind: RecordKind,
    pub id: RecordId,
    #[serde(deserialize_with = "deserialize_latest")]
    pub latest: Option<u32>,
}

fn deserialize_latest<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u32>, D::Error> {
    Option::<u32>::deserialize(deserializer)
}

/// A collection whose membership may affect a reviewed decision.
/// These are structured associations, not global record-kind counters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectionPrecondition {
    pub scope: CollectionScope,
    pub expected: Vec<RecordRef>,
}

/// The exact original bytes of a Source, without normalization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceContent {
    Text { text: String },
    Binary { bytes: Vec<u8> },
}

impl SourceContent {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Text { text } => text.as_bytes(),
            Self::Binary { bytes } => bytes,
        }
    }
}

/// Original evidence with the byte length and digest of its raw content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub title: String,
    pub locator: String,
    pub content: SourceContent,
    pub content_length: u64,
    pub content_digest: String,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscussionStatus {
    Open,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionOption {
    pub id: String,
    pub text: String,
}

/// Original user input, preserved once and in its original order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementInput {
    pub id: String,
    pub text: String,
}

/// A stable item in the effective state or a TASK-local specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub text: String,
}

/// One question asked of the user, with its optional answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub options: Vec<QuestionOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
}

/// The question owns its answer. Mixed input refers to the original Request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// An effective decision can defer existing requirements without passing them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub deferred_requirement_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurrentState {
    pub goal: String,
    pub requirements: Vec<Item>,
    pub constraints: Vec<Item>,
    pub decisions: Vec<Decision>,
}

/// Evidence refers to a changed item even when it was removed this round.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum StateTarget {
    Goal,
    Requirement { id: String },
    Constraint { id: String },
    Decision { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EvidenceRef {
    Request { id: String },
    Answer { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoundEvidence {
    pub target: StateTarget,
    pub confirmed_by: Vec<EvidenceRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub resolved: bool,
}

/// Full immutable snapshot after a round. Round evidence belongs to this version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscussionRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub status: DiscussionStatus,
    pub requests: Vec<RequirementInput>,
    pub current_state: CurrentState,
    pub open_request_ids: Vec<String>,
    pub source_ids: Vec<RecordId>,
    pub questions: Vec<Question>,
    pub pending: Vec<Pending>,
    pub round_evidence: Vec<RoundEvidence>,
}

/// Additive fix for a published record; the corrected version is never touched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionRecord {
    pub schema: String,
    pub id: RecordId,
    pub version: u32,
    pub target: RecordRef,
    pub statement: String,
    pub reason: String,
    pub origin: Origin,
}
