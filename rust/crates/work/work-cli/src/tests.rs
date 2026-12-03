use super::*;

#[test]
fn the_registry_is_structurally_valid_and_has_no_migration_surface() {
    let registry = registry().unwrap();
    assert!(registry.command("work discussion create").is_some());
    assert!(registry.command("work source create").is_none());
    assert!(
        registry
            .commands()
            .all(|entry| !entry.path.to_lowercase().contains("migrat"))
    );
    assert!(
        registry
            .contracts()
            .all(|record| !record.description.id.to_lowercase().contains("migrat"))
    );
}

#[test]
fn removed_query_commands_and_contracts_are_not_discoverable() {
    let registry = registry().unwrap();
    for command in [
        "work trace",
        "work discussion show",
        "work discussion item",
        "work discussion history",
        "work discussion progress",
        "work task show",
        "work task context",
        "work task planning-context",
        "work task plan",
        "work task preview",
        "work task preview-show",
        "work task preview-context",
        "work task apply",
        "work execution show",
        "work acceptance",
        "work acceptance task-show",
        "work acceptance requirement-show",
        "work acceptance requirement-context",
        "work acceptance task-record",
        "work acceptance requirement-record",
    ] {
        assert!(registry.command(command).is_none(), "{command}");
    }
    for contract in [
        "work-discussion-item-request",
        "work-discussion-item-response",
        "work-discussion-response",
        "work-history-response",
        "work-progress-response",
        "work-correction-list-response",
        "work-task-response",
        "work-task-context-response",
        "work-planning-context-request",
        "work-planning-context-response",
        "work-task-plan-request",
        "work-task-plan-response",
        "work-task-preview-request",
        "work-task-preview-response",
        "work-task-preview-context-response",
        "work-task-apply-request",
        "work-task-apply-response",
        "work-execution-response",
        "work-task-acceptance-response",
        "work-requirement-acceptance-response",
        "work-requirement-context-response",
        "work-trace-response",
    ] {
        assert!(registry.contract(contract).is_none(), "{contract}");
        assert!(contract_core::query::describe_contract(&registry, contract).is_err());
        assert!(contract_core::query::scaffold_query(&registry, contract, &[]).is_err());
    }
    for group in [
        "discussion",
        "correction",
        "task",
        "execution",
        "task-acceptance",
        "requirement-acceptance",
        "task-preview",
    ] {
        for operation in ["list", "get"] {
            assert!(
                registry
                    .command(&format!("work {group} {operation}"))
                    .is_some()
            );
        }
    }
}

#[test]
fn the_cli_serializes_model_envelopes_and_maps_errors_at_the_entry_boundary() {
    let ok = success("ready");
    assert_eq!(ok.code, OK);
    assert_eq!(
        ok.stdout,
        "{\n  \"status\": \"ok\",\n  \"data\": \"ready\"\n}\n"
    );

    let work = work_failure(&WorkError::new(Reason::ApprovalMismatch, "not approved"));
    assert_eq!(work.code, FAILED);
    assert!(work.stdout.contains("\"reason\": \"approval_mismatch\""));
    assert!(work.stdout.contains("\"message\": \"not approved\""));
    assert!(work.stdout.contains("Review the exact current candidate"));

    let contract = contract_failure(&contract_core::ContractError::new(
        "contract_not_found",
        "unknown schema",
    ));
    assert_eq!(contract.code, FAILED);
    assert!(
        contract
            .stdout
            .contains("\"reason\": \"contract_not_found\"")
    );
    assert!(contract.stdout.contains("\"message\": \"unknown schema\""));
}
