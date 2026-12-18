use std::fs;
use std::path::PathBuf;

use work_feature::{Precondition, RecordStore, StoredRecord};
use work_model::{
    CORRECTION_SCHEMA, CollectionPrecondition, CollectionScope, CorrectionRecord,
    DISCUSSION_SCHEMA, DiscussionRecord, DiscussionStatus, Origin, OriginSource,
    PlanningDiscussionRef, PlanningScope, Reason, RecordId, RecordKind, RecordRef,
    ReviewedDependencies, TASK_ACCEPTANCE_SCHEMA, TaskAcceptanceRecord, TaskPreview, WorkError,
};

use super::{Fault, FsStore, WRITE_TMP};

struct Dir(PathBuf);

impl Dir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "work-store-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(value: &str) -> RecordId {
    RecordId::parse(value).unwrap()
}

fn original_request(name: &str, content: &str) -> StoredRecord {
    StoredRecord::Discussion(DiscussionRecord {
        schema: DISCUSSION_SCHEMA.to_owned(),
        id: id(name),
        version: 1,
        status: DiscussionStatus::Open,
        requests: vec![work_model::RequirementInput {
            id: "request-1".to_owned(),
            text: content.to_owned(),
        }],
        current_state: Default::default(),
        open_request_ids: vec!["request-1".to_owned()],
        questions: Vec::new(),
        pending: Vec::new(),
        round_evidence: Vec::new(),
    })
}

fn discussion(name: &str, version: u32) -> StoredRecord {
    StoredRecord::Discussion(DiscussionRecord {
        schema: DISCUSSION_SCHEMA.to_owned(),
        id: id(name),
        version,
        requests: vec![work_model::RequirementInput {
            id: "request-1".to_owned(),
            text: "r".to_owned(),
        }],
        current_state: Default::default(),
        open_request_ids: vec!["request-1".to_owned()],
        status: DiscussionStatus::Open,
        questions: Vec::new(),
        pending: Vec::new(),
        round_evidence: Vec::new(),
    })
}

fn create(store: &FsStore, record: StoredRecord) -> Result<(), WorkError> {
    store.write(
        &record,
        &[Precondition {
            kind: record.kind(),
            id: record.id().clone(),
            latest: None,
        }],
    )
}

fn append(store: &FsStore, record: StoredRecord, latest: u32) -> Result<(), WorkError> {
    store.write(
        &record,
        &[Precondition {
            kind: record.kind(),
            id: record.id().clone(),
            latest: Some(latest),
        }],
    )
}

#[test]
fn write_and_read_round_trip_keeps_original_bytes() {
    let dir = Dir::new("round");
    let store = FsStore::open(&dir.0);
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("a"))
            .unwrap(),
        None
    );
    create(&store, original_request("a", "  x\r\n\ty  ")).unwrap();
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("a"))
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        store.read(RecordKind::Discussion, &id("a"), 1).unwrap(),
        original_request("a", "  x\r\n\ty  ")
    );
    assert_eq!(store.ids(RecordKind::Discussion).unwrap(), vec![id("a")]);
    assert!(!dir.0.join(WRITE_TMP).exists());
}

#[test]
fn published_versions_are_never_overwritten() {
    let dir = Dir::new("immutable");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("a", "original")).unwrap();
    let again = create(&store, original_request("a", "replacement")).unwrap_err();
    assert_eq!(again.reason, Reason::AlreadyExists);
    assert_eq!(
        store
            .write(&original_request("a", "replacement"), &[])
            .unwrap_err()
            .reason,
        Reason::AlreadyExists
    );
    assert_eq!(
        store.read(RecordKind::Discussion, &id("a"), 1).unwrap(),
        original_request("a", "original")
    );
}

#[test]
fn stale_preconditions_reject_the_write() {
    let dir = Dir::new("stale");
    let store = FsStore::open(&dir.0);
    create(&store, discussion("d", 1)).unwrap();
    append(&store, discussion("d", 2), 1).unwrap();
    let stale = append(&store, discussion("d", 2), 1).unwrap_err();
    assert_eq!(stale.reason, Reason::VersionConflict);
    let conditions = [
        Precondition {
            kind: RecordKind::Discussion,
            id: id("d"),
            latest: Some(2),
        },
        Precondition {
            kind: RecordKind::Discussion,
            id: id("never"),
            latest: Some(1),
        },
    ];
    assert_eq!(
        store
            .write(&discussion("d", 3), &conditions)
            .unwrap_err()
            .reason,
        Reason::NotFound
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("d"))
            .unwrap(),
        Some(2)
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("ghost-owner"))
            .unwrap(),
        None
    );
}

#[test]
fn interrupted_before_publish_leaves_no_version_and_next_write_cleans_temporary() {
    let dir = Dir::new("before-publish");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("keep", "kept")).unwrap();
    store.fault.set(Some(Fault::InterruptBeforePublish));
    assert!(create(&store, original_request("lost", "x")).is_err());
    store.fault.set(None);
    assert!(dir.0.join(WRITE_TMP).exists());
    assert_eq!(store.ids(RecordKind::Discussion).unwrap(), vec![id("keep")]);
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("lost"))
            .unwrap(),
        None
    );
    create(&store, original_request("lost", "new")).unwrap();
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert!(!dir.0.join("txn").exists());
    assert_eq!(
        store.read(RecordKind::Discussion, &id("lost"), 1).unwrap(),
        original_request("lost", "new")
    );
}

#[test]
fn interrupted_after_publish_preserves_version_and_next_write_only_unlinks_temporary() {
    let dir = Dir::new("after-publish");
    let store = FsStore::open(&dir.0);
    store.fault.set(Some(Fault::InterruptAfterPublish));
    assert!(create(&store, original_request("a", "original")).is_err());
    store.fault.set(None);
    assert!(dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Discussion, &id("a"), 1).unwrap(),
        original_request("a", "original")
    );
    create(&store, original_request("b", "next")).unwrap();
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Discussion, &id("a"), 1).unwrap(),
        original_request("a", "original")
    );
    assert_eq!(
        create(&store, original_request("a", "replacement"))
            .unwrap_err()
            .reason,
        Reason::AlreadyExists
    );
}

#[test]
fn failed_readback_preserves_published_record() {
    let dir = Dir::new("readback");
    let store = FsStore::open(&dir.0);
    store.fault.set(Some(Fault::CorruptReadback));
    assert_eq!(
        create(&store, original_request("a", "x"))
            .unwrap_err()
            .reason,
        Reason::StorageFailure
    );
    store.fault.set(None);
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Discussion, &id("a"), 1).unwrap(),
        original_request("a", "x")
    );
}

#[test]
fn a_second_writer_is_refused_while_the_root_is_locked() {
    let dir = Dir::new("lock");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("a", "x")).unwrap();
    let holder = fs::OpenOptions::new()
        .write(true)
        .open(dir.0.join("lock"))
        .unwrap();
    holder.lock().unwrap();
    let mut contender = FsStore::open(&dir.0);
    contender.lock_attempts = 2;
    assert_eq!(
        create(&contender, original_request("b", "y"))
            .unwrap_err()
            .reason,
        Reason::Locked
    );
    assert_eq!(
        contender.ids(RecordKind::Discussion).unwrap_err().reason,
        Reason::Locked
    );
    drop(holder);
    create(&contender, original_request("b", "y")).unwrap();
}

#[test]
fn edited_content_of_valid_json_is_rejected_in_latest_and_history() {
    let dir = Dir::new("digest");
    let store = FsStore::open(&dir.0);
    create(&store, discussion("d", 1)).unwrap();
    append(&store, discussion("d", 2), 1).unwrap();
    let records = dir.0.join("records").join("discussion").join("d");
    for version in [1u32, 2] {
        assert!(
            store
                .read(RecordKind::Discussion, &id("d"), version)
                .is_ok()
        );
    }
    for version in [2u32, 1] {
        let path = records.join(format!("v{version:04}.json"));
        let text = fs::read_to_string(&path).unwrap();
        let mut envelope: work_model::RecordEnvelope<DiscussionRecord> =
            work_operations::decode(&text).unwrap();
        // Change valid record content without recalculating its published digest.
        envelope.record.requests[0].text = "q".to_owned();
        let edited = work_operations::encode(&envelope).unwrap();
        assert_ne!(text, edited);
        fs::write(&path, edited).unwrap();
        assert_eq!(
            store
                .read(RecordKind::Discussion, &id("d"), version)
                .unwrap_err()
                .reason,
            Reason::InvalidRecord
        );
    }
}

#[test]
fn damaged_stores_are_reported_not_trusted() {
    let dir = Dir::new("damage");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("a", "x")).unwrap();
    create(&store, original_request("b", "y")).unwrap();
    let records = dir.0.join("records").join("discussion");

    fs::copy(
        records.join("b").join("v0001.json"),
        records.join("a").join("v0001.json"),
    )
    .unwrap();
    assert_eq!(
        store
            .read(RecordKind::Discussion, &id("a"), 1)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );

    fs::write(records.join("a").join("v0003.json"), "{}").unwrap();
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("a"))
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    assert_eq!(
        store
            .read(RecordKind::Discussion, &id("a"), 2)
            .unwrap_err()
            .reason,
        Reason::NotFound
    );
}

#[test]
fn reviewed_dependency_is_re_read_under_the_write_lock() {
    let dir = Dir::new("reviewed-dependency");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("s1", "original")).unwrap();
    let path = dir.0.join("records/discussion/s1/v0001.json");
    fs::write(&path, "invalid published content").unwrap();

    let conditions = [
        Precondition {
            kind: RecordKind::Discussion,
            id: id("d1"),
            latest: None,
        },
        Precondition {
            kind: RecordKind::Discussion,
            id: id("s1"),
            latest: Some(1),
        },
    ];
    assert_eq!(
        store
            .write(&discussion("d1", 1), &conditions)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("d1"))
            .unwrap(),
        None
    );
}

fn correction(name: &str, target: &str) -> StoredRecord {
    StoredRecord::Correction(CorrectionRecord {
        schema: CORRECTION_SCHEMA.to_owned(),
        id: id(name),
        version: 1,
        target: RecordRef {
            kind: RecordKind::Discussion,
            id: id(target),
            version: 1,
        },
        statement: "corrected evidence".to_owned(),
        reason: "recorded incorrectly".to_owned(),
        origin: Origin {
            source: OriginSource::Host,
            reference: None,
        },
    })
}

#[test]
fn collection_preconditions_detect_related_additions_not_unrelated_ones() {
    let dir = Dir::new("related");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("a", "first")).unwrap();
    create(&store, original_request("b", "second")).unwrap();
    let scope = CollectionScope::CorrectionsForRecord {
        target_kind: RecordKind::Discussion,
        target_id: id("a"),
    };
    let condition = CollectionPrecondition {
        scope: scope.clone(),
        expected: store.related_refs(&scope).unwrap(),
    };
    create(&store, correction("unrelated", "b")).unwrap();
    store
        .write_with_collections(&discussion("d", 1), &[], std::slice::from_ref(&condition))
        .unwrap();
    create(&store, correction("related", "a")).unwrap();
    assert_eq!(
        store
            .write_with_collections(&discussion("d", 2), &[], &[condition])
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Discussion, &id("d"))
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        store.related_refs(&scope).unwrap(),
        vec![RecordRef {
            kind: RecordKind::Correction,
            id: id("related"),
            version: 1,
        }]
    );
}

#[test]
fn different_acceptance_ids_cannot_both_satisfy_an_empty_owner_collection() {
    let dir = Dir::new("owner-race");
    let barrier = std::sync::Barrier::new(2);
    let outcomes = std::thread::scope(|threads| {
        let handles: Vec<_> = ["acc-a", "acc-b"]
            .into_iter()
            .map(|name| {
                let barrier = &barrier;
                let root = &dir.0;
                threads.spawn(move || {
                    let store = FsStore::open(root);
                    let condition = CollectionPrecondition {
                        scope: CollectionScope::TaskAcceptanceForTask {
                            task_id: id("task"),
                        },
                        expected: Vec::new(),
                    };
                    let record = StoredRecord::TaskAcceptance(TaskAcceptanceRecord {
                        schema: TASK_ACCEPTANCE_SCHEMA.to_owned(),
                        id: id(name),
                        version: 1,
                        task_id: id("task"),
                        conclusions: Vec::new(),
                    });
                    barrier.wait();
                    store.write_with_collections(&record, &[], &[condition])
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(
                |result| matches!(result, Err(error) if error.reason == Reason::VersionConflict)
            )
            .count(),
        1
    );
}

fn preview(name: &str) -> TaskPreview {
    TaskPreview {
        id: id(name),
        discussion_refs: Vec::new(),
        tasks: Vec::new(),
        requirement_resolutions: Vec::new(),
        reviewed_dependencies: ReviewedDependencies {
            records: Vec::new(),
            collections: Vec::new(),
        },
    }
}

#[test]
fn preview_enumeration_validates_every_physical_entry_and_ignores_unmanaged_siblings() {
    let dir = Dir::new("preview-enumeration");
    let store = FsStore::open(&dir.0);
    assert!(store.preview_ids().unwrap().is_empty());
    assert!(!dir.0.exists());
    let a = store.save_preview(&preview("a"), None).unwrap();
    store.save_preview(&preview("z"), None).unwrap();
    let tasks = dir.0.join("preview/task");
    let unmanaged = dir.0.join("preview/unmanaged");
    fs::create_dir_all(&unmanaged).unwrap();
    fs::write(unmanaged.join("not-a-task.json"), "unmanaged content").unwrap();
    assert_eq!(store.preview_ids().unwrap(), [id("a"), id("z")]);
    let bytes = fs::read(tasks.join("a.json")).unwrap();
    assert!(
        String::from_utf8(bytes.clone())
            .unwrap()
            .starts_with("{\n  \"schema\":")
    );
    for invalid in ["bad name.json", "extra.txt"] {
        fs::write(tasks.join(invalid), "{}").unwrap();
        assert_eq!(
            store.preview_ids().unwrap_err().reason,
            Reason::InvalidRecord
        );
        fs::remove_file(tasks.join(invalid)).unwrap();
    }
    fs::create_dir(tasks.join("directory.json")).unwrap();
    assert_eq!(
        store.preview_ids().unwrap_err().reason,
        Reason::InvalidRecord
    );
    fs::remove_dir(tasks.join("directory.json")).unwrap();
    for damage in [
        "{broken".to_owned(),
        work_operations::encode(&a)
            .unwrap()
            .replace("work-task-preview-file-v1", "invalid-schema"),
        work_operations::encode(&a)
            .unwrap()
            .replace(&a.digest, "wrong-digest"),
    ] {
        fs::write(tasks.join("a.json"), damage).unwrap();
        assert_eq!(
            store.preview_ids().unwrap_err().reason,
            Reason::InvalidRecord
        );
        assert_eq!(
            store.read_preview(&id("a")).unwrap_err().reason,
            Reason::InvalidRecord
        );
    }
    fs::write(tasks.join("a.json"), &bytes).unwrap();
    fs::copy(tasks.join("a.json"), tasks.join("mismatch.json")).unwrap();
    assert_eq!(
        store.preview_ids().unwrap_err().reason,
        Reason::InvalidRecord
    );
    fs::remove_file(tasks.join("mismatch.json")).unwrap();
    assert_eq!(store.preview_ids().unwrap(), [id("a"), id("z")]);
    assert_eq!(fs::read(tasks.join("a.json")).unwrap(), bytes);
}

#[cfg(unix)]
fn link_file(target: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).expect("create required file symlink");
}

#[cfg(windows)]
fn link_file(target: &std::path::Path, link: &std::path::Path) {
    std::os::windows::fs::symlink_file(target, link)
        .expect("required file symlink needs Developer Mode or symlink privilege");
}

#[cfg(unix)]
fn link_dir(target: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).expect("create required directory symlink");
}

#[cfg(windows)]
fn link_dir(target: &std::path::Path, link: &std::path::Path) {
    let plain = |path: &std::path::Path| path.to_string_lossy().replace('/', "\\");
    let output = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(plain(link))
        .arg(plain(target))
        .output()
        .expect("launch junction creation");
    assert!(output.status.success(), "required junction: {output:?}");
}

#[test]
fn preview_enumeration_rejects_file_and_directory_symlinks() {
    let dir = Dir::new("preview-enumeration-links");
    let store = FsStore::open(&dir.0);
    store.save_preview(&preview("a"), None).unwrap();
    let tasks = dir.0.join("preview/task");
    link_file(&tasks.join("a.json"), &tasks.join("link.json"));
    assert_eq!(
        store.preview_ids().unwrap_err().reason,
        Reason::InvalidRecord
    );
    fs::remove_file(tasks.join("link.json")).unwrap();
    fs::rename(&tasks, dir.0.join("real-tasks")).unwrap();
    link_dir(&dir.0.join("real-tasks"), &tasks);
    assert_eq!(
        store.preview_ids().unwrap_err().reason,
        Reason::InvalidRecord
    );
    // Remove the alias explicitly before the temporary tree is removed.
    #[cfg(unix)]
    fs::remove_file(&tasks).unwrap();
    #[cfg(windows)]
    fs::remove_dir(&tasks).unwrap();
}

#[test]
fn managed_storage_rejects_wrong_types_and_directory_links() {
    assert_unsafe_entries_are_rejected(None);
    assert_unsafe_entries_are_rejected(Some(true));
}

#[test]
fn managed_storage_rejects_file_symlinks() {
    assert_unsafe_entries_are_rejected(Some(false));
}

// None checks wrong physical types. Some selects directory or file links.
fn assert_unsafe_entries_are_rejected(link_directory: Option<bool>) {
    let dir = Dir::new("managed-entry-types");
    let outside = dir.0.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let sentinel = outside.join("sentinel");
    fs::write(&sentinel, b"untouched").unwrap();

    for (index, (relative, directory)) in [
        ("", true),
        ("records", true),
        ("records/discussion", true),
        ("records/discussion/a", true),
        ("records/discussion/a/v0001.json", false),
        ("lock", false),
        ("preview", true),
        ("preview/task", true),
        ("preview/task/a.json", false),
        ("write.tmp", false),
    ]
    .into_iter()
    .enumerate()
    {
        if link_directory.is_some_and(|link_directory| link_directory != directory) {
            continue;
        }
        let linked = link_directory.is_some();
        let root = dir.0.join(format!("data-{index}-{linked}"));
        let path = if relative.is_empty() {
            root.clone()
        } else {
            root.join(relative)
        };
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        match (linked, directory) {
            (true, true) => link_dir(&outside, &path),
            (true, false) => link_file(&sentinel, &path),
            (false, true) => fs::write(&path, b"wrong type").unwrap(),
            (false, false) => fs::create_dir(&path).unwrap(),
        }
        let store = FsStore::open(&root);
        let (read, write) = if relative.starts_with("preview") {
            (
                store.preview_ids().map(|_| ()),
                store.save_preview(&preview("a"), None).map(|_| ()),
            )
        } else {
            (
                store
                    .latest_version(RecordKind::Discussion, &id("a"))
                    .map(|_| ()),
                create(&store, discussion("a", 1)),
            )
        };
        for result in [read, write] {
            assert_eq!(
                result.unwrap_err().reason,
                Reason::InvalidRecord,
                "{path:?}"
            );
        }
        assert!(fs::symlink_metadata(&path).is_ok());
        assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        if linked && directory {
            #[cfg(unix)]
            fs::remove_file(&path).unwrap();
            #[cfg(windows)]
            fs::remove_dir(&path).unwrap();
        } else if linked {
            fs::remove_file(&path).unwrap();
        }
    }
}

#[test]
fn preview_cas_checks_id_content_and_cleanup_without_touching_other_plans() {
    let dir = Dir::new("preview-cas");
    let store = FsStore::open(&dir.0);
    let mut plan = preview("plan");
    assert!(store.read_preview(&plan.id).unwrap().is_none());
    let first = store.save_preview(&plan, None).unwrap();
    assert_eq!(
        first.digest,
        work_operations::approval_digest(&plan).unwrap()
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(first.clone()));

    let other = store.save_preview(&preview("other"), None).unwrap();
    assert_ne!(first.digest, other.digest);
    let path = dir.0.join("preview").join("task").join("plan.json");
    let text = work_operations::encode(&first).unwrap();
    fs::write(&path, text.replace("\n  ", "\n")).unwrap();
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(first.clone()));
    assert_eq!(
        store.save_preview(&plan, None).unwrap_err().reason,
        Reason::VersionConflict
    );

    plan.discussion_refs.push(PlanningDiscussionRef {
        id: id("d"),
        version: 1,
        scope: PlanningScope::All,
    });
    let second = store.save_preview(&plan, Some(&first.digest)).unwrap();
    assert_ne!(first.digest, second.digest);
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    assert_eq!(
        store
            .remove_preview(&plan.id, &first.digest)
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(second.clone()));
    assert_eq!(
        store.read_preview(&other.preview.id).unwrap(),
        Some(other.clone())
    );
    store.remove_preview(&plan.id, &second.digest).unwrap();
    assert!(store.read_preview(&plan.id).unwrap().is_none());
    assert_eq!(store.read_preview(&other.preview.id).unwrap(), Some(other));
}

#[test]
fn preview_rejects_tampering_and_preserves_published_record() {
    let dir = Dir::new("preview-tamper");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("source", "evidence")).unwrap();
    let plan = preview("plan");
    let envelope = store.save_preview(&plan, None).unwrap();
    let path = store.preview_path(&plan.id).unwrap();
    let formal = dir.0.join("records/discussion/source/v0001.json");
    let published = fs::read(&formal).unwrap();
    assert_eq!(store.preview_ids().unwrap(), vec![plan.id.clone()]);
    assert_eq!(
        store.read_preview(&plan.id).unwrap(),
        Some(envelope.clone())
    );

    let mut digest = envelope.clone();
    digest.digest = "0".repeat(64);
    let mut identity = envelope.clone();
    identity.preview.id = id("other");
    identity.digest = work_operations::approval_digest(&identity.preview).unwrap();
    let mut schema = envelope.clone();
    schema.schema = "unexpected-schema".to_owned();
    for invalid in [digest, identity, schema] {
        let bytes = work_operations::encode(&invalid).unwrap();
        fs::write(&path, &bytes).unwrap();
        for error in [
            store.read_preview(&plan.id).unwrap_err(),
            store.preview_ids().unwrap_err(),
            store
                .save_preview(&plan, Some(&envelope.digest))
                .unwrap_err(),
            store
                .check_approved(&plan.id, &envelope.digest, &plan.reviewed_dependencies)
                .unwrap_err(),
            store
                .remove_preview(&plan.id, &envelope.digest)
                .unwrap_err(),
        ] {
            assert_eq!(error.reason, Reason::InvalidRecord);
            assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
            assert_eq!(fs::read(&formal).unwrap(), published);
        }
    }
}

#[test]
fn preview_interrupted_replacement_keeps_the_old_or_the_new_exact_candidate() {
    let dir = Dir::new("preview-interrupted");
    let store = FsStore::open(&dir.0);
    let mut plan = preview("plan");
    let first = store.save_preview(&plan, None).unwrap();
    plan.discussion_refs.push(PlanningDiscussionRef {
        id: id("d"),
        version: 2,
        scope: PlanningScope::All,
    });
    store.fault.set(Some(Fault::InterruptBeforePublish));
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::StorageFailure
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(first.clone()));
    store.fault.set(Some(Fault::InterruptAfterPublish));
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::StorageFailure
    );
    store.fault.set(None);
    let published = store.read_preview(&plan.id).unwrap().unwrap();
    assert_eq!(published.preview, plan);
    assert_ne!(published.digest, first.digest);
    store.remove_preview(&plan.id, &published.digest).unwrap();
}

#[test]
fn approved_publication_and_cleanup_recheck_the_preview_identity() {
    let dir = Dir::new("approved-write");
    let store = FsStore::open(&dir.0);
    let plan = preview("plan");
    let first = store.save_preview(&plan, None).unwrap();
    let mut changed = plan.clone();
    changed.discussion_refs.push(PlanningDiscussionRef {
        id: id("d"),
        version: 1,
        scope: PlanningScope::All,
    });
    let second = store.save_preview(&changed, Some(&first.digest)).unwrap();
    let item = original_request("source", "evidence");
    assert_eq!(
        store
            .write_approved(&plan.id, &first.digest, &plan.reviewed_dependencies, &item)
            .unwrap_err()
            .reason,
        Reason::ApprovalMismatch
    );
    assert!(
        store
            .latest_version(RecordKind::Discussion, &id("source"))
            .unwrap()
            .is_none()
    );
    store
        .write_approved(
            &plan.id,
            &second.digest,
            &changed.reviewed_dependencies,
            &item,
        )
        .unwrap();
    assert_eq!(
        store
            .remove_approved(&plan.id, &first.digest, &plan.reviewed_dependencies)
            .unwrap_err()
            .reason,
        Reason::ApprovalMismatch
    );
    assert!(store.read_preview(&plan.id).unwrap().is_some());
    store
        .remove_approved(&plan.id, &second.digest, &changed.reviewed_dependencies)
        .unwrap();
    assert!(store.read_preview(&plan.id).unwrap().is_none());
    assert_eq!(
        store
            .read(RecordKind::Discussion, &id("source"), 1)
            .unwrap(),
        item
    );
}

#[test]
fn incompatible_old_discussion_is_rejected_without_rewriting_or_removing_it() {
    let dir = Dir::new("old-discussion");
    let store = FsStore::open(&dir.0);
    let directory = dir.0.join("records").join("discussion").join("legacy");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("v0001.json");
    let old = r#"{"digest":"legacy","record":{"schema":"work-discussion-record","id":"legacy","version":1,"original_request":"old","status":"open","questions":[],"answers":[],"decisions":[],"pending":[]}}"#;
    fs::write(&path, old).unwrap();
    assert!(
        store
            .read(RecordKind::Discussion, &id("legacy"), 1)
            .is_err()
    );
    assert!(append(&store, discussion("legacy", 2), 1).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), old);
    assert!(!directory.join("v0002.json").exists());
}

#[test]
fn identical_preview_saves_skip_publication_and_recreated_content_has_the_same_digest() {
    let dir = Dir::new("preview-content");
    let mut plan = preview("plan");
    let store = FsStore::open(&dir.0);
    let first = store.save_preview(&plan, None).unwrap();
    store.fault.set(Some(Fault::InterruptBeforePublish));
    assert_eq!(
        store.save_preview(&plan, Some(&first.digest)).unwrap(),
        first
    );
    plan.discussion_refs.push(PlanningDiscussionRef {
        id: id("d"),
        version: 1,
        scope: PlanningScope::All,
    });
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::StorageFailure
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(first.clone()));
    store.fault.set(None);
    let changed = store.save_preview(&plan, Some(&first.digest)).unwrap();
    assert_ne!(changed.digest, first.digest);
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    plan.discussion_refs.clear();
    assert_eq!(
        store.save_preview(&plan, Some(&changed.digest)).unwrap(),
        first
    );
    store.remove_preview(&plan.id, &first.digest).unwrap();
    assert_eq!(
        store
            .save_preview(&plan, Some(&first.digest))
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    let reopened = FsStore::open(&dir.0);
    assert_eq!(reopened.save_preview(&plan, None).unwrap(), first);
}

#[test]
fn identical_preview_save_rejects_a_new_record_previously_reviewed_as_absent() {
    let dir = Dir::new("preview-expected-absence");
    let store = FsStore::open(&dir.0);
    let mut plan = preview("plan");
    plan.reviewed_dependencies.records.push(Precondition {
        kind: RecordKind::Discussion,
        id: id("d"),
        latest: None,
    });
    let saved = store.save_preview(&plan, None).unwrap();
    let record = original_request("d", "now present");
    create(&store, record.clone()).unwrap();
    assert_eq!(
        store
            .save_preview(&plan, Some(&saved.digest))
            .unwrap_err()
            .reason,
        Reason::AlreadyExists
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(saved));
    assert_eq!(
        store.read(RecordKind::Discussion, &id("d"), 1).unwrap(),
        record
    );
}

#[test]
fn identical_preview_save_rejects_wrong_expected_and_reviewed_dependency_drift() {
    let dir = Dir::new("preview-stale-no-op");
    let store = FsStore::open(&dir.0);
    create(&store, original_request("d", "reviewed")).unwrap();
    let mut plan = preview("plan");
    plan.reviewed_dependencies.records.push(Precondition {
        kind: RecordKind::Discussion,
        id: id("d"),
        latest: Some(1),
    });
    plan.reviewed_dependencies
        .collections
        .push(CollectionPrecondition {
            scope: CollectionScope::CorrectionsForRecord {
                target_kind: RecordKind::Discussion,
                target_id: id("d"),
            },
            expected: Vec::new(),
        });
    let saved = store.save_preview(&plan, None).unwrap();
    let path = store.preview_path(&plan.id).unwrap();
    let bytes = fs::read(&path).unwrap();
    let formal = dir.0.join("records/discussion/d/v0001.json");
    let published = fs::read(&formal).unwrap();
    assert_eq!(
        store.save_preview(&plan, Some(&saved.digest)).unwrap(),
        saved
    );
    for expected in [None, Some("wrong digest")] {
        assert_eq!(
            store.save_preview(&plan, expected).unwrap_err().reason,
            Reason::VersionConflict
        );
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    // Isolate each dependency conflict so one cannot mask the other.
    create(&store, correction("related", "d")).unwrap();
    let related = dir.0.join("records/correction/related/v0001.json");
    let related_bytes = fs::read(&related).unwrap();
    let error = store.save_preview(&plan, Some(&saved.digest)).unwrap_err();
    assert_eq!(error.reason, Reason::VersionConflict);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::read(&related).unwrap(), related_bytes);
    plan.reviewed_dependencies.collections[0].expected = store
        .related_refs(&plan.reviewed_dependencies.collections[0].scope)
        .unwrap();
    let refreshed = store.save_preview(&plan, Some(&saved.digest)).unwrap();
    let refreshed_bytes = fs::read(&path).unwrap();
    append(&store, discussion("d", 2), 1).unwrap();
    let latest = dir.0.join("records/discussion/d/v0002.json");
    let latest_bytes = fs::read(&latest).unwrap();
    assert_eq!(
        store
            .save_preview(&plan, Some(&refreshed.digest))
            .unwrap_err()
            .reason,
        Reason::VersionConflict
    );
    assert_eq!(store.read_preview(&plan.id).unwrap(), Some(refreshed));
    assert_eq!(fs::read(&path).unwrap(), refreshed_bytes);
    assert_eq!(fs::read(&formal).unwrap(), published);
    assert_eq!(fs::read(&latest).unwrap(), latest_bytes);
    assert_eq!(fs::read(&related).unwrap(), related_bytes);
}

#[test]
fn concurrent_preview_replacements_cannot_both_use_the_same_digest() {
    let dir = Dir::new("preview-race");
    let store = FsStore::open(&dir.0);
    let original = store.save_preview(&preview("plan"), None).unwrap();
    let resaves = race_preview_saves(&dir.0, &original, [None, None]);
    for result in resaves {
        assert_eq!(result.unwrap(), original);
    }
    let outcomes = race_preview_saves(&dir.0, &original, [Some(1), Some(2)]);
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        outcomes
            .iter()
            .filter(
                |result| matches!(result, Err(error) if error.reason == Reason::VersionConflict)
            )
            .count(),
        1
    );
    let winner = outcomes.into_iter().find_map(Result::ok).unwrap();
    assert_eq!(store.read_preview(&id("plan")).unwrap(), Some(winner));
}

fn race_preview_saves(
    root: &std::path::Path,
    original: &work_model::TaskPreviewEnvelope,
    versions: [Option<u32>; 2],
) -> Vec<Result<work_model::TaskPreviewEnvelope, work_model::WorkError>> {
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|threads| {
        let handles: Vec<_> = versions
            .into_iter()
            .map(|version| {
                let barrier = &barrier;
                let expected = &original.digest;
                threads.spawn(move || {
                    let store = FsStore::open(root);
                    let mut plan = original.preview.clone();
                    if let Some(version) = version {
                        plan.discussion_refs.push(PlanningDiscussionRef {
                            id: id("d"),
                            version,
                            scope: PlanningScope::All,
                        });
                    } else {
                        store.fault.set(Some(Fault::InterruptBeforePublish));
                    }
                    barrier.wait();
                    store.save_preview(&plan, Some(expected))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    })
}
