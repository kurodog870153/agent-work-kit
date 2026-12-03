//! Work CLI command tree: names, arguments, Help text and the request and
//! response contract each command references.

use contract_core::model::{ArgumentAction, CommandArgument, CommandNode, ExclusiveGroup};
use contract_core::payload::{
    COMMAND_DESCRIPTION_RESPONSE, CONTRACT_DESCRIPTION_RESPONSE, LIST_RESPONSE, SCAFFOLD_RESPONSE,
    query_contract_records,
};
use contract_core::{ContractResult, DomainResources, Registry};
use work_model::{
    APPLY_REQUEST_SCHEMA, CORRECTION_PREVIEW_RESPONSE, DISCUSSION_CREATE_SCHEMA,
    DISCUSSION_ROUND_SCHEMA, DOMAIN, DRAFT_REQUEST_SCHEMA, EXECUTION_RECORD_SCHEMA,
    REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, STATUS_RESPONSE, TASK_ACCEPTANCE_RECORD_SCHEMA,
    TASK_COMPLETE_SCHEMA, TASK_PREVIEW_APPLY_RESPONSE, TASK_PREVIEW_APPLY_SCHEMA,
    TASK_PREVIEW_SAVE_RESPONSE, TASK_PREVIEW_SAVE_SCHEMA, WRITE_RESPONSE, contract_examples,
    contract_records,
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

fn root_argument() -> CommandArgument {
    argument("root", true, "Work data root directory.")
}

fn request_argument() -> CommandArgument {
    argument(
        "request",
        true,
        "Request file path, or - for standard input.",
    )
}

fn leaf(
    name: &str,
    help: &str,
    arguments: Vec<CommandArgument>,
    request: Option<&str>,
    response: &str,
) -> CommandNode {
    let mut node = command(name, help, arguments);
    node.request_contract = request.map(str::to_owned);
    node.response_contract = Some(response.to_owned());
    let (preconditions, side_effects) = match request {
        Some(work_model::RECORD_REPAIR_REQUEST) => (
            "Use the current record schema and an envelope with optional old digest; single-record checks do not validate actual history or approval.",
            "No store or filesystem writes; return data only.",
        ),
        Some(DISCUSSION_CREATE_SCHEMA) => (
            "Use a new Discussion ID and at least one non-blank original request with unique IDs.",
            "Publish a Discussion version.",
        ),
        Some(DISCUSSION_ROUND_SCHEMA) => (
            "Read current Discussion and exact version. Answer an actual unanswered question; text and request_id are mutually exclusive, and at least one of option_id, text or request_id is required. Use unique item changes and exact round evidence. Reopen a closed Discussion first; close only when all questions, pending items and requests are resolved.",
            "Append one Discussion version.",
        ),
        Some(DRAFT_REQUEST_SCHEMA) => (
            "Target an actual published record version.",
            "Read and produce a Correction candidate; no formal record write.",
        ),
        Some(APPLY_REQUEST_SCHEMA) => (
            "Review correction preview and use its exact candidate and reviewed version with independent approval.",
            "Publish a Correction.",
        ),
        Some(TASK_PREVIEW_SAVE_SCHEMA) => (
            "Provide Drafts and the exact previous digest or absence; review the saved canonical Preview before independent approval.",
            "Save or replace a working Preview, not formal TASK history.",
        ),
        Some(TASK_PREVIEW_APPLY_SCHEMA) => (
            "Review the saved Preview and obtain approval for its exact digest; dependencies must still be compatible.",
            "Publish TASK versions; clean up Preview only after full success.",
        ),
        Some(TASK_COMPLETE_SCHEMA) => (
            "Read the exact TASK version, current passing Criteria and required prerequisite results.",
            "Publish TASK completion.",
        ),
        Some(EXECUTION_RECORD_SCHEMA) => (
            "Use actual TASK version, execution result and expected version or absence.",
            "Publish Execution or append Attempt.",
        ),
        Some(TASK_ACCEPTANCE_RECORD_SCHEMA) => (
            "Use the actual current TASK version and at least one conclusion on a distinct existing criterion; use non-blank evidence and actual completed prerequisite versions.",
            "Publish TASK Acceptance conclusions.",
        ),
        Some(REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA) => (
            "Use the actual Discussion version, effective scope, non-blank evidence and distinct actual TASK references where applicable.",
            "Publish Requirement Acceptance conclusion.",
        ),
        _ => (
            "Use the actual Work data root and existing IDs or versions where required.",
            "Read only; no formal record write.",
        ),
    };
    node.preconditions.push(preconditions.to_owned());
    node.side_effects = side_effects.to_owned();
    node
}

fn group(name: &str, help: &str, children: Vec<CommandNode>) -> CommandNode {
    let mut node = command(name, help, Vec::new());
    node.children = children;
    node
}

fn commands() -> ContractResult<CommandNode> {
    let mut scope = argument("scope", false, "Entries to list; all when omitted.");
    scope.choices = ["all", "commands", "contracts"].map(str::to_owned).into();
    let mut branch = argument("branch", false, "Branch selection as <pointer>=<variant>.");
    branch.action = ArgumentAction::Append;

    let mut root = command("work", "Work formal record manager.", Vec::new());
    root.children = vec![
        group(
            "record",
            "Validate and seal a single current formal record without a store.",
            vec![
                leaf(
                    "validate",
                    "Check current record rules and report digest status.",
                    vec![request_argument()],
                    Some(work_model::RECORD_REPAIR_REQUEST),
                    work_model::RECORD_VALIDATE_RESPONSE,
                ),
                leaf(
                    "seal",
                    "Validate and return a complete envelope with a regenerated integrity digest.",
                    vec![request_argument()],
                    Some(work_model::RECORD_REPAIR_REQUEST),
                    work_model::RECORD_SEAL_RESPONSE,
                ),
            ],
        ),
        group(
            "discussion",
            "Requirement discussion records.",
            vec![
                leaf(
                    "create",
                    "Open a Discussion from the original request.",
                    vec![root_argument(), request_argument()],
                    Some(DISCUSSION_CREATE_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "round",
                    "Record one round as a new Discussion version.",
                    vec![root_argument(), request_argument()],
                    Some(DISCUSSION_ROUND_SCHEMA),
                    WRITE_RESPONSE,
                ),
            ],
        ),
        group(
            "correction",
            "Additive fixes of published records.",
            vec![
                leaf(
                    "preview",
                    "Build the candidate to review; writes nothing.",
                    vec![root_argument(), request_argument()],
                    Some(DRAFT_REQUEST_SCHEMA),
                    CORRECTION_PREVIEW_RESPONSE,
                ),
                leaf(
                    "apply",
                    "Save a Correction bound to the reviewed candidate.",
                    vec![root_argument(), request_argument()],
                    Some(APPLY_REQUEST_SCHEMA),
                    WRITE_RESPONSE,
                ),
            ],
        ),
        group(
            "task",
            "TASK records: goal, requirements, constraints, decisions and acceptance criteria.",
            vec![leaf(
                "complete",
                "Complete a TASK once every required criterion has a passing conclusion.",
                vec![root_argument(), request_argument()],
                Some(TASK_COMPLETE_SCHEMA),
                WRITE_RESPONSE,
            )],
        ),
        group(
            "task-preview",
            "Non-formal TASK candidates for independent review and approval.",
            vec![
                leaf(
                    "list",
                    "List working Preview IDs and available fields.",
                    vec![root_argument()],
                    None,
                    work_model::RECORD_LIST_RESPONSE,
                ),
                leaf(
                    "get",
                    "Read selected Preview fields; all means stored fields only.",
                    vec![
                        root_argument(),
                        argument("ids", true, "Comma-separated Preview IDs, or all alone."),
                        argument(
                            "fields",
                            true,
                            "Comma-separated Field Paths, all (stored only), or derived.",
                        ),
                        {
                            let mut select = argument(
                                "select",
                                false,
                                "Declared collection identity selection.",
                            );
                            select.action = ArgumentAction::Append;
                            select
                        },
                    ],
                    None,
                    work_model::TASK_PREVIEW_GET_RESPONSE,
                ),
                leaf(
                    "save",
                    "Generate, validate and atomically save candidates from Drafts; no formal TASK write.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_PREVIEW_SAVE_SCHEMA),
                    TASK_PREVIEW_SAVE_RESPONSE,
                ),
                leaf(
                    "apply",
                    "Publish the independently approved exact Preview; retain it on incomplete publication.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_PREVIEW_APPLY_SCHEMA),
                    TASK_PREVIEW_APPLY_RESPONSE,
                ),
            ],
        ),
        group(
            "execution",
            "Execution records and their attempts.",
            vec![leaf(
                "record",
                "Create an Execution or add an attempt to it.",
                vec![root_argument(), request_argument()],
                Some(EXECUTION_RECORD_SCHEMA),
                WRITE_RESPONSE,
            )],
        ),
        leaf(
            "status",
            "List every record with its latest version.",
            vec![root_argument()],
            None,
            STATUS_RESPONSE,
        ),
        command(
            "list",
            "List commands and contracts of this CLI.",
            vec![
                scope,
                argument("prefix", false, "Keep entries starting with this text."),
            ],
        ),
        {
            let mut describe = command(
                "describe",
                "Describe one command or contract completely.",
                vec![
                    argument(
                        "command",
                        false,
                        "Command path, such as \"work discussion create\".",
                    ),
                    argument("contract", false, "Contract identifier."),
                ],
            );
            describe.exclusive_groups = vec![ExclusiveGroup {
                members: vec!["command".to_owned(), "contract".to_owned()],
                required: true,
            }];
            describe
        },
        command(
            "scaffold",
            "Derive the structural scaffold of a request contract.",
            vec![argument("contract", true, "Contract identifier."), branch],
        ),
    ];
    // Formal groups share only the query parameter shape; domain contracts
    // and write operations remain owned by their respective groups.
    for (name, request) in [
        ("task-acceptance", TASK_ACCEPTANCE_RECORD_SCHEMA),
        (
            "requirement-acceptance",
            REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
        ),
    ] {
        root.children.push(group(
            name,
            "Formal acceptance records.",
            vec![leaf(
                "record",
                "Record a formal acceptance conclusion.",
                vec![root_argument(), request_argument()],
                Some(request),
                WRITE_RESPONSE,
            )],
        ));
    }
    for (name, response, kind) in [
        (
            "discussion",
            "work-discussion-get-response",
            work_model::RecordKind::Discussion,
        ),
        (
            "correction",
            "work-correction-get-response",
            work_model::RecordKind::Correction,
        ),
        (
            "task",
            "work-task-get-response",
            work_model::RecordKind::Task,
        ),
        (
            "execution",
            "work-execution-get-response",
            work_model::RecordKind::Execution,
        ),
        (
            "task-acceptance",
            "work-task-acceptance-get-response",
            work_model::RecordKind::TaskAcceptance,
        ),
        (
            "requirement-acceptance",
            "work-requirement-acceptance-get-response",
            work_model::RecordKind::RequirementAcceptance,
        ),
    ] {
        let node = root
            .children
            .iter_mut()
            .find(|node| node.name == name)
            .expect("formal group");
        let mut list_args = vec![root_argument()];
        if name == "correction" {
            let mut target_kind = argument(
                "target-kind",
                false,
                "Kind of corrected formal record; pair with target-ids.",
            );
            target_kind.choices = [
                "discussion",
                "task",
                "execution",
                "task_acceptance",
                "requirement_acceptance",
            ]
            .map(str::to_owned)
            .into();
            list_args.extend([
                target_kind,
                argument(
                    "target-ids",
                    false,
                    "Comma-separated corrected record IDs; pair with target-kind.",
                ),
            ]);
        }
        match kind {
            work_model::RecordKind::Task => {
                list_args.extend([
                    argument(
                        "discussion-ids",
                        false,
                        "Comma-separated Discussion IDs; OR within this parameter.",
                    ),
                    argument(
                        "dependency-ids",
                        false,
                        "Return downstream TASKs depending on these IDs.",
                    ),
                    argument(
                        "dependent-ids",
                        false,
                        "Return upstream TASKs these IDs depend on.",
                    ),
                    {
                        let mut flag = argument(
                            "transitive",
                            false,
                            "Include indirect dependencies; requires a dependency direction.",
                        );
                        flag.action = ArgumentAction::SetTrue;
                        flag
                    },
                ]);
            }
            work_model::RecordKind::Execution | work_model::RecordKind::TaskAcceptance => list_args
                .push(argument(
                    "task-ids",
                    false,
                    "Comma-separated owning TASK IDs.",
                )),
            work_model::RecordKind::RequirementAcceptance => list_args.push(argument(
                "discussion-ids",
                false,
                "Comma-separated owning Discussion IDs.",
            )),
            _ => {}
        }
        if let Some(values) = work_model::legal_statuses(kind).map_err(|error| {
            contract_core::ContractError::new("invalid_schema", error.to_string())
        })? {
            let mut filter = argument(
                "status",
                false,
                "Keep records with this latest serialized status.",
            );
            filter.choices = values;
            list_args.push(filter);
        }
        node.children.push(leaf(
            "list",
            "List latest record IDs and discover available fields.",
            list_args,
            None,
            work_model::RECORD_LIST_RESPONSE,
        ));
        node.children.push(leaf(
            "get",
            "Read requested fields from explicit records and versions.",
            vec![
                root_argument(),
                argument("ids", true, "Comma-separated record IDs, or all alone."),
                argument(
                    "fields",
                    true,
                    "Comma-separated dot paths, or all for stored fields only.",
                ),
                argument(
                    "version",
                    false,
                    "latest (default), a positive integer, or all.",
                ),
                { let mut select=argument("select",false,"Select a declared collection by identity or last; repeat for distinct selections."); select.action=ArgumentAction::Append; select },
            ],
            None,
            response,
        ));
    }
    if let Some(node) = root.children.iter_mut().find(|node| node.name == "status") {
        node.help =
            "Summarize the latest records with bounded counts, including zero statuses.".to_owned();
    }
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
    Ok(root)
}

/// Assemble and structurally validate the Work CLI registry.
pub fn registry() -> ContractResult<Registry> {
    Registry::build(DomainResources {
        domain: DOMAIN.to_owned(),
        root_commands: vec![commands()?],
        contracts: contract_records()?
            .into_iter()
            .chain(query_contract_records()?)
            .chain(work_model::record_query_contracts()?)
            .chain(work_model::preview_query_contracts()?)
            .collect(),
        examples: contract_examples(),
    })
}
