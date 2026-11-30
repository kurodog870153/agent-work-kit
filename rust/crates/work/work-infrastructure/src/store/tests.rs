use std::fs;
use std::path::PathBuf;

use work_feature::{Precondition, RecordStore, StoredRecord};
use work_model::{
    CORRECTION_SCHEMA, CollectionPrecondition, CollectionScope, CorrectionRecord,
    DISCUSSION_SCHEMA, DiscussionRecord, DiscussionStatus, Origin, OriginSource,
    PlanningDiscussionRef, PlanningScope, Reason, RecordId, RecordKind, RecordRef,
    ReviewedDependencies, SOURCE_SCHEMA, SourceContent, SourceRecord, TASK_ACCEPTANCE_SCHEMA,
    TaskAcceptanceRecord, TaskPreview, WorkError,
};

use work_operations::digest;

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

fn source(name: &str, content: &str) -> StoredRecord {
    StoredRecord::Source(SourceRecord {
        schema: SOURCE_SCHEMA.to_owned(),
        id: id(name),
        version: 1,
        title: "t".to_owned(),
        locator: "l".to_owned(),
        content: SourceContent::Text {
            text: content.to_owned(),
        },
        content_length: content.len() as u64,
        content_digest: digest(content.as_bytes()),
        origin: Origin {
            source: OriginSource::External,
            reference: None,
        },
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
        source_ids: Vec::new(),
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
        store.latest_version(RecordKind::Source, &id("a")).unwrap(),
        None
    );
    create(&store, source("a", "  x\r\n\ty  ")).unwrap();
    assert_eq!(
        store.latest_version(RecordKind::Source, &id("a")).unwrap(),
        Some(1)
    );
    assert_eq!(
        store.read(RecordKind::Source, &id("a"), 1).unwrap(),
        source("a", "  x\r\n\ty  ")
    );
    assert_eq!(store.ids(RecordKind::Source).unwrap(), vec![id("a")]);
    assert!(!dir.0.join(WRITE_TMP).exists());
}

#[test]
fn published_versions_are_never_overwritten() {
    let dir = Dir::new("immutable");
    let store = FsStore::open(&dir.0);
    create(&store, source("a", "original")).unwrap();
    let again = create(&store, source("a", "replacement")).unwrap_err();
    assert_eq!(again.reason, Reason::AlreadyExists);
    assert_eq!(
        store
            .write(&source("a", "replacement"), &[])
            .unwrap_err()
            .reason,
        Reason::AlreadyExists
    );
    assert_eq!(
        store.read(RecordKind::Source, &id("a"), 1).unwrap(),
        source("a", "original")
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
            kind: RecordKind::Source,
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
            .latest_version(RecordKind::Source, &id("ghost-owner"))
            .unwrap(),
        None
    );
}

#[test]
fn interrupted_before_publish_leaves_no_version_and_next_write_cleans_temporary() {
    let dir = Dir::new("before-publish");
    let store = FsStore::open(&dir.0);
    create(&store, source("keep", "kept")).unwrap();
    store.fault.set(Some(Fault::InterruptBeforePublish));
    assert!(create(&store, source("lost", "x")).is_err());
    store.fault.set(None);
    assert!(dir.0.join(WRITE_TMP).exists());
    assert_eq!(store.ids(RecordKind::Source).unwrap(), vec![id("keep")]);
    assert_eq!(
        store
            .latest_version(RecordKind::Source, &id("lost"))
            .unwrap(),
        None
    );
    create(&store, source("lost", "new")).unwrap();
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert!(!dir.0.join("txn").exists());
    assert_eq!(
        store.read(RecordKind::Source, &id("lost"), 1).unwrap(),
        source("lost", "new")
    );
}

#[test]
fn interrupted_after_publish_preserves_version_and_next_write_only_unlinks_temporary() {
    let dir = Dir::new("after-publish");
    let store = FsStore::open(&dir.0);
    store.fault.set(Some(Fault::InterruptAfterPublish));
    assert!(create(&store, source("a", "original")).is_err());
    store.fault.set(None);
    assert!(dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Source, &id("a"), 1).unwrap(),
        source("a", "original")
    );
    create(&store, source("b", "next")).unwrap();
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Source, &id("a"), 1).unwrap(),
        source("a", "original")
    );
    assert_eq!(
        create(&store, source("a", "replacement"))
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
        create(&store, source("a", "x")).unwrap_err().reason,
        Reason::StorageFailure
    );
    store.fault.set(None);
    assert!(!dir.0.join(WRITE_TMP).exists());
    assert_eq!(
        store.read(RecordKind::Source, &id("a"), 1).unwrap(),
        source("a", "x")
    );
}

#[test]
fn a_second_writer_is_refused_while_the_root_is_locked() {
    let dir = Dir::new("lock");
    let store = FsStore::open(&dir.0);
    create(&store, source("a", "x")).unwrap();
    let holder = fs::OpenOptions::new()
        .write(true)
        .open(dir.0.join("lock"))
        .unwrap();
    holder.lock().unwrap();
    let mut contender = FsStore::open(&dir.0);
    contender.lock_attempts = 2;
    assert_eq!(
        create(&contender, source("b", "y")).unwrap_err().reason,
        Reason::Locked
    );
    assert_eq!(
        contender.ids(RecordKind::Source).unwrap_err().reason,
        Reason::Locked
    );
    drop(holder);
    create(&contender, source("b", "y")).unwrap();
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
    create(&store, source("a", "x")).unwrap();
    create(&store, source("b", "y")).unwrap();
    let records = dir.0.join("records").join("source");

    fs::copy(
        records.join("b").join("v0001.json"),
        records.join("a").join("v0001.json"),
    )
    .unwrap();
    assert_eq!(
        store
            .read(RecordKind::Source, &id("a"), 1)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );

    fs::write(records.join("a").join("v0003.json"), "{}").unwrap();
    assert_eq!(
        store
            .latest_version(RecordKind::Source, &id("a"))
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    assert_eq!(
        store
            .read(RecordKind::Source, &id("a"), 2)
            .unwrap_err()
            .reason,
        Reason::NotFound
    );
}

#[test]
fn binary_source_preserves_invalid_utf8_and_rejects_bad_length_or_digest() {
    let dir = Dir::new("binary");
    let store = FsStore::open(&dir.0);
    let bytes = vec![0, 255, 128, 13, 10, 0, 240];
    let binary = StoredRecord::Source(SourceRecord {
        schema: SOURCE_SCHEMA.to_owned(),
        id: id("raw"),
        version: 1,
        title: "attachment".to_owned(),
        locator: "uploaded".to_owned(),
        content: SourceContent::Binary {
            bytes: bytes.clone(),
        },
        content_length: bytes.len() as u64,
        content_digest: digest(&bytes),
        origin: Origin {
            source: OriginSource::External,
            reference: None,
        },
    });
    create(&store, binary.clone()).unwrap();
    assert_eq!(
        store.read(RecordKind::Source, &id("raw"), 1).unwrap(),
        binary
    );
    let file = dir.0.join("records/source/raw/v0001.json");
    let StoredRecord::Source(original) = binary else {
        unreachable!()
    };
    let mut invalid_length = original.clone();
    invalid_length.content_length += 1;
    fs::write(&file, super::seal(&invalid_length).unwrap()).unwrap();
    assert_eq!(
        store
            .read(RecordKind::Source, &id("raw"), 1)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    let mut invalid_digest = original.clone();
    invalid_digest.content_digest = "not-the-digest".to_owned();
    fs::write(&file, super::seal(&invalid_digest).unwrap()).unwrap();
    assert_eq!(
        store
            .read(RecordKind::Source, &id("raw"), 1)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    // Invalid source content must not enter a published version through a write.
    let mut broken = invalid_digest;
    broken.id = id("broken");
    assert_eq!(
        create(&store, StoredRecord::Source(broken))
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    assert_eq!(
        store
            .latest_version(RecordKind::Source, &id("broken"))
            .unwrap(),
        None
    );
}

#[test]
fn binary_source_failed_readback_preserves_published_record() {
    let dir = Dir::new("binary-readback");
    let store = FsStore::open(&dir.0);
    let bytes = vec![0, 255, 128, 0];
    let source = StoredRecord::Source(SourceRecord {
        schema: SOURCE_SCHEMA.to_owned(),
        id: id("raw"),
        version: 1,
        title: "attachment".to_owned(),
        locator: "uploaded".to_owned(),
        content: SourceContent::Binary {
            bytes: bytes.clone(),
        },
        content_length: bytes.len() as u64,
        content_digest: digest(&bytes),
        origin: Origin {
            source: OriginSource::External,
            reference: None,
        },
    });
    store.fault.set(Some(Fault::CorruptReadback));
    assert_eq!(
        create(&store, source.clone()).unwrap_err().reason,
        Reason::StorageFailure
    );
    store.fault.set(None);
    assert_eq!(
        store
            .latest_version(RecordKind::Source, &id("raw"))
            .unwrap(),
        Some(1)
    );
    assert_eq!(
        store.read(RecordKind::Source, &id("raw"), 1).unwrap(),
        source
    );
}

#[test]
fn reviewed_dependency_is_re_read_under_the_write_lock() {
    let dir = Dir::new("reviewed-dependency");
    let store = FsStore::open(&dir.0);
    create(&store, source("s1", "original")).unwrap();
    let path = dir.0.join("records/source/s1/v0001.json");
    fs::write(&path, "invalid published content").unwrap();

    let conditions = [
        Precondition {
            kind: RecordKind::Discussion,
            id: id("d1"),
            latest: None,
        },
        Precondition {
            kind: RecordKind::Source,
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
            kind: RecordKind::Source,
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
    create(&store, source("a", "first")).unwrap();
    create(&store, source("b", "second")).unwrap();
    let scope = CollectionScope::CorrectionsForRecord {
        target_kind: RecordKind::Source,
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
fn preview_cas_checks_id_content_and_cleanup_without_touching_other_plans() {
    let dir = Dir::new("preview-cas");
    let store = FsStore::open(&dir.0);
    let mut plan = preview("plan");
    assert!(store.read_preview(&plan.id).unwrap().is_none());
    let first = store.save_preview(&plan, None).unwrap();
    assert_eq!(
        first.digest,
        "fdc45bb5e3b609e1e99299617e2d934e17e22588689580149d99784a30ad87cb"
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
    create(&store, source("source", "evidence")).unwrap();
    let plan = preview("plan");
    let mut envelope = store.save_preview(&plan, None).unwrap();
    envelope.preview.id = id("other");
    let path = dir.0.join("preview").join("task").join("plan.json");
    fs::write(&path, work_operations::encode(&envelope).unwrap()).unwrap();
    assert_eq!(
        store.read_preview(&plan.id).unwrap_err().reason,
        Reason::InvalidRecord
    );
    assert_eq!(
        store
            .remove_preview(&plan.id, &envelope.digest)
            .unwrap_err()
            .reason,
        Reason::InvalidRecord
    );
    assert!(path.is_file());
    assert_eq!(
        store.read(RecordKind::Source, &id("source"), 1).unwrap(),
        source("source", "evidence")
    );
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
    let item = source("source", "evidence");
    assert_eq!(
        store
            .write_approved(&plan.id, &first.digest, &plan.reviewed_dependencies, &item)
            .unwrap_err()
            .reason,
        Reason::ApprovalMismatch
    );
    assert!(
        store
            .latest_version(RecordKind::Source, &id("source"))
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
        store.read(RecordKind::Source, &id("source"), 1).unwrap(),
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
    let old = r#"{"digest":"legacy","record":{"schema":"work-discussion-record","id":"legacy","version":1,"original_request":"old","status":"open","source_ids":[],"questions":[],"answers":[],"decisions":[],"pending":[]}}"#;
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
fn concurrent_preview_replacements_cannot_both_use_the_same_digest() {
    let dir = Dir::new("preview-race");
    let store = FsStore::open(&dir.0);
    let original = store.save_preview(&preview("plan"), None).unwrap();
    let barrier = std::sync::Barrier::new(2);
    let outcomes = std::thread::scope(|threads| {
        let handles: Vec<_> = [1, 2]
            .into_iter()
            .map(|version| {
                let barrier = &barrier;
                let root = &dir.0;
                let expected = &original.digest;
                threads.spawn(move || {
                    let store = FsStore::open(root);
                    let mut plan = preview("plan");
                    plan.discussion_refs.push(PlanningDiscussionRef {
                        id: id("d"),
                        version,
                        scope: PlanningScope::All,
                    });
                    barrier.wait();
                    store.save_preview(&plan, Some(expected))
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
    let winner = outcomes.into_iter().find_map(Result::ok).unwrap();
    assert_eq!(store.read_preview(&id("plan")).unwrap(), Some(winner));
}
