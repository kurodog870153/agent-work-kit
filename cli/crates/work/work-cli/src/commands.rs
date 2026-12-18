//! Work CLI command tree: names, arguments, Help text and the request and
//! response contract each command references.

use contract_core::model::{
    ArgumentAction, CommandArgument, CommandNode, ContractLink, ExclusiveGroup,
};
use contract_core::payload::{
    ArgumentConstraint, ArgumentConstraintType, CommandList, LeafDescription,
};
use contract_core::{ContractResult, DomainResources, Registry};
use work_model::{
    APPLY_REQUEST_SCHEMA, DISCUSSION_CREATE_SCHEMA, DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA,
    EXECUTION_RECORD_SCHEMA, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, StoredRecord,
    TASK_ACCEPTANCE_RECORD_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_PREVIEW_APPLY_SCHEMA,
    TASK_PREVIEW_SAVE_SCHEMA,
};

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

fn project_root_argument() -> CommandArgument {
    argument(
        "project-root",
        true,
        "Existing project directory. Work data lives in its .work subdirectory.",
    )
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
    node.response_contract = (!response.is_empty()).then(|| response.to_owned());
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
            "Provide Drafts and the current Preview content digest or expected absence; review changed canonical content before obtaining independent approval.",
            "Save changed working Preview content or return the existing Preview for identical content after validation.",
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
            "Use the existing project directory and existing IDs or versions where required.",
            "Read only; no formal record write.",
        ),
    };
    node.preconditions.push(preconditions.to_owned());
    node.read_only = !matches!(
        request,
        Some(
            DISCUSSION_CREATE_SCHEMA
                | DISCUSSION_ROUND_SCHEMA
                | APPLY_REQUEST_SCHEMA
                | TASK_PREVIEW_SAVE_SCHEMA
                | TASK_PREVIEW_APPLY_SCHEMA
                | TASK_COMPLETE_SCHEMA
                | EXECUTION_RECORD_SCHEMA
                | TASK_ACCEPTANCE_RECORD_SCHEMA
                | REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA
        )
    );
    node.side_effects = side_effects.to_owned();
    node
}

fn group(name: &str, help: &str, children: Vec<CommandNode>) -> CommandNode {
    let mut node = command(name, help, Vec::new());
    node.children = children;
    node
}

fn commands(links: &mut Vec<ContractLink>) -> ContractResult<CommandNode> {
    let mut bind = |link: ContractLink| {
        links.push(link);
        link.id
    };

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
                    Some(bind(ContractLink::of::<
                        work_model::RecordRepairInput<StoredRecord>,
                    >())),
                    bind(ContractLink::of::<work_model::RecordValidation>()),
                ),
                leaf(
                    "seal",
                    "Validate and seal the record. The response uses the actual Artifact contract ID and includes the regenerated integrity digest.",
                    vec![request_argument()],
                    Some(bind(ContractLink::of::<
                        work_model::RecordRepairInput<StoredRecord>,
                    >())),
                    "",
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
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::DiscussionCreateRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::WriteData>()),
                ),
                leaf(
                    "round",
                    "Record one round as a new Discussion version.",
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::DiscussionRoundRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::WriteData>()),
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
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::CorrectionDraftRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::CorrectionPreviewData>()),
                ),
                leaf(
                    "apply",
                    "Save a Correction bound to the reviewed candidate.",
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::CorrectionApplyRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::WriteData>()),
                ),
            ],
        ),
        group(
            "task",
            "TASK records: goal, requirements, constraints, decisions and acceptance criteria.",
            vec![leaf(
                "complete",
                "Complete a TASK once every required criterion has a passing conclusion.",
                vec![project_root_argument(), request_argument()],
                Some(bind(ContractLink::of::<work_model::TaskCompleteRequest>())),
                bind(ContractLink::of::<work_model::WriteData>()),
            )],
        ),
        group(
            "task-preview",
            "Non-formal TASK candidates for independent review and approval.",
            vec![
                leaf(
                    "list",
                    "List working Preview IDs.",
                    vec![project_root_argument()],
                    None,
                    work_model::RECORD_LIST_RESPONSE,
                ),
                leaf(
                    "get",
                    "Read selected Preview fields; all means stored fields only.",
                    vec![
                        project_root_argument(),
                        argument("ids", true, "Comma-separated exact Preview IDs."),
                        argument(
                            "fields",
                            true,
                            "Comma-separated root fields, or all for stored fields only.",
                        ),
                    ],
                    None,
                    work_model::TASK_PREVIEW_GET_RESPONSE,
                ),
                leaf(
                    "save",
                    "Generate, validate and atomically save candidates from Drafts; no formal TASK write.",
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::TaskPreviewSaveRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::TaskPreviewSaveData>()),
                ),
                leaf(
                    "apply",
                    "Publish the independently approved exact Preview; retain it on incomplete publication.",
                    vec![project_root_argument(), request_argument()],
                    Some(bind(
                        ContractLink::of::<work_model::TaskPreviewApplyRequest>(),
                    )),
                    bind(ContractLink::of::<work_model::TaskPreviewApplyData>()),
                ),
            ],
        ),
        group(
            "execution",
            "Execution records and their attempts.",
            vec![leaf(
                "record",
                "Create an Execution or add an attempt to it.",
                vec![project_root_argument(), request_argument()],
                Some(bind(
                    ContractLink::of::<work_model::ExecutionRecordRequest>(),
                )),
                bind(ContractLink::of::<work_model::WriteData>()),
            )],
        ),
        leaf(
            "status",
            "Summarize the latest records with bounded counts, including zero statuses.",
            vec![project_root_argument()],
            None,
            bind(ContractLink::of::<work_model::StatusData>()),
        ),
        {
            let mut list = command(
                "list",
                "List the executable commands of this CLI.",
                Vec::new(),
            );
            list.response_contract = Some(bind(ContractLink::of::<CommandList>()).to_owned());
            list
        },
        {
            let mut describe = command(
                "describe",
                "Describe a command, data contract or object by identifier.",
                vec![
                    argument(
                        "command",
                        false,
                        "Command path, such as \"work discussion create\".",
                    ),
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
            describe
        },
    ];
    // Formal groups share only the query parameter shape; domain contracts
    // and write operations remain owned by their respective groups.
    for (name, request) in [
        (
            "task-acceptance",
            bind(ContractLink::of::<work_model::TaskAcceptanceRecordRequest>()),
        ),
        (
            "requirement-acceptance",
            bind(ContractLink::of::<
                work_model::RequirementAcceptanceRecordRequest,
            >()),
        ),
    ] {
        root.children.push(group(
            name,
            "Formal acceptance records.",
            vec![leaf(
                "record",
                "Record a formal acceptance conclusion.",
                vec![project_root_argument(), request_argument()],
                Some(request),
                bind(ContractLink::of::<work_model::WriteData>()),
            )],
        ));
    }
    for (name, kind) in [
        ("discussion", work_model::RecordKind::Discussion),
        ("correction", work_model::RecordKind::Correction),
        ("task", work_model::RecordKind::Task),
        ("execution", work_model::RecordKind::Execution),
        ("task-acceptance", work_model::RecordKind::TaskAcceptance),
        (
            "requirement-acceptance",
            work_model::RecordKind::RequirementAcceptance,
        ),
    ] {
        let node = root
            .children
            .iter_mut()
            .find(|node| node.name == name)
            .expect("formal group");
        let mut list_args = vec![project_root_argument()];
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
        let mut list = leaf(
            "list",
            "List latest record IDs.",
            list_args,
            None,
            work_model::RECORD_LIST_RESPONSE,
        );
        if kind == work_model::RecordKind::Correction {
            list.constraints.push(ArgumentConstraint {
                arguments: ["--target-kind", "--target-ids"].map(str::to_owned).into(),
                description: "Supply both correction target filters together or omit both."
                    .to_owned(),
                kind: Some(ArgumentConstraintType::AllOrNone),
            });
        }
        if kind == work_model::RecordKind::Task {
            list.constraints.push(ArgumentConstraint {
                arguments: ["--transitive", "--dependency-ids", "--dependent-ids"]
                    .map(str::to_owned)
                    .into(),
                description: "--transitive requires at least one dependency direction.".to_owned(),
                kind: None,
            });
        }
        node.children.push(list);
        node.children.push(leaf(
            "get",
            "Read requested fields from explicit records and versions.",
            vec![
                project_root_argument(),
                argument("ids", true, "Comma-separated exact record IDs."),
                argument(
                    "fields",
                    true,
                    "Comma-separated root fields, or all for stored fields only.",
                ),
                {
                    let mut version = argument(
                        "version",
                        false,
                        "Select latest, all, or a positive integer version.",
                    );
                    version.default = Some("latest".to_owned());
                    version
                },
            ],
            None,
            work_model::record_get_response_id(kind),
        ));
    }
    Ok(root)
}

/// Assemble and structurally validate the Work CLI registry.
pub fn registry() -> ContractResult<Registry> {
    let mut links = vec![
        ContractLink::of::<work_model::ErrorData>(),
        ContractLink::of::<LeafDescription>(),
    ];
    let root = commands(&mut links)?;
    Registry::build(DomainResources {
        root_commands: vec![root],
        contracts: ContractLink::collect(links)?
            .into_iter()
            .chain(work_model::artifact_and_draft_contracts()?)
            .chain(work_model::record_query_contracts()?)
            .chain(work_model::preview_query_contracts()?)
            .collect(),
    })
}
