//! Caller-constructible request shapes of the Skill CLI.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceDto {
    /// Actual selected node or ancestor; empty for the Root.
    pub node: String,
    /// Actual applicable Reference filename declared by the node.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SelectionDto {
    /// Actual activated Skill name in lower kebab-case; select each Skill at most once.
    pub skill: String,
    #[serde(default)]
    /// Actual discovered lower kebab-case node paths; an empty list selects the Root. No absolute paths or traversal.
    pub nodes: Vec<String>,
    #[serde(default, deserialize_with = "contract_core::serde_object::list")]
    /// Declared applicable References within the legitimate Skill source boundary.
    pub references: Vec<ReferenceDto>,
}

/// Caller-constructible candidate set of a resolve or switch request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RequestDto {
    /// Required identifier for this request format.
    #[schemars(schema_with = "crate::description::schema_request_dto")]
    pub schema: String,
    /// Applicable Skill selections; at least one, with no duplicate Skill names.
    #[schemars(length(min = 1))]
    #[serde(deserialize_with = "contract_core::serde_object::list")]
    pub selections: Vec<SelectionDto>,
    #[serde(default)]
    /// Only declared applicable Shared modules, by their actual names.
    pub modules: Vec<String>,
}
