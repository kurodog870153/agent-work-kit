use super::{
    ANSWER, ASK, DISCUSSION, Dir, PreviewEnvelope, QueryArray, REVISE, TASK, complete,
    derived_result, get_all, listed_ids, ok, reason, requirement, run, seed, seed_six, send, show,
    status_data, task_acceptance, task_apply, task_preview, task_save,
};
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use work_cli::registry;
use work_model::TaskCreateRequest;

#[test]
fn complete_derived_is_latest_only_and_share_formal_acceptance_rules() {
    use work_model::AcceptanceStatus;

    let dir = Dir::new("derived-queries");
    let root = dir.project("data");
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
                "--project-root",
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
        "--project-root",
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
        "--project-root",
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

#[test]
fn all_six_formal_groups_query_actual_records_and_preserve_typed_wire_shapes() {
    let dir = Dir::new("formal-queries");
    let root = dir.project("data");
    seed_six(root.as_str());
    for (group, directory, expected) in [
        ("discussion", "discussion", "disc-1"),
        ("correction", "correction", "cor-1"),
        ("task", "task", "task-1"),
        ("execution", "execution", "exec-1"),
        ("task-acceptance", "task_acceptance", "acc-1"),
        ("requirement-acceptance", "requirement_acceptance", "req-1"),
    ] {
        assert!(
            Path::new(&root)
                .join(".work/records")
                .join(directory)
                .join(expected)
                .join("v0001.json")
                .is_file()
        );
        let listed = run(&[group, "list", "--project-root", &root]);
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
        get_all::<work_model::DiscussionRecord>(&root, "discussion", "disc-1")[0].requests[0].text,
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
        "--project-root",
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
            "--project-root",
            &root,
            "--status",
            "failed"
        ]))
        .is_empty()
    );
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
fn record_get_treats_all_as_a_literal_and_only_reads_selected_ids() {
    use work_model::DiscussionRecord;

    let dir = Dir::new("literal-id-query");
    let root = dir.project("data");
    for id in ["all", "disc-1", "unselected"] {
        ok(&send(
            &root,
            &["discussion", "create"],
            &DISCUSSION.replace("disc-1", id),
        ));
    }
    let unselected = dir.0.join("data/.work/records/discussion/unselected");
    let record = fs::read_dir(unselected)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::write(&record, "invalid record").unwrap();
    for (ids, expected) in [
        ("all", &["all"][..]),
        ("all,all", &["all"][..]),
        ("disc-1,all", &["all", "disc-1"][..]),
    ] {
        let records = get_all::<DiscussionRecord>(&root, "discussion", ids);
        assert_eq!(
            records
                .iter()
                .map(|record| record.id.as_str())
                .collect::<Vec<_>>(),
            expected
        );
    }
    for (ids, expected) in [
        ("all,missing", "not_found"),
        ("all,unselected", "invalid_record"),
        ("all,", "invalid_request"),
        (" all", "invalid_request"),
        ("all,bad/id", "invalid_request"),
    ] {
        let output = show(
            &root,
            &["discussion", "get", "--ids", ids, "--fields", "id"],
        );
        assert_eq!(reason(&output), expected);
        assert!(!output.stdout.contains("\"data\""));
    }
    assert_eq!(fs::read_to_string(record).unwrap(), "invalid record");
}

#[test]
fn empty_formal_lists_return_only_ids_and_missing_literal_all_is_not_found() {
    let dir = Dir::new("empty-formal-queries");
    let root = dir.project("empty");
    ok(&run(&["status", "--project-root", &root]));
    for group in [
        "discussion",
        "correction",
        "task",
        "execution",
        "task-acceptance",
        "requirement-acceptance",
    ] {
        assert!(listed_ids(&run(&[group, "list", "--project-root", &root])).is_empty());
        let output = run(&[
            group,
            "get",
            "--project-root",
            &root,
            "--ids",
            "all",
            "--fields",
            "all",
        ]);
        assert_eq!(reason(&output), "not_found");
    }
    assert!(
        !PathBuf::from(&root).join(".work").exists(),
        "queries created a data root"
    );
}

#[test]
fn record_queries_reach_each_former_trace_anchor_and_all_related_evidence() {
    let dir = Dir::new("query-anchors");
    let root = dir.project("data");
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
            group,
            "get",
            "--project-root",
            &root,
            "--ids",
            anchor,
            "--fields",
            fields,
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
            "--project-root",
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
                "--project-root",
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
                    listed_ids(&run(&[
                        related,
                        "list",
                        "--project-root",
                        &root,
                        flag,
                        target
                    ])),
                    [work_model::RecordId::parse(expected).unwrap()]
                );
            }
            assert_eq!(
                listed_ids(&run(&[
                    "correction",
                    "list",
                    "--project-root",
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
    let root = dir.project("data");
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
    let root = dir.project("data");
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
        "--project-root",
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
        "--project-root",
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
            "--project-root",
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
    let root = dir.project("data");
    seed(&root);
    ok(&send(&root, &["discussion", "round"], ASK));
    ok(&send(&root, &["discussion", "round"], ANSWER));
    let output = run(&[
        "discussion",
        "get",
        "--project-root",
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
            "--project-root",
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
    let record_dir = dir.0.join("data/.work/records/discussion/disc-1");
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

#[test]
fn incomplete_physical_records_are_absent_from_public_queries() {
    let dir = Dir::new("temporary-write");
    let root = dir.project("data");
    ok(&send(&root, &["discussion", "create"], DISCUSSION));
    let temporary = dir.0.join("data/.work/write.tmp");
    fs::write(&temporary, "partial").unwrap();
    fs::create_dir_all(dir.0.join("data/.work/records/discussion/half")).unwrap();
    let status = run(&["status", "--project-root", &root]);
    assert_eq!(status_data(&status).discussion.total, 1);
    assert_eq!(
        listed_ids(&run(&["discussion", "list", "--project-root", &root])),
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

#[test]
fn planning_and_execution_facts_are_available_through_separate_queries() {
    let dir = Dir::new("context-schemas");
    let root = dir.project("data");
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
