//! Caller-constructible request shapes of the Work CLI.

use serde::{Deserialize, Serialize};

use crate::{
    Decision, Item, Origin, Question, RecordId, RecordRef, RequirementInput, RoundEvidence,
    SourceContent,
};

pub const SOURCE_CREATE_SCHEMA: &str = "work-source-create-request";
pub const DISCUSSION_CREATE_SCHEMA: &str = "work-discussion-create-request";
pub const DISCUSSION_ROUND_SCHEMA: &str = "work-discussion-round-request";
pub const DRAFT_REQUEST_SCHEMA: &str = "work-correction-draft-request";
pub const APPLY_REQUEST_SCHEMA: &str = "work-correction-apply-request";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceCreateRequest {
    pub schema: String,
    pub id: RecordId,
    pub title: String,
    pub locator: String,
    /// Omit content only when the CLI receives --from-file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<SourceContent>,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscussionCreateRequest {
    pub schema: String,
    pub id: RecordId,
    pub requests: Vec<RequirementInput>,
    #[serde(default)]
    pub source_ids: Vec<RecordId>,
}

/// Typed incremental changes; an omitted collection does not replace it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    default,
    deny_unknown_fields,
    bound(deserialize = "T: Deserialize<'de>")
)]
pub struct ItemChanges<T> {
    pub add: Vec<T>,
    pub update: Vec<T>,
    pub remove: Vec<String>,
}

impl<T> Default for ItemChanges<T> {
    fn default() -> Self {
        Self {
            add: Vec::new(),
            update: Vec::new(),
            remove: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StateChanges {
    pub goal: Option<String>,
    pub requirements: ItemChanges<Item>,
    pub constraints: ItemChanges<Item>,
    pub decisions: ItemChanges<Decision>,
}

/// An answer submitted to a particular question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerRequest {
    pub question_id: String,
    #[serde(default)]
    pub option_id: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPending {
    pub id: String,
    pub text: String,
}

/// One round of an existing Discussion, applied against a reviewed version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscussionRoundRequest {
    pub schema: String,
    pub id: RecordId,
    pub expected_version: u32,
    #[serde(default)]
    pub add_requests: Vec<RequirementInput>,
    #[serde(default)]
    pub resolve_requests: Vec<String>,
    #[serde(default)]
    pub answer: Option<AnswerRequest>,
    #[serde(default)]
    pub changes: StateChanges,
    #[serde(default)]
    pub round_evidence: Vec<RoundEvidence>,
    #[serde(default)]
    pub add_pending: Vec<NewPending>,
    #[serde(default)]
    pub resolve_pending: Vec<String>,
    #[serde(default)]
    pub link_sources: Vec<RecordId>,
    #[serde(default)]
    pub ask: Option<Question>,
    #[serde(default)]
    pub reopen: bool,
    #[serde(default)]
    pub close: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionDraftRequest {
    pub schema: String,
    pub id: RecordId,
    pub target: RecordRef,
    pub statement: String,
    pub reason: String,
    pub origin: Origin,
}

/// Apply a reviewed correction candidate; binds approval to reviewed content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectionApplyRequest {
    pub schema: String,
    pub draft: CorrectionDraftRequest,
    pub approved_candidate: String,
    pub reviewed_target_version: u32,
}
