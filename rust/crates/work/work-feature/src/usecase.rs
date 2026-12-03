//! Use cases over Discussion and Correction records.

use work_model::{
    APPLY_REQUEST_SCHEMA, CorrectionApplyRequest, CorrectionDraftRequest, CorrectionRecord,
    DISCUSSION_CREATE_SCHEMA, DISCUSSION_ROUND_SCHEMA, DRAFT_REQUEST_SCHEMA,
    DiscussionCreateRequest, DiscussionRecord, DiscussionRoundRequest, Reason, RecordId,
    RecordKind, RecordRef, WorkError,
};
use work_operations::{apply_round, encode, new_correction, new_discussion};

use crate::port::{Precondition, RecordStore, StoredRecord};

pub(crate) fn check_schema(actual: &str, expected: &str) -> Result<(), WorkError> {
    if actual == expected {
        Ok(())
    } else {
        Err(WorkError::new(
            Reason::InvalidRequest,
            format!("schema must be {expected}"),
        ))
    }
}

pub(crate) fn not_found(kind: RecordKind, id: &RecordId) -> WorkError {
    WorkError::new(
        Reason::NotFound,
        format!("{} not found: {}", kind.code(), id.as_str()),
    )
}

pub(crate) fn latest(
    store: &impl RecordStore,
    kind: RecordKind,
    id: &RecordId,
) -> Result<u32, WorkError> {
    store
        .latest_version(kind, id)?
        .ok_or_else(|| not_found(kind, id))
}

pub(crate) fn reference(record: &StoredRecord) -> RecordRef {
    RecordRef {
        kind: record.kind(),
        id: record.id().clone(),
        version: record.version(),
    }
}

pub(crate) fn read_discussion(
    store: &impl RecordStore,
    id: &RecordId,
    version: u32,
) -> Result<DiscussionRecord, WorkError> {
    match store.read(RecordKind::Discussion, id, version)? {
        StoredRecord::Discussion(record) => Ok(record),
        _ => Err(WorkError::new(
            Reason::InvalidRecord,
            "record kind mismatch",
        )),
    }
}

pub fn create_discussion(
    store: &impl RecordStore,
    request: DiscussionCreateRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, DISCUSSION_CREATE_SCHEMA)?;
    let record = StoredRecord::Discussion(new_discussion(request)?);
    let preconditions = vec![Precondition {
        kind: RecordKind::Discussion,
        id: record.id().clone(),
        latest: None,
    }];
    store.write(&record, &preconditions)?;
    Ok(reference(&record))
}

pub fn discussion_round(
    store: &impl RecordStore,
    request: DiscussionRoundRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, DISCUSSION_ROUND_SCHEMA)?;
    let id = request.id.clone();
    let newest = latest(store, RecordKind::Discussion, &id)?;
    let base = read_discussion(store, &id, newest)?;
    let needs_history = !request.changes.requirements.add.is_empty()
        || !request.changes.constraints.add.is_empty()
        || !request.changes.decisions.add.is_empty();
    let history = if needs_history {
        (1..newest)
            .map(|version| read_discussion(store, &id, version))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    let next = StoredRecord::Discussion(apply_round(&base, request, &history)?);
    let preconditions = vec![Precondition {
        kind: RecordKind::Discussion,
        id,
        latest: Some(newest),
    }];
    store.write(&next, &preconditions)?;
    Ok(reference(&next))
}

fn correction_candidate(
    store: &impl RecordStore,
    draft: CorrectionDraftRequest,
) -> Result<(CorrectionRecord, String, u32), WorkError> {
    check_schema(&draft.schema, DRAFT_REQUEST_SCHEMA)?;
    let target = draft.target.clone();
    let record = new_correction(draft)?;
    let newest = latest(store, target.kind, &target.id)?;
    if target.version > newest {
        return Err(WorkError::new(
            Reason::NotFound,
            format!(
                "{} {} has no version {}",
                target.kind.code(),
                target.id.as_str(),
                target.version
            ),
        ));
    }
    // A correction must name an actual immutable version, not merely a number below latest.
    store.read(target.kind, &target.id, target.version)?;
    let text = encode(&record)?;
    Ok((record, text, newest))
}

/// Review step: returns the exact candidate text and the target version it
/// was reviewed against. Nothing is written.
pub fn correction_preview(
    store: &impl RecordStore,
    draft: CorrectionDraftRequest,
) -> Result<(String, u32), WorkError> {
    if store
        .latest_version(RecordKind::Correction, &draft.id)?
        .is_some()
    {
        return Err(WorkError::new(
            Reason::AlreadyExists,
            format!("correction already exists: {}", draft.id.as_str()),
        ));
    }
    let (_, text, newest) = correction_candidate(store, draft)?;
    Ok((text, newest))
}

/// Apply step: the approval must equal the candidate rebuilt from the draft and
/// the target must still be at the reviewed version.
pub fn correction_apply(
    store: &impl RecordStore,
    request: CorrectionApplyRequest,
) -> Result<RecordRef, WorkError> {
    check_schema(&request.schema, APPLY_REQUEST_SCHEMA)?;
    let target = request.draft.target.clone();
    let (record, text, newest) = correction_candidate(store, request.draft)?;
    if text != request.approved_candidate {
        return Err(WorkError::new(
            Reason::ApprovalMismatch,
            "the approved candidate differs from the candidate to apply",
        ));
    }
    if newest != request.reviewed_target_version {
        return Err(WorkError::new(
            Reason::VersionConflict,
            format!(
                "target moved from reviewed version {} to {newest}",
                request.reviewed_target_version
            ),
        ));
    }
    let stored = StoredRecord::Correction(record);
    store.write(
        &stored,
        &[
            Precondition {
                kind: RecordKind::Correction,
                id: stored.id().clone(),
                latest: None,
            },
            Precondition {
                kind: target.kind,
                id: target.id,
                latest: Some(newest),
            },
        ],
    )?;
    Ok(reference(&stored))
}
