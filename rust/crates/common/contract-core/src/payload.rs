//! Public contract query payloads.
//!
//! Every payload is an explicitly typed value; there is no dynamic JSON
//! container anywhere in this crate.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{
    ContractDescription, ContractKind, ContractRecord, ContractValue, Example, ExclusiveGroup,
    FieldDescription, FieldType, SchemaNode,
};

/// One contract entry of a list payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractIndex {
    pub contract_id: String,
    pub kind: ContractKind,
    pub caller_constructible: bool,
}

/// Compact command discovery information.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandSummary {
    pub command: String,
    pub description: String,
}

/// Payload of a contract list query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListData {
    pub commands: Vec<CommandSummary>,
    pub contracts: Vec<ContractIndex>,
}

/// Self-contained description of a data contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractDescriptionData {
    pub contract_id: String,
    pub kind: ContractKind,
    pub caller_constructible: bool,
    pub canonical_order: Vec<String>,
    pub fields: BTreeMap<String, FieldDescription>,
    pub definitions: BTreeMap<String, SchemaNode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub referenced_contracts: BTreeMap<String, ContractRecord>,
    pub examples: BTreeMap<String, Example>,
}

/// Summary of one command argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentValueType {
    String,
    Boolean,
    Array,
}

/// Payload describing one command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

fn scalar(field_type: FieldType) -> SchemaNode {
    SchemaNode::Scalar {
        field_type,
        constraint: String::new(),
    }
}
fn reference(name: &str) -> SchemaNode {
    SchemaNode::Reference {
        reference: name.to_owned(),
    }
}
fn constant(value: &str) -> SchemaNode {
    SchemaNode::Constant {
        value: ContractValue::String(value.to_owned()),
    }
}
fn array(items: SchemaNode) -> SchemaNode {
    SchemaNode::Array {
        items: Box::new(items),
        min_items: 0,
    }
}
fn map(values: SchemaNode) -> SchemaNode {
    SchemaNode::Map {
        values: Box::new(values),
    }
}
fn object(fields: Vec<(&str, bool, SchemaNode)>) -> SchemaNode {
    SchemaNode::Object {
        required: fields
            .iter()
            .filter(|(_, required, _)| *required)
            .map(|(name, _, _)| (*name).to_owned())
            .collect(),
        properties: fields
            .into_iter()
            .map(|(name, _, schema)| (name.to_owned(), schema))
            .collect(),
        discriminator: None,
    }
}
fn record(
    id: &str,
    fields: Vec<(&str, FieldType, bool, SchemaNode)>,
    definitions: &BTreeMap<String, SchemaNode>,
) -> ContractRecord {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(name, field_type, required, schema)| FieldDescription {
            name: name.to_owned(),
            field_type,
            nullable: false,
            required,
            reference: None,
            constant: None,
            schema: Some(schema),
        })
        .collect();
    let mut selected = BTreeMap::new();
    for field in &fields {
        if let Some(schema) = &field.schema {
            schema.collect_definitions(definitions, &mut selected);
        }
    }
    let names = |required| {
        fields
            .iter()
            .filter(|field| field.required == required)
            .map(|field| field.name.clone())
            .collect()
    };
    ContractRecord {
        description: ContractDescription {
            id: id.to_owned(),
            kind: ContractKind::Response,
            caller_constructible: false,
            required: names(true),
            optional: names(false),
            canonical_order: fields.iter().map(|field| field.name.clone()).collect(),
            fields,
            example: None,
        },
        definitions: selected,
    }
}

/// Common query response contracts, registered separately by each CLI.
pub fn query_contract_records() -> Vec<ContractRecord> {
    let definitions = BTreeMap::from([
        (
            "ContractValue".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    SchemaNode::Constant {
                        value: ContractValue::Null,
                    },
                    scalar(FieldType::Boolean),
                    scalar(FieldType::Integer),
                    scalar(FieldType::Number),
                    scalar(FieldType::String),
                    array(reference("ContractValue")),
                    map(reference("ContractValue")),
                ],
            },
        ),
        (
            "SchemaNode".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("node", true, constant("reference")),
                        ("reference", true, scalar(FieldType::String)),
                    ]),
                    object(vec![
                        ("node", true, constant("constant")),
                        ("value", true, reference("ContractValue")),
                    ]),
                    object(vec![
                        ("node", true, constant("object")),
                        ("required", true, array(scalar(FieldType::String))),
                        ("properties", true, map(reference("SchemaNode"))),
                        ("discriminator", false, reference("Discriminator")),
                    ]),
                    object(vec![
                        ("node", true, constant("array")),
                        ("items", true, reference("SchemaNode")),
                        ("min_items", true, scalar(FieldType::Integer)),
                    ]),
                    object(vec![
                        ("node", true, constant("map")),
                        ("values", true, reference("SchemaNode")),
                    ]),
                    object(vec![
                        ("node", true, constant("branch")),
                        ("alternatives", true, array(reference("SchemaNode"))),
                    ]),
                    object(vec![
                        ("node", true, constant("scalar")),
                        (
                            "field_type",
                            true,
                            SchemaNode::Branch {
                                alternatives: vec![
                                    constant("string"),
                                    constant("integer"),
                                    constant("number"),
                                    constant("boolean"),
                                    constant("array"),
                                    constant("object"),
                                ],
                            },
                        ),
                        ("constraint", true, scalar(FieldType::String)),
                    ]),
                    object(vec![
                        ("node", true, constant("nullable")),
                        ("schema", true, reference("SchemaNode")),
                    ]),
                    object(vec![
                        ("node", true, constant("described")),
                        ("schema", true, reference("SchemaNode")),
                        ("description", true, scalar(FieldType::String)),
                    ]),
                    object(vec![("node", true, constant("open"))]),
                ],
            },
        ),
        (
            "Discriminator".to_owned(),
            object(vec![
                ("property", true, scalar(FieldType::String)),
                ("mapping", true, map(scalar(FieldType::String))),
            ]),
        ),
        (
            "FieldDescription".to_owned(),
            object(vec![
                ("name", true, scalar(FieldType::String)),
                (
                    "field_type",
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("string"),
                            constant("integer"),
                            constant("number"),
                            constant("boolean"),
                            constant("array"),
                            constant("object"),
                        ],
                    },
                ),
                ("nullable", true, scalar(FieldType::Boolean)),
                ("required", true, scalar(FieldType::Boolean)),
                ("reference", false, scalar(FieldType::String)),
                ("constant", false, reference("ContractValue")),
                ("schema", false, reference("SchemaNode")),
            ]),
        ),
        (
            "ContractDescription".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String)),
                (
                    "kind",
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("semantic_request"),
                            constant("generated_request"),
                            constant("response"),
                            constant("artifact"),
                            constant("envelope"),
                        ],
                    },
                ),
                ("caller_constructible", true, scalar(FieldType::Boolean)),
                ("required", true, array(scalar(FieldType::String))),
                ("optional", true, array(scalar(FieldType::String))),
                ("canonical_order", true, array(scalar(FieldType::String))),
                ("fields", true, array(reference("FieldDescription"))),
                ("example", false, reference("ContractValue")),
            ]),
        ),
        (
            "ContractRecord".to_owned(),
            object(vec![
                ("description", true, reference("ContractDescription")),
                ("definitions", false, map(reference("SchemaNode"))),
            ]),
        ),
        (
            "Example".to_owned(),
            object(vec![
                ("valid", true, scalar(FieldType::Boolean)),
                ("example", true, reference("ContractValue")),
            ]),
        ),
        (
            "ContractIndex".to_owned(),
            object(vec![
                ("contract_id", true, scalar(FieldType::String)),
                (
                    "kind",
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("semantic_request"),
                            constant("generated_request"),
                            constant("response"),
                            constant("artifact"),
                            constant("envelope"),
                        ],
                    },
                ),
                ("caller_constructible", true, scalar(FieldType::Boolean)),
            ]),
        ),
        (
            "CommandSummary".to_owned(),
            object(vec![
                ("command", true, scalar(FieldType::String)),
                ("description", true, scalar(FieldType::String)),
            ]),
        ),
        (
            "ArgumentDescription".to_owned(),
            object(vec![
                ("name", true, scalar(FieldType::String)),
                ("flags", true, array(scalar(FieldType::String))),
                ("required", true, scalar(FieldType::Boolean)),
                (
                    "value_type",
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("string"),
                            constant("boolean"),
                            constant("array"),
                        ],
                    },
                ),
                ("choices", true, array(scalar(FieldType::String))),
                ("exclusive_with", true, array(scalar(FieldType::String))),
                ("help", true, scalar(FieldType::String)),
            ]),
        ),
        (
            "ExclusiveGroup".to_owned(),
            object(vec![
                ("members", true, array(scalar(FieldType::String))),
                ("required", true, scalar(FieldType::Boolean)),
            ]),
        ),
        (
            "ContractDescriptionData".to_owned(),
            object(vec![
                ("contract_id", true, scalar(FieldType::String)),
                (
                    "kind",
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("semantic_request"),
                            constant("generated_request"),
                            constant("response"),
                            constant("artifact"),
                            constant("envelope"),
                        ],
                    },
                ),
                ("caller_constructible", true, scalar(FieldType::Boolean)),
                ("canonical_order", true, array(scalar(FieldType::String))),
                ("fields", true, map(reference("FieldDescription"))),
                ("definitions", true, map(reference("SchemaNode"))),
                (
                    "referenced_contracts",
                    false,
                    map(reference("ContractRecord")),
                ),
                ("examples", true, map(reference("Example"))),
            ]),
        ),
    ]);
    vec![
        record(
            LIST_RESPONSE,
            vec![
                (
                    "commands",
                    FieldType::Array,
                    true,
                    array(reference("CommandSummary")),
                ),
                (
                    "contracts",
                    FieldType::Array,
                    true,
                    array(reference("ContractIndex")),
                ),
            ],
            &definitions,
        ),
        record(
            COMMAND_DESCRIPTION_RESPONSE,
            vec![
                (
                    "command",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                (
                    "description",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                ("usage", FieldType::String, true, scalar(FieldType::String)),
                (
                    "arguments",
                    FieldType::Array,
                    true,
                    array(reference("ArgumentDescription")),
                ),
                (
                    "exclusive_groups",
                    FieldType::Array,
                    true,
                    array(reference("ExclusiveGroup")),
                ),
                (
                    "preconditions",
                    FieldType::Array,
                    true,
                    array(scalar(FieldType::String)),
                ),
                (
                    "side_effects",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                (
                    "subcommands",
                    FieldType::Array,
                    true,
                    array(reference("CommandSummary")),
                ),
                (
                    "response_note",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                (
                    "request_contract",
                    FieldType::Object,
                    false,
                    reference("ContractDescriptionData"),
                ),
                (
                    "response_contract",
                    FieldType::Object,
                    false,
                    reference("ContractDescriptionData"),
                ),
                (
                    "response_variants",
                    FieldType::Object,
                    false,
                    map(reference("ContractDescriptionData")),
                ),
                (
                    "error_contract",
                    FieldType::Object,
                    false,
                    reference("ContractDescriptionData"),
                ),
            ],
            &definitions,
        ),
        record(
            CONTRACT_DESCRIPTION_RESPONSE,
            vec![
                (
                    "contract_id",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                (
                    "kind",
                    FieldType::String,
                    true,
                    SchemaNode::Branch {
                        alternatives: vec![
                            constant("semantic_request"),
                            constant("generated_request"),
                            constant("response"),
                            constant("artifact"),
                            constant("envelope"),
                        ],
                    },
                ),
                (
                    "caller_constructible",
                    FieldType::Boolean,
                    true,
                    scalar(FieldType::Boolean),
                ),
                (
                    "canonical_order",
                    FieldType::Array,
                    true,
                    array(scalar(FieldType::String)),
                ),
                (
                    "fields",
                    FieldType::Object,
                    true,
                    map(reference("FieldDescription")),
                ),
                (
                    "definitions",
                    FieldType::Object,
                    true,
                    map(reference("SchemaNode")),
                ),
                (
                    "referenced_contracts",
                    FieldType::Object,
                    false,
                    map(reference("ContractRecord")),
                ),
                (
                    "examples",
                    FieldType::Object,
                    true,
                    map(reference("Example")),
                ),
            ],
            &definitions,
        ),
        record(
            SCAFFOLD_RESPONSE,
            vec![
                (
                    "contract_id",
                    FieldType::String,
                    true,
                    scalar(FieldType::String),
                ),
                (
                    "scaffold",
                    FieldType::Object,
                    true,
                    map(reference("ContractValue")),
                ),
                (
                    "unresolved_paths",
                    FieldType::Array,
                    true,
                    array(scalar(FieldType::String)),
                ),
                (
                    "selected_branches",
                    FieldType::Object,
                    true,
                    map(scalar(FieldType::String)),
                ),
            ],
            &definitions,
        ),
    ]
}
