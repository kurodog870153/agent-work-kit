use std::cell::RefCell;

use super::*;
use work_model::*;

struct ProbeStore {
    records: Vec<StoredRecord>,
    reads: RefCell<Vec<(RecordKind, RecordId, u32)>>,
    fail_read: bool,
    allowed_related: Vec<RecordKind>,
    fail_relation: bool,
}

fn id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
}

fn discussion(name: &str, version: u32) -> StoredRecord {
    StoredRecord::Discussion(DiscussionRecord {
        schema: DISCUSSION_SCHEMA.into(),
        id: id(name),
        version,
        status: DiscussionStatus::Open,
        requests: vec![RequirementInput {
            id: "R01".into(),
            text: "Preserve this request.".into(),
        }],
        current_state: CurrentState {
            goal: "Query records".into(),
            requirements: vec![Item {
                id: "R01".into(),
                text: "Keep history".into(),
            }],
            constraints: vec![],
            decisions: vec![],
        },
        open_request_ids: vec!["R01".into()],
        questions: vec![],
        pending: vec![],
        round_evidence: vec![],
    })
}

fn execution() -> StoredRecord {
    StoredRecord::Execution(ExecutionRecord {
        schema: EXECUTION_SCHEMA.into(),
        id: id("E01"),
        version: 1,
        task_id: id("T01"),
        attempts: vec![
            Attempt {
                id: "A01".into(),
                task_version: 1,
                result: AttemptResult::Failed,
                changes: vec![],
                anomalies: vec![],
                verification: vec![],
                evidence: vec!["first".into()],
            },
            Attempt {
                id: "A02".into(),
                task_version: 1,
                result: AttemptResult::Succeeded,
                changes: vec![],
                anomalies: vec![],
                verification: vec![],
                evidence: vec!["retry".into()],
            },
        ],
    })
}

fn store() -> ProbeStore {
    ProbeStore {
        records: vec![
            discussion("D02", 1),
            discussion("D01", 1),
            discussion("D01", 2),
            execution(),
        ],
        reads: RefCell::new(vec![]),
        fail_read: false,
        allowed_related: Vec::new(),
        fail_relation: false,
    }
}

impl RecordStore for ProbeStore {
    fn latest_version(&self, kind: RecordKind, id: &RecordId) -> Result<Option<u32>, WorkError> {
        Ok(self
            .records
            .iter()
            .filter(|record| record.kind() == kind && record.id() == id)
            .map(StoredRecord::version)
            .max())
    }
    fn read(
        &self,
        kind: RecordKind,
        id: &RecordId,
        version: u32,
    ) -> Result<StoredRecord, WorkError> {
        self.reads.borrow_mut().push((kind, id.clone(), version));
        if self.fail_read {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "injected read failure",
            ));
        }
        self.records
            .iter()
            .find(|record| {
                record.kind() == kind && record.id() == id && record.version() == version
            })
            .cloned()
            .ok_or_else(|| WorkError::new(Reason::NotFound, "missing version"))
    }
    fn ids(&self, kind: RecordKind) -> Result<Vec<RecordId>, WorkError> {
        // Deliberately unsorted and repeated across historical versions.
        Ok(self
            .records
            .iter()
            .filter(|record| record.kind() == kind)
            .map(|record| record.id().clone())
            .collect())
    }
    fn related_refs(&self, scope: &CollectionScope) -> Result<Vec<RecordRef>, WorkError> {
        assert!(
            self.allowed_related.contains(&scope.record_kind()),
            "query expanded an unrelated collection: {scope:?}"
        );
        if self.fail_relation {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "injected collection failure",
            ));
        }
        Ok(self
            .records
            .iter()
            .filter(|record| {
                record.belongs_to(scope)
                    && self.latest_version(record.kind(), record.id()).unwrap()
                        == Some(record.version())
            })
            .map(StoredRecord::reference)
            .collect())
    }
    fn preview_ids(&self) -> Result<Vec<RecordId>, WorkError> {
        panic!("unexpected Preview enumeration")
    }

    fn read_preview(&self, _: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError> {
        panic!("stored query read a preview")
    }
    fn save_preview(
        &self,
        _: &TaskPreview,
        _: Option<&str>,
    ) -> Result<TaskPreviewEnvelope, WorkError> {
        panic!("query wrote a preview")
    }
    fn remove_preview(&self, _: &RecordId, _: &str) -> Result<(), WorkError> {
        panic!("query removed a preview")
    }
    fn check_approved(
        &self,
        _: &RecordId,
        _: &str,
        _: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        panic!("query checked approval")
    }
    fn write_approved(
        &self,
        _: &RecordId,
        _: &str,
        _: &ReviewedDependencies,
        _: &StoredRecord,
    ) -> Result<(), WorkError> {
        panic!("query published a record")
    }
    fn remove_approved(
        &self,
        _: &RecordId,
        _: &str,
        _: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        panic!("query removed approval")
    }
    fn write_with_collections(
        &self,
        _: &StoredRecord,
        _: &[Precondition],
        _: &[CollectionPrecondition],
    ) -> Result<(), WorkError> {
        panic!("query published a record")
    }
}

fn with_task(mut store: ProbeStore) -> ProbeStore {
    store.records.push(StoredRecord::Task(TaskRecord {
        schema: TASK_SCHEMA.into(),
        id: id("T01"),
        version: 1,
        status: TaskStatus::Open,
        revision: None,
        retirement: None,
        specification: TaskSpecification {
            title: "Title".into(),
            goal: "Goal".into(),
            discussion_refs: vec![DiscussionRef {
                id: id("D01"),
                version: 1,
                requirements: vec!["R01".into()],
                constraints: vec![],
                decisions: vec![],
            }],
            deliverables: vec![Item {
                id: "DL01".into(),
                text: "Deliverable".into(),
            }],
            criteria: vec![Criterion {
                id: "C01".into(),
                text: "Criterion".into(),
                deliverable_ids: vec!["DL01".into()],
            }],
            constraints: vec![],
            decisions: vec![],
            dependencies: vec![],
        },
    }));
    store
}

#[test]
fn derived_collection_read_failures_are_errors_instead_of_missing_or_blockers() {
    let mut store = with_task(store());
    store.allowed_related = vec![RecordKind::TaskAcceptance, RecordKind::Correction];
    store.fail_relation = true;
    let request = RecordGetRequest::parse(RecordKind::Task, "T01", "latest", "derived").unwrap();
    assert_eq!(
        get_records(&store, &request).unwrap_err().reason,
        Reason::StorageFailure
    );
    let stored = RecordGetRequest::parse(RecordKind::Task, "T01", "latest", "all").unwrap();
    assert!(get_records(&store, &stored).is_ok());
}

#[test]
fn get_reads_only_requested_versions_in_stable_order_without_related_data() {
    let store = store();
    let query =
        RecordGetRequest::parse(RecordKind::Discussion, "D02,D01,D01", "1", "current_state")
            .unwrap();
    let records = get_records(&store, &query).unwrap();
    assert_eq!(
        records
            .iter()
            .map(|record| (record.id().as_str(), record.version()))
            .collect::<Vec<_>>(),
        [("D01", 1), ("D02", 1)]
    );
    assert_eq!(
        *store.reads.borrow(),
        [
            (RecordKind::Discussion, id("D01"), 1),
            (RecordKind::Discussion, id("D02"), 1)
        ]
    );
    let text = work_operations::encode(&RecordGetData {
        records,
        projection: query.projection,
    })
    .unwrap();
    assert!(text.contains("Keep history") && !text.contains("Preserve this request."));
}

#[test]
fn all_versions_and_latest_are_distinct_and_missing_subjects_fail_whole_query() {
    let store = store();
    let all = RecordGetRequest::parse(RecordKind::Discussion, "D01", "all", "all").unwrap();
    assert_eq!(get_records(&store, &all).unwrap().len(), 2);
    let latest =
        RecordGetRequest::parse(RecordKind::Discussion, "D01,D02", "latest", "id").unwrap();
    let records = get_records(&store, &latest).unwrap();
    assert_eq!(
        records
            .iter()
            .map(|record| (record.id().as_str(), record.version()))
            .collect::<Vec<_>>(),
        [("D01", 2), ("D02", 1)]
    );
    for (ids, version) in [("D01,missing", "latest"), ("D01", "3")] {
        let request = RecordGetRequest::parse(RecordKind::Discussion, ids, version, "all").unwrap();
        assert_eq!(
            get_records(&store, &request).unwrap_err().reason,
            Reason::NotFound
        );
    }
}

#[test]
fn status_is_bounded_includes_zeroes_and_counts_only_the_latest_attempt() {
    let store = store();
    let summary = status(&store).unwrap();
    assert_eq!(summary.discussion.total, 2);
    assert_eq!(
        summary.discussion.counts,
        [
            StatusCount {
                status: DiscussionStatus::Open,
                count: 2
            },
            StatusCount {
                status: DiscussionStatus::Closed,
                count: 0
            },
        ]
    );
    assert_eq!(summary.execution.total, 1);
    assert_eq!(
        summary.execution.counts,
        [
            StatusCount {
                status: AttemptResult::Succeeded,
                count: 1
            },
            StatusCount {
                status: AttemptResult::Failed,
                count: 0
            },
            StatusCount {
                status: AttemptResult::Interrupted,
                count: 0
            },
        ]
    );
    assert!(!summary.task.exists);
    assert_eq!(
        summary.task.counts,
        [
            StatusCount {
                status: TaskStatus::Open,
                count: 0
            },
            StatusCount {
                status: TaskStatus::Completed,
                count: 0
            },
            StatusCount {
                status: TaskStatus::Retired,
                count: 0
            },
        ]
    );
    assert!(!summary.correction.exists);
    assert!(!summary.task_acceptance.exists);
    assert!(!summary.requirement_acceptance.exists);
}

#[test]
fn filters_use_latest_state_and_read_errors_are_never_empty_successes() {
    let mut store = store();
    let request = RecordListRequest::parse(RecordKind::Execution, Some("failed")).unwrap();
    assert!(list_record_ids(&store, &request).unwrap().is_empty());
    let request = RecordListRequest::parse(RecordKind::Discussion, Some("open")).unwrap();
    assert_eq!(
        list_record_ids(&store, &request).unwrap(),
        [id("D01"), id("D02")]
    );
    store.fail_read = true;
    assert_eq!(
        list_record_ids(&store, &request).unwrap_err().reason,
        Reason::StorageFailure
    );
    assert_eq!(status(&store).unwrap_err().reason, Reason::StorageFailure);
}

fn graph_store() -> ProbeStore {
    let mut store = with_task(store());
    store.allowed_related = vec![RecordKind::Task];
    let StoredRecord::Task(base) = store.records.last().unwrap().clone() else {
        panic!("TASK");
    };
    for (name, dependencies, completed, discussion) in [
        ("T02", vec!["T01"], true, "D01"),
        ("T03", vec!["T01"], false, "D02"),
        ("T04", vec!["T02", "T03"], false, "D01"),
        ("T05", vec!["T04"], true, "D01"),
    ] {
        let mut task = base.clone();
        task.id = id(name);
        task.specification.dependencies = dependencies.into_iter().map(id).collect();
        task.specification.discussion_refs[0].id = id(discussion);
        if completed {
            task.status = TaskStatus::Completed;
        }
        store.records.push(StoredRecord::Task(task));
    }
    store
}

fn task_list(
    store: &ProbeStore,
    filters: RecordListFilters<'_>,
    status: Option<&str>,
) -> Vec<RecordId> {
    let request = RecordListRequest::parse(RecordKind::Task, status)
        .unwrap()
        .with_filters(filters)
        .unwrap();
    list_record_ids(store, &request).unwrap()
}

#[test]
fn dependency_filters_preserve_direction_direct_depth_and_status_independent_traversal() {
    let store = graph_store();
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependency_ids: Some("T01"),
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependent_ids: Some("T04"),
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependency_ids: Some("T01"),
                transitive: true,
                ..Default::default()
            },
            Some("open")
        ),
        [id("T03"), id("T04")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependent_ids: Some("T04"),
                transitive: true,
                ..Default::default()
            },
            None
        ),
        [id("T01"), id("T02"), id("T03")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependency_ids: Some("T01,T03,T01"),
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03"), id("T04")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependency_ids: Some("T01"),
                dependent_ids: Some("T04"),
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03")]
    );
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                discussion_ids: Some("D02"),
                dependency_ids: Some("T01"),
                transitive: true,
                ..Default::default()
            },
            None
        ),
        [id("T03")]
    );
    // Preserve the four open-task diamond used by the CLI case being moved.
    let mut cli_graph = graph_store();
    cli_graph.records.retain(|record| record.id() != &id("T05"));
    for record in &mut cli_graph.records {
        if let StoredRecord::Task(task) = record {
            task.status = TaskStatus::Open;
        }
    }
    assert_eq!(
        task_list(
            &cli_graph,
            RecordListFilters {
                dependency_ids: Some("T01,T03"),
                transitive: true,
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03"), id("T04")]
    );
    assert_eq!(
        task_list(
            &cli_graph,
            RecordListFilters {
                dependency_ids: Some("T01"),
                transitive: true,
                discussion_ids: Some("D02"),
                ..Default::default()
            },
            Some("open")
        ),
        [id("T03")]
    );
    assert!(
        store
            .reads
            .borrow()
            .iter()
            .all(|(kind, _, _)| *kind == RecordKind::Task),
        "dependency filtering expanded other record kinds"
    );
}

#[test]
fn direct_upstream_queries_read_only_latest_anchor_and_direct_neighbors() {
    let mut store = graph_store();
    let mut latest = store
        .records
        .iter()
        .find(|record| record.id().as_str() == "T04")
        .unwrap()
        .clone();
    let StoredRecord::Task(task) = &mut latest else {
        panic!("TASK");
    };
    task.version = 2;
    store.records.push(latest);
    assert_eq!(
        task_list(
            &store,
            RecordListFilters {
                dependent_ids: Some("T04"),
                ..Default::default()
            },
            None
        ),
        [id("T02"), id("T03")]
    );
    let reads: std::collections::BTreeSet<_> = store.reads.borrow().iter().cloned().collect();
    assert_eq!(
        reads,
        [
            (RecordKind::Task, id("T02"), 1),
            (RecordKind::Task, id("T03"), 1),
            (RecordKind::Task, id("T04"), 2),
        ]
        .into()
    );
}

#[test]
fn six_formal_scopes_use_or_within_ids_and_and_with_other_filters() {
    let mut store = graph_store();
    store.allowed_related = RecordKind::ALL.into();
    let StoredRecord::Execution(mut second) = execution() else {
        panic!("Execution");
    };
    second.id = id("E02");
    second.task_id = id("T02");
    store.records.push(StoredRecord::Execution(second));
    store
        .records
        .push(StoredRecord::TaskAcceptance(TaskAcceptanceRecord {
            schema: TASK_ACCEPTANCE_SCHEMA.into(),
            id: id("A01"),
            version: 1,
            task_id: id("T01"),
            conclusions: vec![],
        }));
    store.records.push(StoredRecord::RequirementAcceptance(
        RequirementAcceptanceRecord {
            schema: REQUIREMENT_ACCEPTANCE_SCHEMA.into(),
            id: id("RA01"),
            version: 1,
            discussion_id: id("D01"),
            conclusions: vec![],
        },
    ));
    for (name, kind, target) in [
        ("C01", RecordKind::Task, "T01"),
        ("C02", RecordKind::Discussion, "D01"),
    ] {
        store
            .records
            .push(StoredRecord::Correction(CorrectionRecord {
                schema: CORRECTION_SCHEMA.into(),
                id: id(name),
                version: 1,
                target: RecordRef {
                    kind,
                    id: id(target),
                    version: 1,
                },
                statement: "Correction".into(),
                reason: "Reviewed".into(),
                origin: Origin {
                    source: OriginSource::Host,
                    reference: None,
                },
            }));
    }
    for (kind, filters, expected) in [
        (
            RecordKind::Execution,
            RecordListFilters {
                task_ids: Some("T02,T01,T01"),
                ..Default::default()
            },
            vec![id("E01"), id("E02")],
        ),
        (
            RecordKind::TaskAcceptance,
            RecordListFilters {
                task_ids: Some("T01"),
                ..Default::default()
            },
            vec![id("A01")],
        ),
        (
            RecordKind::RequirementAcceptance,
            RecordListFilters {
                discussion_ids: Some("D01,missing"),
                ..Default::default()
            },
            vec![id("RA01")],
        ),
        (
            RecordKind::Correction,
            RecordListFilters {
                target_kind: Some(RecordKind::Task),
                target_ids: Some("T01,D01"),
                ..Default::default()
            },
            vec![id("C01")],
        ),
    ] {
        let request = RecordListRequest::parse(kind, None)
            .unwrap()
            .with_filters(filters)
            .unwrap();
        assert_eq!(list_record_ids(&store, &request).unwrap(), expected);
    }
    let request = RecordListRequest::parse(RecordKind::Execution, Some("failed"))
        .unwrap()
        .with_filters(RecordListFilters {
            task_ids: Some("T01"),
            ..Default::default()
        })
        .unwrap();
    assert!(list_record_ids(&store, &request).unwrap().is_empty());
    assert!(
        task_list(
            &store,
            RecordListFilters {
                discussion_ids: Some("missing"),
                ..Default::default()
            },
            None
        )
        .is_empty()
    );
}

#[test]
fn invalid_filters_cycles_missing_anchors_and_read_errors_are_not_empty_results() {
    let mut store = graph_store();
    for record in &mut store.records {
        if let StoredRecord::Task(record) = record
            && record.id.as_str() == "T01"
        {
            record.specification.dependencies = vec![id("T02")];
        }
    }
    for filters in [
        RecordListFilters {
            dependent_ids: Some("T02"),
            ..Default::default()
        },
        RecordListFilters {
            dependency_ids: Some("T01"),
            ..Default::default()
        },
    ] {
        let request = RecordListRequest::parse(RecordKind::Task, None)
            .unwrap()
            .with_filters(filters)
            .unwrap();
        assert_eq!(
            list_record_ids(&store, &request).unwrap_err().reason,
            Reason::InvalidRecord
        );
    }
    let mut store = graph_store();
    for record in &mut store.records {
        if let StoredRecord::Task(record) = record
            && record.id.as_str() == "T01"
        {
            record.specification.dependencies = vec![id("T04")];
        }
    }
    let request = RecordListRequest::parse(RecordKind::Task, None)
        .unwrap()
        .with_filters(RecordListFilters {
            dependent_ids: Some("T04"),
            transitive: true,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        list_record_ids(&store, &request).unwrap_err().reason,
        Reason::InvalidRecord
    );
    let mut store = graph_store();
    store.fail_read = true;
    assert_eq!(
        list_record_ids(&store, &request).unwrap_err().reason,
        Reason::StorageFailure
    );
    let store = graph_store();
    let request = RecordListRequest::parse(RecordKind::Task, None)
        .unwrap()
        .with_filters(RecordListFilters {
            dependent_ids: Some("missing"),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        list_record_ids(&store, &request).unwrap_err().reason,
        Reason::NotFound
    );
}
