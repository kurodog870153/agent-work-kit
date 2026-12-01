//! Public contract descriptions owned by the Work model.

use std::collections::BTreeMap;

use contract_core::model::{
    ContractDescription, ContractKind, ContractRecord, ContractValue, FieldDescription, FieldType,
    SchemaNode,
};

use crate::{
    APPLY_REQUEST_SCHEMA, CORRECTION_LIST_RESPONSE, CORRECTION_PREVIEW_RESPONSE,
    DISCUSSION_CREATE_SCHEMA, DISCUSSION_ITEM_RESPONSE, DISCUSSION_ITEM_SCHEMA,
    DISCUSSION_RESPONSE, DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA, EXECUTION_RECORD_SCHEMA,
    EXECUTION_RESPONSE, HISTORY_RESPONSE, PLANNING_CONTEXT_RESPONSE, PLANNING_CONTEXT_SCHEMA,
    PREVIEW_CONTEXT_RESPONSE, PROGRESS_RESPONSE, REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
    REQUIREMENT_ACCEPTANCE_RESPONSE, REQUIREMENT_CONTEXT_RESPONSE, SOURCE_CREATE_SCHEMA,
    SOURCE_RESPONSE, STATUS_RESPONSE, TASK_ACCEPTANCE_RECORD_SCHEMA, TASK_ACCEPTANCE_RESPONSE,
    TASK_APPLY_RESPONSE, TASK_APPLY_SCHEMA, TASK_COMPLETE_SCHEMA, TASK_CONTEXT_RESPONSE,
    TASK_CREATE_SCHEMA, TASK_PLAN_RESPONSE, TASK_PLAN_SCHEMA, TASK_PREVIEW_RESPONSE,
    TASK_PREVIEW_SCHEMA, TASK_RESPONSE, TASK_RETIRE_SCHEMA, TASK_REVISE_SCHEMA, TRACE_RESPONSE,
    WRITE_RESPONSE,
};

pub const DOMAIN: &str = "work";

fn scalar(field_type: FieldType, constraint: &str) -> SchemaNode {
    SchemaNode::Scalar {
        field_type,
        constraint: constraint.to_owned(),
    }
}

fn reference(name: &str) -> SchemaNode {
    SchemaNode::Reference {
        reference: name.to_owned(),
    }
}

fn array(items: SchemaNode) -> SchemaNode {
    SchemaNode::Array {
        items: Box::new(items),
        min_items: 0,
    }
}

fn nonempty_array(items: SchemaNode) -> SchemaNode {
    SchemaNode::Array {
        items: Box::new(items),
        min_items: 1,
    }
}

fn nullable(schema: SchemaNode) -> SchemaNode {
    SchemaNode::Nullable {
        schema: Box::new(schema),
    }
}

fn described(schema: SchemaNode, description: &str) -> SchemaNode {
    SchemaNode::Described {
        schema: Box::new(schema),
        description: description.to_owned(),
    }
}

fn constant(value: &str) -> SchemaNode {
    SchemaNode::Constant {
        value: ContractValue::String(value.to_owned()),
    }
}

fn object(fields: Vec<(&str, bool, SchemaNode)>) -> SchemaNode {
    SchemaNode::Object {
        required: fields
            .iter()
            .filter(|(_, required, _)| *required)
            .map(|(name, _, _)| (*name).to_owned())
            .collect(),
        properties: fields
            .into_iter()
            .map(|(name, _, schema)| (name.to_owned(), schema))
            .collect(),
        discriminator: None,
    }
}

fn record(
    id: &str,
    kind: ContractKind,
    fields: Vec<(&str, FieldType, bool, bool, SchemaNode)>,
    definitions: &BTreeMap<String, SchemaNode>,
) -> ContractRecord {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(name, field_type, required, nullable, schema)| {
            let (constant, schema) = match schema {
                SchemaNode::Constant { value } => (Some(value), None),
                other => (None, Some(other)),
            };
            FieldDescription {
                name: name.to_owned(),
                field_type,
                required,
                nullable,
                reference: None,
                constant,
                schema,
            }
        })
        .collect();
    let mut selected = BTreeMap::new();
    for field in &fields {
        if let Some(schema) = &field.schema {
            schema.collect_definitions(definitions, &mut selected);
        }
    }
    let names = |keep: bool| {
        fields
            .iter()
            .filter(|field| field.required == keep)
            .map(|field| field.name.clone())
            .collect::<Vec<_>>()
    };
    ContractRecord {
        description: ContractDescription {
            id: id.to_owned(),
            kind,
            caller_constructible: kind == ContractKind::SemanticRequest,
            required: names(true),
            optional: names(false),
            canonical_order: fields.iter().map(|field| field.name.clone()).collect(),
            fields,
            example: None,
        },
        definitions: selected,
    }
}

fn definitions() -> BTreeMap<String, SchemaNode> {
    BTreeMap::from([
        (
            "Diagnostic".to_owned(),
            object(vec![
                ("location", false, nullable(scalar(FieldType::String, ""))),
                ("expected", false, nullable(scalar(FieldType::String, ""))),
                ("hint", false, nullable(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "ErrorData".to_owned(),
            object(vec![
                ("reason", true, scalar(FieldType::String, "")),
                ("message", true, scalar(FieldType::String, "")),
                ("diagnostic", false, nullable(reference("Diagnostic"))),
            ]),
        ),
        (
            "SourceContent".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("text")),
                        (
                            "text",
                            true,
                            scalar(
                                FieldType::String,
                                "Non-blank text; preserve the original evidence verbatim.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("binary")),
                        (
                            "bytes",
                            true,
                            array(scalar(FieldType::Integer, "Integer from 0 through 255.")),
                        ),
                    ]),
                ],
            },
        ),
        (
            "Origin".to_owned(),
            object(vec![
                ("source", true, reference("OriginSource")),
                ("reference", false, nullable(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "OriginSource".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    constant("user"),
                    constant("host"),
                    constant("ai"),
                    constant("external"),
                ],
            },
        ),
        (
            "RequirementInput".to_owned(),
            described(
                object(vec![
                    ("id", true, scalar(FieldType::String, "Non-blank text.")),
                    ("text", true, scalar(FieldType::String, "Non-blank text.")),
                ]),
                "Use a unique request ID within the Discussion and preserve the original user request verbatim.",
            ),
        ),
        (
            "AnswerRequest".to_owned(),
            described(
                object(vec![
                    ("question_id", true, scalar(FieldType::String, "")),
                    ("option_id", false, nullable(scalar(FieldType::String, ""))),
                    ("text", false, nullable(scalar(FieldType::String, ""))),
                    ("request_id", false, nullable(scalar(FieldType::String, ""))),
                ]),
                "Use an existing unanswered question. At least one of option_id, text or request_id must be non-null; option_id must name an actual option. text and request_id are mutually exclusive; text must be non-blank, and request_id must name an existing original request.",
            ),
        ),
        (
            "StateChanges".to_owned(),
            object(vec![
                ("goal", false, nullable(scalar(FieldType::String, ""))),
                ("requirements", false, reference("ItemChanges_Item")),
                ("constraints", false, reference("ItemChanges_Item")),
                ("decisions", false, reference("ItemChanges_Decision")),
            ]),
        ),
        (
            "ItemChanges_Item".to_owned(),
            object(vec![
                ("add", false, array(reference("Item"))),
                ("update", false, array(reference("Item"))),
                ("remove", false, array(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "Item".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                ("text", true, scalar(FieldType::String, "")),
            ]),
        ),
        (
            "ItemChanges_Decision".to_owned(),
            object(vec![
                ("add", false, array(reference("Decision"))),
                ("update", false, array(reference("Decision"))),
                ("remove", false, array(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "Decision".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                ("text", true, scalar(FieldType::String, "")),
                (
                    "deferred_requirement_ids",
                    false,
                    array(scalar(FieldType::String, "")),
                ),
            ]),
        ),
        (
            "RoundEvidence".to_owned(),
            described(
                object(vec![
                    ("target", true, reference("StateTarget")),
                    (
                        "confirmed_by",
                        true,
                        nonempty_array(reference("EvidenceRef")),
                    ),
                ]),
                "Cover each changed effective target exactly once with actual unique confirmation references; no extra or missing target evidence.",
            ),
        ),
        (
            "StateTarget".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![("kind", true, constant("goal"))]),
                    object(vec![
                        ("kind", true, constant("requirement")),
                        ("id", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("kind", true, constant("constraint")),
                        ("id", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("kind", true, constant("decision")),
                        ("id", true, scalar(FieldType::String, "")),
                    ]),
                ],
            },
        ),
        (
            "EvidenceRef".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("request")),
                        ("id", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("kind", true, constant("answer")),
                        ("id", true, scalar(FieldType::String, "")),
                    ]),
                ],
            },
        ),
        (
            "NewPending".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                ("text", true, scalar(FieldType::String, "")),
            ]),
        ),
        (
            "Question".to_owned(),
            described(
                object(vec![
                    ("id", true, scalar(FieldType::String, "Non-blank text.")),
                    ("text", true, scalar(FieldType::String, "Non-blank text.")),
                    ("options", false, array(reference("QuestionOption"))),
                    (
                        "recommendation",
                        false,
                        nullable(scalar(FieldType::String, "")),
                    ),
                    ("reason", false, nullable(scalar(FieldType::String, ""))),
                    ("answer", false, nullable(reference("Answer"))),
                ]),
                "For a new question, use an unused ID, unique non-blank option IDs/text, and no existing answer. If present, recommendation must name an option. Ask only when there is no outstanding question.",
            ),
        ),
        (
            "QuestionOption".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                ("text", true, scalar(FieldType::String, "")),
            ]),
        ),
        (
            "Answer".to_owned(),
            object(vec![
                ("option_id", false, nullable(scalar(FieldType::String, ""))),
                ("text", false, nullable(scalar(FieldType::String, ""))),
                ("request_id", false, nullable(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "DiscussionItemSelector".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![("kind", true, constant("goal"))]),
                    object(vec![
                        ("kind", true, constant("request")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("question")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("requirement")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("constraint")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("decision")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("pending")),
                        (
                            "id",
                            true,
                            scalar(
                                FieldType::String,
                                "Actual item ID of the selected kind in the requested Discussion version.",
                            ),
                        ),
                    ]),
                ],
            },
        ),
        (
            "RecordRef".to_owned(),
            described(
                object(vec![
                    ("kind", true, reference("RecordKind")),
                    (
                        "id",
                        true,
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                    ),
                    (
                        "version",
                        true,
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295).",
                        ),
                    ),
                ]),
                "Use the actual kind, ID and published version of the referenced record, not a guessed ID or version.",
            ),
        ),
        (
            "RecordKind".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    constant("source"),
                    constant("discussion"),
                    constant("correction"),
                    constant("task"),
                    constant("execution"),
                    constant("task_acceptance"),
                    constant("requirement_acceptance"),
                ],
            },
        ),
        (
            "DiscussionItemValue".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("goal")),
                        ("value", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("kind", true, constant("request")),
                        ("value", true, reference("RequirementInput")),
                    ]),
                    object(vec![
                        ("kind", true, constant("question")),
                        ("value", true, reference("Question")),
                    ]),
                    object(vec![
                        ("kind", true, constant("requirement")),
                        ("value", true, reference("Item")),
                    ]),
                    object(vec![
                        ("kind", true, constant("constraint")),
                        ("value", true, reference("Item")),
                    ]),
                    object(vec![
                        ("kind", true, constant("decision")),
                        ("value", true, reference("Decision")),
                    ]),
                    object(vec![
                        ("kind", true, constant("pending")),
                        ("value", true, reference("Pending")),
                    ]),
                ],
            },
        ),
        (
            "Pending".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                ("text", true, scalar(FieldType::String, "")),
                ("resolved", false, scalar(FieldType::Boolean, "")),
            ]),
        ),
        (
            "CorrectionDraftRequest".to_owned(),
            object(vec![
                ("schema", true, constant(crate::DRAFT_REQUEST_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                ("target", true, reference("RecordRef")),
                ("statement", true, scalar(FieldType::String, "")),
                ("reason", true, scalar(FieldType::String, "")),
                (
                    "origin",
                    true,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
            ]),
        ),
        (
            "SourceRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::SOURCE_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("title", true, scalar(FieldType::String, "")),
                (
                    "locator",
                    true,
                    described(
                        scalar(FieldType::String, ""),
                        "Use the actual source locator.",
                    ),
                ),
                ("content", true, reference("SourceContent")),
                (
                    "content_length",
                    true,
                    scalar(FieldType::Integer, "Non-negative u64 integer."),
                ),
                ("content_digest", true, scalar(FieldType::String, "")),
                (
                    "origin",
                    true,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
            ]),
        ),
        (
            "CorrectionRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::CORRECTION_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("target", true, reference("RecordRef")),
                ("statement", true, scalar(FieldType::String, "")),
                ("reason", true, scalar(FieldType::String, "")),
                (
                    "origin",
                    true,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
            ]),
        ),
        (
            "DiscussionRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::DISCUSSION_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("status", true, reference("DiscussionStatus")),
                (
                    "requests",
                    true,
                    described(
                        array(reference("RequirementInput")),
                        "Preserve original user requests verbatim.",
                    ),
                ),
                ("current_state", true, reference("CurrentState")),
                (
                    "open_request_ids",
                    true,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "source_ids",
                    true,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                ("questions", true, array(reference("Question"))),
                ("pending", true, array(reference("Pending"))),
                ("round_evidence", true, array(reference("RoundEvidence"))),
            ]),
        ),
        (
            "DiscussionStatus".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![constant("open"), constant("closed")],
            },
        ),
        (
            "CurrentState".to_owned(),
            object(vec![
                ("goal", true, scalar(FieldType::String, "")),
                ("requirements", true, array(reference("Item"))),
                ("constraints", true, array(reference("Item"))),
                ("decisions", true, array(reference("Decision"))),
            ]),
        ),
        (
            "VersionSummary".to_owned(),
            object(vec![
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("status", true, reference("DiscussionStatus")),
                (
                    "questions",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                (
                    "answers",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                (
                    "decisions",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                (
                    "open_pending",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
            ]),
        ),
        (
            "RecordSummary".to_owned(),
            object(vec![
                ("kind", true, reference("RecordKind")),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "latest_version",
                    true,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
            ]),
        ),
        (
            "TaskSpecification".to_owned(),
            described(
                object(vec![
                    ("title", true, scalar(FieldType::String, "Non-blank text.")),
                    ("goal", true, scalar(FieldType::String, "Non-blank text.")),
                    ("discussion_refs", false, array(reference("DiscussionRef"))),
                    ("deliverables", true, nonempty_array(reference("Item"))),
                    ("constraints", false, array(reference("Item"))),
                    ("decisions", false, array(reference("Item"))),
                    (
                        "dependencies",
                        false,
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                    ),
                    ("criteria", true, nonempty_array(reference("Criterion"))),
                    (
                        "source_ids",
                        false,
                        described(
                            array(scalar(
                                FieldType::String,
                                "Non-empty ASCII letters, digits, hyphen or underscore.",
                            )),
                            "Use existing Source IDs when linking evidence.",
                        ),
                    ),
                ]),
                "Use unique IDs and references. Every deliverable needs a referenced criterion. Criterion references must name actual deliverables, Discussion item references must belong to the pinned version, and dependencies cannot include self, unknown or retired prerequisites for an open TASK, or form cycles.",
            ),
        ),
        (
            "DiscussionRef".to_owned(),
            described(
                object(vec![
                    (
                        "id",
                        true,
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                    ),
                    (
                        "version",
                        true,
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295).",
                        ),
                    ),
                    ("requirements", true, array(scalar(FieldType::String, ""))),
                    ("constraints", true, array(scalar(FieldType::String, ""))),
                    ("decisions", true, array(scalar(FieldType::String, ""))),
                ]),
                "Use an actual Discussion version and its effective requirement, constraint and decision IDs; no duplicate Discussion or item references.",
            ),
        ),
        (
            "Criterion".to_owned(),
            described(
                object(vec![
                    ("id", true, scalar(FieldType::String, "Non-blank text.")),
                    ("text", true, scalar(FieldType::String, "Non-blank text.")),
                    (
                        "deliverable_ids",
                        true,
                        array(scalar(FieldType::String, "")),
                    ),
                ]),
                "Use a unique criterion ID; deliverable_ids must name distinct existing deliverables. Together the criteria must cover all deliverables.",
            ),
        ),
        (
            "TaskChanges".to_owned(),
            object(vec![
                ("title", false, nullable(scalar(FieldType::String, ""))),
                ("goal", false, nullable(scalar(FieldType::String, ""))),
                (
                    "discussion_refs",
                    false,
                    reference("ItemChanges_DiscussionRef"),
                ),
                ("deliverables", false, reference("ItemChanges_Item")),
                ("constraints", false, reference("ItemChanges_Item")),
                ("decisions", false, reference("ItemChanges_Item")),
                ("dependencies", false, reference("ReferenceChanges")),
                ("criteria", false, reference("ItemChanges_Criterion")),
                (
                    "source_ids",
                    false,
                    described(
                        reference("ReferenceChanges"),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
            ]),
        ),
        (
            "ItemChanges_DiscussionRef".to_owned(),
            object(vec![
                ("add", false, array(reference("DiscussionRef"))),
                ("update", false, array(reference("DiscussionRef"))),
                ("remove", false, array(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "ReferenceChanges".to_owned(),
            object(vec![
                (
                    "add",
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "remove",
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
            ]),
        ),
        (
            "ItemChanges_Criterion".to_owned(),
            object(vec![
                ("add", false, array(reference("Criterion"))),
                ("update", false, array(reference("Criterion"))),
                ("remove", false, array(scalar(FieldType::String, ""))),
            ]),
        ),
        (
            "RequirementImpact".to_owned(),
            object(vec![
                (
                    "discussion_id",
                    true,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target Discussion ID.",
                    ),
                ),
                ("scope", true, reference("RequirementScope")),
            ]),
        ),
        (
            "RequirementScope".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![("kind", true, constant("discussion"))]),
                    object(vec![
                        ("kind", true, constant("requirement")),
                        ("requirement_id", true, scalar(FieldType::String, "")),
                    ]),
                ],
            },
        ),
        (
            "PlanningDiscussionRef".to_owned(),
            object(vec![
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("scope", true, reference("PlanningScope")),
            ]),
        ),
        (
            "PlanningScope".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![("kind", true, constant("all"))]),
                    object(vec![
                        ("kind", true, constant("requirements")),
                        (
                            "requirement_ids",
                            true,
                            array(scalar(FieldType::String, "")),
                        ),
                    ]),
                ],
            },
        ),
        (
            "TaskDraft".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("operation", true, constant("create")),
                        ("request", true, reference("TaskCreateRequest")),
                    ]),
                    object(vec![
                        ("operation", true, constant("revise")),
                        ("request", true, reference("TaskReviseRequest")),
                    ]),
                    object(vec![
                        ("operation", true, constant("retire")),
                        ("request", true, reference("TaskRetireRequest")),
                    ]),
                    object(vec![
                        ("operation", true, constant("keep")),
                        ("request", true, reference("RecordRef")),
                    ]),
                ],
            },
        ),
        (
            "TaskCreateRequest".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_CREATE_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                ("specification", true, reference("TaskSpecification")),
            ]),
        ),
        (
            "TaskReviseRequest".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_REVISE_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    true,
                    described(
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                        ),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                ("reason", true, scalar(FieldType::String, "")),
                ("changes", false, reference("TaskChanges")),
                (
                    "reconfirm_criteria",
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "reconfirm_requirements",
                    false,
                    array(reference("RequirementImpact")),
                ),
            ]),
        ),
        (
            "TaskRetireRequest".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_RETIRE_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    true,
                    described(
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                        ),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                ("reason", true, scalar(FieldType::String, "")),
            ]),
        ),
        (
            "RequirementResolution".to_owned(),
            object(vec![
                ("discussion_ref", true, reference("RecordRef")),
                ("requirement_id", true, scalar(FieldType::String, "")),
                ("resolution", true, reference("Resolution")),
            ]),
        ),
        (
            "Resolution".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("already_satisfied")),
                        ("acceptance_ref", true, reference("RecordRef")),
                    ]),
                    object(vec![
                        ("kind", true, constant("deferred")),
                        ("decision_id", true, scalar(FieldType::String, "")),
                    ]),
                ],
            },
        ),
        (
            "TaskPreview".to_owned(),
            object(vec![
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "discussion_refs",
                    true,
                    array(reference("PlanningDiscussionRef")),
                ),
                ("tasks", true, array(reference("TaskPlanItem"))),
                (
                    "requirement_resolutions",
                    true,
                    array(reference("RequirementResolution")),
                ),
                (
                    "reviewed_dependencies",
                    true,
                    described(
                        reference("ReviewedDependencies"),
                        "Use the exact dependency set returned by task plan and actually reviewed.",
                    ),
                ),
            ]),
        ),
        (
            "TaskPlanItem".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("create")),
                        ("candidate", true, reference("TaskRecord")),
                    ]),
                    object(vec![
                        ("kind", true, constant("revise")),
                        (
                            "expected_version",
                            true,
                            described(
                                scalar(
                                    FieldType::Integer,
                                    "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                                ),
                                "Use the actual current published version, or absence where permitted; do not guess.",
                            ),
                        ),
                        ("candidate", true, reference("TaskRecord")),
                    ]),
                    object(vec![
                        ("kind", true, constant("keep")),
                        ("task_ref", true, reference("RecordRef")),
                    ]),
                    object(vec![
                        ("kind", true, constant("retire")),
                        (
                            "expected_version",
                            true,
                            described(
                                scalar(
                                    FieldType::Integer,
                                    "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                                ),
                                "Use the actual current published version, or absence where permitted; do not guess.",
                            ),
                        ),
                        ("candidate", true, reference("TaskRecord")),
                    ]),
                ],
            },
        ),
        (
            "TaskRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("specification", true, reference("TaskSpecification")),
                ("status", true, reference("TaskStatus")),
                ("revision", false, nullable(reference("Revision"))),
                ("retirement", false, nullable(reference("Retirement"))),
            ]),
        ),
        (
            "TaskStatus".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![constant("open"), constant("completed"), constant("retired")],
            },
        ),
        (
            "Revision".to_owned(),
            object(vec![
                ("reason", true, scalar(FieldType::String, "")),
                (
                    "affected_criteria",
                    true,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "reconfirm_requirements",
                    true,
                    array(reference("RequirementImpact")),
                ),
            ]),
        ),
        (
            "Retirement".to_owned(),
            object(vec![("reason", true, scalar(FieldType::String, ""))]),
        ),
        (
            "ReviewedDependencies".to_owned(),
            object(vec![
                ("records", true, array(reference("Precondition"))),
                (
                    "collections",
                    true,
                    array(reference("CollectionPrecondition")),
                ),
            ]),
        ),
        (
            "Precondition".to_owned(),
            object(vec![
                ("kind", true, reference("RecordKind")),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "latest",
                    true,
                    nullable(scalar(FieldType::Integer, "Non-negative u32 integer.")),
                ),
            ]),
        ),
        (
            "CollectionPrecondition".to_owned(),
            object(vec![
                ("scope", true, reference("CollectionScope")),
                ("expected", true, array(reference("RecordRef"))),
            ]),
        ),
        (
            "CollectionScope".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("tasks_for_discussion")),
                        (
                            "discussion_id",
                            true,
                            described(
                                scalar(
                                    FieldType::String,
                                    "Non-empty ASCII letters, digits, hyphen or underscore.",
                                ),
                                "Use the actual target Discussion ID.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("tasks_depending_on_task")),
                        (
                            "task_id",
                            true,
                            described(
                                scalar(
                                    FieldType::String,
                                    "Non-empty ASCII letters, digits, hyphen or underscore.",
                                ),
                                "Use the actual target TASK ID.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("task_acceptance_for_task")),
                        (
                            "task_id",
                            true,
                            described(
                                scalar(
                                    FieldType::String,
                                    "Non-empty ASCII letters, digits, hyphen or underscore.",
                                ),
                                "Use the actual target TASK ID.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("executions_for_task")),
                        (
                            "task_id",
                            true,
                            described(
                                scalar(
                                    FieldType::String,
                                    "Non-empty ASCII letters, digits, hyphen or underscore.",
                                ),
                                "Use the actual target TASK ID.",
                            ),
                        ),
                    ]),
                    object(vec![
                        (
                            "kind",
                            true,
                            constant("requirement_acceptance_for_discussion"),
                        ),
                        (
                            "discussion_id",
                            true,
                            described(
                                scalar(
                                    FieldType::String,
                                    "Non-empty ASCII letters, digits, hyphen or underscore.",
                                ),
                                "Use the actual target Discussion ID.",
                            ),
                        ),
                    ]),
                    object(vec![
                        ("kind", true, constant("corrections_for_record")),
                        ("target_kind", true, reference("RecordKind")),
                        (
                            "target_id",
                            true,
                            scalar(
                                FieldType::String,
                                "Non-empty ASCII letters, digits, hyphen or underscore.",
                            ),
                        ),
                    ]),
                ],
            },
        ),
        (
            "RequirementContextData".to_owned(),
            object(vec![
                (
                    "schema",
                    true,
                    constant(crate::REQUIREMENT_CONTEXT_RESPONSE),
                ),
                ("discussion", true, reference("RecordRef")),
                ("current_state", true, reference("CurrentState")),
                (
                    "source_ids",
                    true,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                ("acceptance", true, nullable(reference("RecordRef"))),
                ("overall", true, reference("RequirementState")),
                (
                    "requirements",
                    true,
                    array(reference("RequirementItemState")),
                ),
                (
                    "conclusions",
                    true,
                    array(reference("RequirementConclusion")),
                ),
                ("corrections", true, array(reference("CorrectionRecord"))),
            ]),
        ),
        (
            "RequirementState".to_owned(),
            object(vec![
                ("verdict", true, nullable(reference("Verdict"))),
                ("needs_reconfirm", true, scalar(FieldType::Boolean, "")),
            ]),
        ),
        (
            "Verdict".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![constant("passed"), constant("failed")],
            },
        ),
        (
            "RequirementItemState".to_owned(),
            object(vec![
                ("requirement_id", true, scalar(FieldType::String, "")),
                ("state", true, reference("RequirementState")),
            ]),
        ),
        (
            "RequirementConclusion".to_owned(),
            object(vec![
                (
                    "discussion_version",
                    true,
                    described(
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                        ),
                        "Use the actual reviewed Discussion version.",
                    ),
                ),
                ("scope", true, reference("RequirementScope")),
                ("verdict", true, reference("Verdict")),
                (
                    "evidence",
                    true,
                    described(
                        scalar(FieldType::String, ""),
                        "Use actual evidence; never invent a passing result.",
                    ),
                ),
                (
                    "origin",
                    true,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
                ("task_refs", false, array(reference("RecordRef"))),
                (
                    "source_ids",
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                ("correction_refs", false, array(reference("RecordRef"))),
            ]),
        ),
        (
            "PlanningTask".to_owned(),
            object(vec![
                ("reference", true, reference("RecordRef")),
                ("status", true, reference("TaskStatus")),
                ("specification", true, reference("TaskSpecification")),
                ("criteria", true, array(reference("CriterionState"))),
                ("coverage", true, array(reference("RequirementCoverage"))),
                ("corrections", true, array(reference("CorrectionRecord"))),
            ]),
        ),
        (
            "CriterionState".to_owned(),
            object(vec![
                ("criterion_id", true, scalar(FieldType::String, "")),
                ("status", true, reference("CriterionStatus")),
            ]),
        ),
        (
            "CriterionStatus".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    constant("passed"),
                    constant("failed"),
                    constant("missing"),
                    constant("needs_reconfirm"),
                ],
            },
        ),
        (
            "RequirementCoverage".to_owned(),
            object(vec![
                ("discussion", true, reference("RecordRef")),
                (
                    "requirement_ids",
                    true,
                    array(scalar(FieldType::String, "")),
                ),
            ]),
        ),
        (
            "TaskPreviewEnvelope".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_PREVIEW_FILE_SCHEMA)),
                ("digest", true, scalar(FieldType::String, "")),
                ("preview", true, reference("TaskPreview")),
            ]),
        ),
        (
            "CandidateContext".to_owned(),
            object(vec![
                (
                    "task_id",
                    true,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target TASK ID.",
                    ),
                ),
                ("before", true, nullable(reference("RecordRef"))),
                ("changes", true, array(reference("TaskFieldBefore"))),
                ("kept_task", true, nullable(reference("TaskRecord"))),
                ("discussions", true, array(reference("ResolvedDiscussion"))),
            ]),
        ),
        (
            "TaskFieldBefore".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("field", true, constant("title")),
                        ("before", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("field", true, constant("goal")),
                        ("before", true, scalar(FieldType::String, "")),
                    ]),
                    object(vec![
                        ("field", true, constant("discussion_refs")),
                        ("before", true, array(reference("DiscussionRef"))),
                    ]),
                    object(vec![
                        ("field", true, constant("deliverables")),
                        ("before", true, array(reference("Item"))),
                    ]),
                    object(vec![
                        ("field", true, constant("constraints")),
                        ("before", true, array(reference("Item"))),
                    ]),
                    object(vec![
                        ("field", true, constant("decisions")),
                        ("before", true, array(reference("Item"))),
                    ]),
                    object(vec![
                        ("field", true, constant("dependencies")),
                        (
                            "before",
                            true,
                            array(scalar(
                                FieldType::String,
                                "Non-empty ASCII letters, digits, hyphen or underscore.",
                            )),
                        ),
                    ]),
                    object(vec![
                        ("field", true, constant("criteria")),
                        ("before", true, array(reference("Criterion"))),
                    ]),
                    object(vec![
                        ("field", true, constant("source_ids")),
                        (
                            "before",
                            true,
                            array(scalar(
                                FieldType::String,
                                "Non-empty ASCII letters, digits, hyphen or underscore.",
                            )),
                        ),
                    ]),
                    object(vec![
                        ("field", true, constant("status")),
                        ("before", true, reference("TaskStatus")),
                    ]),
                    object(vec![
                        ("field", true, constant("revision")),
                        ("before", true, nullable(reference("Revision"))),
                    ]),
                    object(vec![
                        ("field", true, constant("retirement")),
                        ("before", true, nullable(reference("Retirement"))),
                    ]),
                ],
            },
        ),
        (
            "ResolvedDiscussion".to_owned(),
            object(vec![
                ("reference", true, reference("DiscussionRef")),
                ("goal", true, scalar(FieldType::String, "")),
                ("requirements", true, array(reference("Item"))),
                ("constraints", true, array(reference("Item"))),
                ("decisions", true, array(reference("Decision"))),
                (
                    "source_ids",
                    true,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                (
                    "latest_version",
                    true,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                ("direct_changes", true, array(reference("StateTarget"))),
                ("other_changes", true, array(reference("StateTarget"))),
                ("corrections", true, array(reference("CorrectionRecord"))),
            ]),
        ),
        (
            "ResolutionContext".to_owned(),
            object(vec![
                ("discussion", true, reference("RecordRef")),
                ("requirement", true, reference("Item")),
                (
                    "evidence",
                    true,
                    described(
                        reference("ResolutionEvidence"),
                        "Use actual evidence; never invent a passing result.",
                    ),
                ),
            ]),
        ),
        (
            "ResolutionEvidence".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    object(vec![
                        ("kind", true, constant("deferred")),
                        ("value", true, reference("Decision")),
                    ]),
                    object(vec![
                        ("kind", true, constant("already_satisfied")),
                        ("value", true, reference("RequirementConclusion")),
                    ]),
                ],
            },
        ),
        (
            "TaskConclusion".to_owned(),
            object(vec![
                ("criterion_id", true, scalar(FieldType::String, "")),
                (
                    "task_version",
                    true,
                    described(
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                        ),
                        "Use the actual formal TASK version being executed or accepted.",
                    ),
                ),
                ("verdict", true, reference("Verdict")),
                (
                    "evidence",
                    true,
                    described(
                        scalar(FieldType::String, ""),
                        "Use actual evidence; never invent a passing result.",
                    ),
                ),
                (
                    "origin",
                    true,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
                (
                    "source_ids",
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                ("correction_refs", false, array(reference("RecordRef"))),
                (
                    "dependency_refs",
                    false,
                    described(
                        array(reference("RecordRef")),
                        "Use the actual completed prerequisite versions on which this conclusion relied.",
                    ),
                ),
            ]),
        ),
        (
            "DependencyContext".to_owned(),
            object(vec![
                ("reference", true, reference("RecordRef")),
                ("direct", true, scalar(FieldType::Boolean, "")),
                ("status", true, reference("TaskStatus")),
                ("criteria", true, array(reference("CriterionState"))),
                ("available", true, scalar(FieldType::Boolean, "")),
            ]),
        ),
        (
            "ExecutionContext".to_owned(),
            object(vec![
                ("reference", true, reference("RecordRef")),
                (
                    "attempts",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                ("latest_attempt", true, nullable(reference("Attempt"))),
            ]),
        ),
        (
            "Attempt".to_owned(),
            object(vec![
                ("id", true, scalar(FieldType::String, "")),
                (
                    "task_version",
                    true,
                    described(
                        scalar(
                            FieldType::Integer,
                            "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                        ),
                        "Use the actual formal TASK version being executed or accepted.",
                    ),
                ),
                ("result", true, reference("AttemptResult")),
                ("changes", false, array(scalar(FieldType::String, ""))),
                ("anomalies", false, array(scalar(FieldType::String, ""))),
                ("verification", false, array(scalar(FieldType::String, ""))),
                (
                    "evidence",
                    false,
                    described(
                        array(scalar(FieldType::String, "")),
                        "Use actual evidence; never invent a passing result.",
                    ),
                ),
            ]),
        ),
        (
            "AttemptResult".to_owned(),
            SchemaNode::Branch {
                alternatives: vec![
                    constant("succeeded"),
                    constant("failed"),
                    constant("interrupted"),
                ],
            },
        ),
        (
            "TaskPlanRequest".to_owned(),
            described(
                object(vec![
                    ("schema", true, constant(crate::TASK_PLAN_SCHEMA)),
                    (
                        "id",
                        true,
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                    ),
                    (
                        "discussion_refs",
                        false,
                        array(reference("PlanningDiscussionRef")),
                    ),
                    ("drafts", true, array(reference("TaskDraft"))),
                    (
                        "requirement_resolutions",
                        false,
                        array(reference("RequirementResolution")),
                    ),
                ]),
                "Each TASK may be addressed once. Use pinned current Discussion scopes, actual draft operations, and evidence or effective decisions for every selected requirement not covered by a TASK. Keep uses an actual current TASK reference.",
            ),
        ),
        (
            "AttemptInput".to_owned(),
            described(
                object(vec![
                    ("id", true, scalar(FieldType::String, "Non-blank text.")),
                    ("result", true, reference("AttemptResult")),
                    (
                        "changes",
                        false,
                        array(scalar(FieldType::String, "Non-blank text.")),
                    ),
                    (
                        "anomalies",
                        false,
                        array(scalar(FieldType::String, "Non-blank text.")),
                    ),
                    (
                        "verification",
                        false,
                        array(scalar(FieldType::String, "Non-blank text.")),
                    ),
                    (
                        "evidence",
                        false,
                        described(
                            array(scalar(FieldType::String, "Non-blank text.")),
                            "Use actual evidence; never invent a passing result.",
                        ),
                    ),
                ]),
                "The attempt ID must be unused in this Execution; changes, anomalies, verification and evidence entries must be non-blank. Record actual outcomes only.",
            ),
        ),
        (
            "ConclusionInput".to_owned(),
            described(
                object(vec![
                    ("criterion_id", true, scalar(FieldType::String, "")),
                    ("verdict", true, reference("Verdict")),
                    (
                        "evidence",
                        true,
                        described(
                            scalar(FieldType::String, "Non-blank text."),
                            "Use actual evidence; never invent a passing result.",
                        ),
                    ),
                    (
                        "origin",
                        true,
                        described(
                            reference("Origin"),
                            "Identify the actual origin of the evidence or conclusion.",
                        ),
                    ),
                    (
                        "source_ids",
                        false,
                        described(
                            array(scalar(
                                FieldType::String,
                                "Non-empty ASCII letters, digits, hyphen or underscore.",
                            )),
                            "Use existing Source IDs when linking evidence.",
                        ),
                    ),
                    ("correction_refs", false, array(reference("RecordRef"))),
                    (
                        "dependency_refs",
                        false,
                        described(
                            array(reference("RecordRef")),
                            "Use the actual completed prerequisite versions on which this conclusion relied.",
                        ),
                    ),
                ]),
                "Use an existing criterion in the actual TASK version and at most one conclusion per criterion; reference actual evidence and completed dependency versions.",
            ),
        ),
        (
            "ExecutionRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::EXECUTION_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                (
                    "task_id",
                    true,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target TASK ID.",
                    ),
                ),
                ("attempts", true, array(reference("Attempt"))),
            ]),
        ),
        (
            "TaskAcceptanceRecord".to_owned(),
            object(vec![
                ("schema", true, constant(crate::TASK_ACCEPTANCE_SCHEMA)),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                (
                    "task_id",
                    true,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target TASK ID.",
                    ),
                ),
                ("conclusions", true, array(reference("TaskConclusion"))),
            ]),
        ),
        (
            "RequirementAcceptanceRecord".to_owned(),
            object(vec![
                (
                    "schema",
                    true,
                    constant(crate::REQUIREMENT_ACCEPTANCE_SCHEMA),
                ),
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                (
                    "discussion_id",
                    true,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target Discussion ID.",
                    ),
                ),
                (
                    "conclusions",
                    true,
                    array(reference("RequirementConclusion")),
                ),
            ]),
        ),
        (
            "TaskTrace".to_owned(),
            object(vec![
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    true,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                ("status", true, reference("TaskStatus")),
                (
                    "discussions",
                    true,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "sources",
                    true,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                ("executions", true, array(reference("ExecutionTrace"))),
                (
                    "acceptance",
                    true,
                    nullable(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                ("criteria", true, array(reference("CriterionState"))),
            ]),
        ),
        (
            "ExecutionTrace".to_owned(),
            object(vec![
                (
                    "id",
                    true,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "attempts",
                    true,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
            ]),
        ),
    ])
}

/// Every public contract of the Work CLI.
pub fn contract_records() -> Vec<ContractRecord> {
    let definitions = definitions();
    vec![
        record(
            "work-error-response",
            ContractKind::Envelope,
            vec![
                ("status", FieldType::String, true, false, constant("error")),
                (
                    "error",
                    FieldType::Object,
                    true,
                    false,
                    reference("ErrorData"),
                ),
            ],
            &definitions,
        ),
        record(
            SOURCE_CREATE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::SOURCE_CREATE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "title",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, "Non-blank text."),
                ),
                (
                    "locator",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(FieldType::String, "Non-blank text."),
                        "Use the actual source locator.",
                    ),
                ),
                (
                    "content",
                    FieldType::Object,
                    false,
                    true,
                    described(
                        nullable(reference("SourceContent")),
                        "Supply actual text or binary content unless --from-file supplies the raw attachment; never supply both.",
                    ),
                ),
                (
                    "origin",
                    FieldType::Object,
                    true,
                    false,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            DISCUSSION_CREATE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DISCUSSION_CREATE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "requests",
                    FieldType::Array,
                    true,
                    false,
                    described(
                        nonempty_array(reference("RequirementInput")),
                        "Preserve at least one original user request verbatim; IDs must be unique.",
                    ),
                ),
                (
                    "source_ids",
                    FieldType::Array,
                    false,
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            DISCUSSION_ROUND_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DISCUSSION_ROUND_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "add_requests",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RequirementInput")),
                ),
                (
                    "resolve_requests",
                    FieldType::Array,
                    false,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "answer",
                    FieldType::Object,
                    false,
                    true,
                    nullable(reference("AnswerRequest")),
                ),
                (
                    "changes",
                    FieldType::Object,
                    false,
                    false,
                    reference("StateChanges"),
                ),
                (
                    "round_evidence",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RoundEvidence")),
                ),
                (
                    "add_pending",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("NewPending")),
                ),
                (
                    "resolve_pending",
                    FieldType::Array,
                    false,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "link_sources",
                    FieldType::Array,
                    false,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "ask",
                    FieldType::Object,
                    false,
                    true,
                    nullable(reference("Question")),
                ),
                (
                    "reopen",
                    FieldType::Boolean,
                    false,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
                (
                    "close",
                    FieldType::Boolean,
                    false,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
            ],
            &definitions,
        ),
        record(
            DISCUSSION_ITEM_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DISCUSSION_ITEM_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    FieldType::Integer,
                    false,
                    true,
                    nullable(scalar(FieldType::Integer, "Non-negative u32 integer.")),
                ),
                (
                    "selector",
                    FieldType::Object,
                    true,
                    false,
                    reference("DiscussionItemSelector"),
                ),
            ],
            &definitions,
        ),
        record(
            DISCUSSION_ITEM_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DISCUSSION_ITEM_RESPONSE),
                ),
                (
                    "reference",
                    FieldType::Object,
                    true,
                    false,
                    reference("RecordRef"),
                ),
                (
                    "item",
                    FieldType::Object,
                    true,
                    true,
                    nullable(reference("DiscussionItemValue")),
                ),
                (
                    "round_evidence",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RoundEvidence")),
                ),
            ],
            &definitions,
        ),
        record(
            DRAFT_REQUEST_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DRAFT_REQUEST_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "target",
                    FieldType::Object,
                    true,
                    false,
                    reference("RecordRef"),
                ),
                (
                    "statement",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, "Non-blank text."),
                ),
                (
                    "reason",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, "Non-blank text."),
                ),
                (
                    "origin",
                    FieldType::Object,
                    true,
                    false,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            APPLY_REQUEST_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::APPLY_REQUEST_SCHEMA),
                ),
                (
                    "draft",
                    FieldType::Object,
                    true,
                    false,
                    reference("CorrectionDraftRequest"),
                ),
                (
                    "approved_candidate",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(FieldType::String, ""),
                        "Use the exact reviewed candidate returned by correction preview and independently approved.",
                    ),
                ),
                (
                    "reviewed_target_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the version returned by correction preview.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            WRITE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::WRITE_RESPONSE),
                ),
                (
                    "kind",
                    FieldType::String,
                    true,
                    false,
                    reference("RecordKind"),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            SOURCE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::SOURCE_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("SourceRecord"),
                ),
                (
                    "referenced_by",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            DISCUSSION_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::DISCUSSION_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("DiscussionRecord"),
                ),
                (
                    "latest_version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            HISTORY_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::HISTORY_RESPONSE),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "versions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("VersionSummary")),
                ),
            ],
            &definitions,
        ),
        record(
            PROGRESS_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::PROGRESS_RESPONSE),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(
                        FieldType::Integer,
                        "Positive u32 integer (1 through 4294967295); use the actual version where a record is referenced.",
                    ),
                ),
                (
                    "status",
                    FieldType::String,
                    true,
                    false,
                    reference("DiscussionStatus"),
                ),
                (
                    "questions",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                (
                    "answered",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative usize integer."),
                ),
                (
                    "outstanding_question",
                    FieldType::Object,
                    true,
                    true,
                    nullable(reference("Question")),
                ),
                (
                    "open_pending",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("Pending")),
                ),
                (
                    "current_state",
                    FieldType::Object,
                    true,
                    false,
                    reference("CurrentState"),
                ),
                (
                    "open_requests",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RequirementInput")),
                ),
                (
                    "source_ids",
                    FieldType::Array,
                    true,
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            STATUS_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::STATUS_RESPONSE),
                ),
                (
                    "records",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RecordSummary")),
                ),
            ],
            &definitions,
        ),
        record(
            CORRECTION_PREVIEW_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::CORRECTION_PREVIEW_RESPONSE),
                ),
                (
                    "candidate",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, ""),
                ),
                (
                    "reviewed_target_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the version returned by correction preview.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            CORRECTION_LIST_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::CORRECTION_LIST_RESPONSE),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_CREATE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_CREATE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "specification",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskSpecification"),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_REVISE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_REVISE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "reason",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, "Non-blank text."),
                ),
                (
                    "changes",
                    FieldType::Object,
                    false,
                    false,
                    reference("TaskChanges"),
                ),
                (
                    "reconfirm_criteria",
                    FieldType::Array,
                    false,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "reconfirm_requirements",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RequirementImpact")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_RETIRE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_RETIRE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "reason",
                    FieldType::String,
                    true,
                    false,
                    scalar(FieldType::String, "Non-blank text."),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_PLAN_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_PLAN_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "discussion_refs",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("PlanningDiscussionRef")),
                ),
                (
                    "drafts",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("TaskDraft")),
                ),
                (
                    "requirement_resolutions",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RequirementResolution")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_PLAN_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_PLAN_RESPONSE),
                ),
                (
                    "preview",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskPreview"),
                ),
            ],
            &definitions,
        ),
        record(
            PLANNING_CONTEXT_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::PLANNING_CONTEXT_SCHEMA),
                ),
                (
                    "discussion_refs",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("PlanningDiscussionRef")),
                ),
                (
                    "preview_id",
                    FieldType::String,
                    false,
                    true,
                    described(
                        nullable(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use the existing working Preview ID.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            PLANNING_CONTEXT_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::PLANNING_CONTEXT_RESPONSE),
                ),
                (
                    "discussions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RequirementContextData")),
                ),
                (
                    "tasks",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("PlanningTask")),
                ),
                (
                    "working_preview",
                    FieldType::Object,
                    true,
                    true,
                    nullable(reference("TaskPreviewEnvelope")),
                ),
            ],
            &definitions,
        ),
        record(
            PREVIEW_CONTEXT_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::PREVIEW_CONTEXT_RESPONSE),
                ),
                (
                    "envelope",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskPreviewEnvelope"),
                ),
                (
                    "candidates",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CandidateContext")),
                ),
                (
                    "resolutions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ResolutionContext")),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
                (
                    "consistent",
                    FieldType::Boolean,
                    true,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
                (
                    "conflict",
                    FieldType::String,
                    true,
                    true,
                    nullable(scalar(FieldType::String, "")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_CONTEXT_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_CONTEXT_RESPONSE),
                ),
                (
                    "task",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskRecord"),
                ),
                (
                    "discussions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ResolvedDiscussion")),
                ),
                (
                    "criteria",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CriterionState")),
                ),
                (
                    "conclusions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("TaskConclusion")),
                ),
                (
                    "dependencies",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("DependencyContext")),
                ),
                (
                    "executions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("ExecutionContext")),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
                (
                    "execution_blockers",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "completion_blockers",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(FieldType::String, "")),
                ),
                (
                    "completable",
                    FieldType::Boolean,
                    true,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
            ],
            &definitions,
        ),
        record(
            REQUIREMENT_CONTEXT_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::REQUIREMENT_CONTEXT_RESPONSE),
                ),
                (
                    "discussion",
                    FieldType::Object,
                    true,
                    false,
                    reference("RecordRef"),
                ),
                (
                    "current_state",
                    FieldType::Object,
                    true,
                    false,
                    reference("CurrentState"),
                ),
                (
                    "source_ids",
                    FieldType::Array,
                    true,
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                (
                    "acceptance",
                    FieldType::Object,
                    true,
                    true,
                    nullable(reference("RecordRef")),
                ),
                (
                    "overall",
                    FieldType::Object,
                    true,
                    false,
                    reference("RequirementState"),
                ),
                (
                    "requirements",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RequirementItemState")),
                ),
                (
                    "conclusions",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RequirementConclusion")),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_PREVIEW_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_PREVIEW_SCHEMA),
                ),
                (
                    "plan",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskPlanRequest"),
                ),
                (
                    "expected_digest",
                    FieldType::String,
                    false,
                    true,
                    described(
                        nullable(scalar(FieldType::String, "")),
                        "Use the actual previous working Preview digest, or null for expected absence.",
                    ),
                ),
                (
                    "reviewed_dependencies",
                    FieldType::Object,
                    true,
                    false,
                    described(
                        reference("ReviewedDependencies"),
                        "Use the exact dependency set returned by task plan and actually reviewed.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_APPLY_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_APPLY_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "approved_digest",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(FieldType::String, ""),
                        "Use the exact digest of the saved, explicitly approved Preview; never generate or infer approval.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_PREVIEW_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_PREVIEW_RESPONSE),
                ),
                (
                    "envelope",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskPreviewEnvelope"),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_APPLY_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_APPLY_RESPONSE),
                ),
                (
                    "records",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RecordRef")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_COMPLETE_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_COMPLETE_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
            ],
            &definitions,
        ),
        record(
            EXECUTION_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::EXECUTION_RECORD_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "task_id",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target TASK ID.",
                    ),
                ),
                (
                    "task_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual formal TASK version being executed or accepted.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    false,
                    true,
                    described(
                        nullable(scalar(FieldType::Integer, "Non-negative u32 integer.")),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "attempt",
                    FieldType::Object,
                    true,
                    false,
                    reference("AttemptInput"),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_ACCEPTANCE_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_ACCEPTANCE_RECORD_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "task_id",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target TASK ID.",
                    ),
                ),
                (
                    "task_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual formal TASK version being executed or accepted.",
                    ),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    false,
                    true,
                    described(
                        nullable(scalar(FieldType::Integer, "Non-negative u32 integer.")),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "conclusions",
                    FieldType::Array,
                    true,
                    false,
                    nonempty_array(reference("ConclusionInput")),
                ),
            ],
            &definitions,
        ),
        record(
            REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA,
            ContractKind::SemanticRequest,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::REQUIREMENT_ACCEPTANCE_RECORD_SCHEMA),
                ),
                (
                    "id",
                    FieldType::String,
                    true,
                    false,
                    scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    ),
                ),
                (
                    "discussion_id",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        ),
                        "Use the actual target Discussion ID.",
                    ),
                ),
                (
                    "discussion_version",
                    FieldType::Integer,
                    true,
                    false,
                    described(
                        scalar(FieldType::Integer, "Non-negative u32 integer."),
                        "Use the actual reviewed Discussion version.",
                    ),
                ),
                (
                    "scope",
                    FieldType::Object,
                    true,
                    false,
                    reference("RequirementScope"),
                ),
                (
                    "expected_version",
                    FieldType::Integer,
                    false,
                    true,
                    described(
                        nullable(scalar(FieldType::Integer, "Non-negative u32 integer.")),
                        "Use the actual current published version, or absence where permitted; do not guess.",
                    ),
                ),
                (
                    "verdict",
                    FieldType::String,
                    true,
                    false,
                    reference("Verdict"),
                ),
                (
                    "evidence",
                    FieldType::String,
                    true,
                    false,
                    described(
                        scalar(FieldType::String, "Non-blank text."),
                        "Use actual evidence; never invent a passing result.",
                    ),
                ),
                (
                    "origin",
                    FieldType::Object,
                    true,
                    false,
                    described(
                        reference("Origin"),
                        "Identify the actual origin of the evidence or conclusion.",
                    ),
                ),
                (
                    "task_refs",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RecordRef")),
                ),
                (
                    "source_ids",
                    FieldType::Array,
                    false,
                    false,
                    described(
                        array(scalar(
                            FieldType::String,
                            "Non-empty ASCII letters, digits, hyphen or underscore.",
                        )),
                        "Use existing Source IDs when linking evidence.",
                    ),
                ),
                (
                    "correction_refs",
                    FieldType::Array,
                    false,
                    false,
                    array(reference("RecordRef")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskRecord"),
                ),
                (
                    "latest_version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                (
                    "criteria",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CriterionState")),
                ),
                (
                    "completable",
                    FieldType::Boolean,
                    true,
                    false,
                    scalar(FieldType::Boolean, ""),
                ),
                (
                    "executions",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "acceptance",
                    FieldType::String,
                    true,
                    true,
                    nullable(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            EXECUTION_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::EXECUTION_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("ExecutionRecord"),
                ),
                (
                    "latest_version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            TASK_ACCEPTANCE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TASK_ACCEPTANCE_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("TaskAcceptanceRecord"),
                ),
                (
                    "latest_version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                (
                    "criteria",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CriterionState")),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            REQUIREMENT_ACCEPTANCE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::REQUIREMENT_ACCEPTANCE_RESPONSE),
                ),
                (
                    "record",
                    FieldType::Object,
                    true,
                    false,
                    reference("RequirementAcceptanceRecord"),
                ),
                (
                    "latest_version",
                    FieldType::Integer,
                    true,
                    false,
                    scalar(FieldType::Integer, "Non-negative u32 integer."),
                ),
                (
                    "state",
                    FieldType::Object,
                    true,
                    false,
                    reference("RequirementState"),
                ),
                (
                    "requirements",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("RequirementItemState")),
                ),
                (
                    "corrections",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("CorrectionRecord")),
                ),
            ],
            &definitions,
        ),
        record(
            TRACE_RESPONSE,
            ContractKind::Response,
            vec![
                (
                    "schema",
                    FieldType::String,
                    true,
                    false,
                    constant(crate::TRACE_RESPONSE),
                ),
                (
                    "root",
                    FieldType::Object,
                    true,
                    false,
                    reference("RecordRef"),
                ),
                (
                    "sources",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "discussions",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
                (
                    "tasks",
                    FieldType::Array,
                    true,
                    false,
                    array(reference("TaskTrace")),
                ),
                (
                    "requirement_acceptances",
                    FieldType::Array,
                    true,
                    false,
                    array(scalar(
                        FieldType::String,
                        "Non-empty ASCII letters, digits, hyphen or underscore.",
                    )),
                ),
            ],
            &definitions,
        ),
    ]
}
