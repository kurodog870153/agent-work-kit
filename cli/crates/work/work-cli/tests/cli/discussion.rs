use super::{
    ANSWER, ASK, DISCUSSION, Dir, QueryArray, ok, reason, run, seed, send, show, status_data,
};
use work_cli::Output;
use work_model::DiscussionRoundRequest;

#[test]
fn discussion_flow_end_to_end_with_resume_and_history() {
    let dir = Dir::new("flow");
    let root = dir.project("data");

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
        "--project-root",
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
        "--project-root",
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
        "--project-root",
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
        "--project-root",
        &root,
        "--ids",
        "disc-1",
        "--fields",
        "all",
    ]);
    assert!(ok(&latest).contains("Use PDF"));

    assert!(latest.stdout.contains(r"  raw\r\nAdd export "));

    let status = run(&["status", "--project-root", &root]);
    assert_eq!(status_data(&status).discussion.total, 1);
    assert_eq!(
        reason(&run(&[
            "discussion",
            "get",
            "--project-root",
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
            "--project-root",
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
            "--project-root",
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
    let root = dir.project("data");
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
        "--project-root",
        &root,
        "--request",
        &dir.path("absent.json"),
    ]);
    assert_eq!(reason(&missing), "invalid_request");
    let summary = status_data(&run(&["status", "--project-root", &root]));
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
    let root = dir.project("data");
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
    let root = dir.project("data");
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
fn discussion_answer_forms_and_root_fields_execute_against_actual_records() {
    for (scenario, answer) in [
        ("answer_text", r#"{"question_id":"q1","text":"PDF"}"#),
        (
            "answer_request",
            r#"{"question_id":"q1","request_id":"request-1"}"#,
        ),
    ] {
        let dir = Dir::new(scenario);
        let root = dir.project("data");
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
