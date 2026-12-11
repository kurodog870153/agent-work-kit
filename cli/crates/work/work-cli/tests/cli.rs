//! CLI contract tests: Parser, Help, Schema and Serde stay consistent, and the
//! record commands behave end to end on temporary roots built by the test.

use std::fs;
use std::path::PathBuf;

use contract_core::clap_tree;
use work_cli::{Output, execute, registry};
use work_model::{
    CorrectionApplyRequest, CorrectionDraftRequest, DiscussionCreateRequest,
    DiscussionRoundRequest, ExecutionRecordRequest, RequirementAcceptanceRecordRequest,
    TaskAcceptanceRecordRequest, TaskCompleteRequest, TaskCreateRequest, TaskPreviewApplyRequest,
    TaskPreviewSaveRequest, TaskReviseRequest,
};

struct Dir(PathBuf);

impl Dir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "work-cli-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }

    fn path(&self, relative: &str) -> String {
        self.0.join(relative).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_stdin(args: &[&str], input: &str) -> Output {
    let mut all = vec!["work".to_owned()];
    all.extend(args.iter().map(|item| (*item).to_owned()));
    let input = input.to_owned();
    execute(&all, &mut || input.clone())
}

fn run(args: &[&str]) -> Output {
    run_stdin(args, "")
}

/// Run a record command against `root`, feeding `request` on standard input.
fn send(root: &str, command: &[&str], request: &str) -> Output {
    let mut args = command.to_vec();
    args.extend(["--root", root, "--request", "-"]);
    let output = run_stdin(&args, request);
    if output.code == 0 {
        use contract_core::schema::{ErrorFields, TypedEnvelope};
        let response: TypedEnvelope<serde::de::IgnoredAny, ErrorFields> =
            serde_json::from_str(&output.stdout).unwrap();
        let TypedEnvelope::Ok { data } = response else {
            panic!("expected typed success for {command:?}");
        };
        assert_eq!(
            data.schema,
            match command {
                ["correction", "preview"] => "work-correction-preview-response",
                ["task-preview", "save"] => "work-task-preview-save-response",
                ["task-preview", "apply"] => "work-task-preview-apply-response",
                _ => "work-write-response",
            }
        );
    }
    output
}

fn ok(output: &Output) -> &str {
    assert_eq!(output.code, 0, "{}{}", output.stdout, output.stderr);
    &output.stdout
}

fn status_data(output: &Output) -> work_model::WorkStatistics {
    #[derive(serde::Deserialize)]
    struct Envelope {
        data: contract_core::schema::TypedData<work_model::StatusData>,
    }
    let parsed: Envelope = serde_json::from_str(ok(output)).unwrap();
    assert_eq!(parsed.data.schema, work_model::STATUS_RESPONSE);
    parsed.data.value.statistics
}

fn listed_ids(output: &Output) -> Vec<work_model::RecordId> {
    #[derive(serde::Deserialize)]
    struct Envelope {
        data: contract_core::schema::TypedData<work_model::RecordListData>,
    }
    let parsed: Envelope = serde_json::from_str(ok(output)).unwrap();

    parsed.data.value.ids
}

#[derive(serde::Deserialize)]
struct QueryArray<T> {
    data: contract_core::schema::TypedData<Vec<T>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct DerivedResult<T> {
    id: work_model::RecordId,
    version: u32,
    derived: T,
}

fn derived_result<T: serde::de::DeserializeOwned>(
    root: &str,
    group: &str,
    id: &str,
    fields: &str,
) -> DerivedResult<T> {
    let output = run(&[
        group, "get", "--root", root, "--ids", id, "--fields", fields,
    ]);
    let mut records = serde_json::from_str::<QueryArray<DerivedResult<T>>>(ok(&output))
        .unwrap()
        .data
        .value;
    let record = records.remove(0);
    assert_eq!(record.id.as_str(), id);
    assert!(record.version > 0);
    record
}

#[test]
fn complete_derived_is_latest_only_and_share_formal_acceptance_rules() {
    use work_model::AcceptanceStatus;

    let dir = Dir::new("derived-queries");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, TASK));
    let criteria =
        || derived_result::<work_model::TaskDerived>(&root, "task", "task-1", "derived").derived;
    let initial = criteria();
    assert!(
        initial
            .criteria
            .iter()
            .all(|state| state.status == AcceptanceStatus::Missing)
    );
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, None, "c1", "passed"),
    ));
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, Some(1), "c2", "passed"),
    ));
    assert!(
        criteria()
            .criteria
            .iter()
            .all(|state| state.status == AcceptanceStatus::Passed)
    );
    ok(&send(&root, &["task", "complete"], &complete(1)));
    let blockers =
        derived_result::<work_model::TaskDerived>(&root, "task", "task-1", "derived").derived;
    assert_eq!(
        blockers.execution_blockers[0].reason,
        work_model::ExecutionBlockerReason::TaskNotOpen
    );
    let initial =
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived;
    assert_eq!(initial.overall, AcceptanceStatus::Missing);
    assert!(initial.requirements.is_empty() && initial.coverage.is_empty());
    ok(&send(
        &root,
        &["requirement-acceptance", "record"],
        &requirement(None, 2),
    ));
    assert_eq!(
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived
            .overall,
        AcceptanceStatus::Passed
    );
    ok(&task_save(&root, REVISE));
    let current = criteria().criteria;
    assert_eq!(current[0].status, AcceptanceStatus::NeedsReconfirm);
    assert_eq!(current[1].status, AcceptanceStatus::Passed);
    assert_eq!(
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived
            .overall,
        AcceptanceStatus::NeedsReconfirm
    );
    for version in ["1", "all"] {
        assert_eq!(
            reason(&run(&[
                "task",
                "get",
                "--root",
                &root,
                "--ids",
                "task-1",
                "--version",
                version,
                "--fields",
                "derived"
            ])),
            "invalid_request"
        );
    }
    let latest = run(&[
        "task",
        "get",
        "--root",
        &root,
        "--ids",
        "task-1",
        "--version",
        "3",
        "--fields",
        "derived",
    ]);
    ok(&latest);
    let stored = run(&[
        "task",
        "get",
        "--root",
        &root,
        "--ids",
        "task-1",
        "--version",
        "all",
        "--fields",
        "all",
    ]);
    assert!(!ok(&stored).contains("derived"));
}

fn get_all<T: serde::de::DeserializeOwned>(root: &str, group: &str, ids: &str) -> Vec<T> {
    let output = run(&[
        group, "get", "--root", root, "--ids", ids, "--fields", "all",
    ]);
    serde_json::from_str::<QueryArray<T>>(ok(&output))
        .unwrap()
        .data
        .value
}

fn seed_six(root: &str) {
    seed(root);
    ok(&task_save(root, TASK));
    ok(&send(root, &["execution", "record"], EXEC));
    ok(&send(root, &["execution", "record"], EXEC_RETRY));
    ok(&send(
        root,
        &["task-acceptance", "record"],
        &task_acceptance(1, None, "c1", "passed"),
    ));
    ok(&send(
        root,
        &["task-acceptance", "record"],
        &task_acceptance(1, Some(1), "c2", "passed"),
    ));
    ok(&send(root, &["task", "complete"], &complete(1)));
    ok(&send(
        root,
        &["requirement-acceptance", "record"],
        &requirement(None, 2),
    ));

    #[derive(serde::Deserialize)]
    struct Candidate {
        candidate: String,
        reviewed_target_version: u32,
    }
    #[derive(serde::Deserialize)]
    struct Preview {
        data: contract_core::schema::TypedData<Candidate>,
    }
    let preview: Preview =
        serde_json::from_str(ok(&send(root, &["correction", "preview"], DRAFT))).unwrap();
    let request = CorrectionApplyRequest {
        schema: "work-correction-apply-request".into(),
        draft: serde_json::from_str(DRAFT).unwrap(),
        approved_candidate: preview.data.value.candidate,
        reviewed_target_version: preview.data.value.reviewed_target_version,
    };
    ok(&send(
        root,
        &["correction", "apply"],
        &serde_json::to_string(&request).unwrap(),
    ));
}

#[test]
fn all_six_formal_groups_query_actual_records_and_preserve_typed_wire_shapes() {
    let dir = Dir::new("formal-queries");
    let root = dir.path("data");
    seed_six(root.as_str());
    for (group, expected) in [
        ("discussion", "disc-1"),
        ("correction", "cor-1"),
        ("task", "task-1"),
        ("execution", "exec-1"),
        ("task-acceptance", "acc-1"),
        ("requirement-acceptance", "req-1"),
    ] {
        let listed = run(&[group, "list", "--root", &root]);
        assert!(
            !listed.stdout.trim_end().contains('\n'),
            "query output is not compact"
        );
        assert_eq!(
            listed_ids(&listed),
            [work_model::RecordId::parse(expected).unwrap()]
        );
    }
    assert_eq!(
        get_all::<work_model::DiscussionRecord>(&root, "discussion", "all")[0].requests[0].text,
        "  raw\r\nAdd export "
    );
    assert_eq!(
        get_all::<work_model::CorrectionRecord>(&root, "correction", "cor-1")[0]
            .target
            .version,
        1
    );
    assert_eq!(
        get_all::<work_model::TaskRecord>(&root, "task", "task-1")[0].version,
        2
    );
    assert_eq!(
        get_all::<work_model::ExecutionRecord>(&root, "execution", "exec-1")[0]
            .attempts
            .len(),
        2
    );
    assert_eq!(
        get_all::<work_model::TaskAcceptanceRecord>(&root, "task-acceptance", "acc-1")[0]
            .conclusions
            .len(),
        2
    );
    assert_eq!(
        get_all::<work_model::RequirementAcceptanceRecord>(
            &root,
            "requirement-acceptance",
            "req-1"
        )[0]
        .conclusions
        .len(),
        1
    );

    #[derive(serde::Deserialize, serde::Serialize)]
    #[serde(deny_unknown_fields)]
    struct PartialTask {
        id: work_model::RecordId,
        version: u32,
        specification: work_model::TaskSpecification,
        status: work_model::TaskStatus,
    }
    let output = run(&[
        "task",
        "get",
        "--root",
        &root,
        "--ids",
        "task-1",
        "--fields",
        "specification,status",
    ]);
    let partial: QueryArray<PartialTask> = serde_json::from_str(ok(&output)).unwrap();
    assert_eq!(partial.data.value[0].id.as_str(), "task-1");
    assert_eq!(partial.data.value[0].version, 2);
    let full = get_all::<work_model::TaskRecord>(&root, "task", "task-1");
    assert_eq!(partial.data.value[0].specification, full[0].specification);
    assert_eq!(partial.data.value[0].status, full[0].status);
    let wire: contract_core::model::ContractValue =
        serde_json::from_str(&serde_json::to_string(&partial.data.value).unwrap()).unwrap();
    contract_core::validation::validate_value(
        &registry().unwrap(),
        "work-task-get-response",
        &wire,
    )
    .unwrap();
    assert!(
        listed_ids(&run(&[
            "execution",
            "list",
            "--root",
            &root,
            "--status",
            "failed"
        ]))
        .is_empty()
    );
    let summary = status_data(&run(&["status", "--root", &root]));
    assert_eq!(
        [
            summary.discussion.total,
            summary.correction.total,
            summary.task.total,
            summary.execution.total,
            summary.task_acceptance.total,
            summary.requirement_acceptance.total,
        ],
        [1; 6]
    );
    assert!(summary.execution.exists);
    assert_eq!(
        summary.execution.counts,
        [
            work_model::StatusCount {
                status: work_model::AttemptResult::Succeeded,
                count: 1
            },
            work_model::StatusCount {
                status: work_model::AttemptResult::Failed,
                count: 0
            },
            work_model::StatusCount {
                status: work_model::AttemptResult::Interrupted,
                count: 0
            },
        ]
    );
}

#[test]
fn empty_formal_lists_return_only_ids_and_get_all_is_an_empty_array() {
    let dir = Dir::new("empty-formal-queries");
    let root = dir.path("absent");
    for group in [
        "discussion",
        "correction",
        "task",
        "execution",
        "task-acceptance",
        "requirement-acceptance",
    ] {
        assert!(listed_ids(&run(&[group, "list", "--root", &root])).is_empty());
        let output = run(&[
            group, "get", "--root", &root, "--ids", "all", "--fields", "all",
        ]);
        let parsed: QueryArray<work_model::RecordRef> = serde_json::from_str(ok(&output)).unwrap();
        assert_eq!(parsed.data.schema, format!("work-{group}-get-response"));
        assert!(parsed.data.value.is_empty());
    }
    assert!(
        !std::path::Path::new(&root).exists(),
        "queries created a data root"
    );
}

#[test]
fn record_queries_reach_each_former_trace_anchor_and_all_related_evidence() {
    let dir = Dir::new("query-anchors");
    let root = dir.path("data");
    seed_six(&root);
    for (group, anchor, fields, expected) in [
        ("discussion", "disc-1", "id,requests", "Add export"),
        ("task", "task-1", "specification", "disc-1"),
        ("execution", "exec-1", "task_id,attempts", "task-1"),
        ("task-acceptance", "acc-1", "task_id,conclusions", "task-1"),
        (
            "requirement-acceptance",
            "req-1",
            "discussion_id,conclusions",
            "disc-1",
        ),
        (
            "correction",
            "cor-1",
            "target,statement",
            "Original request corrected",
        ),
    ] {
        let output = run(&[
            group, "get", "--root", &root, "--ids", anchor, "--fields", fields,
        ]);
        assert!(
            ok(&output).contains(expected),
            "missing anchor evidence for {group}"
        );
        // Follow actual formal references returned by each anchor. No expanded
        // context, synthesized links or preselected relationship IDs are used.
        let task_id = match group {
            "task" => Some(work_model::RecordId::parse(anchor).unwrap()),
            "execution" => Some(
                get_all::<work_model::ExecutionRecord>(&root, group, anchor)
                    .remove(0)
                    .task_id,
            ),
            "task-acceptance" => Some(
                get_all::<work_model::TaskAcceptanceRecord>(&root, group, anchor)
                    .remove(0)
                    .task_id,
            ),
            _ => None,
        };
        let discussion_id = match group {
            "discussion" => work_model::RecordId::parse(anchor).unwrap(),
            "requirement-acceptance" => {
                get_all::<work_model::RequirementAcceptanceRecord>(&root, group, anchor)
                    .remove(0)
                    .discussion_id
            }
            "correction" => {
                let target = get_all::<work_model::CorrectionRecord>(&root, group, anchor)
                    .remove(0)
                    .target;
                assert_eq!(target.kind, work_model::RecordKind::Discussion);
                let pinned = show(
                    &root,
                    &[
                        "discussion",
                        "get",
                        "--ids",
                        target.id.as_str(),
                        "--version",
                        &target.version.to_string(),
                        "--fields",
                        "requests",
                    ],
                );
                assert!(ok(&pinned).contains("Add export"));
                target.id
            }
            _ => {
                get_all::<work_model::TaskRecord>(&root, "task", task_id.as_ref().unwrap().as_str())
                    .remove(0)
                    .specification
                    .discussion_refs
                    .remove(0)
                    .id
            }
        };
        let tasks = listed_ids(&run(&[
            "task",
            "list",
            "--root",
            &root,
            "--discussion-ids",
            discussion_id.as_str(),
        ]));
        let task_id = task_id.unwrap_or_else(|| tasks[0].clone());
        assert!(tasks.contains(&task_id));
        assert_eq!(
            get_all::<work_model::DiscussionRecord>(&root, "discussion", discussion_id.as_str())[0]
                .requests[0]
                .id,
            "request-1"
        );
        assert_eq!(
            listed_ids(&run(&[
                "task",
                "list",
                "--root",
                &root,
                "--discussion-ids",
                discussion_id.as_str()
            ])),
            [work_model::RecordId::parse("task-1").unwrap()]
        );
        if group == "discussion" {
            for (related, flag, target, expected) in [
                ("execution", "--task-ids", task_id.as_str(), "exec-1"),
                ("task-acceptance", "--task-ids", task_id.as_str(), "acc-1"),
                (
                    "requirement-acceptance",
                    "--discussion-ids",
                    discussion_id.as_str(),
                    "req-1",
                ),
            ] {
                assert_eq!(
                    listed_ids(&run(&[related, "list", "--root", &root, flag, target])),
                    [work_model::RecordId::parse(expected).unwrap()]
                );
            }
            assert_eq!(
                listed_ids(&run(&[
                    "correction",
                    "list",
                    "--root",
                    &root,
                    "--target-kind",
                    "discussion",
                    "--target-ids",
                    discussion_id.as_str()
                ])),
                [work_model::RecordId::parse("cor-1").unwrap()]
            );
        }
    }
}

#[test]
fn cli_dependency_filters_follow_a_formally_published_diamond() {
    let dir = Dir::new("query-dependencies");
    let root = dir.path("data");
    seed(&root);
    ok(&send(
        &root,
        &["discussion", "create"],
        &DISCUSSION.replace("disc-1", "disc-2"),
    ));
    for (name, dependencies, discussion) in [
        ("T01", vec![], "disc-1"),
        ("T02", vec!["T01"], "disc-1"),
        ("T03", vec!["T01"], "disc-2"),
        ("T04", vec!["T02", "T03"], "disc-1"),
    ] {
        let mut request: TaskCreateRequest = serde_json::from_str(TASK).unwrap();
        request.id = work_model::RecordId::parse(name).unwrap();
        request.specification.dependencies = dependencies
            .into_iter()
            .map(|id| work_model::RecordId::parse(id).unwrap())
            .collect();
        request.specification.discussion_refs[0].id =
            work_model::RecordId::parse(discussion).unwrap();
        ok(&task_save(&root, &serde_json::to_string(&request).unwrap()));
    }
    for (filters, expected) in [
        (vec!["--dependency-ids", "T01"], vec!["T02", "T03"]),
        (
            vec![
                "--dependency-ids",
                "T01",
                "--transitive",
                "--discussion-ids",
                "disc-2",
                "--status",
                "open",
            ],
            vec!["T03"],
        ),
        (vec!["--dependent-ids", "T01"], vec![]),
    ] {
        let mut args = vec!["task", "list"];
        args.extend(filters);
        assert_eq!(
            listed_ids(&show(&root, &args))
                .iter()
                .map(work_model::RecordId::as_str)
                .collect::<Vec<_>>(),
            expected
        );
    }
    assert_eq!(
        reason(&show(&root, &["task", "list", "--transitive"])),
        "invalid_request"
    );
    assert_eq!(
        reason(&show(
            &root,
            &["task", "list", "--dependency-ids", "missing"]
        )),
        "not_found"
    );
}

#[test]
fn cli_preserves_complete_conclusions_and_rejects_select() {
    let dir = Dir::new("query-select");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, TASK));
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, None, "c1", "failed"),
    ));
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, Some(1), "c2", "passed"),
    ));
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, Some(2), "c1", "passed"),
    ));
    let output = run(&[
        "task-acceptance",
        "get",
        "--root",
        &root,
        "--ids",
        "acc-1",
        "--fields",
        "conclusions",
    ]);
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct SelectedAcceptance {
        id: work_model::RecordId,
        version: u32,
        conclusions: Vec<work_model::TaskConclusion>,
    }
    let selected: QueryArray<SelectedAcceptance> = serde_json::from_str(ok(&output)).unwrap();
    assert_eq!(selected.data.value[0].id.as_str(), "acc-1");
    assert_eq!(selected.data.value[0].version, 3);
    assert_eq!(selected.data.value[0].conclusions.len(), 3);
    assert_eq!(selected.data.value[0].conclusions[0].criterion_id, "c1");
    assert_eq!(
        selected.data.value[0].conclusions[2].verdict,
        work_model::Verdict::Passed
    );
    let history = run(&[
        "task-acceptance",
        "get",
        "--root",
        &root,
        "--ids",
        "acc-1",
        "--version",
        "1",
        "--fields",
        "conclusions",
    ]);
    assert!(ok(&history).contains("\"verdict\":\"failed\""));
    assert_eq!(
        run(&[
            "task-acceptance",
            "get",
            "--root",
            &root,
            "--ids",
            "acc-1",
            "--fields",
            "id",
            "--select",
            "conclusions=last",
        ])
        .code,
        2
    );
}

#[test]
fn query_history_errors_and_corruption_do_not_return_partial_success() {
    let dir = Dir::new("query-history-integrity");
    let root = dir.path("data");
    seed(&root);
    ok(&send(&root, &["discussion", "round"], ASK));
    ok(&send(&root, &["discussion", "round"], ANSWER));
    let output = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--version",
        "all",
        "--fields",
        "all",
    ]);
    let versions: QueryArray<work_model::DiscussionRecord> =
        serde_json::from_str(ok(&output)).unwrap();
    assert_eq!(
        versions
            .data
            .value
            .iter()
            .map(|record| record.version)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    for (ids, version, fields) in [
        ("disc-1,missing", "latest", "all"),
        ("disc-1", "4", "all"),
        ("disc-1", "latest", "unknown"),
        ("disc-1", "latest", "requests.text"),
        ("disc-1", "latest", "all,id"),
        ("all,disc-1", "latest", "id"),
    ] {
        let output = run(&[
            "discussion",
            "get",
            "--root",
            &root,
            "--ids",
            ids,
            "--version",
            version,
            "--fields",
            fields,
        ]);
        assert_eq!(
            output.code, 1,
            "{ids}/{version}/{fields}: {}",
            output.stdout
        );
        assert!(!output.stdout.contains("\"data\""));
    }
    let record_dir = dir.0.join("data/records/discussion/disc-1");
    let mut paths = fs::read_dir(&record_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    paths.sort();
    let latest = paths.last().unwrap();
    let bytes = fs::read_to_string(latest).unwrap();
    fs::write(latest, bytes.replace("Use PDF", "tampered")).unwrap();
    for command in [
        vec!["discussion", "list"],
        vec!["discussion", "get", "--ids", "disc-1", "--fields", "all"],
        vec!["status"],
    ] {
        let output = show(&root, &command);
        assert_eq!(reason(&output), "invalid_record");
        assert!(!output.stdout.contains("\"data\""));
    }
}

fn reason(output: &Output) -> String {
    assert_eq!(output.code, 1, "{}", output.stdout);
    let marker = "\"reason\": \"";
    let start = output.stdout.find(marker).expect("reason") + marker.len();
    output.stdout[start..]
        .split('"')
        .next()
        .expect("reason end")
        .to_owned()
}

const DISCUSSION: &str = r#"{"schema":"work-discussion-create-request","id":"disc-1","requests":[{"id":"request-1","text":"  raw\r\nAdd export "}]}"#;
const ASK: &str = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":1,"ask":{"id":"q1","text":"Format?","options":[{"id":"1","text":"CSV"},{"id":"2","text":"PDF"}],"recommendation":"1","reason":"simple"}}"#;
const ANSWER: &str = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":2,"answer":{"question_id":"q1","option_id":"2"},"changes":{"decisions":{"add":[{"id":"dec1","text":"Use PDF"}]}},"round_evidence":[{"target":{"kind":"decision","id":"dec1"},"confirmed_by":[{"kind":"answer","id":"q1"}]}],"resolve_requests":["request-1"]}"#;
const DRAFT: &str = r#"{"schema":"work-correction-draft-request","id":"cor-1","target":{"kind":"discussion","id":"disc-1","version":1},"statement":"Original request corrected","reason":"typo","origin":{"source":"user"}}"#;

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
    assert!(sub.stdout.contains("--root") && sub.stdout.contains("--request"));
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
            "--root",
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
            vec![group, "get", "--root", "x"],
            vec![group, "get", "--root", "x", "--ids", "all"],
            vec![group, "get", "--root", "x", "--fields", "all"],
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
            "--root",
            "x",
            "--ids",
            "all",
            "--fields",
            "all",
            "--version",
            "all",
        ],
        vec!["task-preview", "list", "--root", "x", "--status", "open"],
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
    for item in listed.data.value.commands {
        let response: Response<LeafDescription> =
            serde_json::from_str(ok(&run(&["describe", "--command", &item.command]))).unwrap();
        assert_eq!(
            response.data.schema,
            "contract-command-description-response"
        );
        assert_eq!(response.data.value.command, item.command);
        let command = response.data.value;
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
fn discussion_flow_end_to_end_with_resume_and_history() {
    let dir = Dir::new("flow");
    let root = dir.path("data");

    ok(&send(&root, &["discussion", "create"], DISCUSSION));
    assert_eq!(
        reason(&send(&root, &["discussion", "create"], DISCUSSION)),
        "already_exists"
    );
    ok(&send(&root, &["discussion", "round"], ASK));

    // A later session sees the open question and its numbered options.
    let progress = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "questions,pending",
    ]);
    let text = ok(&progress);
    assert!(text.contains("\"questions\"") && text.contains("\"text\":\"PDF\""));

    assert_eq!(
        reason(&send(&root, &["discussion", "round"], ASK)),
        "version_conflict"
    );
    let wrong = ANSWER.replace("\"option_id\":\"2\"", "\"option_id\":\"9\"");
    assert_eq!(
        reason(&send(&root, &["discussion", "round"], &wrong)),
        "rule_violation"
    );
    ok(&send(&root, &["discussion", "round"], ANSWER));
    assert_eq!(
        reason(&send(
            &root,
            &["discussion", "round"],
            &ANSWER.replace("\"expected_version\":2", "\"expected_version\":3")
        )),
        "rule_violation"
    );

    let history = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "all",
        "--version",
        "all",
    ]);
    let text = ok(&history);
    let records: QueryArray<work_model::DiscussionRecord> = serde_json::from_str(text).unwrap();
    assert_eq!(
        records
            .data
            .value
            .iter()
            .map(|record| record.version)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );

    let old = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "all",
        "--version",
        "2",
    ]);
    let records: QueryArray<work_model::DiscussionRecord> = serde_json::from_str(ok(&old)).unwrap();
    assert_eq!(records.data.value[0].version, 2);
    assert!(!old.stdout.contains("Use PDF"));
    let latest = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "all",
    ]);
    assert!(ok(&latest).contains("Use PDF"));

    assert!(latest.stdout.contains(r"  raw\r\nAdd export "));

    let status = run(&["status", "--root", &root]);
    assert_eq!(status_data(&status).discussion.total, 1);
    assert_eq!(
        reason(&run(&[
            "discussion",
            "get",
            "--root",
            &root,
            "--ids",
            "ghost",
            "--fields",
            "all"
        ])),
        "not_found"
    );
    assert_eq!(
        reason(&run(&[
            "discussion",
            "get",
            "--root",
            &root,
            "--ids",
            "bad id",
            "--fields",
            "all"
        ])),
        "invalid_request"
    );
    assert_eq!(
        reason(&run(&[
            "discussion",
            "get",
            "--root",
            &root,
            "--ids",
            "disc-1",
            "--fields",
            "all",
            "--version",
            "0"
        ])),
        "invalid_request"
    );
}

#[test]
fn bad_requests_are_rejected_without_writing() {
    let dir = Dir::new("bad");
    let root = dir.path("data");
    assert_eq!(
        reason(&send(&root, &["discussion", "create"], "{not json")),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["discussion", "create"],
            &DISCUSSION.replace("work-discussion-create-request", "other")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["discussion", "create"],
            &DISCUSSION.replace("\"requests\"", "\"missing\"")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["discussion", "create"],
            &DISCUSSION.replace("\"requests\"", "\"extra\":1,\"requests\"")
        )),
        "invalid_request"
    );
    let missing = run(&[
        "discussion",
        "create",
        "--root",
        &root,
        "--request",
        &dir.path("absent.json"),
    ]);
    assert_eq!(reason(&missing), "invalid_request");
    let summary = status_data(&run(&["status", "--root", &root]));
    assert_eq!(
        [
            summary.discussion.total,
            summary.correction.total,
            summary.task.total,
            summary.execution.total,
            summary.task_acceptance.total,
            summary.requirement_acceptance.total,
        ],
        [0; 6]
    );
}

#[test]
fn published_history_is_changed_only_by_an_approved_correction() {
    let dir = Dir::new("correction");
    let root = dir.path("data");
    ok(&send(&root, &["discussion", "create"], DISCUSSION));

    let preview = send(&root, &["correction", "preview"], DRAFT);
    let text = ok(&preview).to_owned();
    assert!(text.contains("\"reviewed_target_version\": 1"));
    assert!(
        listed_ids(&run(&[
            "correction",
            "list",
            "--root",
            &root,
            "--target-kind",
            "discussion",
            "--target-ids",
            "disc-1"
        ]))
        .is_empty()
    );

    // The candidate is the string value of the preview; extract it as typed data.
    let candidate = {
        let marker = "\"candidate\": ";
        let start = text.find(marker).unwrap() + marker.len();
        let end = text[start..].find("\",\n").unwrap() + 1;
        serde_json::from_str::<String>(&text[start..start + end]).unwrap()
    };
    let apply = |approved: &str, version: u32, draft: &str| {
        let request = format!(
            "{{\"schema\":\"work-correction-apply-request\",\"draft\":{draft},\"approved_candidate\":{},\"reviewed_target_version\":{version}}}",
            serde_json::to_string(approved).unwrap()
        );
        send(&root, &["correction", "apply"], &request)
    };
    assert_eq!(reason(&apply("", 1, DRAFT)), "approval_mismatch");
    assert_eq!(
        reason(&apply(
            &candidate,
            1,
            &DRAFT.replace("typo", "other reason")
        )),
        "approval_mismatch"
    );
    assert_eq!(reason(&apply(&candidate, 4, DRAFT)), "version_conflict");
    ok(&apply(&candidate, 1, DRAFT));
    assert_eq!(reason(&apply(&candidate, 1, DRAFT)), "already_exists");
    assert_eq!(
        reason(&send(&root, &["correction", "preview"], DRAFT)),
        "already_exists"
    );

    let shown = run(&[
        "discussion",
        "get",
        "--root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "all",
    ]);
    let text = ok(&shown);
    assert!(text.contains("  raw"));
    assert!(!text.contains("Original request corrected"));
    let correction = get_all::<work_model::CorrectionRecord>(&root, "correction", "cor-1");
    assert_eq!(correction[0].statement, "Original request corrected");
    assert_eq!(correction[0].target.version, 1);
    let listed = run(&[
        "correction",
        "list",
        "--root",
        &root,
        "--target-kind",
        "discussion",
        "--target-ids",
        "disc-1",
    ]);
    assert!(ok(&listed).contains("cor-1"));

    let missing_target = DRAFT
        .replace("cor-1", "cor-2")
        .replace("\"version\":1", "\"version\":3");
    assert_eq!(
        reason(&send(&root, &["correction", "preview"], &missing_target)),
        "not_found"
    );
    let on_correction = DRAFT
        .replace("cor-1", "cor-2")
        .replace("\"kind\":\"discussion\"", "\"kind\":\"correction\"");
    assert_eq!(
        reason(&send(&root, &["correction", "preview"], &on_correction)),
        "rule_violation"
    );
}

#[test]
fn incomplete_physical_records_are_absent_from_public_queries() {
    let dir = Dir::new("temporary-write");
    let root = dir.path("data");
    ok(&send(&root, &["discussion", "create"], DISCUSSION));
    let temporary = dir.0.join("data/write.tmp");
    fs::write(&temporary, "partial").unwrap();
    fs::create_dir_all(dir.0.join("data/records/discussion/half")).unwrap();
    let status = run(&["status", "--root", &root]);
    assert_eq!(status_data(&status).discussion.total, 1);
    assert_eq!(
        listed_ids(&run(&["discussion", "list", "--root", &root])),
        [work_model::RecordId::parse("disc-1").unwrap()]
    );
    ok(&send(
        &root,
        &["discussion", "create"],
        &DISCUSSION.replace("disc-1", "disc-2"),
    ));
    assert_eq!(
        get_all::<work_model::DiscussionRecord>(&root, "discussion", "disc-2")[0].version,
        1
    );
}

const TASK: &str = r#"{"schema":"work-task-create-request","id":"task-1","specification":{"title":"Export","goal":"Users can export","deliverables":[{"id":"dl1","text":"Export as PDF"}],"criteria":[{"id":"c1","text":"PDF opens","deliverable_ids":["dl1"]},{"id":"c2","text":"Docs updated","deliverable_ids":[]}],"discussion_refs":[{"id":"disc-1","version":1,"requirements":[],"constraints":[],"decisions":[]}]}}"#;
const EXEC: &str = r#"{"schema":"work-execution-record-request","id":"exec-1","task_id":"task-1","task_version":1,"attempt":{"id":"at-1","result":"failed","changes":["added button"],"anomalies":["timeout"]}}"#;
const EXEC_RETRY: &str = r#"{"schema":"work-execution-record-request","id":"exec-1","task_id":"task-1","task_version":1,"expected_version":1,"attempt":{"id":"at-2","result":"succeeded","changes":["fixed timeout"],"verification":["export test"]}}"#;
const REVISE: &str = r#"{"schema":"work-task-revise-request","id":"task-1","expected_version":2,"reason":"also CSV","changes":{"deliverables":{"update":[{"id":"dl1","text":"Export as PDF and CSV"}]},"criteria":{"update":[{"id":"c1","text":"PDF and CSV open","deliverable_ids":["dl1"]}]}},"reconfirm_requirements":[{"discussion_id":"disc-1","scope":{"kind":"discussion"}}]}"#;

#[derive(serde::Deserialize)]
struct PreviewEnvelope {
    data: contract_core::schema::TypedData<ReviewedTask>,
}

#[derive(serde::Deserialize)]
struct ReviewedTask {
    envelope: work_model::TaskPreviewEnvelope,
}

fn task_preview(root: &str, draft: &str) -> Output {
    task_preview_with_digest(root, draft, None)
}

fn task_preview_with_digest(root: &str, draft: &str, expected: Option<&str>) -> Output {
    let expected = serde_json::to_string(&expected).unwrap();
    send(
        root,
        &["task-preview", "save"],
        &format!(
            r#"{{"schema":"work-task-preview-save-request","id":"plan-1","drafts":[{draft}],"expected_digest":{expected}}}"#
        ),
    )
}

fn task_apply(root: &str, reviewed: &ReviewedTask) -> Output {
    let request = work_model::TaskPreviewApplyRequest {
        schema: "work-task-preview-apply-request".to_owned(),
        id: reviewed.envelope.preview.id.clone(),
        approved_digest: reviewed.envelope.digest.clone(),
    };
    send(
        root,
        &["task-preview", "apply"],
        &serde_json::to_string(&request).unwrap(),
    )
}

fn task_save(root: &str, draft: &str) -> Output {
    let preview = task_preview(root, draft);
    if preview.code != 0 {
        return preview;
    }
    let reviewed: PreviewEnvelope = serde_json::from_str(ok(&preview)).unwrap();
    task_apply(root, &reviewed.data.value)
}

#[test]
fn task_preview_lifecycle_returns_all_candidate_variants_without_changing_storage() {
    use work_model::*;
    let dir = Dir::new("preview-query-lifecycle");
    let root = dir.path("data");
    assert!(listed_ids(&show(&root, &["task-preview", "list"])).is_empty());
    assert_eq!(
        ok(&show(
            &root,
            &["task-preview", "get", "--ids", "all", "--fields", "derived"]
        )),
        "{\"status\":\"ok\",\"data\":{\"schema\":\"work-task-preview-get-response\",\"value\":[]}}\n"
    );
    assert!(!std::path::Path::new(&root).exists());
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
    let path = PathBuf::from(&root).join("preview/task/review.json");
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
        &["task-preview", "get", "--ids", "all", "--fields", "all"],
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
    let root = dir.path("data");
    seed(&root);
    let saved: PreviewEnvelope = serde_json::from_str(ok(&task_preview(&root, TASK))).unwrap();
    let preview_path = PathBuf::from(&root).join("preview/task/plan-1.json");
    let preview_bytes = fs::read(&preview_path).unwrap();
    let formal_path = PathBuf::from(&root).join("records/discussion/disc-1/v0001.json");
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
    assert!(!PathBuf::from(&root).join("records/task/task-1").exists());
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
            &["task-preview", "get", "--ids", "all", "--fields", "all"]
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

fn complete(version: u32) -> String {
    format!(
        r#"{{"schema":"work-task-complete-request","id":"task-1","expected_version":{version}}}"#
    )
}

fn task_acceptance(version: u32, expected: Option<u32>, criterion: &str, verdict: &str) -> String {
    let expected = expected.map_or(String::new(), |v| format!(r#","expected_version":{v}"#));
    format!(
        r#"{{"schema":"work-task-acceptance-record-request","id":"acc-1","task_id":"task-1","task_version":{version}{expected},"conclusions":[{{"criterion_id":"{criterion}","verdict":"{verdict}","evidence":"checked","origin":{{"source":"host"}}}}]}}"#
    )
}

fn requirement(expected: Option<u32>, task_version: u32) -> String {
    let expected = expected.map_or(String::new(), |v| format!(r#","expected_version":{v}"#));
    format!(
        r#"{{"schema":"work-requirement-acceptance-record-request","id":"req-1","discussion_id":"disc-1","discussion_version":1,"scope":{{"kind":"discussion"}}{expected},"verdict":"passed","evidence":"user confirmed","origin":{{"source":"user"}},"task_refs":[{{"kind":"task","id":"task-1","version":{task_version}}}]}}"#
    )
}

fn seed(root: &str) {
    ok(&send(root, &["discussion", "create"], DISCUSSION));
}

fn show(root: &str, args: &[&str]) -> Output {
    let mut all = args.to_vec();
    all.extend(["--root", root]);
    run(&all)
}

#[test]
fn task_execution_and_acceptance_queries_end_to_end_with_revision() {
    let dir = Dir::new("task");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, TASK));
    assert_eq!(reason(&task_save(&root, TASK)), "already_exists");

    // Execution keeps both attempts; it never completes or accepts anything.
    ok(&send(&root, &["execution", "record"], EXEC));
    ok(&send(&root, &["execution", "record"], EXEC_RETRY));
    let execution = show(
        &root,
        &["execution", "get", "--ids", "exec-1", "--fields", "all"],
    );
    let text = ok(&execution);
    assert!(text.contains("\"at-1\"") && text.contains("\"at-2\"") && text.contains("timeout"));
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(1))),
        "rule_violation"
    );

    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, None, "c1", "passed"),
    ));
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(1))),
        "rule_violation"
    );
    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(1, Some(1), "c2", "passed"),
    ));
    let criteria = derived_result::<work_model::TaskDerived>(&root, "task", "task-1", "derived")
        .derived
        .criteria;
    assert!(
        criteria
            .iter()
            .all(|criterion| criterion.status == work_model::AcceptanceStatus::Passed)
    );
    ok(&send(&root, &["task", "complete"], &complete(1)));
    assert!(
        ok(&show(
            &root,
            &["task", "get", "--ids", "task-1", "--fields", "all"]
        ))
        .contains("\"status\":\"completed\"")
    );

    // Requirement Acceptance is separate: completion did not create it.
    assert_eq!(
        reason(&show(
            &root,
            &[
                "requirement-acceptance",
                "get",
                "--ids",
                "req-1",
                "--fields",
                "all"
            ]
        )),
        "not_found"
    );
    ok(&send(
        &root,
        &["requirement-acceptance", "record"],
        &requirement(None, 2),
    ));
    let req = show(
        &root,
        &[
            "requirement-acceptance",
            "get",
            "--ids",
            "req-1",
            "--fields",
            "all",
        ],
    );
    assert!(ok(&req).contains("\"verdict\":\"passed\""));
    assert_eq!(
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived
            .overall,
        work_model::AcceptanceStatus::Passed
    );

    // Revise: the changed criterion and the requirement must be confirmed again.
    ok(&task_save(&root, REVISE));
    let shown = show(
        &root,
        &[
            "task",
            "get",
            "--ids",
            "task-1",
            "--fields",
            "status,derived",
        ],
    );
    let text = ok(&shown);
    assert!(
        text.contains("\"status\":\"open\"") && text.contains("needs_reconfirm"),
        "{text}"
    );
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(3))),
        "rule_violation"
    );
    assert_eq!(
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived
            .overall,
        work_model::AcceptanceStatus::NeedsReconfirm
    );

    // History is kept: version 2 still shows the completed TASK and old text.
    let old = show(
        &root,
        &[
            "task",
            "get",
            "--ids",
            "task-1",
            "--fields",
            "all",
            "--version",
            "2",
        ],
    );
    let text = ok(&old);
    assert!(text.contains("\"status\":\"completed\"") && text.contains("\"text\":\"PDF opens\""));

    ok(&send(
        &root,
        &["task-acceptance", "record"],
        &task_acceptance(3, Some(2), "c1", "passed"),
    ));
    ok(&send(&root, &["task", "complete"], &complete(3)));
    ok(&send(
        &root,
        &["requirement-acceptance", "record"],
        &requirement(Some(1), 4),
    ));
    assert_eq!(
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived
            .overall,
        work_model::AcceptanceStatus::Passed
    );
    let acceptance = show(
        &root,
        &[
            "task-acceptance",
            "get",
            "--ids",
            "acc-1",
            "--fields",
            "all",
        ],
    );
    assert_eq!(
        ok(&acceptance).matches("\"criterion_id\":\"c1\"").count(),
        2
    );
}

#[test]
fn task_commands_reject_bad_requests_without_writing() {
    let dir = Dir::new("task-bad");
    let root = dir.path("data");
    assert_eq!(reason(&task_save(&root, TASK)), "not_found");
    seed(&root);
    let no_criteria = TASK.replace(
        r#""criteria":[{"id":"c1","text":"PDF opens","deliverable_ids":["dl1"]},{"id":"c2","text":"Docs updated","deliverable_ids":[]}],"#,
        r#""criteria":[],"#,
    );
    for bad in [
        no_criteria,
        TASK.replace("task-1", "bad id"),
        TASK.replace("\"goal\"", "\"extra\":1,\"goal\""),
    ] {
        assert!(
            ["invalid_request", "rule_violation"]
                .contains(&reason(&task_save(&root, &bad)).as_str())
        );
    }
    assert_eq!(
        reason(&send(
            &root,
            &["task-acceptance", "record"],
            &task_acceptance(1, None, "c1", "passed")
        )),
        "not_found"
    );
    ok(&task_save(&root, TASK));
    assert_eq!(
        reason(&send(
            &root,
            &["task-acceptance", "record"],
            &task_acceptance(1, None, "zz", "passed")
        )),
        "rule_violation"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["task-acceptance", "record"],
            &task_acceptance(5, None, "c1", "passed")
        )),
        "version_conflict"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["task-acceptance", "record"],
            &task_acceptance(1, None, "c1", "maybe")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["execution", "record"],
            &EXEC.replace("task-1", "ghost")
        )),
        "not_found"
    );
    assert_eq!(
        reason(&show(
            &root,
            &[
                "task",
                "get",
                "--ids",
                "task-1",
                "--fields",
                "all",
                "--version",
                "9"
            ]
        )),
        "not_found"
    );
    let status = show(&root, &["status"]);
    let counts = status_data(&status);
    assert_eq!(counts.task.total, 1);
    assert_eq!(counts.execution.total, 0);
    assert_eq!(counts.task_acceptance.total, 0);
}

#[test]
fn a_correction_preview_can_target_a_task_without_writing() {
    let dir = Dir::new("task-correction");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, TASK));
    let draft = DRAFT.replace(
        r#""kind":"discussion","id":"disc-1""#,
        r#""kind":"task","id":"task-1""#,
    );
    let preview = send(&root, &["correction", "preview"], &draft);
    assert!(ok(&preview).contains("\"reviewed_target_version\": 1"));
    let listed = show(&root, &["correction", "list"]);
    assert!(listed_ids(&listed).is_empty());
    assert!(
        ok(&show(
            &root,
            &["task", "get", "--ids", "task-1", "--fields", "all"]
        ))
        .contains("PDF opens")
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
fn task_requires_reviewed_candidate_and_dependency_versions() {
    let dir = Dir::new("task-review");
    let root = dir.path("data");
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

#[test]
fn planning_and_execution_facts_are_available_through_separate_queries() {
    let dir = Dir::new("context-schemas");
    let root = dir.path("data");
    seed(&root);

    let discussion = get_all::<work_model::DiscussionRecord>(&root, "discussion", "disc-1");
    assert_eq!(discussion[0].version, 1);
    assert_eq!(discussion[0].requests[0].id, "request-1");
    assert!(
        listed_ids(&show(
            &root,
            &["task", "list", "--discussion-ids", "disc-1"]
        ))
        .is_empty()
    );

    let reviewed: PreviewEnvelope = serde_json::from_str(ok(&task_preview(&root, TASK))).unwrap();
    let preview = show(
        &root,
        &[
            "task-preview",
            "get",
            "--ids",
            "plan-1",
            "--fields",
            "derived",
        ],
    );
    assert!(ok(&preview).contains(r#""conflict":null"#));

    ok(&task_apply(&root, &reviewed.data.value));
    assert_eq!(
        listed_ids(&show(
            &root,
            &["task", "list", "--discussion-ids", "disc-1"]
        )),
        [work_model::RecordId::parse("task-1").unwrap()]
    );
    let task = get_all::<work_model::TaskRecord>(&root, "task", "task-1").remove(0);
    assert_eq!(task.specification.discussion_refs[0].id.as_str(), "disc-1");
    assert_eq!(task.specification.discussion_refs[0].version, 1);
    let facts =
        derived_result::<work_model::TaskDerived>(&root, "task", "task-1", "derived").derived;
    assert_eq!(facts.criteria.len(), 2);
    assert!(facts.execution_blockers.is_empty());
    assert!(facts.other_changes.is_empty());
    let requirement =
        derived_result::<work_model::DiscussionDerived>(&root, "discussion", "disc-1", "derived")
            .derived;
    assert_eq!(requirement.overall, work_model::AcceptanceStatus::Missing);
    assert!(requirement.requirements.is_empty());
    assert!(requirement.coverage.is_empty());
}

fn decision_evidence(root: &str, version: &str) -> Output {
    show(
        root,
        &[
            "discussion",
            "get",
            "--ids",
            "disc-1",
            "--version",
            version,
            "--fields",
            "current_state,round_evidence",
        ],
    )
}

#[test]
fn discussion_query_resolves_exact_version_and_evidence() {
    let dir = Dir::new("discussion-item");
    let root = dir.path("data");
    seed(&root);
    ok(&send(&root, &["discussion", "round"], ASK));
    ok(&send(&root, &["discussion", "round"], ANSWER));
    let output = decision_evidence(&root, "3");
    let text = ok(&output);
    assert!(text.contains(r#""version":3"#));
    assert!(text.contains(r#""text":"Use PDF""#));
    assert!(text.contains(r#""confirmed_by":[{"kind":"answer","id":"q1"}]"#));
    assert!(!text.contains("Add export"));
    let older = decision_evidence(&root, "2");
    assert!(ok(&older).contains(r#""decisions":[]"#));
    assert!(older.stdout.contains(r#""round_evidence":[]"#));
}

#[test]
fn removed_discussion_item_retains_round_evidence_without_current_value() {
    let dir = Dir::new("discussion-removed-item");
    let root = dir.path("data");
    seed(&root);
    ok(&send(&root, &["discussion", "round"], ASK));
    ok(&send(&root, &["discussion", "round"], ANSWER));
    let remove = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":3,"changes":{"decisions":{"remove":["dec1"]}},"round_evidence":[{"target":{"kind":"decision","id":"dec1"},"confirmed_by":[{"kind":"request","id":"request-1"}]}]}"#;
    ok(&send(&root, &["discussion", "round"], remove));
    let output = decision_evidence(&root, "4");
    let text = ok(&output);
    assert!(text.contains(r#""decisions":[]"#));
    assert!(text.contains(r#""confirmed_by":[{"kind":"request","id":"request-1"}]"#));
    let original = decision_evidence(&root, "3");
    assert!(ok(&original).contains("Use PDF"));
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
        &dir.path("data"),
        &["discussion", "create"],
        r#"{"schema":"work-discussion-create-request"}"#,
    );
    assert_eq!(reason(&invalid), "invalid_request");
    assert!(invalid.stdout.contains("JSON line") && invalid.stdout.contains("Required field: id"));
}

#[test]
fn declared_discussion_constraints_match_business_rejections() {
    let dir = Dir::new("discussion-constraints");
    let root = dir.path("data");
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
    let root = dir.path("data");
    let sentinel = "private/test-value";
    for (args, field) in [
        (
            vec![
                "discussion",
                "get",
                "--root",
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
                "--root",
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
fn discussion_answer_forms_and_root_fields_execute_against_actual_records() {
    for (scenario, answer) in [
        ("answer_text", r#"{"question_id":"q1","text":"PDF"}"#),
        (
            "answer_request",
            r#"{"question_id":"q1","request_id":"request-1"}"#,
        ),
    ] {
        let dir = Dir::new(scenario);
        let root = dir.path("data");
        seed(&root);
        ok(&send(&root, &["discussion", "round"], ASK));
        let mut request: DiscussionRoundRequest = serde_json::from_str(&format!(
            r#"{{"schema":"work-discussion-round-request","id":"disc-1","expected_version":2,"answer":{answer}}}"#
        ))
        .unwrap();
        let changes: DiscussionRoundRequest = serde_json::from_str(
            r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":2,
            "changes":{"goal":"Export","requirements":{"add":[{"id":"R01","text":"Export PDF"}]},
            "constraints":{"add":[{"id":"C01","text":"Offline"}]},
            "decisions":{"add":[{"id":"dec1","text":"Use PDF"}]}},
            "round_evidence":[{"target":{"kind":"goal"},"confirmed_by":[{"kind":"answer","id":"q1"}]},
            {"target":{"kind":"requirement","id":"R01"},"confirmed_by":[{"kind":"answer","id":"q1"}]},
            {"target":{"kind":"constraint","id":"C01"},"confirmed_by":[{"kind":"answer","id":"q1"}]},
            {"target":{"kind":"decision","id":"dec1"},"confirmed_by":[{"kind":"answer","id":"q1"}]}],
            "add_pending":[{"id":"p1","text":"Review"}]}"#,
        )
        .unwrap();
        request.changes = changes.changes;
        request.round_evidence = changes.round_evidence;
        request.add_pending = changes.add_pending;
        ok(&send(
            &root,
            &["discussion", "round"],
            &serde_json::to_string(&request).unwrap(),
        ));
        for (fields, expected) in [
            ("requests", "Add export"),
            ("questions", "Format?"),
            ("pending", "Review"),
            ("current_state", "Export PDF"),
            ("current_state", "Offline"),
            ("current_state", "Use PDF"),
        ] {
            let output = show(
                &root,
                &[
                    "discussion",
                    "get",
                    "--ids",
                    "disc-1",
                    "--version",
                    "3",
                    "--fields",
                    fields,
                ],
            );
            assert!(
                ok(&output).contains(expected),
                "{scenario}/{fields}: {}",
                output.stdout
            );
        }
        assert!(
            ok(&show(
                &root,
                &[
                    "discussion",
                    "get",
                    "--ids",
                    "disc-1",
                    "--fields",
                    "current_state"
                ]
            ))
            .contains("Export")
        );
    }
}

#[test]
fn request_text_constraint_matches_domain_validation() {
    let dir = Dir::new("blank-request");
    let root = dir.path("data");
    let request = DISCUSSION.replace(r#"  raw\r\nAdd export "#, "   ");
    let output = send(&root, &["discussion", "create"], &request);
    assert_eq!(reason(&output), "invalid_request");
    assert!(output.stdout.contains("request.text"));
}

#[test]
fn record_repair_uses_actual_formal_records_and_stays_read_only() {
    let dir = Dir::new("repair");
    let root = dir.path("data");
    seed_six(&root);
    for (schema, kind, id) in [
        ("work-discussion", "discussion", "disc-1"),
        ("work-correction", "correction", "cor-1"),
        ("work-task", "task", "task-1"),
        ("work-execution", "execution", "exec-1"),
        ("work-task-acceptance", "task_acceptance", "acc-1"),
        (
            "work-requirement-acceptance",
            "requirement_acceptance",
            "req-1",
        ),
    ] {
        let record_dir = dir.0.join("data").join("records").join(kind).join(id);
        let mut paths = fs::read_dir(&record_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>();
        paths.sort();
        let input = fs::read_to_string(paths.last().unwrap()).unwrap();
        let validated = run_stdin(&["record", "validate", "--request", "-"], &input);
        assert!(
            ok(&validated).contains("\"digest_status\": \"valid\""),
            "{schema}: {}",
            validated.stdout
        );
        let sealed = run_stdin(&["record", "seal", "--request", "-"], &input);
        assert!(ok(&sealed).contains("\"digest\":"));
        assert!(ok(&run(&["describe", "--contract", schema])).contains(schema));
        #[derive(serde::Deserialize)]
        struct ArtifactIdentity {
            schema: String,
        }
        let parsed: contract_core::schema::TypedEnvelope<
            work_model::RecordEnvelope<ArtifactIdentity>,
            contract_core::schema::ErrorFields,
        > = serde_json::from_str(ok(&sealed)).unwrap();
        let contract_core::schema::TypedEnvelope::Ok { data } = parsed else {
            panic!("expected a sealed artifact");
        };
        assert_eq!(data.schema, schema);
        assert_eq!(data.value.record.schema, schema);
        if schema == "work-discussion" {
            let invalid_version = input.replace("\"version\": 1", "\"version\": 0");
            assert_ne!(input, invalid_version);
            let invalid = run_stdin(&["record", "validate", "--request", "-"], &invalid_version);
            assert!(ok(&invalid).contains("\"valid\": false"));
            assert!(ok(&invalid).contains("\"not_checked\""));
            assert_eq!(
                run_stdin(&["record", "seal", "--request", "-"], &invalid_version).code,
                1
            );
        }
    }
    let invalid = r#"{"record":{"schema":"work-source"}}"#;
    let result = run_stdin(&["record", "validate", "--request", "-"], invalid);
    assert!(ok(&result).contains("\"valid\": false"));
    assert!(ok(&result).contains("\"not_checked\""));
    assert_eq!(
        run_stdin(&["record", "seal", "--request", "-"], invalid).code,
        1
    );
    for flag in ["--kind", "--root", "--output", "--force"] {
        assert_eq!(
            run(&["record", "seal", "--request", "-", flag, "unused"]).code,
            2
        );
    }
}
