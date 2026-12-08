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
fn current_query_groups_are_discoverable_and_unknown_contracts_fail() {
    let registry = registry().unwrap();
    let unknown = "work-unknown-contract";
    assert!(registry.contract(unknown).is_none());
    assert!(registry.discovery().unwrap().contract(unknown).is_err());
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
    let ok = success_with_id("work-test-response", "ready");
    assert_eq!(ok.code, OK);
    assert_eq!(
        ok.stdout,
        "{\n  \"status\": \"ok\",\n  \"data\": {\n    \"schema\": \"work-test-response\",\n    \"value\": \"ready\"\n  }\n}\n"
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

#[test]
fn serialization_failure_keeps_the_typed_error_wire_in_either_output_mode() {
    struct Unserializable;

    impl serde::Serialize for Unserializable {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("test serialization failure"))
        }
    }

    for output in [
        success_with_id("test-response", Unserializable),
        compact_with_id("test-response", Unserializable),
    ] {
        assert_eq!(output.code, FAILED);
        let envelope: TypedEnvelope<(), contract_core::schema::ErrorFields> =
            serde_json::from_str(&output.stdout).unwrap();
        let TypedEnvelope::Error { error } = envelope else {
            panic!("expected typed fallback error");
        };
        assert_eq!(error.schema, "work-error-response");
        assert_eq!(error.value.reason, "serialize");
    }
}
