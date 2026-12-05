use super::*;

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
fn derived_catalog_contains_exactly_the_eight_approved_fields() {
    for (kind, expected) in [
        (
            RecordKind::Discussion,
            &["coverage", "overall", "requirements"][..],
        ),
        (
            RecordKind::Task,
            &["criteria", "execution_blockers", "other_changes"][..],
        ),
        (RecordKind::Correction, &[][..]),
        (RecordKind::Execution, &[][..]),
        (RecordKind::TaskAcceptance, &[][..]),
        (RecordKind::RequirementAcceptance, &[][..]),
    ] {
        let fields = record_query_schema(kind).unwrap().fields().unwrap();
        let mut derived = fields
            .iter()
            .filter_map(|field| field.name.strip_prefix("derived."))
            .filter(|path| !path.contains('.'))
            .collect::<Vec<_>>();
        derived.sort_unstable();
        assert_eq!(derived, expected, "{kind:?}");
        assert_eq!(
            fields.iter().any(|field| field.name == "derived"),
            !expected.is_empty(),
            "{kind:?}"
        );
        let query = RecordGetRequest::parse(kind, "all", "latest", "all").unwrap();
        assert!(!query.projection.includes("derived"), "{kind:?}");
    }

    let fields = preview_query_schema().unwrap().fields().unwrap();
    let mut derived = fields
        .iter()
        .filter_map(|field| field.name.strip_prefix("derived."))
        .filter(|path| !path.contains('.'))
        .collect::<Vec<_>>();
    derived.sort_unstable();
    assert_eq!(derived, ["changes", "conflict"]);
    let query = TaskPreviewGetRequest::parse("all", "all", &[]).unwrap();
    assert!(!query.projection.includes("derived"));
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
fn collection_descriptions_match_declared_identity_and_last_contracts() {
    for kind in RecordKind::ALL {
        let fields = record_query_schema(kind).unwrap().fields().unwrap();
        for rule in record_collection_rules(kind) {
            let field = fields
                .iter()
                .find(|field| field.name == rule.path)
                .unwrap_or_else(|| panic!("undeclared collection {} for {kind:?}", rule.path));
            assert!(
                field.description.contains(rule.identity),
                "missing identity {} on {}",
                rule.identity,
                rule.path
            );
            assert!(
                field.description.contains(if rule.ordered {
                    "last uses stored order"
                } else {
                    "last is not supported"
                }),
                "wrong last description on {}",
                rule.path
            );
        }
    }
}

#[test]
fn preview_selection_locates_all_four_variants_by_their_actual_identity() {
    use contract_core::schema::SchemaDocument;
    use contract_core::selection::CollectionContract;

    let id = |value: &str| RecordId::parse(value).unwrap();
    let candidate = |name: &str| TaskRecord {
        schema: TASK_SCHEMA.into(),
        id: id(name),
        version: 1,
        specification: TaskSpecification {
            title: "Export".into(),
            goal: "Export PDF".into(),
            discussion_refs: vec![DiscussionRef {
                id: id("D01"),
                version: 1,
                requirements: vec![],
                constraints: vec![],
                decisions: vec![],
            }],
            deliverables: vec![Item {
                id: "dl1".into(),
                text: "PDF".into(),
            }],
            constraints: vec![],
            decisions: vec![],
            dependencies: vec![],
            criteria: vec![Criterion {
                id: "c1".into(),
                text: "PDF opens".into(),
                deliverable_ids: vec!["dl1".into()],
            }],
        },
        status: TaskStatus::Open,
        revision: None,
        retirement: None,
    };
    let envelope = TaskPreviewEnvelope {
        schema: TASK_PREVIEW_FILE_SCHEMA.into(),
        digest: "unchanged-query-snapshot".into(),
        preview: TaskPreview {
            id: id("P01"),
            discussion_refs: vec![PlanningDiscussionRef {
                id: id("D01"),
                version: 1,
                scope: PlanningScope::All,
            }],
            tasks: vec![
                TaskPlanItem::Create {
                    candidate: candidate("created"),
                },
                TaskPlanItem::Revise {
                    expected_version: 1,
                    candidate: candidate("revised"),
                },
                TaskPlanItem::Keep {
                    task_ref: RecordRef {
                        kind: RecordKind::Task,
                        id: id("kept"),
                        version: 1,
                    },
                },
                TaskPlanItem::Retire {
                    expected_version: 1,
                    candidate: candidate("retired"),
                },
            ],
            requirement_resolutions: vec![],
            reviewed_dependencies: ReviewedDependencies {
                records: vec![],
                collections: vec![],
            },
        },
    };
    let schema = SchemaDocument::for_type::<TaskPreviewEnvelope>().unwrap();
    let fields = schema.fields().unwrap();
    for rule in TaskPreviewEnvelope::collection_rules() {
        let description = &fields
            .iter()
            .find(|field| field.name == rule.path)
            .unwrap()
            .description;
        assert!(description.contains(rule.identity));
        assert!(description.contains("last is not supported"));
    }
    let projection = FieldProjection::parse(&schema, "preview.tasks", &[], &[]).unwrap();
    for (selector, expected) in [
        ("preview.tasks.candidate.id=created", vec!["created"]),
        ("preview.tasks.candidate.id=revised", vec!["revised"]),
        ("preview.tasks.candidate.id=retired", vec!["retired"]),
        (
            "preview.tasks.candidate.id=created,retired,missing",
            vec!["created", "retired"],
        ),
        ("preview.tasks.task_ref.id=kept", vec!["kept"]),
        ("preview.tasks.candidate.id=kept", vec![]),
    ] {
        let selections = contract_core::selection::parse(
            &[selector.into()],
            TaskPreviewEnvelope::collection_rules(),
            &projection,
        )
        .unwrap();
        let mut selected = envelope.clone();
        selected.apply_selections(&selections);
        assert_eq!(
            selected
                .preview
                .tasks
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(selected.digest, envelope.digest);
    }
    for selectors in [
        vec!["preview.tasks=last"],
        vec!["preview.tasks.id=created"],
        vec![
            "preview.tasks.candidate.id=created",
            "preview.tasks.task_ref.id=kept",
        ],
    ] {
        assert!(
            contract_core::selection::parse(
                &selectors.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                TaskPreviewEnvelope::collection_rules(),
                &projection
            )
            .is_err()
        );
    }
    assert_eq!(envelope.preview.tasks.len(), 4);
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
fn preview_query_discovery_and_changed_fields_match_the_stored_contract() {
    use contract_core::schema::SchemaDocument;
    use contract_core::selection::CollectionContract;
    let fields = preview_query_schema().unwrap().fields().unwrap();
    for rule in TaskPreviewQueryRecord::collection_rules() {
        let field = fields.iter().find(|field| field.name == rule.path).unwrap();
        assert!(field.description.contains(rule.identity), "{}", rule.path);
        assert!(
            field.description.contains("last is not supported"),
            "{}",
            rule.path
        );
    }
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
    for (ids, projection, selectors) in [
        ("all,a", "all", vec![]),
        ("a", "all,derived", vec![]),
        ("a", "version", vec![]),
        ("a", "derived.consistent", vec![]),
        (
            "a",
            "derived.changes",
            vec!["derived.changes=last".to_owned()],
        ),
        (
            "a",
            "preview.tasks",
            vec![
                "preview.tasks.candidate.id=t".to_owned(),
                "preview.tasks.task_ref.id=t".to_owned(),
            ],
        ),
    ] {
        assert!(TaskPreviewGetRequest::parse(ids, projection, &selectors).is_err());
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
        ("all,D01", "latest", "all"),
        ("all,all", "latest", "all"),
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
