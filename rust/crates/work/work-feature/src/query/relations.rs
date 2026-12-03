//! Work's six formal associations and two TASK dependency directions.

use crate::RecordStore;
use crate::usecase::latest;
use std::collections::BTreeSet;
use work_model::{
    CollectionScope, Reason, RecordId, RecordKind, RecordListRequest, StoredRecord, TaskRecord,
    WorkError,
};

pub(super) fn filtered_ids(
    store: &impl RecordStore,
    request: &RecordListRequest,
    mut ids: Vec<RecordId>,
) -> Result<Vec<RecordId>, WorkError> {
    if !request.discussion_ids.is_empty() {
        let matching = related(store, &request.discussion_ids, |id| match request.kind {
            RecordKind::Task => CollectionScope::TasksForDiscussion {
                discussion_id: id.clone(),
            },
            _ => CollectionScope::RequirementAcceptanceForDiscussion {
                discussion_id: id.clone(),
            },
        })?;
        ids.retain(|id| matching.contains(id));
    }
    if !request.task_ids.is_empty() {
        let matching = related(store, &request.task_ids, |id| match request.kind {
            RecordKind::Execution => CollectionScope::ExecutionsForTask {
                task_id: id.clone(),
            },
            _ => CollectionScope::TaskAcceptanceForTask {
                task_id: id.clone(),
            },
        })?;
        ids.retain(|id| matching.contains(id));
    }
    if let Some(kind) = request.target_kind {
        let matching = related(store, &request.target_ids, |id| {
            CollectionScope::CorrectionsForRecord {
                target_kind: kind,
                target_id: id.clone(),
            }
        })?;
        ids.retain(|id| matching.contains(id));
    }
    if !request.dependency_ids.is_empty() {
        let matching = dependency_ids(store, &request.dependency_ids, false, request.transitive)?;
        ids.retain(|id| matching.contains(id));
    }
    if !request.dependent_ids.is_empty() {
        let matching = dependency_ids(store, &request.dependent_ids, true, request.transitive)?;
        ids.retain(|id| matching.contains(id));
    }
    Ok(ids)
}

fn related(
    store: &impl RecordStore,
    ids: &[RecordId],
    scope: impl Fn(&RecordId) -> CollectionScope,
) -> Result<BTreeSet<RecordId>, WorkError> {
    let mut selected = BTreeSet::new();
    for id in ids {
        let scope = scope(id);
        for reference in store.related_refs(&scope)? {
            if reference.kind != scope.record_kind() {
                return Err(WorkError::new(
                    Reason::InvalidRecord,
                    "Related record has the wrong kind.",
                ));
            }
            selected.insert(reference.id);
        }
    }
    Ok(selected)
}

fn read_task(store: &impl RecordStore, id: &RecordId) -> Result<TaskRecord, WorkError> {
    let version = latest(store, RecordKind::Task, id)?;
    let record = store.read(RecordKind::Task, id, version)?;
    super::check_identity(&record, RecordKind::Task, id, version)?;
    match record {
        StoredRecord::Task(record) => Ok(record),
        _ => Err(WorkError::new(
            Reason::InvalidRecord,
            "Dependency is not a TASK.",
        )),
    }
}

fn dependency_ids(
    store: &impl RecordStore,
    roots: &[RecordId],
    upstream: bool,
    transitive: bool,
) -> Result<BTreeSet<RecordId>, WorkError> {
    struct Traversal {
        upstream: bool,
        transitive: bool,
        selected: BTreeSet<RecordId>,
        visited: BTreeSet<RecordId>,
        active: BTreeSet<RecordId>,
    }
    impl Traversal {
        fn visit(&mut self, store: &impl RecordStore, id: &RecordId) -> Result<(), WorkError> {
            if self.active.contains(id) {
                return Err(WorkError::new(
                    Reason::InvalidRecord,
                    "Cyclic TASK dependency.",
                ));
            }
            if self.visited.contains(id) {
                return Ok(());
            }
            self.active.insert(id.clone());
            let current = read_task(store, id)?;
            let neighbors = if self.upstream {
                current.specification.dependencies.clone()
            } else {
                store
                    .related_refs(&CollectionScope::TasksDependingOnTask {
                        task_id: id.clone(),
                    })?
                    .into_iter()
                    .map(|reference| reference.id)
                    .collect()
            };
            for neighbor in neighbors {
                if self.active.contains(&neighbor) {
                    return Err(WorkError::new(
                        Reason::InvalidRecord,
                        "Cyclic TASK dependency.",
                    ));
                }
                let task = read_task(store, &neighbor)?;
                if current.specification.dependencies.contains(&neighbor)
                    && task.specification.dependencies.contains(id)
                {
                    return Err(WorkError::new(
                        Reason::InvalidRecord,
                        "Cyclic TASK dependency.",
                    ));
                }
                self.selected.insert(neighbor.clone());
                if self.transitive {
                    self.visit(store, &neighbor)?;
                }
            }
            self.active.remove(id);
            self.visited.insert(id.clone());
            Ok(())
        }
    }
    let mut traversal = Traversal {
        upstream,
        transitive,
        selected: BTreeSet::new(),
        visited: BTreeSet::new(),
        active: BTreeSet::new(),
    };
    for id in roots {
        traversal.visit(store, id)?;
    }
    Ok(traversal.selected)
}
