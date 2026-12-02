//! Declared examples of the Work CLI request contracts.

use std::collections::BTreeMap;

use contract_core::model::{ContractValue, Example};

use crate::{
    APPLY_REQUEST_SCHEMA, DISCUSSION_CREATE_SCHEMA, DISCUSSION_ITEM_SCHEMA,
    DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA, EXECUTION_RECORD_SCHEMA,
    PLANNING_CONTEXT_SCHEMA, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA, TASK_ACCEPTANCE_RECORD_SCHEMA,
    TASK_APPLY_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_CREATE_SCHEMA, TASK_PLAN_SCHEMA,
    TASK_PREVIEW_SCHEMA, TASK_RETIRE_SCHEMA, TASK_REVISE_SCHEMA,
};

fn text(value: &str) -> ContractValue {
    ContractValue::String(value.to_owned())
}

fn object(entries: Vec<(&str, ContractValue)>) -> ContractValue {
    ContractValue::Object(
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn origin() -> ContractValue {
    object(vec![("source", text("user"))])
}

fn draft() -> ContractValue {
    object(vec![
        ("schema", text(DRAFT_REQUEST_SCHEMA)),
        ("id", text("cor-1")),
        (
            "target",
            object(vec![
                ("kind", text("discussion")),
                ("id", text("disc-1")),
                ("version", ContractValue::Integer(1)),
            ]),
        ),
        ("statement", text("The requirement is export as PDF.")),
        ("reason", text("Mistyped requirement.")),
        ("origin", origin()),
    ])
}

fn task_plan_example() -> ContractValue {
    object(vec![
        ("schema", text(TASK_PLAN_SCHEMA)),
        ("id", text("plan-1")),
        (
            "drafts",
            ContractValue::Array(vec![object(vec![
                ("operation", text("create")),
                ("request", task_create()),
            ])]),
        ),
    ])
}

fn task_create() -> ContractValue {
    object(vec![
        ("schema", text(TASK_CREATE_SCHEMA)),
        ("id", text("task-1")),
        (
            "specification",
            object(vec![
                ("title", text("Report export")),
                ("goal", text("Users can export the report.")),
                (
                    "discussion_refs",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("disc-1")),
                        ("version", ContractValue::Integer(1)),
                        ("requirements", ContractValue::Array(Vec::new())),
                        ("constraints", ContractValue::Array(Vec::new())),
                        ("decisions", ContractValue::Array(Vec::new())),
                    ])]),
                ),
                (
                    "deliverables",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("dl1")),
                        ("text", text("Export as PDF.")),
                    ])]),
                ),
                (
                    "criteria",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("c1")),
                        ("text", text("The PDF opens.")),
                        ("deliverable_ids", ContractValue::Array(vec![text("dl1")])),
                    ])]),
                ),
            ]),
        ),
    ])
}

/// Examples keyed by contract identifier and scenario name.
pub fn contract_examples() -> BTreeMap<String, BTreeMap<String, Example>> {
    let sample = |id: &str, value: ContractValue| {
        (
            id.to_owned(),
            BTreeMap::from([(
                "default".to_owned(),
                Example {
                    valid: true,
                    example: value,
                },
            )]),
        )
    };
    let mut examples = BTreeMap::from([
        sample(
            DISCUSSION_CREATE_SCHEMA,
            object(vec![
                ("schema", text(DISCUSSION_CREATE_SCHEMA)),
                ("id", text("disc-1")),
                (
                    "requests",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("request-1")),
                        ("text", text("Add export to the report page.")),
                    ])]),
                ),
            ]),
        ),
        sample(
            DISCUSSION_ITEM_SCHEMA,
            object(vec![
                ("schema", text(DISCUSSION_ITEM_SCHEMA)),
                ("id", text("disc-1")),
                ("version", ContractValue::Integer(1)),
                (
                    "selector",
                    object(vec![("kind", text("request")), ("id", text("request-1"))]),
                ),
            ]),
        ),
        sample(
            DISCUSSION_ROUND_SCHEMA,
            object(vec![
                ("schema", text(DISCUSSION_ROUND_SCHEMA)),
                ("id", text("disc-1")),
                ("expected_version", ContractValue::Integer(1)),
                (
                    "ask",
                    object(vec![
                        ("id", text("q1")),
                        ("text", text("Which format?")),
                        (
                            "options",
                            ContractValue::Array(vec![
                                object(vec![("id", text("1")), ("text", text("CSV"))]),
                                object(vec![("id", text("2")), ("text", text("PDF"))]),
                            ]),
                        ),
                        ("recommendation", text("1")),
                        ("reason", text("Simplest to produce.")),
                    ]),
                ),
            ]),
        ),
        sample(DRAFT_REQUEST_SCHEMA, draft()),
        sample(TASK_CREATE_SCHEMA, task_create()),
        sample(
            TASK_REVISE_SCHEMA,
            object(vec![
                ("schema", text(TASK_REVISE_SCHEMA)),
                ("id", text("task-1")),
                ("expected_version", ContractValue::Integer(1)),
                ("reason", text("The user also wants CSV.")),
                (
                    "changes",
                    object(vec![(
                        "deliverables",
                        object(vec![(
                            "update",
                            ContractValue::Array(vec![object(vec![
                                ("id", text("dl1")),
                                ("text", text("Export as PDF and CSV.")),
                            ])]),
                        )]),
                    )]),
                ),
            ]),
        ),
        sample(
            TASK_RETIRE_SCHEMA,
            object(vec![
                ("schema", text(TASK_RETIRE_SCHEMA)),
                ("id", text("task-1")),
                ("expected_version", ContractValue::Integer(1)),
                ("reason", text("User cancelled delivery.")),
            ]),
        ),
        sample(TASK_PLAN_SCHEMA, task_plan_example()),
        sample(
            PLANNING_CONTEXT_SCHEMA,
            object(vec![
                ("schema", text(PLANNING_CONTEXT_SCHEMA)),
                (
                    "discussion_refs",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("disc-1")),
                        ("version", ContractValue::Integer(1)),
                        ("scope", object(vec![("kind", text("all"))])),
                    ])]),
                ),
                ("preview_id", text("plan-1")),
            ]),
        ),
        sample(
            TASK_PREVIEW_SCHEMA,
            object(vec![
                ("schema", text(TASK_PREVIEW_SCHEMA)),
                ("plan", task_plan_example()),
                (
                    "reviewed_dependencies",
                    object(vec![
                        ("records", ContractValue::Array(Vec::new())),
                        ("collections", ContractValue::Array(Vec::new())),
                    ]),
                ),
            ]),
        ),
        sample(
            TASK_APPLY_SCHEMA,
            object(vec![
                ("schema", text(TASK_APPLY_SCHEMA)),
                ("id", text("plan-1")),
                ("approved_digest", text("<exact digest approved by Host>")),
            ]),
        ),
        sample(
            TASK_COMPLETE_SCHEMA,
            object(vec![
                ("schema", text(TASK_COMPLETE_SCHEMA)),
                ("id", text("task-1")),
                ("expected_version", ContractValue::Integer(1)),
            ]),
        ),
        sample(
            EXECUTION_RECORD_SCHEMA,
            object(vec![
                ("schema", text(EXECUTION_RECORD_SCHEMA)),
                ("id", text("exec-1")),
                ("task_id", text("task-1")),
                ("task_version", ContractValue::Integer(1)),
                (
                    "attempt",
                    object(vec![
                        ("id", text("attempt-1")),
                        ("result", text("succeeded")),
                        (
                            "changes",
                            ContractValue::Array(vec![text("Added the export button.")]),
                        ),
                        (
                            "verification",
                            ContractValue::Array(vec![text("Ran the export test.")]),
                        ),
                    ]),
                ),
            ]),
        ),
        sample(
            TASK_ACCEPTANCE_RECORD_SCHEMA,
            object(vec![
                ("schema", text(TASK_ACCEPTANCE_RECORD_SCHEMA)),
                ("id", text("acc-1")),
                ("task_id", text("task-1")),
                ("task_version", ContractValue::Integer(1)),
                (
                    "conclusions",
                    ContractValue::Array(vec![object(vec![
                        ("criterion_id", text("c1")),
                        ("verdict", text("passed")),
                        ("evidence", text("Opened the exported PDF.")),
                        ("origin", object(vec![("source", text("host"))])),
                        ("dependency_refs", ContractValue::Array(Vec::new())),
                    ])]),
                ),
            ]),
        ),
        sample(
            REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
            object(vec![
                ("schema", text(REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA)),
                ("id", text("req-acc-1")),
                ("discussion_id", text("disc-1")),
                ("discussion_version", ContractValue::Integer(1)),
                ("scope", object(vec![("kind", text("discussion"))])),
                ("verdict", text("passed")),
                ("evidence", text("The user confirmed the result.")),
                ("origin", origin()),
                (
                    "task_refs",
                    ContractValue::Array(vec![object(vec![
                        ("kind", text("task")),
                        ("id", text("task-1")),
                        ("version", ContractValue::Integer(2)),
                    ])]),
                ),
            ]),
        ),
        sample(
            APPLY_REQUEST_SCHEMA,
            object(vec![
                ("schema", text(APPLY_REQUEST_SCHEMA)),
                ("draft", draft()),
                ("approved_candidate", text("<candidate text from preview>")),
                ("reviewed_target_version", ContractValue::Integer(1)),
            ]),
        ),
    ]);

    fn variant(
        examples: &mut BTreeMap<String, BTreeMap<String, Example>>,
        id: &str,
        name: &str,
        changes: Vec<(&str, ContractValue)>,
        omit: &[&str],
    ) {
        let ContractValue::Object(mut fields) = examples[id]["default"].example.clone() else {
            unreachable!("request example must be an object");
        };
        for (key, value) in changes {
            fields.insert(key.to_owned(), value);
        }
        for field in omit {
            fields.remove(*field);
        }
        examples.get_mut(id).expect("declared contract").insert(
            name.to_owned(),
            Example {
                valid: true,
                example: ContractValue::Object(fields),
            },
        );
    }

    variant(
        &mut examples,
        DISCUSSION_ROUND_SCHEMA,
        "answer",
        vec![
            ("expected_version", ContractValue::Integer(2)),
            (
                "answer",
                object(vec![("question_id", text("q1")), ("option_id", text("2"))]),
            ),
            (
                "changes",
                object(vec![(
                    "decisions",
                    object(vec![(
                        "add",
                        ContractValue::Array(vec![object(vec![
                            ("id", text("dec1")),
                            ("text", text("Use PDF")),
                        ])]),
                    )]),
                )]),
            ),
            (
                "round_evidence",
                ContractValue::Array(vec![object(vec![
                    (
                        "target",
                        object(vec![("kind", text("decision")), ("id", text("dec1"))]),
                    ),
                    (
                        "confirmed_by",
                        ContractValue::Array(vec![object(vec![
                            ("kind", text("answer")),
                            ("id", text("q1")),
                        ])]),
                    ),
                ])]),
            ),
            (
                "resolve_requests",
                ContractValue::Array(vec![text("request-1")]),
            ),
        ],
        &["ask"],
    );
    for (scenario, field, value) in [
        ("answer_text", "text", "PDF"),
        ("answer_request", "request_id", "request-1"),
    ] {
        variant(
            &mut examples,
            DISCUSSION_ROUND_SCHEMA,
            scenario,
            vec![
                ("expected_version", ContractValue::Integer(2)),
                (
                    "answer",
                    object(vec![("question_id", text("q1")), (field, text(value))]),
                ),
            ],
            &["ask"],
        );
    }
    for (kind, id) in [
        ("goal", ""),
        ("question", "q1"),
        ("requirement", "R01"),
        ("constraint", "C01"),
        ("decision", "dec1"),
        ("pending", "p1"),
    ] {
        let mut selector = vec![("kind", text(kind))];
        if !id.is_empty() {
            selector.push(("id", text(id)));
        }
        variant(
            &mut examples,
            DISCUSSION_ITEM_SCHEMA,
            kind,
            vec![
                ("version", ContractValue::Integer(3)),
                ("selector", object(selector)),
            ],
            &[],
        );
    }
    variant(
        &mut examples,
        PLANNING_CONTEXT_SCHEMA,
        "selected_requirements",
        vec![(
            "discussion_refs",
            ContractValue::Array(vec![object(vec![
                ("id", text("disc-1")),
                ("version", ContractValue::Integer(1)),
                (
                    "scope",
                    object(vec![
                        ("kind", text("requirements")),
                        ("requirement_ids", ContractValue::Array(vec![text("R01")])),
                    ]),
                ),
            ])]),
        )],
        &["preview_id"],
    );
    variant(
        &mut examples,
        REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
        "single_requirement",
        vec![(
            "scope",
            object(vec![
                ("kind", text("requirement")),
                ("requirement_id", text("R01")),
            ]),
        )],
        &[],
    );
    for (operation, id) in [
        ("revise", TASK_REVISE_SCHEMA),
        ("retire", TASK_RETIRE_SCHEMA),
    ] {
        let request = examples[id]["default"].example.clone();
        variant(
            &mut examples,
            TASK_PLAN_SCHEMA,
            operation,
            vec![(
                "drafts",
                ContractValue::Array(vec![object(vec![
                    ("operation", text(operation)),
                    ("request", request),
                ])]),
            )],
            &[],
        );
    }
    variant(
        &mut examples,
        TASK_PLAN_SCHEMA,
        "keep",
        vec![(
            "drafts",
            ContractValue::Array(vec![object(vec![
                ("operation", text("keep")),
                (
                    "request",
                    object(vec![
                        ("kind", text("task")),
                        ("id", text("task-1")),
                        ("version", ContractValue::Integer(1)),
                    ]),
                ),
            ])]),
        )],
        &[],
    );
    let stored_examples = [
        (
            "work-discussion",
            "3b29eb7d520eec8f44d95e82021d7580644762a1bf523a06069f937b441e0f2d",
            object(vec![
                ("schema", text("work-discussion")),
                ("id", text("disc-1")),
                ("version", ContractValue::Integer(1)),
                ("status", text("open")),
                (
                    "requests",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("R01")),
                        ("text", text("  Original request\n")),
                    ])]),
                ),
                (
                    "current_state",
                    object(vec![
                        ("goal", text("")),
                        ("requirements", ContractValue::Array(Vec::new())),
                        ("constraints", ContractValue::Array(Vec::new())),
                        ("decisions", ContractValue::Array(Vec::new())),
                    ]),
                ),
                ("open_request_ids", ContractValue::Array(vec![text("R01")])),
                ("questions", ContractValue::Array(Vec::new())),
                ("pending", ContractValue::Array(Vec::new())),
                ("round_evidence", ContractValue::Array(Vec::new())),
            ]),
        ),
        (
            "work-correction",
            "25f250b847ff06129f61eccfa6c1a41ee0105f8128cc6232b91e2cf28346789b",
            object(vec![
                ("schema", text("work-correction")),
                ("id", text("cor-1")),
                ("version", ContractValue::Integer(1)),
                (
                    "target",
                    object(vec![
                        ("kind", text("discussion")),
                        ("id", text("disc-1")),
                        ("version", ContractValue::Integer(1)),
                    ]),
                ),
                ("statement", text("Correct evidence.")),
                ("reason", text("Typo.")),
                ("origin", object(vec![("source", text("user"))])),
            ]),
        ),
        (
            "work-task",
            "5bbe3f87f673633a9f9d45e9a4a1c8a74bd89a7deb34a907dafcc53790e56859",
            object(vec![
                ("schema", text("work-task")),
                ("id", text("task-1")),
                ("version", ContractValue::Integer(1)),
                (
                    "specification",
                    object(vec![
                        ("title", text("Report")),
                        ("goal", text("Export report")),
                        (
                            "discussion_refs",
                            ContractValue::Array(vec![object(vec![
                                ("id", text("disc-1")),
                                ("version", ContractValue::Integer(1)),
                                ("requirements", ContractValue::Array(Vec::new())),
                                ("constraints", ContractValue::Array(Vec::new())),
                                ("decisions", ContractValue::Array(Vec::new())),
                            ])]),
                        ),
                        (
                            "deliverables",
                            ContractValue::Array(vec![object(vec![
                                ("id", text("d1")),
                                ("text", text("PDF")),
                            ])]),
                        ),
                        ("constraints", ContractValue::Array(Vec::new())),
                        ("decisions", ContractValue::Array(Vec::new())),
                        ("dependencies", ContractValue::Array(Vec::new())),
                        (
                            "criteria",
                            ContractValue::Array(vec![object(vec![
                                ("id", text("c1")),
                                ("text", text("PDF opens")),
                                ("deliverable_ids", ContractValue::Array(vec![text("d1")])),
                            ])]),
                        ),
                    ]),
                ),
                ("status", text("open")),
            ]),
        ),
        (
            "work-execution",
            "275535f2a3b793a14908c3fde7c45f72b798e2ee2215a8b3b4d91c889bde2d28",
            object(vec![
                ("schema", text("work-execution")),
                ("id", text("exec-1")),
                ("version", ContractValue::Integer(1)),
                ("task_id", text("task-1")),
                (
                    "attempts",
                    ContractValue::Array(vec![object(vec![
                        ("id", text("a1")),
                        ("task_version", ContractValue::Integer(1)),
                        ("result", text("succeeded")),
                        ("changes", ContractValue::Array(Vec::new())),
                        ("anomalies", ContractValue::Array(Vec::new())),
                        ("verification", ContractValue::Array(Vec::new())),
                        ("evidence", ContractValue::Array(Vec::new())),
                    ])]),
                ),
            ]),
        ),
        (
            "work-task-acceptance",
            "1b4abb1de263aa616bde52fd8bfbf3567c5d231244b36d4e521157c644e7118b",
            object(vec![
                ("schema", text("work-task-acceptance")),
                ("id", text("ta-1")),
                ("version", ContractValue::Integer(1)),
                ("task_id", text("task-1")),
                (
                    "conclusions",
                    ContractValue::Array(vec![object(vec![
                        ("criterion_id", text("c1")),
                        ("task_version", ContractValue::Integer(1)),
                        ("verdict", text("passed")),
                        ("evidence", text("PDF opens.")),
                        ("origin", object(vec![("source", text("user"))])),
                        ("correction_refs", ContractValue::Array(Vec::new())),
                    ])]),
                ),
            ]),
        ),
        (
            "work-requirement-acceptance",
            "fabdfaaa471db4b2d3c513fabcc869a77e32c36ce074ba7517e2f43683cdd9c3",
            object(vec![
                ("schema", text("work-requirement-acceptance")),
                ("id", text("ra-1")),
                ("version", ContractValue::Integer(1)),
                ("discussion_id", text("disc-1")),
                (
                    "conclusions",
                    ContractValue::Array(vec![object(vec![
                        ("discussion_version", ContractValue::Integer(1)),
                        ("scope", object(vec![("kind", text("discussion"))])),
                        ("verdict", text("passed")),
                        ("evidence", text("Verified.")),
                        ("origin", object(vec![("source", text("user"))])),
                        ("task_refs", ContractValue::Array(Vec::new())),
                        ("correction_refs", ContractValue::Array(Vec::new())),
                    ])]),
                ),
            ]),
        ),
    ];
    let mut repair = BTreeMap::new();
    let mut sealed = BTreeMap::new();
    for (schema, hash, formal_record) in stored_examples {
        let envelope = object(vec![
            ("digest", text(hash)),
            ("record", formal_record.clone()),
        ]);
        examples.insert(
            schema.to_owned(),
            BTreeMap::from([(
                "default".to_owned(),
                Example {
                    valid: true,
                    example: envelope.clone(),
                },
            )]),
        );
        let scenario = if schema == crate::DISCUSSION_SCHEMA {
            "default"
        } else {
            schema
        };
        repair.insert(
            scenario.to_owned(),
            Example {
                valid: true,
                example: object(vec![("record", formal_record)]),
            },
        );
        sealed.insert(
            scenario.to_owned(),
            Example {
                valid: true,
                example: envelope,
            },
        );
    }
    examples.insert(crate::RECORD_REPAIR_REQUEST.to_owned(), repair);
    examples.insert(crate::RECORD_SEAL_RESPONSE.to_owned(), sealed);
    examples.insert(
        crate::RECORD_VALIDATE_RESPONSE.to_owned(),
        BTreeMap::from([(
            "default".to_owned(),
            Example {
                valid: true,
                example: object(vec![
                    ("valid", ContractValue::Boolean(true)),
                    ("digest_status", text("missing")),
                ]),
            },
        )]),
    );
    examples
}
