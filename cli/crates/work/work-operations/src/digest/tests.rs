use super::digest;

#[test]
fn matches_published_test_vectors() {
    assert_eq!(
        digest(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        digest(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        digest(b"body\r\n"),
        "0a4e52a11356529491e17d023afed1e6e6f6a544ed97ac73e1d4c5cfefa38b83"
    );
    assert_eq!(
        digest(&[0, 255, 13, 10]),
        "e9489f37fb3051e9efa1dc916004d7274e7b63975e3209708947267f2393a9be"
    );
}

#[test]
fn approval_digest_preserves_the_original_canonical_identity() {
    let preview = work_model::TaskPreview {
        id: work_model::RecordId::parse("plan").unwrap(),
        discussion_refs: Vec::new(),
        tasks: Vec::new(),
        requirement_resolutions: Vec::new(),
        reviewed_dependencies: work_model::ReviewedDependencies {
            records: Vec::new(),
            collections: Vec::new(),
        },
    };
    let approved = super::approval_digest(&preview).unwrap();
    assert_eq!(
        approved,
        "fdc45bb5e3b609e1e99299617e2d934e17e22588689580149d99784a30ad87cb"
    );

    let canonical = crate::encode(&preview).unwrap();
    let compact: String = canonical.lines().map(str::trim).collect();
    let restored = crate::decode::<work_model::TaskPreview>(&compact).unwrap();
    assert_eq!(super::approval_digest(&restored).unwrap(), approved);
    assert_ne!(approved, digest(canonical.as_bytes()));

    let mut changed = preview.clone();
    changed.id = work_model::RecordId::parse("other").unwrap();
    assert_ne!(super::approval_digest(&changed).unwrap(), approved);

    use work_model::{
        CollectionPrecondition, CollectionScope, PlanningDiscussionRef, PlanningScope,
        Precondition, RecordId, RecordKind, RecordRef,
    };

    let discussion = RecordId::parse("source").unwrap();
    let mut candidate = preview;
    candidate.discussion_refs.push(PlanningDiscussionRef {
        id: discussion.clone(),
        version: 1,
        scope: PlanningScope::All,
    });
    let with_candidate = super::approval_digest(&candidate).unwrap();
    assert_ne!(with_candidate, approved);
    candidate.reviewed_dependencies.records.push(Precondition {
        kind: RecordKind::Discussion,
        id: discussion.clone(),
        latest: None,
    });
    let with_absence = super::approval_digest(&candidate).unwrap();
    assert_ne!(with_absence, with_candidate);
    candidate.reviewed_dependencies.records[0].latest = Some(1);
    let with_version = super::approval_digest(&candidate).unwrap();
    assert_ne!(with_version, with_absence);
    candidate
        .reviewed_dependencies
        .collections
        .push(CollectionPrecondition {
            scope: CollectionScope::TasksForDiscussion {
                discussion_id: discussion,
            },
            expected: Vec::new(),
        });
    let empty_collection = super::approval_digest(&candidate).unwrap();
    assert_ne!(empty_collection, with_version);
    candidate.reviewed_dependencies.collections[0]
        .expected
        .push(RecordRef {
            kind: RecordKind::Task,
            id: RecordId::parse("related").unwrap(),
            version: 1,
        });
    let populated_collection = super::approval_digest(&candidate).unwrap();
    assert_ne!(populated_collection, empty_collection);
    let encoded = crate::encode(&candidate).unwrap();
    let restored = crate::decode::<work_model::TaskPreview>(&encoded).unwrap();
    assert_eq!(
        super::approval_digest(&restored).unwrap(),
        populated_collection
    );
}
