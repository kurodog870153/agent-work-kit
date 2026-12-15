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
/// Create the first discussion version from original requests.
pub struct DiscussionCreateRequest {
    #[schemars(schema_with = "crate::description::schema_discussion_create_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[schemars(length(min = 1))]
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Original requests supplied for this discussion.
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
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// New items to add with previously unused identifiers.
    pub add: Vec<T>,
    #[serde(deserialize_with = "crate::serde_object::list")]
    /// Replacement content for identified existing items.
    pub update: Vec<T>,
    /// Identifiers of existing items to remove.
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
/// Changes to the confirmed content of a discussion.
pub struct StateChanges {
    /// Replacement goal value, if the round changes the current goal.
    pub goal: Option<String>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub requirements: ItemChanges<Item>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub constraints: ItemChanges<Item>,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub decisions: ItemChanges<Decision>,
}

/// An answer submitted to a particular question.
/// At least one of option_id, text or request_id is required. Text and request_id
/// are mutually exclusive; request_id names a preserved original user request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnswerRequest {
    /// Identifier of the unanswered question.
    pub question_id: String,
    #[serde(default)]
    /// Identifier of an offered answer option.
    pub option_id: Option<String>,
    #[serde(default)]
    /// User-confirmed answer written as text.
    pub text: Option<String>,
    #[serde(default)]
    /// Existing original request used as the answer.
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Pending item introduced during a discussion round.
pub struct NewPending {
    /// Formal identifier within this collection.
    pub id: String,
    /// Unresolved point to track as a pending item.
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
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Original requests introduced during this round.
    pub add_requests: Vec<RequirementInput>,
    #[serde(default)]
    /// Identifiers of original requests resolved in this round.
    pub resolve_requests: Vec<String>,
    #[serde(default, deserialize_with = "crate::serde_object::optional")]
    /// User-confirmed answer to an existing unanswered question.
    pub answer: Option<AnswerRequest>,
    #[serde(default, deserialize_with = "crate::serde_object::one")]
    /// Changes to the current discussion goal and confirmed content.
    pub changes: StateChanges,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Evidence confirming the changes made in this round.
    pub round_evidence: Vec<RoundEvidence>,
    #[serde(default, deserialize_with = "crate::serde_object::list")]
    /// Pending items introduced during this round.
    pub add_pending: Vec<NewPending>,
    #[serde(default)]
    /// Identifiers of pending items resolved in this round.
    pub resolve_pending: Vec<String>,
    #[serde(default, deserialize_with = "crate::serde_object::optional")]
    /// Question to publish for a subsequent answer.
    pub ask: Option<Question>,
    #[serde(default)]
    /// Reopen a closed discussion before further work.
    pub reopen: bool,
    #[serde(default)]
    /// Close the discussion when all outstanding items are resolved.
    pub close: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
/// Build a correction candidate against an existing published version.
pub struct CorrectionDraftRequest {
    #[schemars(schema_with = "crate::description::schema_correction_draft_request")]
    /// Current contract identifier; use the declared constant.
    pub schema: String,
    /// Stable record identifier: ASCII letters, digits, hyphen or underscore.
    pub id: RecordId,
    #[serde(deserialize_with = "crate::serde_object::one")]
    pub target: RecordRef,
    /// Proposed additive correction to the published target.
    pub statement: String,
    /// Reason for requesting the correction.
    pub reason: String,
    #[serde(deserialize_with = "crate::serde_object::one")]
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
    #[serde(deserialize_with = "crate::serde_object::one")]
    /// Same correction draft used to produce the reviewed preview.
    pub draft: CorrectionDraftRequest,
    /// Exact candidate returned during preview and independently approved.
    pub approved_candidate: String,
    #[schemars(range(min = 1))]
    /// Use the version returned by Correction Preview.
    pub reviewed_target_version: u32,
}
