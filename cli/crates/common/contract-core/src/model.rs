//! Explicit contract data model shared by the Work and Skill domains.
//!
//! Each domain owns its contract resources and parses them into these types;
//! `contract-core` never reads or interprets domain resources itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Declared role of a public contract.
///
/// Kinds are ordered by declaration, so a semantic request sorts before a
/// response:
///
/// ```
/// use contract_core::model::ContractKind;
///
/// assert!(ContractKind::SemanticRequest < ContractKind::Response);
/// ```
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ContractKind {
    SemanticRequest,
    GeneratedRequest,
    Response,
    Artifact,
    Envelope,
}

/// Narrow, explicitly typed value used by declared constants and example data.
///
/// This is a contract-level value model, not a general JSON container: it has a
/// closed set of variants and no arbitrary extension points.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum ContractValue {
    #[default]
    Null,
    Boolean(bool),
    Integer(i64),
    Unsigned(u64),
    Number(f64),
    String(String),
    Array(Vec<ContractValue>),
    Object(BTreeMap<String, ContractValue>),
}

impl ContractValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(value) => Some(*value),
            _ => None,
        }
    }
}

/// Metadata independent of a model's generated JSON Schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractDescription {
    pub id: String,
    pub kind: ContractKind,
    pub caller_constructible: bool,
}

/// One domain-owned contract and its complete generated standard schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractRecord {
    pub description: ContractDescription,
    pub schema: crate::schema::SchemaDocument,
}

/// A model with one stable public CLI contract.
pub trait PublicContract: crate::schema::ContractSchema {
    const ID: &'static str;
    const KIND: ContractKind;

    fn contract() -> crate::ContractResult<ContractRecord>
    where
        Self: Sized,
    {
        ContractRecord::for_type::<Self>(Self::ID, Self::KIND)
    }
}

/// A public contract link and its deferred schema constructor.
#[derive(Debug, Clone, Copy)]
pub struct ContractLink {
    pub id: &'static str,
    build: fn() -> crate::ContractResult<ContractRecord>,
    identity: fn() -> std::any::TypeId,
}

impl ContractLink {
    pub const fn of<T: PublicContract + 'static>() -> Self {
        Self {
            id: T::ID,
            build: T::contract,
            identity: std::any::TypeId::of::<T>,
        }
    }

    pub fn record(self) -> crate::ContractResult<ContractRecord> {
        (self.build)()
    }

    pub fn collect(
        links: impl IntoIterator<Item = Self>,
    ) -> crate::ContractResult<Vec<ContractRecord>> {
        let mut seen = BTreeMap::new();
        let mut records = Vec::new();
        for link in links {
            let identity = (link.identity)();
            match seen.insert(link.id, identity) {
                None => records.push(link.record()?),
                Some(previous) if previous == identity => {}
                Some(_) => {
                    return Err(crate::ContractError::new(
                        "duplicate_contract_id",
                        format!("Different model types declare contract {}.", link.id),
                    ));
                }
            }
        }
        Ok(records)
    }
}

impl ContractRecord {
    pub fn for_projected_array<T: schemars::JsonSchema>(
        id: &str,
        fixed: &[&str],
    ) -> crate::ContractResult<Self> {
        Ok(Self {
            description: ContractDescription {
                id: id.to_owned(),
                kind: ContractKind::Response,
                caller_constructible: false,
            },
            schema: crate::schema::SchemaDocument::for_projected_array::<T>(fixed)?,
        })
    }

    pub fn for_type<T: crate::schema::ContractSchema>(
        id: &str,
        kind: ContractKind,
    ) -> crate::ContractResult<Self> {
        let schema = if matches!(
            kind,
            ContractKind::SemanticRequest | ContractKind::GeneratedRequest
        ) {
            T::input_schema()?
        } else {
            T::contract_schema()?
        };
        Ok(Self {
            description: ContractDescription {
                id: id.to_owned(),
                kind,
                caller_constructible: kind == ContractKind::SemanticRequest,
            },
            schema,
        })
    }
}

/// Argument behaviour of one public command argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentAction {
    Set,
    SetTrue,
    Append,
}

/// One declared argument of a public command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandArgument {
    pub name: String,
    #[serde(default)]
    pub flags: Vec<String>,
    #[serde(default)]
    pub required: bool,
    pub action: ArgumentAction,
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub help: String,
}

/// Mutually exclusive argument group of a public command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExclusiveGroup {
    pub members: Vec<String>,
    #[serde(default)]
    pub required: bool,
}

/// One node of a domain command tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandNode {
    #[serde(default)]
    pub read_only: bool,
    pub name: String,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub arguments: Vec<CommandArgument>,
    #[serde(default)]
    pub exclusive_groups: Vec<ExclusiveGroup>,
    #[serde(default)]
    pub constraints: Vec<crate::payload::ArgumentConstraint>,
    #[serde(default)]
    pub children: Vec<CommandNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_contract: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_contract: Option<String>,
    #[serde(default)]
    pub preconditions: Vec<String>,
    #[serde(default)]
    pub side_effects: String,
}
