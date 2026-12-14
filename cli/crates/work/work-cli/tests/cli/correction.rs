use super::{
    DISCUSSION, DRAFT, Dir, TASK, get_all, listed_ids, ok, reason, run, seed, send, show, task_save,
};

#[test]
fn published_history_is_changed_only_by_an_approved_correction() {
    let dir = Dir::new("correction");
    let root = dir.project("data");
    ok(&send(&root, &["discussion", "create"], DISCUSSION));

    let preview = send(&root, &["correction", "preview"], DRAFT);
    let text = ok(&preview).to_owned();
    assert!(text.contains("\"reviewed_target_version\": 1"));
    assert!(
        listed_ids(&run(&[
            "correction",
            "list",
            "--project-root",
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
        "--project-root",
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
        "--project-root",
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
fn a_correction_preview_can_target_a_task_without_writing() {
    let dir = Dir::new("task-correction");
    let root = dir.project("data");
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
