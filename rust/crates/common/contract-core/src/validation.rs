//! Structural validation of a domain registry.

use std::collections::BTreeSet;

use crate::error::{ContractError, ContractResult};
use crate::model::{
    ArgumentAction, ContractKind, ContractRecord, ContractValue, FieldType, SchemaNode,
};
use crate::registry::Registry;

fn fail(reason: &'static str, message: impl Into<String>) -> ContractError {
    ContractError::new(reason, message)
}

// The field summary must agree with its actual schema. Only resolve aliases at
// the current value boundary; recursion through an object or array is legal.
fn schema_shape(
    schema: &SchemaNode,
    record: &ContractRecord,
    visiting: &mut BTreeSet<String>,
) -> ContractResult<Option<(BTreeSet<FieldType>, bool)>> {
    let shape = |field_type| Some((BTreeSet::from([field_type]), false));
    Ok(match schema {
        SchemaNode::Reference { reference } => {
            if !visiting.insert(reference.clone()) {
                return Err(fail(
                    "cyclic_schema_alias",
                    format!("Cyclic schema alias: {reference}"),
                ));
            }
            let target = record.definitions.get(reference).ok_or_else(|| {
                fail(
                    "missing_schema_definition",
                    format!("Unknown definition: {reference}"),
                )
            })?;
            let result = schema_shape(target, record, visiting)?;
            visiting.remove(reference);
            result
        }
        SchemaNode::Constant { value } => match value {
            ContractValue::Null => Some((BTreeSet::new(), true)),
            ContractValue::String(_) => shape(FieldType::String),
            ContractValue::Boolean(_) => shape(FieldType::Boolean),
            ContractValue::Integer(_) => shape(FieldType::Integer),
            ContractValue::Number(_) => shape(FieldType::Number),
            ContractValue::Array(_) => shape(FieldType::Array),
            ContractValue::Object(_) => shape(FieldType::Object),
        },
        SchemaNode::Scalar { field_type, .. } => shape(*field_type),
        SchemaNode::Object { .. } | SchemaNode::Map { .. } => shape(FieldType::Object),
        SchemaNode::Array { .. } => shape(FieldType::Array),
        SchemaNode::Nullable { schema } => {
            schema_shape(schema, record, visiting)?.map(|(types, _)| (types, true))
        }
        SchemaNode::Described { schema, .. } => schema_shape(schema, record, visiting)?,
        SchemaNode::Branch { alternatives } => {
            let mut types = BTreeSet::new();
            let mut nullable = false;
            for alternative in alternatives {
                let Some((inner, accepts_null)) = schema_shape(alternative, record, visiting)?
                else {
                    return Ok(None);
                };
                types.extend(inner);
                nullable |= accepts_null;
            }
            Some((types, nullable))
        }
        SchemaNode::Open => None,
    })
}

/// Validate one contract record in isolation from its siblings.
///
/// Cross-record checks (references, command links) live in [`validate`].
pub fn validate_contract(record: &ContractRecord) -> ContractResult<()> {
    let description = &record.description;
    let id = &description.id;
    if id.is_empty() {
        return Err(fail("empty_contract_id", "Contract ID must not be empty."));
    }
    if description.caller_constructible && description.kind != ContractKind::SemanticRequest {
        return Err(fail(
            "caller_constructible_requires_request",
            format!("Only semantic requests are caller constructible: {id}"),
        ));
    }
    if description.kind == ContractKind::GeneratedRequest && description.caller_constructible {
        return Err(fail(
            "generated_request_not_caller_constructible",
            format!("Generated request must not be caller constructible: {id}"),
        ));
    }

    let required: BTreeSet<&str> = description.required.iter().map(String::as_str).collect();
    let optional: BTreeSet<&str> = description.optional.iter().map(String::as_str).collect();
    if !required.is_disjoint(&optional) {
        return Err(fail(
            "field_presence_conflict",
            format!("Required and optional fields overlap: {id}"),
        ));
    }

    let mut names = BTreeSet::new();
    for field in &description.fields {
        if field.name.is_empty() {
            return Err(fail("empty_field_name", format!("Empty field name: {id}")));
        }
        if !names.insert(field.name.as_str()) {
            return Err(fail(
                "duplicate_field",
                format!("Duplicate field: {id}/{}", field.name),
            ));
        }
        if required.contains(field.name.as_str()) == optional.contains(field.name.as_str()) {
            return Err(fail(
                "field_presence_mismatch",
                format!(
                    "Field must be exactly required or optional: {id}/{}",
                    field.name
                ),
            ));
        }
        if field.required != required.contains(field.name.as_str()) {
            return Err(fail(
                "field_presence_mismatch",
                format!(
                    "Field presence flag disagrees with list: {id}/{}",
                    field.name
                ),
            ));
        }
        if field.constant.is_some() && field.schema.is_some() {
            return Err(fail(
                "ambiguous_field_constraint",
                format!(
                    "Field declares both constant and schema: {id}/{}",
                    field.name
                ),
            ));
        }
        if let Some(constant) = &field.constant
            && ((matches!(constant, ContractValue::Null) && !field.nullable)
                || (!matches!(constant, ContractValue::Null)
                    && !type_matches(field.field_type, constant)))
        {
            return Err(fail(
                "field_type_mismatch",
                format!("Constant conflicts with field type: {id}/{}", field.name),
            ));
        }
        if let Some(schema) = &field.schema {
            validate_schema(schema, record, &field.name)?;
            if let Some((types, nullable)) = schema_shape(schema, record, &mut BTreeSet::new())? {
                if types.iter().any(|kind| {
                    *kind != field.field_type
                        && !(field.field_type == FieldType::Number && *kind == FieldType::Integer)
                }) {
                    return Err(fail(
                        "field_type_mismatch",
                        format!("Schema conflicts with field type: {id}/{}", field.name),
                    ));
                }
                if nullable != field.nullable {
                    return Err(fail(
                        "field_nullability_mismatch",
                        format!(
                            "Schema conflicts with field nullability: {id}/{}",
                            field.name
                        ),
                    ));
                }
            }
        }
    }

    for (name, schema) in &record.definitions {
        validate_schema(schema, record, name)?;
        let _ = schema_shape(schema, record, &mut BTreeSet::new())?;
    }

    let declared: BTreeSet<&str> = required.union(&optional).copied().collect();
    if names != declared {
        return Err(fail(
            "field_presence_mismatch",
            format!("Field list disagrees with required/optional: {id}"),
        ));
    }

    let order: BTreeSet<&str> = description
        .canonical_order
        .iter()
        .map(String::as_str)
        .collect();
    if description.canonical_order.len() != names.len() || order != names {
        return Err(fail(
            "canonical_order_mismatch",
            format!("Canonical order must list every field exactly once: {id}"),
        ));
    }
    Ok(())
}

fn validate_schema(
    schema: &SchemaNode,
    record: &ContractRecord,
    field: &str,
) -> ContractResult<()> {
    match schema {
        SchemaNode::Reference { reference } => {
            if !record.definitions.contains_key(reference) {
                return Err(fail(
                    "missing_schema_definition",
                    format!(
                        "Unknown definition {reference} for {}/{}",
                        record.description.id, field
                    ),
                ));
            }
        }
        SchemaNode::Constant { .. } | SchemaNode::Scalar { .. } | SchemaNode::Open => {}
        SchemaNode::Nullable { schema } | SchemaNode::Described { schema, .. } => {
            validate_schema(schema, record, field)?;
        }
        SchemaNode::Object {
            required,
            properties,
            discriminator,
        } => {
            let mut seen = BTreeSet::new();
            for name in required {
                if !seen.insert(name) {
                    return Err(fail(
                        "duplicate_required_property",
                        format!(
                            "Duplicate required property {name} for {}/{}",
                            record.description.id, field
                        ),
                    ));
                }
                if !properties.contains_key(name) {
                    return Err(fail(
                        "missing_schema_property",
                        format!(
                            "Required property {name} is not declared for {}/{}",
                            record.description.id, field
                        ),
                    ));
                }
            }
            for property in properties.values() {
                validate_schema(property, record, field)?;
            }
            if let Some(discriminator) = discriminator {
                for reference in discriminator.mapping.values() {
                    if !record.definitions.contains_key(reference) {
                        return Err(fail(
                            "missing_schema_definition",
                            format!(
                                "Unknown discriminator target {reference} for {}/{}",
                                record.description.id, field
                            ),
                        ));
                    }
                }
            }
        }
        SchemaNode::Array { items, .. } => validate_schema(items, record, field)?,
        SchemaNode::Map { values } => validate_schema(values, record, field)?,
        SchemaNode::Branch { alternatives } => {
            if alternatives.is_empty() {
                return Err(fail(
                    "empty_branch",
                    format!(
                        "Branch has no alternatives for {}/{}",
                        record.description.id, field
                    ),
                ));
            }
            for alternative in alternatives {
                validate_schema(alternative, record, field)?;
            }
        }
    }
    Ok(())
}

fn validate_command(registry: &Registry, path: &str) -> ContractResult<()> {
    let entry = registry
        .command(path)
        .ok_or_else(|| fail("unknown_command", format!("Unknown command: {path}")))?;
    let node = &entry.node;
    if node.name.is_empty() || node.name.contains(char::is_whitespace) {
        return Err(fail(
            "invalid_command_name",
            format!("Invalid command name at {path}"),
        ));
    }
    let mut names = BTreeSet::new();
    let mut flags = BTreeSet::new();
    for argument in &node.arguments {
        if !names.insert(argument.name.as_str()) {
            return Err(fail(
                "duplicate_argument",
                format!("Duplicate argument {path}: {}", argument.name),
            ));
        }
        if argument.action == ArgumentAction::Set && argument.flags.is_empty() {
            return Err(fail(
                "missing_argument_flag",
                format!("Value argument has no flag {path}: {}", argument.name),
            ));
        }
        for flag in &argument.flags {
            if !flags.insert(flag.as_str()) {
                return Err(fail(
                    "duplicate_flag",
                    format!("Duplicate flag {path}: {flag}"),
                ));
            }
        }
        if argument.action == ArgumentAction::SetTrue && argument.nargs_any {
            return Err(fail(
                "invalid_argument_action",
                format!("Boolean flag cannot accept any number of values: {path}"),
            ));
        }
        if argument.nargs_any && argument.action != ArgumentAction::Append {
            return Err(fail(
                "invalid_argument_action",
                format!("Only append arguments accept any number of values: {path}"),
            ));
        }
    }
    for group in &node.exclusive_groups {
        if group.members.len() < 2 {
            return Err(fail(
                "invalid_exclusive_group",
                format!("Exclusive group needs at least two members: {path}"),
            ));
        }
        for member in &group.members {
            if !names.contains(member.as_str()) {
                return Err(fail(
                    "unknown_group_member",
                    format!("Unknown exclusive group member {path}: {member}"),
                ));
            }
        }
    }
    for (flag, id) in &node.response_variants {
        if !flags.contains(flag.as_str()) || registry.contract(id).is_none() {
            return Err(fail(
                "invalid_response_variant",
                format!("Invalid response variant {path}: {flag}"),
            ));
        }
    }
    for link in [&node.request_contract, &node.response_contract] {
        if let Some(id) = link
            && registry.contract(id).is_none()
        {
            return Err(fail(
                "missing_command_contract",
                format!("Command links unknown contract {path}: {id}"),
            ));
        }
    }
    Ok(())
}

fn type_matches(field_type: FieldType, value: &ContractValue) -> bool {
    matches!(
        (field_type, value),
        (FieldType::String, ContractValue::String(_))
            | (FieldType::Integer, ContractValue::Integer(_))
            | (
                FieldType::Number,
                ContractValue::Integer(_) | ContractValue::Number(_)
            )
            | (FieldType::Boolean, ContractValue::Boolean(_))
            | (FieldType::Array, ContractValue::Array(_))
            | (FieldType::Object, ContractValue::Object(_))
    )
}

fn schema_matches(
    node: &SchemaNode,
    record: &ContractRecord,
    value: &ContractValue,
    depth: usize,
) -> bool {
    if depth > 64 {
        return false;
    }
    match node {
        SchemaNode::Reference { reference } => record
            .definitions
            .get(reference)
            .is_some_and(|node| schema_matches(node, record, value, depth + 1)),
        SchemaNode::Constant { value: expected } => expected == value,
        SchemaNode::Scalar { field_type, .. } => type_matches(*field_type, value),
        SchemaNode::Nullable { schema } => {
            matches!(value, ContractValue::Null) || schema_matches(schema, record, value, depth + 1)
        }
        SchemaNode::Described { schema, .. } => schema_matches(schema, record, value, depth + 1),
        SchemaNode::Array { items, min_items } => match value {
            ContractValue::Array(values) => {
                values.len() as u64 >= *min_items
                    && values
                        .iter()
                        .all(|value| schema_matches(items, record, value, depth + 1))
            }
            _ => false,
        },
        SchemaNode::Map { values: schema } => match value {
            ContractValue::Object(values) => values
                .values()
                .all(|value| schema_matches(schema, record, value, depth + 1)),
            _ => false,
        },
        SchemaNode::Branch { alternatives } => alternatives
            .iter()
            .any(|node| schema_matches(node, record, value, depth + 1)),
        SchemaNode::Object {
            required,
            properties,
            discriminator,
        } => {
            let ContractValue::Object(values) = value else {
                return false;
            };
            if let Some(discriminator) = discriminator {
                return values
                    .get(&discriminator.property)
                    .and_then(ContractValue::as_str)
                    .and_then(|variant| discriminator.mapping.get(variant))
                    .and_then(|reference| record.definitions.get(reference))
                    .is_some_and(|node| schema_matches(node, record, value, depth + 1));
            }
            required.iter().all(|name| values.contains_key(name))
                && values.iter().all(|(name, value)| {
                    properties
                        .get(name)
                        .is_some_and(|node| schema_matches(node, record, value, depth + 1))
                })
        }
        SchemaNode::Open => true,
    }
}

fn example_matches(
    registry: &Registry,
    record: &ContractRecord,
    example: &ContractValue,
    depth: usize,
) -> bool {
    if depth > 64 {
        return false;
    }
    let ContractValue::Object(values) = example else {
        return false;
    };
    record
        .description
        .required
        .iter()
        .all(|name| values.contains_key(name))
        && values.iter().all(|(name, value)| {
            let Some(field) = record
                .description
                .fields
                .iter()
                .find(|field| &field.name == name)
            else {
                return false;
            };
            if matches!(value, ContractValue::Null) {
                return field.nullable;
            }
            if !type_matches(field.field_type, value) {
                return false;
            }
            if let Some(constant) = &field.constant
                && constant != value
            {
                return false;
            }
            if let Some(schema) = &field.schema
                && !schema_matches(schema, record, value, depth + 1)
            {
                return false;
            }
            if let Some(reference) = &field.reference {
                return registry
                    .contract(reference)
                    .is_some_and(|target| example_matches(registry, target, value, depth + 1));
            }
            true
        })
}

/// Check the declared wire structure of a request or response in a test or
/// contract consumer. This is not domain validation or operation authorization.
pub fn validate_value(registry: &Registry, id: &str, value: &ContractValue) -> ContractResult<()> {
    let record = registry
        .contract(id)
        .ok_or_else(|| fail("unknown_contract_id", format!("Unknown contract ID: {id}")))?;
    if !example_matches(registry, record, value, 0) {
        return Err(fail(
            "contract_value_mismatch",
            format!("Value does not match the declared structure: {id}"),
        ));
    }
    Ok(())
}

/// Validate the whole registry: every contract, every command and every link.
pub fn validate(registry: &Registry) -> ContractResult<()> {
    let mut ids = BTreeSet::new();
    for contract in registry.contracts() {
        validate_contract(contract)?;
        ids.insert(contract.description.id.as_str());
    }
    for contract in registry.contracts() {
        let description = &contract.description;
        for field in &description.fields {
            if let Some(reference) = &field.reference
                && !ids.contains(reference.as_str())
            {
                return Err(fail(
                    "missing_contract_reference",
                    format!("Unknown contract reference {}: {reference}", description.id),
                ));
            }
            if field.reference.is_some() && field.field_type != FieldType::Object {
                return Err(fail(
                    "invalid_contract_reference",
                    format!(
                        "Only object fields may reference another contract: {}/{}",
                        description.id, field.name
                    ),
                ));
            }
        }
    }
    let paths: Vec<String> = registry
        .commands()
        .map(|entry| entry.path.clone())
        .collect();
    for path in paths {
        validate_command(registry, &path)?;
    }
    for (id, scenarios) in registry.examples_index() {
        if !ids.contains(id.as_str()) {
            return Err(fail(
                "example_unknown_contract",
                format!("Example references unknown contract: {id}"),
            ));
        }
        let record = registry
            .contract(id)
            .expect("validated contract identifier");
        for (scenario, example) in scenarios {
            if scenario.is_empty() {
                return Err(fail("empty_scenario", format!("Empty scenario: {id}")));
            }
            if example.valid && !example_matches(registry, record, &example.example, 0) {
                return Err(fail(
                    "invalid_contract_example",
                    format!(
                        "Declared valid example does not match its structural contract: {id}/{scenario}"
                    ),
                ));
            }
        }
    }
    Ok(())
}
