//! Work CLI command tree: names, arguments, Help text and the request and
//! response contract each command references.

use contract_core::model::{ArgumentAction, CommandArgument, CommandNode, ExclusiveGroup};
use contract_core::payload::{
    COMMAND_DESCRIPTION_RESPONSE, CONTRACT_DESCRIPTION_RESPONSE, LIST_RESPONSE, SCAFFOLD_RESPONSE,
    query_contract_records,
};
use contract_core::{ContractResult, DomainResources, Registry};
use work_model::{
    APPLY_REQUEST_SCHEMA, CORRECTION_LIST_RESPONSE, CORRECTION_PREVIEW_RESPONSE,
    DISCUSSION_CREATE_SCHEMA, DISCUSSION_ITEM_RESPONSE, DISCUSSION_ITEM_SCHEMA,
    DISCUSSION_RESPONSE, DISCUSSION_ROUND_SCHEMA, DOMAIN, DRAFT_REQUEST_SCHEMA,
    EXECUTION_RECORD_SCHEMA, EXECUTION_RESPONSE, HISTORY_RESPONSE, PLANNING_CONTEXT_RESPONSE,
    PLANNING_CONTEXT_SCHEMA, PREVIEW_CONTEXT_RESPONSE, PROGRESS_RESPONSE,
    REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, REQUIREMENT_ACCEPTANCE_RESPONSE,
    REQUIREMENT_CONTEXT_RESPONSE, SOURCE_CREATE_SCHEMA, SOURCE_RESPONSE, STATUS_RESPONSE,
    TASK_ACCEPTANCE_RECORD_SCHEMA, TASK_ACCEPTANCE_RESPONSE, TASK_APPLY_RESPONSE,
    TASK_APPLY_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_CONTEXT_RESPONSE, TASK_PLAN_RESPONSE,
    TASK_PLAN_SCHEMA, TASK_PREVIEW_RESPONSE, TASK_PREVIEW_SCHEMA, TASK_RESPONSE, TRACE_RESPONSE,
    WRITE_RESPONSE, contract_examples, contract_records,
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

fn id_argument(help: &str) -> CommandArgument {
    argument(
        "id",
        true,
        &format!(
            "{help} Non-empty ASCII letters, digits, hyphen or underscore; use the actual record ID."
        ),
    )
}

fn version_argument() -> CommandArgument {
    argument(
        "version",
        false,
        "Positive u32 published version (1 through 4294967295); the latest when omitted.",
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
        Some(SOURCE_CREATE_SCHEMA) => (
            "Use a new Source ID and actual origin. Supply content or --from-file, never both.",
            "Publish a Source version.",
        ),
        Some(DISCUSSION_CREATE_SCHEMA) => (
            "Use a new Discussion ID and at least one non-blank original request with unique IDs; linked Sources must exist and be distinct.",
            "Publish a Discussion version.",
        ),
        Some(DISCUSSION_ROUND_SCHEMA) => (
            "Read current Discussion and exact version. Answer an actual unanswered question; text and request_id are mutually exclusive, and at least one of option_id, text or request_id is required. Use unique item changes, exact round evidence and actual linked Sources. Reopen a closed Discussion first; close only when all questions, pending items and requests are resolved.",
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
        Some(TASK_PLAN_SCHEMA) => (
            "Use current pinned Discussion versions and actual selected requirement scopes. Address each TASK once; every selected requirement needs a TASK or an effective formal resolution. New/revised TASKs need nonempty deliverables and criteria, full criterion coverage and an acyclic dependency graph.",
            "Read canonical plan and observed dependencies; no formal record write.",
        ),
        Some(TASK_PREVIEW_SCHEMA) => (
            "Use task plan's actual reviewed dependencies and expected previous digest or absence.",
            "Save or replace a working Preview, not formal TASK history.",
        ),
        Some(TASK_APPLY_SCHEMA) => (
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
        Some(PLANNING_CONTEXT_SCHEMA) => (
            "Use actual Discussion references and optional working Preview ID.",
            "Read planning context.",
        ),
        Some(DISCUSSION_ITEM_SCHEMA) => (
            "Use actual Discussion ID, version and typed selector.",
            "Read Discussion item.",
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

fn commands() -> CommandNode {
    let mut kind = argument("kind", true, "Kind of the corrected record.");
    kind.choices = [
        "source",
        "discussion",
        "task",
        "execution",
        "task_acceptance",
        "requirement_acceptance",
    ]
    .map(str::to_owned)
    .into();
    let mut trace_kind = argument("kind", true, "Kind of the record to trace from.");
    trace_kind.choices = [
        "source",
        "discussion",
        "task",
        "execution",
        "task_acceptance",
        "requirement_acceptance",
    ]
    .map(str::to_owned)
    .into();
    let mut scope = argument("scope", false, "Entries to list; all when omitted.");
    scope.choices = ["all", "commands", "contracts"].map(str::to_owned).into();
    let mut branch = argument("branch", false, "Branch selection as <pointer>=<variant>.");
    branch.action = ArgumentAction::Append;

    let mut root = command("work", "Work formal record manager.", Vec::new());
    root.children = vec![
        group(
            "source",
            "Original external evidence.",
            vec![
                leaf(
                    "create",
                    "Save a Source.",
                    vec![
                        root_argument(),
                        request_argument(),
                        argument(
                            "from-file",
                            false,
                            "Read raw attachment bytes; omit content from the request.",
                        ),
                    ],
                    Some(SOURCE_CREATE_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "show",
                    "Read a Source with its links and corrections.",
                    vec![
                        root_argument(),
                        id_argument("Source ID."),
                        version_argument(),
                    ],
                    None,
                    SOURCE_RESPONSE,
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
                leaf(
                    "show",
                    "Read one Discussion version.",
                    vec![
                        root_argument(),
                        id_argument("Discussion ID."),
                        version_argument(),
                    ],
                    None,
                    DISCUSSION_RESPONSE,
                ),
                leaf(
                    "item",
                    "Read one typed item and its evidence in a Discussion version.",
                    vec![root_argument(), request_argument()],
                    Some(DISCUSSION_ITEM_SCHEMA),
                    DISCUSSION_ITEM_RESPONSE,
                ),
                leaf(
                    "history",
                    "Summarise every Discussion version.",
                    vec![root_argument(), id_argument("Discussion ID.")],
                    None,
                    HISTORY_RESPONSE,
                ),
                leaf(
                    "progress",
                    "Report open question, pending items and decisions.",
                    vec![root_argument(), id_argument("Discussion ID.")],
                    None,
                    PROGRESS_RESPONSE,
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
                leaf(
                    "list",
                    "List Corrections of one record.",
                    vec![root_argument(), kind, id_argument("Corrected record ID.")],
                    None,
                    CORRECTION_LIST_RESPONSE,
                ),
            ],
        ),
        group(
            "task",
            "TASK records: goal, requirements, constraints, decisions and acceptance criteria.",
            vec![
                leaf(
                    "plan",
                    "Read a canonical plan and its observed dependencies; writes nothing.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_PLAN_SCHEMA),
                    TASK_PLAN_RESPONSE,
                ),
                leaf(
                    "preview",
                    "Save a working Preview using the exact reviewed dependencies and expected digest.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_PREVIEW_SCHEMA),
                    TASK_PREVIEW_RESPONSE,
                ),
                leaf(
                    "planning-context",
                    "Read selected requirements, related TASKs, effective acceptance and a working Preview.",
                    vec![root_argument(), request_argument()],
                    Some(PLANNING_CONTEXT_SCHEMA),
                    PLANNING_CONTEXT_RESPONSE,
                ),
                leaf(
                    "preview-context",
                    "Resolve a working Preview, candidate changes and consistency.",
                    vec![root_argument(), id_argument("Preview ID.")],
                    None,
                    PREVIEW_CONTEXT_RESPONSE,
                ),
                leaf(
                    "context",
                    "Read approved TASK specification, effective evidence and prerequisites.",
                    vec![root_argument(), id_argument("TASK ID.")],
                    None,
                    TASK_CONTEXT_RESPONSE,
                ),
                leaf(
                    "preview-show",
                    "Read a working Preview by its independent ID.",
                    vec![root_argument(), id_argument("Preview ID.")],
                    None,
                    TASK_PREVIEW_RESPONSE,
                ),
                leaf(
                    "apply",
                    "Publish the exact approved Preview; clean up only after full success.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_APPLY_SCHEMA),
                    TASK_APPLY_RESPONSE,
                ),
                leaf(
                    "complete",
                    "Complete a TASK once every required criterion has a passing conclusion.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_COMPLETE_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "show",
                    "Read one TASK version with criterion states and links.",
                    vec![root_argument(), id_argument("TASK ID."), version_argument()],
                    None,
                    TASK_RESPONSE,
                ),
            ],
        ),
        group(
            "execution",
            "Execution records and their attempts.",
            vec![
                leaf(
                    "record",
                    "Create an Execution or add an attempt to it.",
                    vec![root_argument(), request_argument()],
                    Some(EXECUTION_RECORD_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "show",
                    "Read one Execution version.",
                    vec![
                        root_argument(),
                        id_argument("Execution ID."),
                        version_argument(),
                    ],
                    None,
                    EXECUTION_RESPONSE,
                ),
            ],
        ),
        group(
            "acceptance",
            "Acceptance conclusions for TASKs and for the requirement.",
            vec![
                leaf(
                    "task-record",
                    "Save TASK Acceptance conclusions reported by the Host or a named user.",
                    vec![root_argument(), request_argument()],
                    Some(TASK_ACCEPTANCE_RECORD_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "task-show",
                    "Read TASK Acceptance with current criterion states.",
                    vec![
                        root_argument(),
                        id_argument("TASK Acceptance ID."),
                        version_argument(),
                    ],
                    None,
                    TASK_ACCEPTANCE_RESPONSE,
                ),
                leaf(
                    "requirement-record",
                    "Save a Requirement Acceptance conclusion for a Discussion.",
                    vec![root_argument(), request_argument()],
                    Some(REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA),
                    WRITE_RESPONSE,
                ),
                leaf(
                    "requirement-context",
                    "Read current scoped acceptance and effective evidence for a Discussion.",
                    vec![root_argument(), id_argument("Discussion ID.")],
                    None,
                    REQUIREMENT_CONTEXT_RESPONSE,
                ),
                leaf(
                    "requirement-show",
                    "Read Requirement Acceptance with its current state.",
                    vec![
                        root_argument(),
                        id_argument("Requirement Acceptance ID."),
                        version_argument(),
                    ],
                    None,
                    REQUIREMENT_ACCEPTANCE_RESPONSE,
                ),
            ],
        ),
        leaf(
            "trace",
            "Trace Source, Discussion, TASK, Execution and Acceptance links around one record.",
            vec![root_argument(), trace_kind, id_argument("Record ID.")],
            None,
            TRACE_RESPONSE,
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
                        "Command path, such as \"work source create\".",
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

/// Assemble and structurally validate the Work CLI registry.
pub fn registry() -> ContractResult<Registry> {
    Registry::build(DomainResources {
        domain: DOMAIN.to_owned(),
        root_commands: vec![commands()],
        contracts: contract_records()
            .into_iter()
            .chain(query_contract_records())
            .collect(),
        examples: contract_examples(),
    })
}
