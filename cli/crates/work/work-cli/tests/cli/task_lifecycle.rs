use super::{
    Dir, EXEC, EXEC_RETRY, REVISE, TASK, complete, derived_result, ok, reason, requirement, seed,
    send, show, status_data, task_acceptance, task_save,
};

#[test]
fn task_execution_and_acceptance_queries_end_to_end_with_revision() {
    let dir = Dir::new("task");
    let root = dir.project("data");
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
    let root = dir.project("data");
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
