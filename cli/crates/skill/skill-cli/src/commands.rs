//! Skill CLI command tree: names, arguments, Help text and the request and
//! response contract each command references.

use contract_core::model::{
    ArgumentAction, CommandArgument, CommandNode, ContractLink, ExclusiveGroup,
};
use contract_core::payload::{CommandList, LeafDescription};
use contract_core::{ContractResult, DomainResources, Registry};

fn argument(name: &str, required: bool, help: &str) -> CommandArgument {
    CommandArgument {
        name: name.to_owned(),
        flags: vec![format!("--{name}")],
        required,
        action: ArgumentAction::Set,
        choices: Vec::new(),
        default: None,
        help: help.to_owned(),
    }
}

fn command(name: &str, help: &str, arguments: Vec<CommandArgument>) -> CommandNode {
    CommandNode {
        read_only: true,
        name: name.to_owned(),
        help: help.to_owned(),
        arguments,
        exclusive_groups: Vec::new(),
        constraints: Vec::new(),
        children: Vec::new(),
        request_contract: None,
        response_contract: None,
        preconditions: Vec::new(),
        side_effects: "No formal data write.".to_owned(),
    }
}

fn commands(links: &mut Vec<ContractLink>) -> CommandNode {
    let mut bind = |link: ContractLink| {
        links.push(link);
        link.id.to_owned()
    };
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
            {
                let mut node = argument(
                    "node",
                    false,
                    "Actual slash-separated lower kebab-case parent node path; empty at the Root.",
                );
                node.default = Some(String::new());
                node
            },
        ],
    );
    discover.response_contract = Some(bind(ContractLink::of::<skill_model::DiscoverData>()));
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
    resolve.request_contract = Some(bind(ContractLink::of::<skill_model::RequestDto>()));
    resolve.response_contract = Some(bind(ContractLink::of::<skill_model::ResolveData>()));
    resolve.preconditions.push("Use the complete selected candidate from the same legitimate installation; the request is JSON.".to_owned());
    let mut switch = command(
        "switch",
        "Validate the next candidate; plan an incremental replacement or a full context reset when old sources are invalid.",
        vec![
            install(),
            argument(
                "active",
                true,
                "The actual active selection as a skill-resolve-request file, or - for standard input (only one of --active and --next may use -).",
            ),
            argument(
                "next",
                true,
                "The complete next selection as a skill-resolve-request file, or - for standard input (only one of --active and --next may use -).",
            ),
        ],
    );
    switch.request_contract = Some(bind(ContractLink::of::<skill_model::RequestDto>()));
    switch.response_contract = Some(bind(ContractLink::of::<skill_model::SwitchData>()));
    switch.preconditions.push("Supply two skill-resolve-request inputs: actual active and complete next selections. At least one must be a file.".to_owned());
    switch.preconditions.push("If reset is true, discard the entire old context and load added in order; never reuse old bodies. The Host must check applicability, semantic compatibility and operation authorization.".to_owned());
    let mut validate = command(
        "validate",
        "Validate every source of an installation.",
        vec![install()],
    );
    validate.response_contract = Some(bind(ContractLink::of::<skill_model::ValidateData>()));
    validate.preconditions.push(
        "Use the actual installation root; a response with valid=false has a nonzero exit code."
            .to_owned(),
    );

    let mut list = command(
        "list",
        "List the executable commands of this CLI.",
        Vec::new(),
    );
    list.response_contract = Some(bind(ContractLink::of::<CommandList>()));
    let mut describe = command(
        "describe",
        "Describe a command, data contract or object by identifier.",
        vec![
            argument("command", false, "Command path, such as \"skill resolve\"."),
            argument("contract", false, "Contract identifier."),
            argument("object", false, "Object identifier from discovery."),
        ],
    );
    describe.exclusive_groups = vec![ExclusiveGroup {
        members: vec![
            "command".to_owned(),
            "contract".to_owned(),
            "object".to_owned(),
        ],
        required: true,
    }];
    let mut root = command("skill", "Runtime skill instruction resolver.", Vec::new());
    root.children = vec![discover, resolve, switch, validate, list, describe];
    root
}

/// Assemble and structurally validate the Skill CLI registry.
pub fn registry() -> ContractResult<Registry> {
    let mut links = vec![
        ContractLink::of::<skill_model::ErrorData>(),
        ContractLink::of::<LeafDescription>(),
    ];
    let root = commands(&mut links);
    Registry::build(DomainResources {
        root_commands: vec![root],
        contracts: ContractLink::collect(links)?,
    })
}
