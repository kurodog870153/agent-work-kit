use super::{
    ANSWER, ASK, DISCUSSION, DRAFT, Dir, EXEC, REVISE, TASK, complete, ok, reason, requirement,
    run, run_stdin, send, task_acceptance,
};
use contract_core::clap_tree;
use work_cli::registry;
use work_model::CorrectionApplyRequest;
use work_model::CorrectionDraftRequest;
use work_model::DiscussionCreateRequest;
use work_model::DiscussionRoundRequest;
use work_model::ExecutionRecordRequest;
use work_model::RequirementAcceptanceRecordRequest;
use work_model::TaskAcceptanceRecordRequest;
use work_model::TaskCompleteRequest;
use work_model::TaskCreateRequest;
use work_model::TaskPreviewApplyRequest;
use work_model::TaskPreviewSaveRequest;
use work_model::TaskReviseRequest;

#[test]
fn the_clap_tree_is_consistent_with_the_registry_declaration() {
    let registry = registry().unwrap();
    let root = &registry.command("work").unwrap().node;
    let tree = clap_tree::build(root);
    tree.clone().debug_assert();
    fn check(node: &contract_core::model::CommandNode, command: &clap::Command) {
        for argument in &node.arguments {
            assert!(
                command
                    .get_arguments()
                    .any(|candidate| candidate.get_id().as_str() == argument.name),
                "{} --{}",
                node.name,
                argument.name
            );
        }
        for child in &node.children {
            check(
                child,
                command.find_subcommand(&child.name).expect(&child.name),
            );
        }
    }
    check(root, &tree);
}

#[test]
fn help_is_derived_from_the_declared_commands_and_has_no_migration() {
    let output = run(&["--help"]);
    assert_eq!(output.code, 0);
    for name in [
        "discussion",
        "correction",
        "task",
        "execution",
        "task-acceptance",
        "requirement-acceptance",
        "status",
        "list",
        "describe",
    ] {
        assert!(output.stdout.contains(name), "help lacks {name}");
    }
    assert!(!output.stdout.to_lowercase().contains("migrat"));
    let sub = run(&["discussion", "round", "--help"]);
    assert_eq!(sub.code, 0);
    assert!(sub.stdout.contains("--project-root") && sub.stdout.contains("--request"));
    assert!(run(&["migration"]).code == 2);
}

#[test]
fn parser_rejects_bad_usage_with_exit_code_two() {
    for args in [
        vec![],
        vec!["unknown"],
        vec!["status"],
        vec![
            "correction",
            "list",
            "--project-root",
            "x",
            "--kind",
            "correction",
            "--id",
            "a",
        ],
        vec!["describe", "--command", "x", "--contract", "y"],
        vec!["describe", "--contract", "x", "--field", "/id"],
        vec!["describe", "--contract", "x", "--variant", "a"],
    ] {
        let output = run(&args);
        assert_eq!(output.code, 2, "{args:?}");
        assert!(
            output.stdout.is_empty() && !output.stderr.is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn all_query_groups_require_ids_and_fields_and_preview_has_no_version_or_status_filter() {
    for group in [
        "discussion",
        "correction",
        "task",
        "execution",
        "task-acceptance",
        "requirement-acceptance",
        "task-preview",
    ] {
        for args in [
            vec![group, "get", "--project-root", "x"],
            vec![group, "get", "--project-root", "x", "--ids", "all"],
            vec![group, "get", "--project-root", "x", "--fields", "all"],
        ] {
            let output = run(&args);
            assert_eq!(output.code, 2, "{args:?}");
            assert!(output.stdout.is_empty() && !output.stderr.is_empty());
        }
    }
    for args in [
        vec![
            "task-preview",
            "get",
            "--project-root",
            "x",
            "--ids",
            "all",
            "--fields",
            "all",
            "--version",
            "all",
        ],
        vec![
            "task-preview",
            "list",
            "--project-root",
            "x",
            "--status",
            "open",
        ],
    ] {
        let output = run(&args);
        assert_eq!(output.code, 2, "{args:?}");
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    }
}

#[test]
fn list_and_describe_query_the_current_work_contract() {
    use contract_core::discovery::{ContractDescription, ObjectDescription, ValueShape};
    use contract_core::{
        payload::{CommandList, LeafDescription},
        schema::TypedData,
    };

    #[derive(serde::Deserialize)]
    struct Response<T> {
        data: TypedData<T>,
    }

    fn collect_reference(shape: ValueShape, pending: &mut Vec<String>) {
        if let Some(object) = shape.object_id {
            pending.push(object);
        }
        if let Some(item) = shape.items {
            collect_reference(item.shape, pending);
        }
    }

    let listed: Response<CommandList> = serde_json::from_str(ok(&run(&["list"]))).unwrap();
    assert_eq!(listed.data.schema, "contract-list-response");
    assert!(
        listed
            .data
            .value
            .commands
            .iter()
            .any(|item| item.command == "work discussion create")
    );
    assert!(
        !listed
            .data
            .value
            .commands
            .iter()
            .any(|item| item.command == "work discussion")
    );
    let dir = Dir::new("discovery-project");
    let project = dir.project("data");
    let mut store_commands = 0;
    for item in listed.data.value.commands {
        let response: Response<LeafDescription> =
            serde_json::from_str(ok(&run(&["describe", "--command", &item.command]))).unwrap();
        assert_eq!(
            response.data.schema,
            "contract-command-description-response"
        );
        assert_eq!(response.data.value.command, item.command);
        let command = response.data.value;
        let requires_store = !matches!(
            item.command.as_str(),
            "work list" | "work describe" | "work record seal" | "work record validate"
        );
        let mut args: Vec<_> = item.command.split_whitespace().skip(1).collect();
        args.push("--help");
        assert_eq!(ok(&run(&args)).contains("--project-root"), requires_store);
        args.pop();
        assert!(command.arguments.iter().all(|arg| arg.name != "--root"));
        let root = command
            .arguments
            .iter()
            .find(|arg| arg.name == "--project-root");
        assert_eq!(root.is_some(), requires_store);
        if let Some(root) = root {
            store_commands += 1;
            assert!(root.required);
            for argument in &command.arguments {
                if argument.required && argument.name != "--project-root" {
                    args.extend([argument.name.as_str(), "all"]);
                }
            }
            let missing = run(&args);
            assert_eq!(missing.code, 2, "{args:?}");
            assert!(missing.stderr.contains("--project-root"));
            args.extend(["--root", &project]);
            let legacy = run(&args);
            assert_eq!(legacy.code, 2, "{args:?}");
            assert!(legacy.stderr.contains("--root"));
        }
        match item.command.as_str() {
            "work task get" => {
                assert!(command.read_only);
                assert_eq!(
                    command.response_contract.as_deref(),
                    Some("work-task-get-response")
                );
                let version = command
                    .arguments
                    .iter()
                    .find(|arg| arg.name == "--version")
                    .unwrap();
                assert_eq!(version.default.as_deref(), Some("latest"));
                assert!(version.choices.is_empty());
            }
            "work task-preview save" => {
                assert!(!command.read_only);
                assert!(!command.side_effects.is_empty());
            }
            "work record seal" => {
                assert!(command.read_only);
                assert!(command.response_contract.is_none());
            }
            _ => {}
        }
    }
    assert_eq!(store_commands, 25);
    let registry = registry().unwrap();
    let mut pending = Vec::new();
    for id in registry
        .contracts()
        .map(|record| record.description.id.as_str())
        .chain([
            "contract-data-description-response",
            "contract-object-description-response",
        ])
    {
        let response: Response<ContractDescription> =
            serde_json::from_str(ok(&run(&["describe", "--contract", id]))).unwrap();
        assert_eq!(response.data.schema, "contract-data-description-response");
        assert_eq!(response.data.value.contract_id, id);
        collect_reference(response.data.value.shape, &mut pending);
        for field in response.data.value.fields.into_iter().flatten() {
            collect_reference(field.shape, &mut pending);
        }
    }
    let mut visited = std::collections::BTreeSet::new();
    while let Some(id) = pending.pop() {
        if visited.insert(id.clone()) {
            let output = run(&["describe", "--object", &id]);
            let response: Response<ObjectDescription> = serde_json::from_str(ok(&output)).unwrap();
            assert_eq!(response.data.schema, "contract-object-description-response");
            assert_eq!(response.data.value.object_id, id);
            for field in response.data.value.fields {
                collect_reference(field.shape, &mut pending);
            }
        }
    }
    assert!(visited.contains("Diagnostic"));
    assert_eq!(
        reason(&run(&["describe", "--command", "work discussion"])),
        "unknown_command"
    );
    assert_eq!(
        reason(&run(&["describe", "--object", "unknown"])),
        "unknown_object_id"
    );
    assert_eq!(
        reason(&run(&[
            "describe",
            "--contract",
            "work-record-seal-response"
        ])),
        "unknown_contract_id"
    );
}

#[test]
fn repair_and_draft_descriptions_link_actual_typed_requests() {
    use contract_core::discovery::{ContractDescription, ValueType};
    use contract_core::schema::{ErrorFields, TypedEnvelope};

    fn describe(id: &str) -> ContractDescription {
        let output = run(&["describe", "--contract", id]);
        let parsed: TypedEnvelope<ContractDescription, ErrorFields> =
            serde_json::from_str(ok(&output)).unwrap();
        let TypedEnvelope::Ok { data } = parsed else {
            panic!("expected contract description");
        };
        data.value
    }

    let repair = describe("work-record-repair-request").fields.unwrap();
    let digest = repair.iter().find(|field| field.name == "digest").unwrap();
    assert!(!digest.required && !digest.shape.nullable);
    let record = repair.iter().find(|field| field.name == "record").unwrap();
    assert_eq!(record.shape.value_type, ValueType::Object);
    for id in [
        "work-discussion",
        "work-correction",
        "work-task",
        "work-execution",
        "work-task-acceptance",
        "work-requirement-acceptance",
    ] {
        assert!(record.description.contains(id));
        assert_eq!(
            describe(id).kind,
            contract_core::discovery::DescriptionKind::Artifact
        );
    }

    let preview = describe("work-task-preview-save-request").fields.unwrap();
    let drafts = preview
        .into_iter()
        .find(|field| field.name == "drafts")
        .unwrap();
    let description = drafts.shape.items.unwrap().description.unwrap();
    for id in [
        "work-task-create-request",
        "work-task-revise-request",
        "work-task-retire-request",
        "work-task-keep-request",
    ] {
        assert!(description.contains(id));
        assert_eq!(
            describe(id).kind,
            contract_core::discovery::DescriptionKind::Request
        );
    }

    let registry = registry().unwrap();
    let contract = registry.contract("work-record-repair-request").unwrap();
    let record = r#"{"schema":"work-discussion","id":"disc-1","version":1,"status":"open","requests":[{"id":"R01","text":"  original\n"}],"current_state":{"goal":"","requirements":[],"constraints":[],"decisions":[]},"open_request_ids":["R01"],"questions":[],"pending":[],"round_evidence":[]}"#;
    for (prefix, valid, status) in [
        ("{", true, "missing"),
        (r#"{"digest":"stale","#, true, "mismatch"),
        (r#"{"digest":null,"#, false, "not_checked"),
        (r#"{"digest":17,"#, false, "not_checked"),
    ] {
        let input = format!(r#"{prefix}"record":{record}"#) + "}";
        assert_eq!(
            contract
                .schema
                .matches(&serde_json::from_str(&input).unwrap()),
            valid
        );
        let output = run_stdin(&["record", "validate", "--request", "-"], &input);
        assert!(ok(&output).contains(&format!(r#""valid": {valid}"#)));
        assert!(
            output
                .stdout
                .contains(&format!(r#""digest_status": "{status}""#))
        );
    }
}

#[test]
fn declared_request_contracts_accept_the_serde_types_and_their_wire_shapes() {
    fn check<T: serde::de::DeserializeOwned + serde::Serialize>(id: &str, text: &str) {
        use contract_core::model::ContractValue;
        use contract_core::validation::validate_value;
        let registry = registry().unwrap();
        let value: ContractValue =
            serde_json::from_str(text).unwrap_or_else(|error| panic!("{id}: {error}"));
        validate_value(&registry, id, &value).unwrap_or_else(|error| panic!("{id}: {error}"));
        let parsed: T = serde_json::from_str(text).unwrap_or_else(|error| panic!("{id}: {error}"));
        let serialized: ContractValue =
            serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
        validate_value(&registry, id, &serialized)
            .unwrap_or_else(|error| panic!("{id} after Serde round trip: {error}"));
    }
    check::<DiscussionCreateRequest>("work-discussion-create-request", DISCUSSION);
    check::<DiscussionRoundRequest>("work-discussion-round-request", ASK);
    check::<DiscussionRoundRequest>("work-discussion-round-request", ANSWER);
    check::<CorrectionDraftRequest>("work-correction-draft-request", DRAFT);
    let correction_apply = format!(
        r#"{{"schema":"work-correction-apply-request","draft":{DRAFT},"approved_candidate":"reviewed candidate","reviewed_target_version":1}}"#
    );
    check::<CorrectionApplyRequest>("work-correction-apply-request", &correction_apply);
    check::<TaskCreateRequest>("work-task-create-request", TASK);
    check::<TaskReviseRequest>("work-task-revise-request", REVISE);
    check::<work_model::TaskRetireRequest>(
        "work-task-retire-request",
        r#"{"schema":"work-task-retire-request","id":"task-1","expected_version":1,"reason":"User cancelled delivery."}"#,
    );
    let preview_save = format!(
        r#"{{"schema":"work-task-preview-save-request","id":"plan-1","expected_digest":null,"drafts":[{TASK}]}}"#
    );
    check::<TaskPreviewSaveRequest>("work-task-preview-save-request", &preview_save);
    check::<TaskPreviewApplyRequest>(
        "work-task-preview-apply-request",
        r#"{"schema":"work-task-preview-apply-request","id":"plan-1","approved_digest":"approved digest"}"#,
    );
    check::<TaskCompleteRequest>("work-task-complete-request", &complete(1));
    check::<ExecutionRecordRequest>("work-execution-record-request", EXEC);
    check::<TaskAcceptanceRecordRequest>(
        "work-task-acceptance-record-request",
        &task_acceptance(1, None, "c1", "passed"),
    );
    check::<RequirementAcceptanceRecordRequest>(
        "work-requirement-acceptance-record-request",
        &requirement(None, 2),
    );
}

#[test]
fn the_cli_exposes_no_handoff_workflow_selection_or_routing_surface() {
    let listed = run(&["list"]);
    let text = ok(&listed).to_lowercase();
    for banned in [
        "handoff",
        "delegat",
        "invocation",
        "workflow",
        "selection",
        "routing",
        "migrat",
    ] {
        assert!(!text.contains(banned), "contract surface mentions {banned}");
    }
}

#[test]
fn describe_exposes_complete_nested_contract_and_request_diagnostic() {
    let output = run(&["describe", "--command", "work discussion round"]);
    let text = ok(&output);
    assert!(text.contains("work-discussion-round-request"));
    assert!(text.contains("preconditions"));
    let contract = run(&["describe", "--contract", "work-discussion-round-request"]);
    assert!(ok(&contract).contains("expected_version"));
    assert!(contract.stdout.contains("StateChanges") && contract.stdout.contains("RoundEvidence"));
    let dir = Dir::new("contract-diagnostic");
    let invalid = send(
        &dir.project("data"),
        &["discussion", "create"],
        r#"{"schema":"work-discussion-create-request"}"#,
    );
    assert_eq!(reason(&invalid), "invalid_request");
    assert!(invalid.stdout.contains("JSON line") && invalid.stdout.contains("Required field: id"));
}

#[test]
fn declared_discussion_constraints_match_business_rejections() {
    let dir = Dir::new("discussion-constraints");
    let root = dir.project("data");
    let empty = send(
        &root,
        &["discussion", "create"],
        r#"{"schema":"work-discussion-create-request","id":"disc-1","requests":[]}"#,
    );
    assert_eq!(reason(&empty), "rule_violation");
    ok(&send(&root, &["discussion", "create"], DISCUSSION));
    ok(&send(&root, &["discussion", "round"], ASK));
    for answer in [
        r#"{"question_id":"q1"}"#,
        r#"{"question_id":"q1","text":"PDF","request_id":"request-1"}"#,
    ] {
        let json = format!(
            r#"{{"schema":"work-discussion-round-request","id":"disc-1","expected_version":2,"answer":{answer}}}"#
        );
        assert_eq!(
            reason(&send(&root, &["discussion", "round"], &json)),
            "rule_violation"
        );
    }
    let description = run(&["describe", "--command", "work discussion round"]);
    assert!(ok(&description).contains("mutually exclusive"));
    assert!(description.stdout.contains("at least one of option_id"));
}

#[test]
fn invalid_argument_diagnostics_do_not_echo_rejected_values() {
    let dir = Dir::new("diagnostic-sensitive-input");
    let root = dir.project("data");
    let sentinel = "private/test-value";
    for (args, field) in [
        (
            vec![
                "discussion",
                "get",
                "--project-root",
                &root,
                "--ids",
                sentinel,
                "--fields",
                "all",
            ],
            "--ids",
        ),
        (
            vec![
                "discussion",
                "get",
                "--project-root",
                &root,
                "--ids",
                "disc-1",
                "--fields",
                "all",
                "--version",
                sentinel,
            ],
            "--version",
        ),
        (vec!["describe", "--command", sentinel], "--command"),
        (vec!["describe", "--contract", sentinel], "--contract"),
    ] {
        let output = run(&args);
        assert_eq!(output.code, 1, "{field}");
        assert!(output.stdout.contains(field) && output.stdout.contains("expected"));
        assert!(
            !output.stdout.contains(sentinel),
            "{field} leaked rejected value"
        );
    }
}

#[test]
fn request_text_constraint_matches_domain_validation() {
    let dir = Dir::new("blank-request");
    let root = dir.project("data");
    let request = DISCUSSION.replace(r#"  raw\r\nAdd export "#, "   ");
    let output = send(&root, &["discussion", "create"], &request);
    assert_eq!(reason(&output), "invalid_request");
    assert!(output.stdout.contains("request.text"));
}
