//! Public contract descriptions owned by the Skill model.

use std::collections::BTreeMap;

use contract_core::model::{
    ContractDescription, ContractKind, ContractRecord, ContractValue, FieldDescription, FieldType,
    SchemaNode,
};

pub const RESOLVE_REQUEST: &str = "skill-resolve-request";
pub const DISCOVER_RESPONSE: &str = "skill-discover-response";
pub const RESOLVE_RESPONSE: &str = "skill-resolve-response";
pub const SWITCH_RESPONSE: &str = "skill-switch-response";
pub const VALIDATE_RESPONSE: &str = "skill-validate-response";

pub const DOMAIN: &str = "skill";

fn scalar(field_type: FieldType, constraint: &str) -> SchemaNode {
    SchemaNode::Scalar {
        field_type,
        constraint: constraint.to_owned(),
    }
}

fn reference(name: &str) -> SchemaNode {
    SchemaNode::Reference {
        reference: name.to_owned(),
    }
}

fn array(items: SchemaNode) -> SchemaNode {
    SchemaNode::Array {
        items: Box::new(items),
        min_items: 0,
    }
}

fn nullable(schema: SchemaNode) -> SchemaNode {
    SchemaNode::Nullable {
        schema: Box::new(schema),
    }
}

fn described(schema: SchemaNode, description: &str) -> SchemaNode {
    SchemaNode::Described {
        schema: Box::new(schema),
        description: description.to_owned(),
    }
}

fn constant(value: &str) -> SchemaNode {
    SchemaNode::Constant {
        value: ContractValue::String(value.to_owned()),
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
    kind: ContractKind,
    fields: Vec<(&str, FieldType, bool, bool, SchemaNode)>,
    definitions: &BTreeMap<String, SchemaNode>,
) -> ContractRecord {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(name, field_type, required, nullable, schema)| {
            let (constant, schema) = match schema {
                SchemaNode::Constant { value } => (Some(value), None),
                other => (None, Some(other)),
            };
            FieldDescription {
                name: name.to_owned(),
                field_type,
                required,
                nullable,
                reference: None,
                constant,
                schema,
            }
        })
        .collect();
    let mut selected = BTreeMap::new();
    for field in &fields {
        if let Some(schema) = &field.schema {
            schema.collect_definitions(definitions, &mut selected);
        }
    }
    let names = |keep: bool| {
        fields
            .iter()
            .filter(|field| field.required == keep)
            .map(|field| field.name.clone())
            .collect::<Vec<_>>()
    };
    ContractRecord {
        description: ContractDescription {
            id: id.to_owned(),
            kind,
            caller_constructible: kind == ContractKind::SemanticRequest,
            required: names(true),
            optional: names(false),
            canonical_order: fields.iter().map(|field| field.name.clone()).collect(),
            fields,
            example: None,
        },
        definitions: selected,
    }
}

fn definitions() -> BTreeMap<String, SchemaNode> {
    BTreeMap::from([
        (
            "SelectionDto".to_owned(),
            object(vec![
                (
                    "skill",
                    true,
                    described(
                        scalar(FieldType::String, ""),
                        "Use the actual activated Skill name in lower kebab-case; select each Skill at most once.",
                    ),
                ),
                (
                    "nodes",
                    false,
                    described(
                        array(scalar(FieldType::String, "")),
                        "Use actual discovered lower kebab-case slash-separated node paths. An empty nodes list selects the Root. No absolute paths or traversal.",
                    ),
                ),
                (
                    "references",
                    false,
                    described(
                        array(reference("ReferenceDto")),
                        "Use declared applicable References of the selected node and legitimate source; do not invent names or traverse outside the Skill.",
                    ),
                ),
            ]),
        ),
        (
            "ReferenceDto".to_owned(),
            object(vec![
                (
                    "node",
                    true,
                    scalar(
                        FieldType::String,
                        "Actual selected node or ancestor; empty for Root.",
                    ),
                ),
                (
                    "name",
                    true,
                    scalar(
                        FieldType::String,
                        "Actual Reference filename declared by that node.",
                    ),
                ),
            ]),
        ),
        (
            "ChildData".to_owned(),
            object(vec![
                ("node", true, scalar(FieldType::String, "")),
                ("name", true, scalar(FieldType::String, "")),
                ("description", true, scalar(FieldType::String, "")),
                ("tags", true, array(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "Diagnostic".to_owned(),
            object(vec![
                ("location", false, nullable(scalar(FieldType::String, ""))),
                ("expected", false, nullable(scalar(FieldType::String, ""))),
                ("hint", false, nullable(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "ErrorData".to_owned(),
            object(vec![
                ("reason", true, scalar(FieldType::String, "")),
                ("message", true, scalar(FieldType::String, "")),
                ("source", false, nullable(scalar(FieldType::String, ""))),
                (
                    "scope",
                    false,
                    nullable(SchemaNode::Branch {
                        alternatives: [
                            crate::FailureScope::SharedBootstrap,
                            crate::FailureScope::RootOrAncestor,
                            crate::FailureScope::Branch,
                        ]
                        .into_iter()
                        .map(|scope| constant(scope.code()))
                        .collect(),
                    }),
                ),
                ("selection", false, nullable(scalar(FieldType::String, ""))),
                ("diagnostic", false, nullable(reference("Diagnostic"))),
            ]),
        ),
        (
            "SourceData".to_owned(),
            object(vec![
                ("source", true, scalar(FieldType::String, "")),
                ("id", true, scalar(FieldType::String, "")),
                ("kind", true, scalar(FieldType::String, "")),
            ]),
        ),
    ])
}

/// Every public contract of the Skill CLI.
pub fn contract_records() -> Vec<ContractRecord> {
    let definitions = definitions();
    vec![
        record(
            "skill-error-response",
            ContractKind::Envelope,
            vec![
                ("status", FieldType::String, true, false, constant("error")),
                (
                    "error",
                    FieldType::Object,
                    true,
                    false,
                    reference("ErrorData"),
                ),
            ],
            &definitions,
        ),
        record(
            RESOLVE_REQUEST,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(RESOLVE_REQUEST),
                ),
                (
                    "selections",
                    FieldType::Array,
                    true,
                    false,
                    described(
                        SchemaNode::Array {
                            items: Box::new(reference("SelectionDto")),
                            min_items: 1,
                        },
                        "Select at least one applicable Skill from the valid installation; no duplicate Skill selections. Resolve validates complete ancestor chains and sources.",
                    ),
                ),
                (
                    "modules",
                    FieldType::Array,
                    false,
                    false,
                    described(
                        array(scalar(FieldType::String, "")),
                        "Use only declared applicable Shared modules, by their actual names.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            DISCOVER_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(DISCOVER_RESPONSE),
                ),
                (
                    "skill",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(FieldType::String, ""),
                        "Use the actual activated Skill name.",
                    ),
                ),
                (
                    "node",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, ""),
                ),
                (
                    "children",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ChildData")),
                ),
                (
                    "failures",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ErrorData")),
                ),
            ],
            &definitions,
        ),
        record(
            RESOLVE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(RESOLVE_RESPONSE),
                ),
                (
                    "sources",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("SourceData")),
                ),
            ],
            &definitions,
        ),
        record(
            SWITCH_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(SWITCH_RESPONSE),
                ),
                (
                    "reused",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "added",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "dropped",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
            ],
            &definitions,
        ),
        record(
            VALIDATE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(VALIDATE_RESPONSE),
                ),
                (
                    "valid",
                    FieldType::Boolean,
                    true,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
                (
                    "checked",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "failures",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ErrorData")),
                ),
            ],
            &definitions,
        ),
    ]
}
