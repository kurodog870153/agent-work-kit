//! On-demand public contract queries. Business validation stays in each domain.

use crate::error::{ContractError, ContractResult};
use crate::model::ArgumentAction;
use crate::registry::Registry;

use crate::payload::{
    ArgumentConstraint, ArgumentConstraintType, CommandList, CommandSummary, LeafArgument,
    LeafArgumentType, LeafDescription,
};

pub fn list_commands(registry: &Registry) -> CommandList {
    CommandList {
        commands: registry
            .commands()
            .filter(|entry| entry.node.children.is_empty())
            .map(|entry| CommandSummary {
                command: entry.path.clone(),
                description: entry.node.help.clone(),
            })
            .collect(),
    }
}

pub fn describe_leaf(registry: &Registry, path: &str) -> ContractResult<LeafDescription> {
    let node = &registry
        .command(path)
        .filter(|entry| entry.node.children.is_empty())
        .ok_or_else(|| ContractError::new("unknown_command", "Unknown executable command."))?
        .node;
    let arguments = node
        .arguments
        .iter()
        .map(|argument| LeafArgument {
            name: argument.flags[0].clone(),
            description: argument.help.clone(),
            required: argument.required,
            value_type: match argument.action {
                ArgumentAction::SetTrue => LeafArgumentType::Flag,
                ArgumentAction::Append => LeafArgumentType::Repeatable,
                ArgumentAction::Set => LeafArgumentType::String,
            },
            choices: argument.choices.clone(),
            default: argument.default.clone(),
        })
        .collect();
    let constraints = node
        .exclusive_groups
        .iter()
        .map(|group| ArgumentConstraint {
            arguments: group
                .members
                .iter()
                .map(|member| format!("--{member}"))
                .collect(),
            description: if group.required {
                "Supply exactly one of these arguments."
            } else {
                "Supply at most one of these arguments."
            }
            .to_owned(),
            kind: Some(if group.required {
                ArgumentConstraintType::ExactlyOne
            } else {
                ArgumentConstraintType::AtMostOne
            }),
        })
        .chain(node.constraints.iter().cloned())
        .collect();
    Ok(LeafDescription {
        command: path.to_owned(),
        description: node.help.clone(),
        read_only: node.read_only,
        arguments,
        constraints,
        preconditions: node.preconditions.clone(),
        side_effects: (!node.read_only)
            .then(|| node.side_effects.clone())
            .into_iter()
            .collect(),
        request_contract: node.request_contract.clone(),
        response_contract: node.response_contract.clone(),
    })
}
