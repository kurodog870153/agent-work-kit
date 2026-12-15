use super::{
    Dir, PreviewEnvelope, QueryArray, ReviewedTask, TASK, get_all, listed_ids, ok, reason, run,
    seed, send, show, task_apply, task_preview, task_preview_with_digest, task_save,
};
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use work_cli::registry;

#[test]
fn apply_reports_the_conflicting_task_and_preserves_the_unpublished_plan() {
    use work_model::{
        TaskCreateRequest, TaskDraft, TaskPreviewApplyRequest, TaskPreviewSaveRequest,
    };

    let dir = Dir::new("preview-conflicting-task");
    let root = dir.project("data");
    seed(&root);
    let input = TaskPreviewSaveRequest {
        schema: work_model::TASK_PREVIEW_SAVE_SCHEMA.to_owned(),
        id: work_model::RecordId::parse("review").unwrap(),
        drafts: ["t1", "t2"]
            .into_iter()
            .map(|id| {
                TaskDraft::Create(
                    serde_json::from_str::<TaskCreateRequest>(&TASK.replace("task-1", id)).unwrap(),
                )
            })
            .collect(),
        discussion_refs: Vec::new(),
        requirement_resolutions: Vec::new(),
        expected_digest: None,
    };
    let saved: PreviewEnvelope = serde_json::from_str(ok(&send(
        &root,
        &["task-preview", "save"],
        &serde_json::to_string(&input).unwrap(),
    )))
    .unwrap();
    let later = TASK
        .replace("task-1", "t2")
        .replace("Export", "Unrelated title");
    ok(&task_save(&root, &later));
    let apply = TaskPreviewApplyRequest {
        schema: work_model::TASK_PREVIEW_APPLY_SCHEMA.to_owned(),
        id: input.id,
        approved_digest: saved.data.value.envelope.digest,
    };
    let output = send(
        &root,
        &["task-preview", "apply"],
        &serde_json::to_string(&apply).unwrap(),
    );
    assert_eq!(reason(&output), "version_conflict");
    assert!(output.stdout.contains("[task t2]"));
    assert_eq!(
        listed_ids(&show(&root, &["task", "list"])),
        [work_model::RecordId::parse("t2").unwrap()]
    );
    assert_eq!(
        listed_ids(&show(&root, &["task-preview", "list"])),
        [work_model::RecordId::parse("review").unwrap()]
    );
}

#[test]
fn task_preview_lifecycle_returns_all_candidate_variants_without_changing_storage() {
    use work_model::*;
    let dir = Dir::new("preview-query-lifecycle");
    let root = dir.project("data");
    assert!(listed_ids(&show(&root, &["task-preview", "list"])).is_empty());
    assert_eq!(
        reason(&show(
            &root,
            &["task-preview", "get", "--ids", "all", "--fields", "derived"]
        )),
        "not_found"
    );
    assert!(!PathBuf::from(&root).join(".work").exists());
    seed(&root);
    for name in ["task-1", "kept", "retired"] {
        ok(&task_save(&root, &TASK.replace("task-1", name)));
    }
    let mut created: TaskCreateRequest = serde_json::from_str(TASK).unwrap();
    created.id = RecordId::parse("created").unwrap();
    let request = TaskPreviewSaveRequest {
        schema: TASK_PREVIEW_SAVE_SCHEMA.to_owned(),
        id: RecordId::parse("review").unwrap(),
        expected_digest: None,
        discussion_refs: vec![],
        requirement_resolutions: vec![],
        drafts: vec![
            TaskDraft::Create(created),
            TaskDraft::Revise(Box::new(TaskReviseRequest {
                schema: TASK_REVISE_SCHEMA.to_owned(),
                id: RecordId::parse("task-1").unwrap(),
                expected_version: 1,
                reason: "PDF scope".to_owned(),
                changes: TaskChanges {
                    goal: Some("PDF".to_owned()),
                    ..Default::default()
                },
                reconfirm_criteria: vec![],
                reconfirm_requirements: vec![],
            })),
            TaskDraft::Keep(work_model::TaskKeepRequest {
                schema: work_model::TASK_KEEP_SCHEMA.to_owned(),
                id: RecordId::parse("kept").unwrap(),
                expected_version: 1,
            }),
            TaskDraft::Retire(TaskRetireRequest {
                schema: TASK_RETIRE_SCHEMA.to_owned(),
                id: RecordId::parse("retired").unwrap(),
                expected_version: 1,
                reason: "Cancelled".to_owned(),
            }),
        ],
    };
    let response = send(
        &root,
        &["task-preview", "save"],
        &serde_json::to_string(&request).unwrap(),
    );
    let saved: PreviewEnvelope = serde_json::from_str(ok(&response)).unwrap();
    let path = PathBuf::from(&root).join(".work/preview/task/review.json");
    let bytes = fs::read(&path).unwrap();
    assert_eq!(
        listed_ids(&show(&root, &["task-preview", "list"])),
        [RecordId::parse("review").unwrap()]
    );
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PreviewFields {
        id: RecordId,
        digest: String,
        preview: TaskPreview,
    }
    let output = show(
        &root,
        &[
            "task-preview",
            "get",
            "--ids",
            "review",
            "--fields",
            "preview",
        ],
    );
    let parsed: QueryArray<PreviewFields> = serde_json::from_str(ok(&output)).unwrap();
    assert_eq!(parsed.data.value[0].id.as_str(), "review");
    assert_eq!(
        parsed.data.value[0].digest,
        saved.data.value.envelope.digest
    );
    assert_eq!(
        parsed.data.value[0].preview,
        saved.data.value.envelope.preview
    );
    let wire = serde_json::from_str(&serde_json::to_string(&parsed.data.value).unwrap()).unwrap();
    contract_core::validation::validate_value(
        &registry().unwrap(),
        TASK_PREVIEW_GET_RESPONSE,
        &wire,
    )
    .unwrap();
    let all = show(
        &root,
        &["task-preview", "get", "--ids", "review", "--fields", "all"],
    );
    assert!(!ok(&all).contains("derived"));
    assert!(ok(&all).contains("reviewed_dependencies"));
    let derived = show(
        &root,
        &[
            "task-preview",
            "get",
            "--ids",
            "review",
            "--fields",
            "derived",
        ],
    );
    assert!(ok(&derived).contains(r#""conflict":null"#));
    assert!(ok(&derived).contains(r#""fields":["specification.goal","revision"]"#));
    assert!(ok(&derived).contains(r#""fields":["status","retirement"]"#));
    assert!(!ok(&derived).contains("reviewed_dependencies"));
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DerivedPreview {
        id: RecordId,
        digest: String,
        derived: DerivedFields,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct DerivedFields {
        conflict: Option<ConflictFields>,
        changes: Vec<ChangeFields>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ConflictFields {
        reason: String,
        records: Vec<SubjectFields>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct SubjectFields {
        kind: RecordKind,
        id: RecordId,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ChangeFields {
        task_id: RecordId,
        fields: Vec<String>,
    }
    let parsed: QueryArray<DerivedPreview> = serde_json::from_str(ok(&derived)).unwrap();
    assert!(parsed.data.value[0].derived.conflict.is_none());
    assert_eq!(parsed.data.value[0].derived.changes.len(), 4);
    let wire = serde_json::from_str(&serde_json::to_string(&parsed.data.value).unwrap()).unwrap();
    contract_core::validation::validate_value(
        &registry().unwrap(),
        TASK_PREVIEW_GET_RESPONSE,
        &wire,
    )
    .unwrap();
    let registry = registry().unwrap();
    for invalid in [
        r#"[{"id":"review","digest":"digest","derived":{"changes":[]}}]"#,
        r#"[{"id":"review","digest":"digest","derived":{"conflict":null}}]"#,
    ] {
        let wire = serde_json::from_str(invalid).unwrap();
        assert!(
            contract_core::validation::validate_value(&registry, TASK_PREVIEW_GET_RESPONSE, &wire)
                .is_err()
        );
    }
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(get_all::<TaskRecord>(&root, "task", "task-1")[0].version, 1);
    assert_eq!(
        show(
            &root,
            &[
                "task-preview",
                "get",
                "--ids",
                "review",
                "--fields",
                "preview",
                "--select",
                "preview.tasks=last"
            ]
        )
        .code,
        2
    );
    assert_eq!(
        reason(&show(
            &root,
            &[
                "task-preview",
                "get",
                "--ids",
                "review,missing",
                "--fields",
                "all"
            ]
        )),
        "not_found"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["task-preview", "save"],
            &serde_json::to_string(&request).unwrap()
        )),
        "version_conflict"
    );
    for extra in [["--version", "latest"], ["--status", "open"]] {
        assert_eq!(
            show(
                &root,
                &[
                    "task-preview",
                    "get",
                    "--ids",
                    "review",
                    "--fields",
                    "all",
                    extra[0],
                    extra[1]
                ]
            )
            .code,
            2
        );
    }
    ok(&task_apply(&root, &saved.data.value));
    assert!(!path.exists());
    let data = Path::new(&root).join(".work");
    assert!(data.join("lock").is_file());
    assert!(
        fs::read_to_string(data.join("preview-generation"))
            .unwrap()
            .parse::<u64>()
            .is_ok_and(|generation| generation > 0)
    );
    assert!(!data.join("write.tmp").exists());
    assert_eq!(get_all::<TaskRecord>(&root, "task", "task-1")[0].version, 2);
    assert_eq!(get_all::<TaskRecord>(&root, "task", "kept")[0].version, 1);
    assert_eq!(
        get_all::<TaskRecord>(&root, "task", "retired")[0].status,
        TaskStatus::Retired
    );
    assert_eq!(
        get_all::<TaskRecord>(&root, "task", "created")[0].version,
        1
    );
}

#[test]
fn preview_queries_propagate_formal_corruption_and_validate_all_physical_previews() {
    let dir = Dir::new("preview-query-corruption");
    let root = dir.project("data");
    seed(&root);
    let saved: PreviewEnvelope = serde_json::from_str(ok(&task_preview(&root, TASK))).unwrap();
    let preview_path = PathBuf::from(&root).join(".work/preview/task/plan-1.json");
    let preview_bytes = fs::read(&preview_path).unwrap();
    let formal_path = PathBuf::from(&root).join(".work/records/discussion/disc-1/v0001.json");
    let formal_bytes = fs::read(&formal_path).unwrap();
    fs::write(&formal_path, "broken formal record").unwrap();
    ok(&show(
        &root,
        &["task-preview", "get", "--ids", "plan-1", "--fields", "all"],
    ));
    assert_eq!(
        reason(&show(
            &root,
            &[
                "task-preview",
                "get",
                "--ids",
                "plan-1",
                "--fields",
                "derived"
            ]
        )),
        "invalid_record"
    );
    assert_eq!(
        reason(&task_apply(&root, &saved.data.value)),
        "invalid_record"
    );
    assert_eq!(fs::read(&preview_path).unwrap(), preview_bytes);
    assert!(
        !PathBuf::from(&root)
            .join(".work/records/task/task-1")
            .exists()
    );
    fs::write(&formal_path, &formal_bytes).unwrap();
    fs::write(
        &preview_path,
        String::from_utf8(preview_bytes.clone())
            .unwrap()
            .replace(&saved.data.value.envelope.digest, "invalid-digest"),
    )
    .unwrap();
    assert_eq!(
        reason(&show(&root, &["task-preview", "list"])),
        "invalid_record"
    );
    assert_eq!(
        reason(&show(
            &root,
            &["task-preview", "get", "--ids", "plan-1", "--fields", "all"]
        )),
        "invalid_record"
    );
    assert_eq!(
        reason(&show(
            &root,
            &[
                "task-preview",
                "get",
                "--ids",
                "plan-1",
                "--fields",
                "digest"
            ]
        )),
        "invalid_record"
    );
    fs::write(&preview_path, preview_bytes).unwrap();
    ok(&task_apply(&root, &saved.data.value));
    assert_eq!(fs::read(&formal_path).unwrap(), formal_bytes);
}

#[test]
fn task_requires_reviewed_candidate_and_dependency_versions() {
    let dir = Dir::new("task-review");
    let root = dir.project("data");
    seed(&root);
    assert_eq!(run(&["task", "create"]).code, 2);
    assert_eq!(run(&["task", "revise"]).code, 2);
    let reviewed: PreviewEnvelope = serde_json::from_str(ok(&task_preview(&root, TASK))).unwrap();
    assert_eq!(
        reason(&show(
            &root,
            &["task", "get", "--ids", "task-1", "--fields", "all"]
        )),
        "not_found"
    );
    assert!(
        reviewed
            .data
            .value
            .envelope
            .preview
            .reviewed_dependencies
            .records
            .iter()
            .any(|d| d.kind == work_model::RecordKind::Discussion
                && d.id.as_str() == "disc-1"
                && d.latest == Some(1))
    );
    let mut altered = ReviewedTask {
        envelope: reviewed.data.value.envelope.clone(),
    };
    altered.envelope.digest.push('!');
    assert_eq!(reason(&task_apply(&root, &altered)), "approval_mismatch");

    let round = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":1,"add_pending":[{"id":"p1","text":"recheck"}]}"#;
    ok(&send(&root, &["discussion", "round"], round));
    assert_eq!(
        reason(&task_apply(&root, &reviewed.data.value)),
        "version_conflict"
    );
    let current: PreviewEnvelope = serde_json::from_str(ok(&task_preview_with_digest(
        &root,
        TASK,
        Some(&reviewed.data.value.envelope.digest),
    )))
    .unwrap();
    ok(&task_apply(&root, &current.data.value));
    assert_eq!(reason(&task_apply(&root, &current.data.value)), "not_found");
}
