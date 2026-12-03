//! Skill CLI command tree: names, arguments, Help text and the request and
//! response contract each command references.

use contract_core::model::{ArgumentAction, CommandArgument, CommandNode, ExclusiveGroup};
use contract_core::payload::{
    COMMAND_DESCRIPTION_RESPONSE, CONTRACT_DESCRIPTION_RESPONSE, LIST_RESPONSE, SCAFFOLD_RESPONSE,
    query_contract_records,
};
use contract_core::{ContractResult, DomainResources, Registry};
use skill_model::{
    DISCOVER_RESPONSE, DOMAIN, RESOLVE_REQUEST, RESOLVE_RESPONSE, SWITCH_RESPONSE,
    VALIDATE_RESPONSE, contract_examples, contract_records,
};

fn argument(name: &str, required: bool, help: &str) -> CommandArgument {
    CommandArgument {
        name: name.to_owned(),
        flags: vec![format!("--{name}")],
        required,
        action: ArgumentAction::Set,
        choices: Vec::new(),
        nargs_any: false,
        help: help.to_owned(),
    }
}

fn command(name: &str, help: &str, arguments: Vec<CommandArgument>) -> CommandNode {
    CommandNode {
        name: name.to_owned(),
        help: help.to_owned(),
        arguments,
        exclusive_groups: Vec::new(),
        children: Vec::new(),
        request_contract: None,
        response_contract: None,
        response_variants: Default::default(),
        preconditions: Vec::new(),
        side_effects: "No formal data write.".to_owned(),
    }
}

fn commands() -> CommandNode {
    let install = || {
        argument(
            "install",
            true,
            "Installation root holding shared and Skill directories.",
        )
    };
    let mut discover = command(
        "discover",
        "List the direct children of one instruction node.",
        vec![
            install(),
            argument(
                "skill",
                true,
                "Actual activated Skill name in lower kebab-case.",
            ),
            argument(
                "node",
                false,
                "Actual slash-separated lower kebab-case parent node path; the Root when omitted.",
            ),
        ],
    );
    discover.response_contract = Some(DISCOVER_RESPONSE.to_owned());
    discover.preconditions.push(
        "Use the actual installation root, activated Skill and applicable parent node.".to_owned(),
    );
    let mut resolve = command(
        "resolve",
        "Validate a complete candidate set and list its sources.",
        vec![
            install(),
            argument(
                "request",
                true,
                "Request file path, or - for standard input.",
            ),
        ],
    );
    resolve.request_contract = Some(RESOLVE_REQUEST.to_owned());
    resolve.response_contract = Some(RESOLVE_RESPONSE.to_owned());
    resolve.preconditions.push("Use the complete selected candidate from the same legitimate installation; the request is JSON.".to_owned());
    let mut switch = command(
        "switch",
        "Validate both candidates and plan the incremental replacement.",
        vec![
            install(),
            argument("active", true, "Request file of the active set."),
            argument("next", true, "Request file of the next set."),
        ],
    );
    switch.request_contract = Some(RESOLVE_REQUEST.to_owned());
    switch.response_contract = Some(SWITCH_RESPONSE.to_owned());
    switch.preconditions.push("Supply two request files of the skill-resolve-request contract: actual active and complete next selections.".to_owned());
    let mut validate = command(
        "validate",
        "Validate every source of an installation.",
        vec![install()],
    );
    validate.response_contract = Some(VALIDATE_RESPONSE.to_owned());
    validate.preconditions.push(
        "Use the actual installation root; a response with valid=false has a nonzero exit code."
            .to_owned(),
    );

    let mut scope = argument("scope", false, "Entries to list; all when omitted.");
    scope.choices = ["all", "commands", "contracts"].map(str::to_owned).into();
    let list = command(
        "list",
        "List commands and contracts of this CLI.",
        vec![
            scope,
            argument("prefix", false, "Keep entries starting with this text."),
        ],
    );
    let mut describe = command(
        "describe",
        "Describe one command or contract completely.",
        vec![
            argument("command", false, "Command path, such as \"skill resolve\"."),
            argument("contract", false, "Contract identifier."),
        ],
    );
    describe.exclusive_groups = vec![ExclusiveGroup {
        members: vec!["command".to_owned(), "contract".to_owned()],
        required: true,
    }];
    let mut branch = argument("branch", false, "Branch selection as <pointer>=<variant>.");
    branch.action = ArgumentAction::Append;
    let scaffold = command(
        "scaffold",
        "Derive the structural scaffold of a request contract.",
        vec![argument("contract", true, "Contract identifier."), branch],
    );
    let mut root = command("skill", "Runtime skill instruction resolver.", Vec::new());
    root.children = vec![
        discover, resolve, switch, validate, list, describe, scaffold,
    ];
    for child in &mut root.children {
        match child.name.as_str() {
            "list" => child.response_contract = Some(LIST_RESPONSE.to_owned()),
            "describe" => {
                child.response_contract = Some(COMMAND_DESCRIPTION_RESPONSE.to_owned());
                child.response_variants.insert(
                    "--contract".to_owned(),
                    CONTRACT_DESCRIPTION_RESPONSE.to_owned(),
                );
            }
            "scaffold" => {
                child.response_contract = Some(SCAFFOLD_RESPONSE.to_owned());
                child.preconditions.push("Use a caller-constructible contract; unresolved paths are not business values.".to_owned());
            }
            _ => {}
        }
    }
    root
}

/// Assemble and structurally validate the Skill CLI registry.
pub fn registry() -> ContractResult<Registry> {
    Registry::build(DomainResources {
        domain: DOMAIN.to_owned(),
        root_commands: vec![commands()],
        contracts: contract_records()?
            .into_iter()
            .chain(query_contract_records()?)
            .collect(),
        examples: contract_examples(),
    })
}
