//! Public response shapes of the Skill CLI.

use serde::{Deserialize, Serialize};

/// Public CLI envelope shared by all Skill success and failure responses.
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Envelope<T> {
    Ok { data: T },
    Error { error: ErrorData },
}

/// Failure of one source in a response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ErrorData {
    #[serde(flatten)]
    pub common: contract_core::schema::ErrorFields,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<Box<contract_core::error::Diagnostic>>,
}

impl contract_core::schema::ContractSchema for ErrorData {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ChildData {
    pub node: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct DiscoverData {
    #[schemars(schema_with = "crate::description::schema_discover_data")]
    pub schema: &'static str,
    pub skill: String,
    pub node: String,
    pub children: Vec<ChildData>,
    pub failures: Vec<ErrorData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct SourceData {
    pub source: String,
    pub id: String,
    pub kind: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ResolveData {
    #[schemars(schema_with = "crate::description::schema_resolve_data")]
    pub schema: &'static str,
    pub sources: Vec<SourceData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct SwitchData {
    #[schemars(schema_with = "crate::description::schema_switch_data")]
    pub schema: &'static str,
    pub reused: Vec<String>,
    pub added: Vec<String>,
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ValidateData {
    #[schemars(schema_with = "crate::description::schema_validate_data")]
    pub schema: &'static str,
    pub valid: bool,
    pub checked: Vec<String>,
    pub failures: Vec<ErrorData>,
}
