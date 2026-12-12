//! Public response shapes of the Skill CLI.

use serde::{Deserialize, Serialize};

/// Failure of one source in a response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorData {
    #[serde(flatten)]
    pub common: contract_core::schema::ErrorFields,
    /// Canonical source reference associated with the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Boundary in which the failure was detected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Selection involved in the failed resolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Box<contract_core::error::Diagnostic>>,
}

impl contract_core::schema::ContractSchema for ErrorData {}

/// Public metadata for an immediate child instruction node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ChildData {
    /// Node path relative to the activated Skill's instructions root.
    pub node: String,
    /// Name declared by the node.
    pub name: String,
    /// Node purpose and applicability declared by the source.
    pub description: String,
    /// Tags declared by the node.
    pub tags: Vec<String>,
}

/// Immediate child nodes and any source failures encountered during discovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct DiscoverData {
    /// Activated Skill name used for discovery.
    pub skill: String,
    /// Queried parent path, empty at the instructions root.
    pub node: String,
    /// Legible direct children of the queried parent.
    pub children: Vec<ChildData>,
    /// Child source validation failures.
    pub failures: Vec<ErrorData>,
}

/// Source to load as part of a resolved instruction set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct SourceData {
    /// Canonical source reference relative to the installation.
    pub source: String,
    /// Logical identifier of this instruction or reference.
    pub id: String,
    /// Document kind used to classify the source.
    pub kind: &'static str,
}

/// Complete ordered source set for one validated candidate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ResolveData {
    /// Deduplicated sources in their load order.
    pub sources: Vec<SourceData>,
}

/// Replacement of the active context by a completely validated next set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct SwitchData {
    /// When true, discard the entire old context before loading `added` in order.
    /// `reused` and `dropped` are empty because the old set could not be validated.
    pub reset: bool,
    /// Actual old-source failure for reporting its reason, source and affected scope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_reason: Option<ErrorData>,
    /// Valid sources present in both selections; body freshness is checked by Host.
    pub reused: Vec<String>,
    /// Sources to load for the next selection.
    pub added: Vec<String>,
    /// Sources to remove incrementally when `reset` is false.
    pub dropped: Vec<String>,
}

/// Validation report for the installed instruction sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ValidateData {
    /// Whether all checked sources passed validation.
    pub valid: bool,
    /// Canonical references of inspected sources.
    pub checked: Vec<String>,
    /// Reasons that individual sources failed validation.
    pub failures: Vec<ErrorData>,
}
