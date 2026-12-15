//! CLI contract tests: Parser, Help, Schema and Serde stay consistent, and the
//! record commands behave end to end on temporary roots built by the test.

use std::fs;
use std::path::PathBuf;
use work_cli::Output;
use work_cli::execute;
use work_model::CorrectionApplyRequest;

#[path = "cli/contract.rs"]
mod contract;
#[path = "cli/correction.rs"]
mod correction;
#[path = "cli/discussion.rs"]
mod discussion;
#[path = "cli/project_root.rs"]
mod project_root;
#[path = "cli/query.rs"]
mod query;
#[path = "cli/record_repair.rs"]
mod record_repair;
#[path = "cli/task_lifecycle.rs"]
mod task_lifecycle;
#[path = "cli/task_preview.rs"]
mod task_preview;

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

    fn project(&self, relative: &str) -> String {
        let project = self.path(relative);
        fs::create_dir_all(&project).expect("project directory");
        project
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
    execute(&all, &mut || Ok(input.clone()))
}

#[test]
fn request_transport_and_object_shapes_are_checked_before_publication() {
    let dir = Dir::new("request-boundary");
    let root = dir.project("data");
    let args = [
        "work",
        "discussion",
        "create",
        "--project-root",
        &root,
        "--request",
        "-",
    ]
    .map(str::to_owned);
    struct ReadFailure;

    impl std::io::Read for ReadFailure {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("read failed after valid JSON prefix"))
        }
    }

    use std::io::Read;
    let output = execute(&args, &mut || {
        std::io::read_to_string(DISCUSSION.as_bytes().chain(ReadFailure))
    });
    assert_eq!(reason(&output), "invalid_request");
    assert!(output.stdout.contains("Cannot read request standard input"));
    let output = execute(&args, &mut || Err(std::io::ErrorKind::InvalidData.into()));
    assert_eq!(reason(&output), "invalid_request");

    let schema = "work-discussion-create-request";
    for invalid in [
        format!(r#"["{schema}","disc-1",[{{"id":"req-1","text":"original"}}]]"#),
        format!(r#"{{"schema":"{schema}","id":"disc-1","requests":[["req-1","original"]]}}"#),
        format!(r#"{{"schema":"{schema}","id":"disc-1","id":"disc-2","requests":[]}}"#),
        "{".to_owned(),
    ] {
        assert_eq!(
            reason(&send(&root, &["discussion", "create"], &invalid)),
            "invalid_request"
        );
    }
    let missing = dir.path("missing.json");
    assert_eq!(
        reason(&run(&[
            "discussion",
            "create",
            "--project-root",
            &root,
            "--request",
            &missing
        ])),
        "invalid_request"
    );
    assert!(!std::path::Path::new(&root).join(".work").exists());

    ok(&send(
        &root,
        &["discussion", "create"],
        &format!("  \r\n{DISCUSSION}\r\n"),
    ));
    let request = dir.path("request.json");
    fs::write(&request, DISCUSSION.replace("disc-1", "file-id")).unwrap();
    ok(&run(&[
        "discussion",
        "create",
        "--project-root",
        &root,
        "--request",
        &request,
    ]));
}

fn run(args: &[&str]) -> Output {
    run_stdin(args, "")
}

#[test]
fn binary_rejects_invalid_utf8_on_stdin_before_publishing() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = Dir::new("binary-stdin");
    let root = dir.project("data");
    let mut child = Command::new(env!("CARGO_BIN_EXE_work"))
        .args([
            "discussion",
            "create",
            "--project-root",
            &root,
            "--request",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut request = DISCUSSION.as_bytes().to_vec();
    request.push(0xff);
    child.stdin.take().unwrap().write_all(&request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        response.contains(r#""reason": "invalid_request""#),
        "{response}"
    );
    assert!(response.contains("Cannot read request standard input"));
    assert!(!response.contains(r#""data""#));
    assert!(!std::path::Path::new(&root).join(".work").exists());
}

/// Run a record command against `root`, feeding `request` on standard input.
fn send(root: &str, command: &[&str], request: &str) -> Output {
    let mut args = command.to_vec();
    args.extend(["--project-root", root, "--request", "-"]);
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

fn get_all<T: serde::de::DeserializeOwned>(root: &str, group: &str, ids: &str) -> Vec<T> {
    let output = run(&[
        group,
        "get",
        "--project-root",
        root,
        "--ids",
        ids,
        "--fields",
        "all",
    ]);
    serde_json::from_str::<QueryArray<T>>(ok(&output))
        .unwrap()
        .data
        .value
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
    all.extend(["--project-root", root]);
    run(&all)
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
        group,
        "get",
        "--project-root",
        root,
        "--ids",
        id,
        "--fields",
        fields,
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
