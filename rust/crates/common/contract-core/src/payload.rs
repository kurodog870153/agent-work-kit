//! Public contract query payloads.
//!
//! Every payload is an explicitly typed value; there is no dynamic JSON
//! container anywhere in this crate.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{ContractKind, ContractRecord, ContractValue, Example, ExclusiveGroup};

/// One contract entry of a list payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractIndex {
    pub contract_id: String,
    pub kind: ContractKind,
    pub caller_constructible: bool,
}

/// Compact command discovery information.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandSummary {
    pub command: String,
    pub description: String,
}

/// Payload of a contract list query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListData {
    pub commands: Vec<CommandSummary>,
    pub contracts: Vec<ContractIndex>,
}

/// Self-contained description of a data contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractDescriptionData {
    pub contract_id: String,
    pub kind: ContractKind,
    pub caller_constructible: bool,
    pub schema: crate::schema::SchemaDocument,
    pub examples: BTreeMap<String, Example>,
}

/// Summary of one command argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArgumentDescription {
    pub name: String,
    pub flags: Vec<String>,
    pub required: bool,
    pub value_type: ArgumentValueType,
    pub choices: Vec<String>,
    pub exclusive_with: Vec<String>,
    pub help: String,
}

/// Value type accepted by a command argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentValueType {
    String,
    Boolean,
    Array,
}

/// Payload describing one command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandDescriptionData {
    pub command: String,
    pub description: String,
    pub usage: String,
    pub arguments: Vec<ArgumentDescription>,
    pub exclusive_groups: Vec<ExclusiveGroup>,
    pub preconditions: Vec<String>,
    pub side_effects: String,
    pub subcommands: Vec<CommandSummary>,
    pub response_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_contract: Option<ContractDescriptionData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_contract: Option<ContractDescriptionData>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub response_variants: BTreeMap<String, ContractDescriptionData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_contract: Option<ContractDescriptionData>,
}

/// Payload of a scaffold query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScaffoldData {
    pub contract_id: String,
    pub scaffold: ContractValue,
    pub unresolved_paths: Vec<String>,
    pub selected_branches: BTreeMap<String, String>,
}

// Common query payloads describe their own wire types. Recursive schema metadata
// uses local definitions, not recursive calls to Describe.
pub const LIST_RESPONSE: &str = "contract-list-response";
pub const COMMAND_DESCRIPTION_RESPONSE: &str = "contract-command-description-response";
pub const CONTRACT_DESCRIPTION_RESPONSE: &str = "contract-data-description-response";
pub const SCAFFOLD_RESPONSE: &str = "contract-scaffold-response";

/// Contracts are generated from the same payload types serialized by queries.
pub fn query_contract_records() -> crate::ContractResult<Vec<ContractRecord>> {
    Ok(vec![
        ContractRecord::for_type::<ListData>(LIST_RESPONSE, ContractKind::Response)?,
        ContractRecord::for_type::<CommandDescriptionData>(
            COMMAND_DESCRIPTION_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<ContractDescriptionData>(
            CONTRACT_DESCRIPTION_RESPONSE,
            ContractKind::Response,
        )?,
        ContractRecord::for_type::<ScaffoldData>(SCAFFOLD_RESPONSE, ContractKind::Response)?,
    ])
}

impl crate::schema::ContractSchema for CommandDescriptionData {}
impl crate::schema::ContractSchema for ContractDescriptionData {}
impl crate::schema::ContractSchema for ListData {}
impl crate::schema::ContractSchema for ScaffoldData {}
