use super::*;

#[test]
fn task_drafts_dispatch_exactly_by_schema_and_require_typed_objects() {
    let create = r#"{"schema":"work-task-create-request","id":"task-1","specification":{"title":"Report export","goal":"Users can export the report.","discussion_refs":[{"id":"disc-1","version":1,"requirements":[],"constraints":[],"decisions":[]}],"deliverables":[{"id":"dl1","text":"Export as PDF."}],"criteria":[{"id":"c1","text":"The PDF opens.","deliverable_ids":["dl1"]}]}}"#;
    let revise = r#"{"schema":"work-task-revise-request","id":"task-1","expected_version":1,"reason":"The user also wants CSV.","changes":{"deliverables":{"update":[{"id":"dl1","text":"Export as PDF and CSV."}]}}}"#;
    let retire = r#"{"schema":"work-task-retire-request","id":"task-1","expected_version":1,"reason":"User cancelled delivery."}"#;
    let keep = r#"{"schema":"work-task-keep-request","id":"task-1","expected_version":1}"#;
    for (name, draft) in [
        ("create", create),
        ("revise", revise),
        ("retire", retire),
        ("keep", keep),
    ] {
        let text = format!(
            r#"{{"schema":"work-task-preview-save-request","id":"plan-1","expected_digest":null,"drafts":[{draft}]}}"#
        );
        let request: TaskPreviewSaveRequest = serde_json::from_str(&text).unwrap();
        let operation = match &request.drafts[0] {
            TaskDraft::Create(_) => "create",
            TaskDraft::Revise(_) => "revise",
            TaskDraft::Retire(_) => "retire",
            TaskDraft::Keep(_) => "keep",
        };
        assert_eq!(operation, name);
        let serialized = serde_json::to_string(&request).unwrap();
        assert!(!serialized.contains(r#""operation""#));
        assert!(!serialized.contains(r#""request":"#));
        assert_eq!(
            serde_json::from_str::<TaskPreviewSaveRequest>(&serialized).unwrap(),
            request
        );
    }

    for invalid in [
        r#"null"#,
        r#"["work-task-keep-request","t1",1]"#,
        r#"{"id":"t1","expected_version":1}"#,
        r#"{"schema":"unknown","id":"t1","expected_version":1}"#,
        r#"{"schema":"work-task-retire-request","id":"t1","expected_version":1}"#,
        r#"{"schema":"work-task-keep-request","id":"t1","expected_version":1,"reason":"retire"}"#,
        r#"{"schema":"work-task-keep-request","schema":"work-task-keep-request","id":"t1","expected_version":1}"#,
        r#"{"schema":"work-task-keep-request","id":"t1","id":"t2","expected_version":1}"#,
        r#"{"schema":"work-task-keep-request","id":"invalid id","expected_version":1}"#,
        r#"{"schema":"work-task-keep-request","id":"t1","expected_version":0}"#,
        r#"{"schema":"work-task-retire-request","id":"t1","expected_version":-1,"reason":"retire"}"#,
        r#"{"schema":"work-task-revise-request","id":"t1","expected_version":4294967296,"reason":"revise"}"#,
        r#"{"schema":"work-task-revise-request","id":"t1","expected_version":1,"reason":"revise","changes":[]}"#,
        r#"{"schema":"work-task-revise-request","id":"t1","expected_version":1,"reason":"revise","changes":{"dependencies":[]}}"#,
        r#"{"schema":"work-task-create-request","id":"t1","specification":[]}"#,
    ] {
        assert!(
            serde_json::from_str::<TaskDraft>(invalid).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn task_plan_item_exposes_choices_and_variant_constraints() {
    use contract_core::discovery::{DescriptionKind, DiscoveryIndex, DiscoverySource, ValueType};
    use contract_core::schema::SchemaDocument;

    let index = DiscoveryIndex::build(vec![DiscoverySource::new(
        "plan-item",
        DescriptionKind::Artifact,
        SchemaDocument::for_type::<TaskPlanItem>().unwrap(),
    )])
    .unwrap();
    let contract = index.contract("plan-item").unwrap();
    let fields = contract.fields.as_ref().unwrap();
    let kind = fields.iter().find(|field| field.name == "kind").unwrap();
    assert!(kind.required);
    assert_eq!(kind.shape.value_type, ValueType::String);
    assert_eq!(kind.shape.choices.as_ref().unwrap().len(), 4);
    assert_eq!(contract.constraints.len(), 4);
    assert!(contract.constraints.iter().any(|constraint| {
        constraint
            .description
            .contains(r#"When kind equals "keep""#)
            && constraint
                .description
                .contains("required properties besides kind: task_ref.")
            && constraint
                .description
                .contains("Other permitted properties: task_ref.")
            && constraint.fields == ["kind", "task_ref"]
    }));
    assert!(
        serde_json::from_str::<TaskPlanItem>(
            r#"{"kind":"keep","task_ref":{"kind":"task","id":"t1","version":1}}"#
        )
        .is_ok()
    );
    assert!(serde_json::from_str::<TaskPlanItem>(r#"{"kind":"keep","task_ref":{"kind":"task","id":"t1","version":1},"expected_version":1}"#).is_err());
}

#[test]
fn error_schema_extends_common_fields_with_work_diagnostics() {
    use contract_core::schema::{ContractSchema, StandardSchema};

    let schema = ErrorData::contract_schema().unwrap();
    let StandardSchema::Object(root) = schema.keywords() else {
        panic!("error schema must describe an object");
    };
    assert_eq!(
        root.properties
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["diagnostic", "message", "reason"]
    );
    assert!(root.required.contains("reason"));
    assert!(root.required.contains("message"));
    assert!(!root.required.contains("diagnostic"));
    assert!(!root.properties.contains_key("common"));
    assert!(root.definitions.contains_key("Diagnostic"));
}

#[test]
fn blocker_reason_schema_matches_the_documented_wire_codes() {
    use contract_core::schema::{ScalarLiteral, SchemaDocument, StandardSchema};

    let schema = SchemaDocument::for_type::<ExecutionBlockerReason>().unwrap();
    let StandardSchema::Object(root) = schema.keywords() else {
        panic!("blocker reason must describe an enum");
    };
    let mut values = root
        .enum_values
        .as_ref()
        .unwrap()
        .iter()
        .map(|value| match value {
            ScalarLiteral::String(value) => value.as_str(),
            _ => panic!("blocker reason must be a string"),
        })
        .collect::<Vec<_>>();
    values.sort_unstable();
    assert_eq!(
        values,
        [
            "prerequisite_not_accepted",
            "referenced_content_changed",
            "task_not_open",
        ]
    );
}

#[test]
fn identifiers_are_restricted_to_stable_characters() {
    assert!(RecordId::parse("task-01").is_ok());
    assert_eq!(RecordId::parse(""), Err(ModelError::EmptyId));
    assert!(matches!(
        RecordId::parse("task 01"),
        Err(ModelError::InvalidId(_))
    ));
    assert!(RecordId::parse("../escape").is_err());
    assert!(RecordId::try_from("a b".to_owned()).is_err());
}

#[test]
fn preview_query_rejects_invalid_roots_and_preserves_business_field_paths() {
    use contract_core::schema::SchemaDocument;
    let stored = SchemaDocument::for_type::<TaskRecord>()
        .unwrap()
        .fields()
        .unwrap();
    let changed = SchemaDocument::for_type::<TaskChangedField>().unwrap();
    let contract_core::schema::StandardSchema::Object(changed) = changed.keywords() else {
        panic!("changed fields must describe a string enum");
    };
    let changed = changed.enum_values.as_ref().unwrap();
    assert_eq!(changed.len(), 11);
    for field in changed {
        let contract_core::schema::ScalarLiteral::String(path) = field else {
            panic!("changed field must be a string");
        };
        assert!(stored.iter().any(|field| &field.name == path), "{path}");
    }

    for (ids, fields) in [
        ("all,a,", "all"),
        ("a", "all,derived"),
        ("a", "version"),
        ("a", "derived.changes"),
        ("a", "preview.tasks"),
    ] {
        assert!(TaskPreviewGetRequest::parse(ids, fields).is_err());
    }
}

#[test]
fn required_text_rejects_blank_values() {
    assert!(RequiredText::parse("goal", "ship it").is_ok());
    assert_eq!(
        RequiredText::parse("goal", "   "),
        Err(ModelError::EmptyText("goal"))
    );
}

#[test]
fn invalid_query_parameters_are_rejected_by_the_model() {
    for (ids, version, fields) in [
        ("all, D01", "latest", "all"),
        ("all,,all", "latest", "all"),
        ("D01", "0", "id"),
        ("D01", "-1", "id"),
        ("D01", "latest", "requests.0.text"),
        ("D01", "latest", "unknown"),
        ("D01", "latest", "all,id"),
    ] {
        assert!(RecordGetRequest::parse(RecordKind::Discussion, ids, version, fields).is_err());
    }
    assert!(RecordListRequest::parse(RecordKind::Correction, Some("open")).is_err());
    assert!(RecordListRequest::parse(RecordKind::Execution, Some("open")).is_err());
}

#[test]
fn invalid_record_filters_are_rejected_by_the_model() {
    for filters in [
        RecordListFilters {
            transitive: true,
            ..Default::default()
        },
        RecordListFilters {
            target_kind: Some(RecordKind::Task),
            ..Default::default()
        },
        RecordListFilters {
            task_ids: Some("T01"),
            ..Default::default()
        },
    ] {
        assert!(
            RecordListRequest::parse(RecordKind::Task, None)
                .unwrap()
                .with_filters(filters)
                .is_err()
        );
    }
}
