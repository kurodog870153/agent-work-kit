//! On-demand public contract queries. Business validation stays in each domain.

use std::collections::BTreeMap;

use crate::error::{ContractError, ContractResult};
use crate::model::{ArgumentAction, ContractKind, ContractRecord};
use crate::payload::{
    ArgumentDescription, ArgumentValueType, CommandDescriptionData, CommandSummary,
    ContractDescriptionData, ContractIndex, ListData, ScaffoldData,
};
use crate::registry::Registry;
use crate::scaffold;

/// Query scope of a list request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListScope {
    All,
    Commands,
    Contracts,
}

pub fn list(registry: &Registry, scope: ListScope, prefix: Option<&str>) -> ListData {
    let prefix = prefix.unwrap_or("");
    let commands = if scope == ListScope::Contracts {
        Vec::new()
    } else {
        registry
            .commands()
            .filter(|entry| entry.path.starts_with(prefix))
            .map(|entry| CommandSummary {
                command: entry.path.clone(),
                description: entry.node.help.clone(),
            })
            .collect()
    };
    let contracts = if scope == ListScope::Commands {
        Vec::new()
    } else {
        registry
            .contracts()
            .filter(|record| record.description.id.starts_with(prefix))
            .map(|record| ContractIndex {
                contract_id: record.description.id.clone(),
                kind: record.description.kind,
                caller_constructible: record.description.caller_constructible,
            })
            .collect()
    };
    ListData {
        commands,
        contracts,
    }
}

pub fn describe_command(registry: &Registry, path: &str) -> ContractResult<CommandDescriptionData> {
    let entry = registry
        .command(path)
        .ok_or_else(|| ContractError::new("unknown_command", "Unknown command path."))?;
    let node = &entry.node;
    let arguments = node
        .arguments
        .iter()
        .map(|argument| {
            let exclusive_with = node
                .exclusive_groups
                .iter()
                .filter(|group| group.members.iter().any(|member| member == &argument.name))
                .flat_map(|group| group.members.iter())
                .filter(|member| **member != argument.name)
                .cloned()
                .collect();
            ArgumentDescription {
                name: argument.name.clone(),
                flags: argument.flags.clone(),
                required: argument.required,
                value_type: match argument.action {
                    ArgumentAction::SetTrue => ArgumentValueType::Boolean,
                    ArgumentAction::Append => ArgumentValueType::Array,
                    ArgumentAction::Set if argument.nargs_any => ArgumentValueType::Array,
                    ArgumentAction::Set => ArgumentValueType::String,
                },
                choices: argument.choices.clone(),
                exclusive_with,
                help: argument.help.clone(),
            }
        })
        .collect();
    let mut command = crate::clap_tree::build(node);
    command = command.bin_name(path.to_owned());
    let usage = command.render_usage().to_string();
    let subcommands = node
        .children
        .iter()
        .map(|child| CommandSummary {
            command: format!("{path} {}", child.name),
            description: child.help.clone(),
        })
        .collect();
    let response_note = "Success returns status=ok and data; domain errors return status=error and error. Usage errors use stderr and exit code 2. Inspect exit code. Alternate success contracts are selected by their argument flags.";
    Ok(CommandDescriptionData {
        command: path.to_owned(),
        description: node.help.clone(),
        usage,
        arguments,
        exclusive_groups: node.exclusive_groups.clone(),
        preconditions: node.preconditions.clone(),
        side_effects: node.side_effects.clone(),
        subcommands,
        response_note: response_note.to_owned(),
        request_contract: node
            .request_contract
            .as_deref()
            .map(|id| describe_contract(registry, id))
            .transpose()?,
        response_contract: node
            .response_contract
            .as_deref()
            .map(|id| describe_contract(registry, id))
            .transpose()?,
        response_variants: node
            .response_variants
            .iter()
            .map(|(flag, id)| Ok((flag.clone(), describe_contract(registry, id)?)))
            .collect::<ContractResult<BTreeMap<_, _>>>()?,
        error_contract: registry
            .contract(&format!("{}-error-response", registry.domain()))
            .map(|record| describe_contract(registry, &record.description.id))
            .transpose()?,
    })
}

pub fn describe_contract(registry: &Registry, id: &str) -> ContractResult<ContractDescriptionData> {
    let record = registry
        .contract(id)
        .ok_or_else(|| ContractError::new("unknown_contract_id", "Unknown contract ID."))?;
    let fields = record
        .description
        .fields
        .iter()
        .map(|field| (field.name.clone(), field.clone()))
        .collect();
    let examples = registry
        .scenarios(id)
        .into_iter()
        .filter_map(|scenario| {
            registry
                .example(id, scenario)
                .map(|example| (scenario.to_owned(), example.clone()))
        })
        .collect();

    fn collect(
        registry: &Registry,
        record: &ContractRecord,
        root: &str,
        selected: &mut BTreeMap<String, ContractRecord>,
    ) {
        for field in &record.description.fields {
            if let Some(id) = &field.reference
                && id != root
                && !selected.contains_key(id)
                && let Some(target) = registry.contract(id)
            {
                selected.insert(id.clone(), target.clone());
                collect(registry, target, root, selected);
            }
        }
    }
    let mut referenced_contracts = BTreeMap::new();
    collect(registry, record, id, &mut referenced_contracts);
    Ok(ContractDescriptionData {
        contract_id: id.to_owned(),
        kind: record.description.kind,
        caller_constructible: record.description.caller_constructible,
        canonical_order: record.description.canonical_order.clone(),
        fields,
        definitions: record.definitions.clone(),
        referenced_contracts,
        examples,
    })
}

pub fn scaffold_query(
    registry: &Registry,
    id: &str,
    branch_args: &[String],
) -> ContractResult<ScaffoldData> {
    let record = request_record(registry, id)?;
    let mut branches = BTreeMap::new();
    for raw in branch_args {
        let (pointer, variant) = raw.split_once('=').ok_or_else(|| {
            ContractError::new("invalid_branch", "Branch must be <pointer>=<variant>.")
        })?;
        scaffold::decode_pointer(pointer)?;
        if variant.is_empty() {
            return Err(ContractError::new(
                "invalid_branch",
                "Branch variant is empty.",
            ));
        }
        if branches
            .insert(pointer.to_owned(), variant.to_owned())
            .is_some()
        {
            return Err(ContractError::new(
                "duplicate_branch",
                "Duplicate branch selection.",
            ));
        }
    }
    let scaffold = scaffold::derive(record, branches)?;
    Ok(ScaffoldData {
        contract_id: id.to_owned(),
        scaffold: scaffold.value,
        unresolved_paths: scaffold.unresolved_paths,
        selected_branches: scaffold.selected_branches,
    })
}

fn request_record<'a>(registry: &'a Registry, id: &str) -> ContractResult<&'a ContractRecord> {
    let record = registry
        .contract(id)
        .ok_or_else(|| ContractError::new("unknown_contract_id", "Unknown contract ID."))?;
    if record.description.kind == ContractKind::GeneratedRequest {
        return Err(ContractError::new(
            "generated_request_not_caller_constructible",
            "Generated requests must come from their formal prepare flow.",
        ));
    }
    if !record.description.caller_constructible {
        return Err(ContractError::new(
            "contract_scaffold_requires_request",
            "Only caller-constructible requests can be scaffolded.",
        ));
    }
    Ok(record)
}
