//! Caller-constructible request shapes of the Work CLI.

use serde::{Deserialize, Serialize};

use crate::{
    Decision, Item, Origin, Question, RecordId, RecordRef, RequirementInput, RoundEvidence,
};

pub const DISCUSSION_CREATE_SCHEMA: &str = "work-discussion-create-request";
pub const DISCUSSION_ROUND_SCHEMA: &str = "work-discussion-round-request";
pub const DRAFT_REQUEST_SCHEMA: &str = "work-correction-draft-request";
pub const APPLY_REQUEST_SCHEMA: &str = "work-correction-apply-request";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscussionCreateRequest {
    #[schemars(schema_with = "crate::description::schema_discussion_create_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(length(min = 1))]
    pub requests: Vec<RequirementInput>,
}

/// Typed incremental changes; an omitted collection does not replace it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    default,
    deny_unknown_fields,
    bound(deserialize = "T: Deserialize<'de>")
)]
#[schemars(bound = "T: schemars::JsonSchema + Serialize")]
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StateChanges {
    pub goal: Option<String>,
    pub requirements: ItemChanges<Item>,
    pub constraints: ItemChanges<Item>,
    pub decisions: ItemChanges<Decision>,
}

/// An answer submitted to a particular question.
/// At least one of option_id, text or request_id is required. Text and request_id
/// are mutually exclusive; request_id names a preserved original user request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPending {
    /// Formal identifier within this collection.
    pub id: String,
    pub text: String,
}

/// One round of an existing Discussion, applied against a reviewed version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiscussionRoundRequest {
    #[schemars(schema_with = "crate::description::schema_discussion_round_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(range(min = 1))]
    /// Use the actual current published version, or absence where permitted; do not guess.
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
    pub ask: Option<Question>,
    #[serde(default)]
    pub reopen: bool,
    #[serde(default)]
    pub close: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectionDraftRequest {
    #[schemars(schema_with = "crate::description::schema_correction_draft_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    pub target: RecordRef,
    pub statement: String,
    pub reason: String,
    /// Identify the actual source of the evidence or conclusion.
    pub origin: Origin,
}

/// Apply a reviewed correction candidate; binds approval to reviewed content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrectionApplyRequest {
    #[schemars(schema_with = "crate::description::schema_correction_apply_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    pub draft: CorrectionDraftRequest,
    pub approved_candidate: String,
    #[schemars(range(min = 1))]
    /// Use the version returned by Correction Preview.
    pub reviewed_target_version: u32,
}
