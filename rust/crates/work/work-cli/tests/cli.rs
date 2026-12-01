//! CLI contract tests: Parser, Help, Schema and Serde stay consistent, and the
//! record commands behave end to end on temporary roots built by the test.

use std::fs;
use std::path::PathBuf;

use contract_core::clap_tree;
use work_cli::{Output, execute, registry};
use work_model::{
    CorrectionApplyRequest, CorrectionDraftRequest, DiscussionCreateRequest,
    DiscussionRoundRequest, ExecutionRecordRequest, RequirementAcceptanceRecordRequest,
    SourceCreateRequest, TaskAcceptanceRecordRequest, TaskApplyRequest, TaskCompleteRequest,
    TaskCreateRequest, TaskPreviewRequest, TaskReviseRequest,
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
    run_stdin(&args, request)
}

fn ok(output: &Output) -> &str {
    assert_eq!(output.code, 0, "{}{}", output.stdout, output.stderr);
    &output.stdout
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

const SOURCE: &str = r#"{"schema":"work-source-create-request","id":"src-1","title":"Issue","locator":"https://example.test/1","content":{"kind":"text","text":"  raw\r\nbody "},"origin":{"source":"external"}}"#;
const DISCUSSION: &str = r#"{"schema":"work-discussion-create-request","id":"disc-1","requests":[{"id":"request-1","text":"Add export"}],"source_ids":["src-1"]}"#;
const ASK: &str = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":1,"ask":{"id":"q1","text":"Format?","options":[{"id":"1","text":"CSV"},{"id":"2","text":"PDF"}],"recommendation":"1","reason":"simple"}}"#;
const ANSWER: &str = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":2,"answer":{"question_id":"q1","option_id":"2"},"changes":{"decisions":{"add":[{"id":"dec1","text":"Use PDF"}]}},"round_evidence":[{"target":{"kind":"decision","id":"dec1"},"confirmed_by":[{"kind":"answer","id":"q1"}]}],"resolve_requests":["request-1"]}"#;
const DRAFT: &str = r#"{"schema":"work-correction-draft-request","id":"cor-1","target":{"kind":"source","id":"src-1","version":1},"statement":"Locator is https://example.test/2","reason":"typo","origin":{"source":"user"}}"#;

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
        "source",
        "discussion",
        "correction",
        "task",
        "execution",
        "acceptance",
        "trace",
        "status",
        "list",
        "describe",
        "scaffold",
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
        vec!["source"],
        vec!["source", "create"],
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
        vec!["example"],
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
fn list_describe_and_scaffold_serve_the_work_contract() {
    let listed = run(&["list"]);
    assert!(
        ok(&listed).contains("work source create")
            && listed.stdout.contains("work-source-create-request")
    );
    assert!(
        ok(&run(&["describe", "--command", "work discussion round"]))
            .contains("work-discussion-round-request")
    );
    assert!(
        ok(&run(&[
            "describe",
            "--contract",
            "work-source-create-request"
        ]))
        .contains("locator")
    );
    for id in [
        "work-source-create-request",
        "work-discussion-create-request",
        "work-discussion-round-request",
        "work-discussion-item-request",
        "work-correction-draft-request",
        "work-correction-apply-request",
        "work-task-create-request",
        "work-task-revise-request",
        "work-task-retire-request",
        "work-task-plan-request",
        "work-planning-context-request",
        "work-task-preview-request",
        "work-task-apply-request",
        "work-task-complete-request",
        "work-execution-record-request",
        "work-task-acceptance-record-request",
        "work-requirement-acceptance-record-request",
    ] {
        ok(&run(&["scaffold", "--contract", id]));
        let description = run(&["describe", "--contract", id]);
        assert!(ok(&description).contains("\"default\""));
    }
    let refused = run(&["scaffold", "--contract", "work-write-response"]);
    assert_eq!(reason(&refused), "contract_scaffold_requires_request");
    assert_eq!(
        reason(&run(&["describe", "--command", "work migrate"])),
        "unknown_command"
    );
}

#[test]
fn declared_examples_deserialise_into_the_request_types() {
    fn examples<T: serde::de::DeserializeOwned + serde::Serialize>(id: &str) {
        use contract_core::model::ContractValue;
        use contract_core::validation::validate_value;
        let registry = registry().unwrap();
        let description = contract_core::query::describe_contract(&registry, id).unwrap();
        assert!(!description.examples.is_empty(), "{id}");
        for (scenario, example) in description.examples {
            if example.valid {
                validate_value(&registry, id, &example.example).unwrap();
                let json = serde_json::to_string(&example.example).unwrap();
                let parsed: T = serde_json::from_str(&json)
                    .unwrap_or_else(|error| panic!("{id}/{scenario}: {error}"));
                let serialized: ContractValue =
                    serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
                validate_value(&registry, id, &serialized).unwrap_or_else(|error| {
                    panic!("{id}/{scenario} after Serde round trip: {error}")
                });
            }
        }
    }
    examples::<SourceCreateRequest>("work-source-create-request");
    examples::<DiscussionCreateRequest>("work-discussion-create-request");
    examples::<work_model::DiscussionItemRequest>("work-discussion-item-request");
    examples::<DiscussionRoundRequest>("work-discussion-round-request");
    examples::<CorrectionDraftRequest>("work-correction-draft-request");
    examples::<CorrectionApplyRequest>("work-correction-apply-request");
    examples::<TaskCreateRequest>("work-task-create-request");
    examples::<TaskReviseRequest>("work-task-revise-request");
    examples::<work_model::TaskRetireRequest>("work-task-retire-request");
    examples::<work_model::TaskPlanRequest>("work-task-plan-request");
    examples::<work_model::PlanningContextRequest>("work-planning-context-request");
    examples::<TaskPreviewRequest>("work-task-preview-request");
    examples::<TaskApplyRequest>("work-task-apply-request");
    examples::<TaskCompleteRequest>("work-task-complete-request");
    examples::<ExecutionRecordRequest>("work-execution-record-request");
    examples::<TaskAcceptanceRecordRequest>("work-task-acceptance-record-request");
    examples::<RequirementAcceptanceRecordRequest>("work-requirement-acceptance-record-request");
}

#[test]
fn source_and_discussion_flow_end_to_end_with_resume_and_history() {
    let dir = Dir::new("flow");
    let root = dir.path("data");

    ok(&send(&root, &["source", "create"], SOURCE));
    assert_eq!(
        reason(&send(&root, &["source", "create"], SOURCE)),
        "already_exists"
    );
    ok(&send(&root, &["discussion", "create"], DISCUSSION));
    ok(&send(&root, &["discussion", "round"], ASK));

    // A later session sees the open question and its numbered options.
    let progress = run(&["discussion", "progress", "--root", &root, "--id", "disc-1"]);
    let text = ok(&progress);
    assert!(text.contains("\"outstanding_question\"") && text.contains("\"text\":\"PDF\""));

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

    let history = run(&["discussion", "history", "--root", &root, "--id", "disc-1"]);
    let text = ok(&history);
    assert_eq!(text.matches("\"version\"").count(), 3, "{text}");

    let old = run(&[
        "discussion",
        "show",
        "--root",
        &root,
        "--id",
        "disc-1",
        "--version",
        "2",
    ]);
    assert!(ok(&old).contains("\"latest_version\": 3") && !old.stdout.contains("Use PDF"));
    let latest = run(&["discussion", "show", "--root", &root, "--id", "disc-1"]);
    assert!(ok(&latest).contains("Use PDF"));

    let source = run(&["source", "show", "--root", &root, "--id", "src-1"]);
    let text = ok(&source);
    assert!(text.contains("\"referenced_by\"") && text.contains("disc-1"));
    assert!(text.contains(r"  raw\r\nbody "));

    let status = run(&["status", "--root", &root]);
    assert!(ok(&status).contains("\"latest_version\": 3"));
    assert_eq!(
        reason(&run(&["source", "show", "--root", &root, "--id", "ghost"])),
        "not_found"
    );
    assert_eq!(
        reason(&run(&[
            "discussion",
            "show",
            "--root",
            &root,
            "--id",
            "bad id"
        ])),
        "invalid_request"
    );
    assert_eq!(
        reason(&run(&[
            "source",
            "show",
            "--root",
            &root,
            "--id",
            "src-1",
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
        reason(&send(&root, &["source", "create"], "{not json")),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["source", "create"],
            &SOURCE.replace("work-source-create-request", "other")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["source", "create"],
            &SOURCE.replace("\"title\":\"Issue\",", "")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["source", "create"],
            &SOURCE.replace("\"origin\"", "\"extra\":1,\"origin\"")
        )),
        "invalid_request"
    );
    assert_eq!(
        reason(&send(&root, &["discussion", "create"], DISCUSSION)),
        "not_found"
    );
    let missing = run(&[
        "source",
        "create",
        "--root",
        &root,
        "--request",
        &dir.path("absent.json"),
    ]);
    assert_eq!(reason(&missing), "invalid_request");
    assert!(ok(&run(&["status", "--root", &root])).contains("\"records\": []"));
}

#[test]
fn published_history_is_changed_only_by_an_approved_correction() {
    let dir = Dir::new("correction");
    let root = dir.path("data");
    ok(&send(&root, &["source", "create"], SOURCE));

    let preview = send(&root, &["correction", "preview"], DRAFT);
    let text = ok(&preview).to_owned();
    assert!(text.contains("\"reviewed_target_version\": 1"));
    assert!(
        ok(&run(&[
            "correction",
            "list",
            "--root",
            &root,
            "--kind",
            "source",
            "--id",
            "src-1"
        ]))
        .contains("\"corrections\": []")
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

    let shown = run(&["source", "show", "--root", &root, "--id", "src-1"]);
    let text = ok(&shown);
    assert!(text.contains("  raw") && text.contains("Locator is https://example.test/2"));
    let listed = run(&[
        "correction",
        "list",
        "--root",
        &root,
        "--kind",
        "source",
        "--id",
        "src-1",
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
        .replace("\"kind\":\"source\"", "\"kind\":\"correction\"");
    assert_eq!(
        reason(&send(&root, &["correction", "preview"], &on_correction)),
        "rule_violation"
    );
}

#[test]
fn abandoned_temporary_write_is_not_a_record_and_is_cleaned_by_next_write() {
    let dir = Dir::new("temporary-write");
    let root = dir.path("data");
    ok(&send(&root, &["source", "create"], SOURCE));
    let temporary = dir.0.join("data/write.tmp");
    fs::write(&temporary, "partial").unwrap();
    fs::create_dir_all(dir.0.join("data/records/source/half")).unwrap();
    let status = run(&["status", "--root", &root]);
    assert!(ok(&status).contains("src-1") && !status.stdout.contains("half"));
    ok(&send(
        &root,
        &["source", "create"],
        &SOURCE.replace("src-1", "src-2"),
    ));
    assert!(!temporary.exists());
    assert!(!dir.0.join("data/txn").exists());
}

const TASK: &str = r#"{"schema":"work-task-create-request","id":"task-1","specification":{"title":"Export","goal":"Users can export","deliverables":[{"id":"dl1","text":"Export as PDF"}],"criteria":[{"id":"c1","text":"PDF opens","deliverable_ids":["dl1"]},{"id":"c2","text":"Docs updated","deliverable_ids":[]}],"discussion_refs":[{"id":"disc-1","version":1,"requirements":[],"constraints":[],"decisions":[]}],"source_ids":["src-1"]}}"#;
const EXEC: &str = r#"{"schema":"work-execution-record-request","id":"exec-1","task_id":"task-1","task_version":1,"attempt":{"id":"at-1","result":"failed","changes":["added button"],"anomalies":["timeout"]}}"#;
const EXEC_RETRY: &str = r#"{"schema":"work-execution-record-request","id":"exec-1","task_id":"task-1","task_version":1,"expected_version":1,"attempt":{"id":"at-2","result":"succeeded","changes":["fixed timeout"],"verification":["export test"]}}"#;
const REVISE: &str = r#"{"schema":"work-task-revise-request","id":"task-1","expected_version":2,"reason":"also CSV","changes":{"deliverables":{"update":[{"id":"dl1","text":"Export as PDF and CSV"}]},"criteria":{"update":[{"id":"c1","text":"PDF and CSV open","deliverable_ids":["dl1"]}]}},"reconfirm_requirements":[{"discussion_id":"disc-1","scope":{"kind":"discussion"}}]}"#;

#[derive(serde::Deserialize)]
struct PreviewEnvelope {
    data: ReviewedTask,
}

#[derive(serde::Deserialize)]
struct ReviewedTask {
    envelope: work_model::TaskPreviewEnvelope,
}

#[derive(serde::Deserialize)]
struct PlanResponse {
    data: PlanBody,
}

#[derive(serde::Deserialize)]
struct PlanBody {
    preview: work_model::TaskPreview,
}

fn task_preview(root: &str, operation: &str, draft: &str) -> Output {
    task_preview_with_digest(root, operation, draft, None)
}

fn task_preview_with_digest(
    root: &str,
    operation: &str,
    draft: &str,
    expected: Option<&str>,
) -> Output {
    let plan = format!(
        r#"{{"schema":"work-task-plan-request","id":"plan-1","drafts":[{{"operation":"{operation}","request":{draft}}}]}}"#
    );
    let observed = send(root, &["task", "plan"], &plan);
    if observed.code != 0 {
        return observed;
    }
    let reviewed: PlanResponse = serde_json::from_str(ok(&observed)).unwrap();
    let dependencies = serde_json::to_string(&reviewed.data.preview.reviewed_dependencies).unwrap();
    let expected = serde_json::to_string(&expected).unwrap();
    send(
        root,
        &["task", "preview"],
        &format!(
            r#"{{"schema":"work-task-preview-request","plan":{plan},"expected_digest":{expected},"reviewed_dependencies":{dependencies}}}"#
        ),
    )
}

fn task_apply(root: &str, reviewed: &ReviewedTask) -> Output {
    let request = work_model::TaskApplyRequest {
        schema: "work-task-apply-request".to_owned(),
        id: reviewed.envelope.preview.id.clone(),
        approved_digest: reviewed.envelope.digest.clone(),
    };
    send(
        root,
        &["task", "apply"],
        &serde_json::to_string(&request).unwrap(),
    )
}

fn task_save(root: &str, operation: &str, draft: &str) -> Output {
    let preview = task_preview(root, operation, draft);
    if preview.code != 0 {
        return preview;
    }
    let reviewed: PreviewEnvelope = serde_json::from_str(ok(&preview)).unwrap();
    task_apply(root, &reviewed.data)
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
    ok(&send(root, &["source", "create"], SOURCE));
    ok(&send(root, &["discussion", "create"], DISCUSSION));
}

fn show(root: &str, args: &[&str]) -> Output {
    let mut all = args.to_vec();
    all.extend(["--root", root]);
    run(&all)
}

#[test]
fn task_execution_and_acceptance_trace_end_to_end_with_revision() {
    let dir = Dir::new("task");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, "create", TASK));
    assert_eq!(reason(&task_save(&root, "create", TASK)), "already_exists");

    // Execution keeps both attempts; it never completes or accepts anything.
    ok(&send(&root, &["execution", "record"], EXEC));
    ok(&send(&root, &["execution", "record"], EXEC_RETRY));
    let execution = show(&root, &["execution", "show", "--id", "exec-1"]);
    let text = ok(&execution);
    assert!(text.contains("\"at-1\"") && text.contains("\"at-2\"") && text.contains("timeout"));
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(1))),
        "rule_violation"
    );

    // Every formal criterion gates completion.
    ok(&send(
        &root,
        &["acceptance", "task-record"],
        &task_acceptance(1, None, "c1", "failed"),
    ));
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(1))),
        "rule_violation"
    );
    ok(&send(
        &root,
        &["acceptance", "task-record"],
        &task_acceptance(1, Some(1), "c1", "passed"),
    ));
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(1))),
        "rule_violation"
    );
    ok(&send(
        &root,
        &["acceptance", "task-record"],
        &task_acceptance(1, Some(2), "c2", "passed"),
    ));
    assert!(
        ok(&show(&root, &["task", "show", "--id", "task-1"])).contains("\"completable\": true")
    );
    ok(&send(&root, &["task", "complete"], &complete(1)));
    assert!(
        ok(&show(&root, &["task", "show", "--id", "task-1"])).contains("\"status\": \"completed\"")
    );

    // Requirement Acceptance is separate: completion did not create it.
    assert_eq!(
        reason(&show(
            &root,
            &["acceptance", "requirement-show", "--id", "req-1"]
        )),
        "not_found"
    );
    ok(&send(
        &root,
        &["acceptance", "requirement-record"],
        &requirement(None, 2),
    ));
    let req = show(&root, &["acceptance", "requirement-show", "--id", "req-1"]);
    assert!(
        ok(&req).contains("\"verdict\": \"passed\"")
            && req.stdout.contains("\"needs_reconfirm\": false")
    );

    // Revise: the changed criterion and the requirement must be confirmed again.
    ok(&task_save(&root, "revise", REVISE));
    let shown = show(&root, &["task", "show", "--id", "task-1"]);
    let text = ok(&shown);
    assert!(
        text.contains("\"status\": \"open\"") && text.contains("needs_reconfirm"),
        "{text}"
    );
    assert_eq!(
        reason(&send(&root, &["task", "complete"], &complete(3))),
        "rule_violation"
    );
    assert!(
        ok(&show(
            &root,
            &["acceptance", "requirement-show", "--id", "req-1"]
        ))
        .contains("\"needs_reconfirm\": true")
    );

    // History is kept: version 2 still shows the completed TASK and old text.
    let old = show(&root, &["task", "show", "--id", "task-1", "--version", "2"]);
    let text = ok(&old);
    assert!(text.contains("\"status\": \"completed\"") && text.contains("\"text\": \"PDF opens\""));

    ok(&send(
        &root,
        &["acceptance", "task-record"],
        &task_acceptance(3, Some(3), "c1", "passed"),
    ));
    ok(&send(&root, &["task", "complete"], &complete(3)));
    ok(&send(
        &root,
        &["acceptance", "requirement-record"],
        &requirement(Some(1), 4),
    ));
    assert!(
        ok(&show(
            &root,
            &["acceptance", "requirement-show", "--id", "req-1"]
        ))
        .contains("\"needs_reconfirm\": false")
    );
    let acceptance = show(&root, &["acceptance", "task-show", "--id", "acc-1"]);
    assert!(ok(&acceptance).matches("\"criterion_id\": \"c1\"").count() >= 3);

    // Source → Discussion → TASK → Execution → Acceptance, from any anchor.
    for (kind, id) in [
        ("source", "src-1"),
        ("discussion", "disc-1"),
        ("task", "task-1"),
        ("execution", "exec-1"),
        ("task_acceptance", "acc-1"),
        ("requirement_acceptance", "req-1"),
    ] {
        let traced = show(&root, &["trace", "--kind", kind, "--id", id]);
        let text = ok(&traced);
        for expected in ["src-1", "disc-1", "task-1", "exec-1", "acc-1", "req-1"] {
            assert!(text.contains(expected), "{kind}/{id} lacks {expected}");
        }
    }
    // Corrections are not trace anchors; the parser refuses the kind.
    let refused = show(&root, &["trace", "--kind", "correction", "--id", "x"]);
    assert_eq!(refused.code, 2);
}

#[test]
fn task_commands_reject_bad_requests_without_writing() {
    let dir = Dir::new("task-bad");
    let root = dir.path("data");
    assert_eq!(reason(&task_save(&root, "create", TASK)), "not_found");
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
                .contains(&reason(&task_save(&root, "create", &bad)).as_str())
        );
    }
    assert_eq!(
        reason(&send(
            &root,
            &["acceptance", "task-record"],
            &task_acceptance(1, None, "c1", "passed")
        )),
        "not_found"
    );
    ok(&task_save(&root, "create", TASK));
    assert_eq!(
        reason(&send(
            &root,
            &["acceptance", "task-record"],
            &task_acceptance(1, None, "zz", "passed")
        )),
        "rule_violation"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["acceptance", "task-record"],
            &task_acceptance(5, None, "c1", "passed")
        )),
        "version_conflict"
    );
    assert_eq!(
        reason(&send(
            &root,
            &["acceptance", "task-record"],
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
            &["task", "show", "--id", "task-1", "--version", "9"]
        )),
        "not_found"
    );
    let status = show(&root, &["status"]);
    let text = ok(&status);
    assert!(text.contains("task-1") && !text.contains("exec-1") && !text.contains("acc-1"));
}

#[test]
fn a_correction_can_target_a_task_but_never_rewrites_it() {
    let dir = Dir::new("task-correction");
    let root = dir.path("data");
    seed(&root);
    ok(&task_save(&root, "create", TASK));
    let draft = DRAFT.replace(
        r#""kind":"source","id":"src-1""#,
        r#""kind":"task","id":"task-1""#,
    );
    let preview = send(&root, &["correction", "preview"], &draft);
    assert!(ok(&preview).contains("\"reviewed_target_version\": 1"));
    let listed = show(
        &root,
        &["correction", "list", "--kind", "task", "--id", "task-1"],
    );
    assert!(ok(&listed).contains("\"corrections\": []"));
    assert!(ok(&show(&root, &["task", "show", "--id", "task-1"])).contains("PDF opens"));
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
fn binary_source_from_file_matches_direct_request() {
    use work_model::{SourceContent, SourceRecord};
    #[derive(serde::Deserialize)]
    struct Response {
        data: Body,
    }
    #[derive(serde::Deserialize)]
    struct Body {
        record: SourceRecord,
    }

    let dir = Dir::new("binary-file");
    let root = dir.path("data");
    let file = dir.0.join("attachment.bin");
    let bytes = vec![0, 255, 128, 13, 10, 0, 240];
    fs::write(&file, &bytes).unwrap();
    let metadata = r#"{"schema":"work-source-create-request","id":"from-file","title":"Attachment","locator":"uploaded","origin":{"source":"external"}}"#;
    let output = run_stdin(
        &[
            "source",
            "create",
            "--root",
            &root,
            "--request",
            "-",
            "--from-file",
            &file.to_string_lossy(),
        ],
        metadata,
    );
    ok(&output);

    let direct = r#"{"schema":"work-source-create-request","id":"direct","title":"Attachment","locator":"uploaded","content":{"kind":"binary","bytes":[0,255,128,13,10,0,240]},"origin":{"source":"external"}}"#;
    ok(&send(&root, &["source", "create"], direct));
    let show = |id: &str| -> SourceRecord {
        let output = run(&["source", "show", "--root", &root, "--id", id]);
        serde_json::from_str::<Response>(ok(&output))
            .unwrap()
            .data
            .record
    };
    let from_file = show("from-file");
    let direct = show("direct");
    assert_eq!(
        from_file.content,
        SourceContent::Binary {
            bytes: bytes.clone()
        }
    );
    assert_eq!(from_file.content, direct.content);
    assert_eq!(from_file.content_length, bytes.len() as u64);
    assert_eq!(from_file.content_length, direct.content_length);
    assert_eq!(from_file.content_digest, direct.content_digest);

    assert_eq!(
        reason(&run_stdin(
            &[
                "source",
                "create",
                "--root",
                &root,
                "--request",
                "-",
                "--from-file",
                &dir.path("missing.bin")
            ],
            &metadata.replace("from-file", "missing"),
        )),
        "invalid_request"
    );
    let conflict = r#"{"schema":"work-source-create-request","id":"conflict","title":"Attachment","locator":"uploaded","content":{"kind":"text","text":"already supplied"},"origin":{"source":"external"}}"#;
    assert_eq!(
        reason(&run_stdin(
            &[
                "source",
                "create",
                "--root",
                &root,
                "--request",
                "-",
                "--from-file",
                &file.to_string_lossy()
            ],
            conflict,
        )),
        "invalid_request"
    );
    assert!(run(&["source", "show", "--root", &root, "--id", "missing"]).code != 0);
    assert!(run(&["source", "show", "--root", &root, "--id", "conflict"]).code != 0);
}

#[test]
fn task_requires_reviewed_candidate_and_dependency_versions() {
    let dir = Dir::new("task-review");
    let root = dir.path("data");
    seed(&root);
    assert_eq!(run(&["task", "create"]).code, 2);
    assert_eq!(run(&["task", "revise"]).code, 2);
    let reviewed: PreviewEnvelope =
        serde_json::from_str(ok(&task_preview(&root, "create", TASK))).unwrap();
    assert_eq!(
        reason(&show(&root, &["task", "show", "--id", "task-1"])),
        "not_found"
    );
    assert!(
        reviewed
            .data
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
        envelope: reviewed.data.envelope.clone(),
    };
    altered.envelope.digest.push('!');
    assert_eq!(reason(&task_apply(&root, &altered)), "approval_mismatch");

    let round = r#"{"schema":"work-discussion-round-request","id":"disc-1","expected_version":1,"add_pending":[{"id":"p1","text":"recheck"}]}"#;
    ok(&send(&root, &["discussion", "round"], round));
    assert_eq!(
        reason(&task_apply(&root, &reviewed.data)),
        "version_conflict"
    );
    let current: PreviewEnvelope = serde_json::from_str(ok(&task_preview_with_digest(
        &root,
        "create",
        TASK,
        Some(&reviewed.data.envelope.digest),
    )))
    .unwrap();
    ok(&task_apply(&root, &current.data));
    assert_eq!(reason(&task_apply(&root, &current.data)), "not_found");
}

#[test]
fn stage_contexts_preserve_public_response_schemas() {
    let dir = Dir::new("context-schemas");
    let root = dir.path("data");
    seed(&root);

    let progress = show(&root, &["discussion", "progress", "--id", "disc-1"]);
    assert!(ok(&progress).contains(r#""schema":"work-progress-response""#));

    let reviewed: PreviewEnvelope =
        serde_json::from_str(ok(&task_preview(&root, "create", TASK))).unwrap();
    let preview = show(&root, &["task", "preview-context", "--id", "plan-1"]);
    assert!(ok(&preview).contains(r#""schema":"work-preview-context-response""#));

    let planning = send(
        &root,
        &["task", "planning-context"],
        r#"{"schema":"work-planning-context-request","discussion_refs":[{"id":"disc-1","version":1,"scope":{"kind":"all"}}],"preview_id":"plan-1"}"#,
    );
    let text = ok(&planning);
    assert!(text.contains(r#""schema":"work-planning-context-response""#));
    assert!(text.contains(r#""schema":"work-requirement-context-response""#));

    ok(&task_apply(&root, &reviewed.data));
    let task = show(&root, &["task", "context", "--id", "task-1"]);
    assert!(ok(&task).contains(r#""schema":"work-task-context-response""#));
    let requirement = show(
        &root,
        &["acceptance", "requirement-context", "--id", "disc-1"],
    );
    assert!(ok(&requirement).contains(r#""schema":"work-requirement-context-response""#));
}

#[test]
fn discussion_item_resolves_exact_version_and_evidence() {
    let dir = Dir::new("discussion-item");
    let root = dir.path("data");
    seed(&root);
    ok(&send(&root, &["discussion", "round"], ASK));
    ok(&send(&root, &["discussion", "round"], ANSWER));
    let request = r#"{"schema":"work-discussion-item-request","id":"disc-1","version":3,"selector":{"kind":"decision","id":"dec1"}}"#;
    let output = send(&root, &["discussion", "item"], request);
    let text = ok(&output);
    assert!(text.contains(r#""schema":"work-discussion-item-response""#));
    assert!(text.contains(r#""version":3"#));
    assert!(text.contains(r#""text":"Use PDF""#));
    assert!(text.contains(r#""confirmed_by":[{"kind":"answer","id":"q1"}]"#));
    assert!(!text.contains("Add export"));
    let older = request.replace(r#""version":3"#, r#""version":2"#);
    assert_eq!(
        reason(&send(&root, &["discussion", "item"], &older)),
        "not_found"
    );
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
    let request = r#"{"schema":"work-discussion-item-request","id":"disc-1","version":4,"selector":{"kind":"decision","id":"dec1"}}"#;
    let output = send(&root, &["discussion", "item"], request);
    let text = ok(&output);
    assert!(text.contains(r#""item":null"#));
    assert!(text.contains(r#""confirmed_by":[{"kind":"request","id":"request-1"}]"#));
    let original = send(
        &root,
        &["discussion", "item"],
        &request.replace(r#""version":4"#, r#""version":3"#),
    );
    assert!(ok(&original).contains("Use PDF"));
}

#[test]
fn describe_exposes_complete_nested_contract_and_request_diagnostic() {
    let output = run(&["describe", "--command", "work discussion round"]);
    let text = ok(&output);
    assert!(text.contains("StateChanges") && text.contains("RoundEvidence"));
    assert!(text.contains("expected_version") && text.contains("preconditions"));
    assert!(text.contains("work-error-response"));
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
    ok(&send(&root, &["source", "create"], SOURCE));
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
    assert!(description.stdout.contains("At least one of option_id"));
}

#[test]
fn invalid_argument_diagnostics_do_not_echo_rejected_values() {
    let dir = Dir::new("diagnostic-sensitive-input");
    let root = dir.path("data");
    let sentinel = "private/test-value";
    for (args, field) in [
        (
            vec!["source", "show", "--root", &root, "--id", sentinel],
            "--id",
        ),
        (
            vec![
                "source",
                "show",
                "--root",
                &root,
                "--id",
                "src-1",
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
fn declared_discussion_answer_and_selector_examples_execute_against_actual_records() {
    let registry = registry().unwrap();
    let round = contract_core::query::describe_contract(&registry, "work-discussion-round-request")
        .unwrap();
    let item =
        contract_core::query::describe_contract(&registry, "work-discussion-item-request").unwrap();
    for scenario in ["answer_text", "answer_request"] {
        let dir = Dir::new(scenario);
        let root = dir.path("data");
        seed(&root);
        ok(&send(&root, &["discussion", "round"], ASK));
        let mut request: DiscussionRoundRequest = serde_json::from_str(
            &serde_json::to_string(&round.examples[scenario].example).unwrap(),
        )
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
        for (name, example) in &item.examples {
            let output = send(
                &root,
                &["discussion", "item"],
                &serde_json::to_string(&example.example).unwrap(),
            );
            assert_eq!(output.code, 0, "{scenario}/{name}: {}", output.stdout);
            assert!(ok(&output).contains("work-discussion-item-response"));
        }
    }
}

#[test]
fn source_text_constraint_matches_domain_validation() {
    let dir = Dir::new("blank-source");
    let root = dir.path("data");
    let request = SOURCE.replace(r#"  raw\r\nbody "#, "   ");
    let output = send(&root, &["source", "create"], &request);
    assert_eq!(reason(&output), "invalid_request");
    assert!(output.stdout.contains("content.text"));
}
