//! Registry consistency and generated standard schema validation.
use crate::model::{ArgumentAction, ContractKind, ContractRecord, ContractValue};
use crate::registry::Registry;
use crate::{ContractError, ContractResult};
use std::collections::BTreeSet;

fn fail(reason: &'static str, message: impl Into<String>) -> ContractError {
    ContractError::new(reason, message)
}

pub fn validate_contract(record: &ContractRecord) -> ContractResult<()> {
    if record.description.id.is_empty() {
        return Err(fail("empty_contract_id", "Contract ID must not be empty."));
    }
    if record.description.caller_constructible
        && record.description.kind != ContractKind::SemanticRequest
    {
        return Err(fail(
            "caller_constructible_requires_request",
            "Only semantic requests are caller constructible.",
        ));
    }
    record.schema.validate_structure()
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

pub fn validate_value(registry: &Registry, id: &str, value: &ContractValue) -> ContractResult<()> {
    let record = registry
        .contract(id)
        .ok_or_else(|| fail("unknown_contract_id", "Unknown contract ID."))?;
    if !record.schema.matches(value) {
        return Err(fail(
            "contract_value_mismatch",
            format!("Value does not match the declared structure: {id}"),
        ));
    }
    Ok(())
}

pub fn validate(registry: &Registry) -> ContractResult<()> {
    for record in registry.contracts() {
        validate_contract(record)?;
    }
    for entry in registry.commands() {
        validate_command(registry, &entry.path)?;
    }
    for (id, scenarios) in registry.examples_index() {
        let record = registry.contract(id).ok_or_else(|| {
            fail(
                "example_unknown_contract",
                format!("Unknown contract: {id}"),
            )
        })?;
        for (scenario, example) in scenarios {
            if scenario.is_empty() {
                return Err(fail("empty_scenario", "Empty scenario name."));
            }
            if example.valid && !record.schema.matches(&example.example) {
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
