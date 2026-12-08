//! Public contract query payloads.
//!
//! Every payload is an explicitly typed value; there is no dynamic JSON
//! container anywhere in this crate.

use serde::{Deserialize, Serialize};

use crate::model::ContractKind;

/// Compact command discovery information.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandSummary {
    /// Full command path, including the domain.
    pub command: String,
    /// Purpose of the command.
    pub description: String,
}

// Common query payloads describe their own wire types. Recursive schema metadata
// uses local definitions, not recursive calls to Describe.
pub const LIST_RESPONSE: &str = "contract-list-response";
pub const COMMAND_DESCRIPTION_RESPONSE: &str = "contract-command-description-response";
pub const CONTRACT_DESCRIPTION_RESPONSE: &str = "contract-data-description-response";
pub const OBJECT_DESCRIPTION_RESPONSE: &str = "contract-object-description-response";

impl crate::schema::ContractSchema for CommandList {}
impl crate::schema::ContractSchema for LeafDescription {}

impl crate::model::PublicContract for CommandList {
    const ID: &'static str = LIST_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

impl crate::model::PublicContract for LeafDescription {
    const ID: &'static str = COMMAND_DESCRIPTION_RESPONSE;
    const KIND: ContractKind = ContractKind::Response;
}

/// All executable leaf commands exposed by this CLI.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CommandList {
    /// Full command paths and their purposes.
    pub commands: Vec<CommandSummary>,
}

/// One executable command and the information needed to invoke it.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LeafDescription {
    /// Full command path, including its domain.
    pub command: String,
    /// Purpose of the command.
    pub description: String,
    /// Whether this command has no write side effects.
    pub read_only: bool,
    /// Arguments accepted by the command.
    pub arguments: Vec<LeafArgument>,
    /// Co-occurrence and other restrictions on arguments.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub constraints: Vec<ArgumentConstraint>,
    /// Conditions to satisfy before invoking the command.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub preconditions: Vec<String>,
    /// Changes that may be made by the command.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub side_effects: Vec<String>,
    /// Request contract identifier when the command accepts a typed request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_contract: Option<String>,
    /// Response contract identifier when success has a fixed payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_contract: Option<String>,
}

/// One argument accepted by an executable command.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LeafArgument {
    /// Actual CLI flag.
    pub name: String,
    /// Meaning and usage of the argument.
    pub description: String,
    /// Whether the argument is individually required.
    pub required: bool,
    /// How values are supplied on the command line.
    #[serde(rename = "type")]
    pub value_type: LeafArgumentType,
    /// Complete accepted choices for a closed value set.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub choices: Vec<String>,
    /// Effective default when the argument is omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// Ways to supply a CLI argument.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeafArgumentType {
    String,
    Flag,
    Repeatable,
}

/// Restriction involving one or more arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ArgumentConstraint {
    /// CLI flags subject to this restriction.
    pub arguments: Vec<String>,
    /// Condition the caller must satisfy.
    pub description: String,
    /// Machine-readable restriction, where applicable.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<ArgumentConstraintType>,
}

/// Common argument co-occurrence rules.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentConstraintType {
    ExactlyOne,
    AtMostOne,
    AllOrNone,
}
