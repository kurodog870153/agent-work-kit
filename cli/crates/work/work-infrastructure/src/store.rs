//! File-system adapter of the formal record store.
//!
//! Published versions live at records/<kind>/<id>/v0001.json. A root lock
//! protects preconditions, publication and readback; write.tmp is unpublished.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use work_feature::{Precondition, RecordStore, StoredRecord};
use work_model::{
    CORRECTION_SCHEMA, CollectionPrecondition, CollectionScope, DISCUSSION_SCHEMA,
    EXECUTION_SCHEMA, REQUIREMENT_ACCEPTANCE_SCHEMA, Reason, RecordId, RecordKind, RecordRef,
    ReviewedDependencies, TASK_ACCEPTANCE_SCHEMA, TASK_PREVIEW_FILE_SCHEMA, TASK_SCHEMA,
    TaskPreview, TaskPreviewEnvelope, WorkError,
};
use work_operations::{
    decode, encode, preview_digest_matches, preview_generation_digest, seal, unseal,
};

const LOCK_FILE: &str = "lock";
const RECORDS: &str = "records";
const PREVIEW: &str = "preview";
const WRITE_TMP: &str = "write.tmp";
const PREVIEW_GENERATION: &str = "preview-generation";
const LOCK_ATTEMPTS: u32 = 100;
const LOCK_WAIT: Duration = Duration::from_millis(20);

/// Failure points a test can force; production code never sets one.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// Stop after syncing the temporary file, before publication.
    InterruptBeforePublish,
    /// Stop after atomic publication, before temporary-file cleanup.
    InterruptAfterPublish,
    /// Make the readback disagree with the published content.
    CorruptReadback,
}

#[derive(Debug)]
pub struct FsStore {
    root: PathBuf,
    lock_attempts: u32,
    #[cfg(test)]
    fault: std::cell::Cell<Option<Fault>>,
}

fn storage(error: &std::io::Error, context: &str) -> WorkError {
    WorkError::new(Reason::StorageFailure, format!("{context}: {error}"))
}

// Check each managed component before using it. The store lock coordinates
// Work processes. External tools must leave managed paths in place during use.
fn physical_entry(path: &Path, directory: bool) -> Result<bool, WorkError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(storage(&error, &format!("inspect {}", path.display()))),
    };
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    if reparse
        || metadata.file_type().is_symlink()
        || if directory {
            !metadata.is_dir()
        } else {
            !metadata.is_file()
        }
    {
        return Err(WorkError::new(
            Reason::InvalidRecord,
            format!("unsafe Work storage path: {}", path.display()),
        ));
    }
    Ok(true)
}

fn version_name(version: u32) -> String {
    format!("v{version:04}.json")
}

fn parse_version(name: &str) -> Option<u32> {
    name.strip_prefix('v')?.strip_suffix(".json")?.parse().ok()
}

impl FsStore {
    /// Open a store at `root`; the directory is created on the first write.
    pub fn open(root: impl AsRef<Path>) -> Self {
        Self {
            root: root.as_ref().to_path_buf(),
            lock_attempts: LOCK_ATTEMPTS,
            #[cfg(test)]
            fault: std::cell::Cell::new(None),
        }
    }

    fn record_kind_dir(&self, kind: RecordKind) -> Result<PathBuf, WorkError> {
        let records = self.root.join(RECORDS);
        physical_entry(&records, true)?;
        let directory = records.join(kind.code());
        physical_entry(&directory, true)?;
        Ok(directory)
    }

    fn records_dir(&self, kind: RecordKind, id: &RecordId) -> Result<PathBuf, WorkError> {
        let directory = self.record_kind_dir(kind)?.join(id.as_str());
        physical_entry(&directory, true)?;
        Ok(directory)
    }

    fn lock(&self, exclusive: bool) -> Result<Option<File>, WorkError> {
        if !physical_entry(&self.root, true)? {
            if !exclusive {
                return Ok(None);
            }
            fs::create_dir_all(&self.root).map_err(|e| storage(&e, "create root"))?;
            physical_entry(&self.root, true)?;
        }
        physical_entry(&self.root.join(RECORDS), true)?;
        physical_entry(&self.root.join(PREVIEW), true)?;
        physical_entry(&self.root.join(PREVIEW_GENERATION), false)?;
        physical_entry(&self.root.join(WRITE_TMP), false)?;
        let path = self.root.join(LOCK_FILE);
        physical_entry(&path, false)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|e| storage(&e, "open lock"))?;
        for attempt in 0..self.lock_attempts {
            let outcome = if exclusive {
                file.try_lock()
            } else {
                file.try_lock_shared()
            };
            match outcome {
                Ok(()) => return Ok(Some(file)),
                Err(TryLockError::WouldBlock) => {
                    if attempt + 1 < self.lock_attempts {
                        sleep(LOCK_WAIT);
                    }
                }
                Err(TryLockError::Error(error)) => return Err(storage(&error, "lock")),
            }
        }
        Err(WorkError::new(
            Reason::Locked,
            "another process holds the Work root",
        ))
    }

    fn versions_of(&self, kind: RecordKind, id: &RecordId) -> Result<Vec<u32>, WorkError> {
        let directory = self.records_dir(kind, id)?;
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(storage(&error, "list versions")),
        };
        let mut versions = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| storage(&e, "list versions"))?;
            physical_entry(&entry.path(), false)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            versions.push(parse_version(&name).ok_or_else(|| {
                WorkError::new(
                    Reason::InvalidRecord,
                    format!("unexpected entry in {}: {name}", directory.display()),
                )
            })?);
        }
        versions.sort_unstable();
        if versions
            .iter()
            .zip(1u32..)
            .any(|(version, expected)| *version != expected)
        {
            return Err(WorkError::new(
                Reason::InvalidRecord,
                format!(
                    "version history of {} {} is not contiguous",
                    kind.code(),
                    id.as_str()
                ),
            ));
        }
        Ok(versions)
    }

    fn read_unlocked(
        &self,
        kind: RecordKind,
        id: &RecordId,
        version: u32,
    ) -> Result<StoredRecord, WorkError> {
        let path = self.records_dir(kind, id)?.join(version_name(version));
        physical_entry(&path, false)?;
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(WorkError::new(
                    Reason::NotFound,
                    format!("{} {} has no version {version}", kind.code(), id.as_str()),
                ));
            }
            Err(error) => return Err(storage(&error, "read record")),
        };
        let record = match kind {
            RecordKind::Discussion => StoredRecord::Discussion(unseal(&text)?),
            RecordKind::Correction => StoredRecord::Correction(unseal(&text)?),
            RecordKind::Task => StoredRecord::Task(unseal(&text)?),
            RecordKind::Execution => StoredRecord::Execution(unseal(&text)?),
            RecordKind::TaskAcceptance => StoredRecord::TaskAcceptance(unseal(&text)?),
            RecordKind::RequirementAcceptance => {
                StoredRecord::RequirementAcceptance(unseal(&text)?)
            }
        };
        let expected_schema = match kind {
            RecordKind::Discussion => DISCUSSION_SCHEMA,
            RecordKind::Correction => CORRECTION_SCHEMA,
            RecordKind::Task => TASK_SCHEMA,
            RecordKind::Execution => EXECUTION_SCHEMA,
            RecordKind::TaskAcceptance => TASK_ACCEPTANCE_SCHEMA,
            RecordKind::RequirementAcceptance => REQUIREMENT_ACCEPTANCE_SCHEMA,
        };
        if record.schema() != expected_schema || record.id() != id || record.version() != version {
            return Err(WorkError::new(
                Reason::InvalidRecord,
                format!(
                    "{} {} v{version} does not match its stored identity",
                    kind.code(),
                    id.as_str()
                ),
            ));
        }
        Ok(record)
    }

    fn ids_unlocked(&self, kind: RecordKind) -> Result<Vec<RecordId>, WorkError> {
        let entries = match fs::read_dir(self.record_kind_dir(kind)?) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(storage(&error, "list records")),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let name = entry
                .map_err(|e| storage(&e, "list records"))?
                .file_name()
                .to_string_lossy()
                .into_owned();
            let id = RecordId::parse(&name).map_err(|_| {
                WorkError::new(Reason::InvalidRecord, format!("unexpected entry: {name}"))
            })?;
            if !self.versions_of(kind, &id)?.is_empty() {
                ids.push(id);
            }
        }
        ids.sort();
        Ok(ids)
    }

    fn related_refs_unlocked(&self, scope: &CollectionScope) -> Result<Vec<RecordRef>, WorkError> {
        let kind = scope.record_kind();
        let mut related = Vec::new();
        for id in self.ids_unlocked(kind)? {
            let version = self
                .versions_of(kind, &id)?
                .last()
                .copied()
                .ok_or_else(|| {
                    WorkError::new(Reason::InvalidRecord, "collection member disappeared")
                })?;
            let record = self.read_unlocked(kind, &id, version)?;
            if record.belongs_to(scope) {
                related.push(record.reference());
            }
        }
        Ok(related)
    }

    fn preview_path(&self, id: &RecordId) -> Result<PathBuf, WorkError> {
        let preview = self.root.join(PREVIEW);
        let tasks = preview.join(RecordKind::Task.code());
        let file = tasks.join(format!("{}.json", id.as_str()));
        physical_entry(&self.root, true)?;
        physical_entry(&preview, true)?;
        physical_entry(&tasks, true)?;
        physical_entry(&file, false)?;
        Ok(file)
    }

    fn read_preview_unlocked(
        &self,
        id: &RecordId,
    ) -> Result<Option<TaskPreviewEnvelope>, WorkError> {
        let path = self.preview_path(id)?;
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(storage(&error, "read preview")),
        };
        let envelope: TaskPreviewEnvelope = decode(&text)?;
        if envelope.schema != TASK_PREVIEW_FILE_SCHEMA
            || &envelope.preview.id != id
            || !preview_digest_matches(&envelope.preview, &envelope.digest)?
        {
            return Err(WorkError::new(
                Reason::InvalidRecord,
                "preview identity or approval digest does not match",
            ));
        }
        Ok(Some(envelope))
    }

    fn check_dependencies_unlocked(
        &self,
        preconditions: &[Precondition],
        collections: &[CollectionPrecondition],
    ) -> Result<(), WorkError> {
        for condition in preconditions {
            let actual = self
                .versions_of(condition.kind, &condition.id)?
                .last()
                .copied();
            if actual != condition.latest {
                let reason = if condition.latest.is_none() {
                    Reason::AlreadyExists
                } else if actual.is_none() {
                    Reason::NotFound
                } else {
                    Reason::VersionConflict
                };
                return Err(WorkError::new(
                    reason,
                    format!(
                        "{} {} is at {actual:?}, plan expected {:?}",
                        condition.kind.code(),
                        condition.id.as_str(),
                        condition.latest
                    ),
                )
                .with_record(condition.kind, &condition.id));
            }
        }
        // Under the same exclusive lock that publishes and reads back the record,
        // re-read all reviewed dependency versions and check their integrity.
        // A version number alone is not proof that its published content is valid.
        for condition in preconditions {
            if let Some(version) = condition.latest {
                self.read_unlocked(condition.kind, &condition.id, version)?;
            }
        }
        for condition in collections {
            if self.related_refs_unlocked(&condition.scope)? != condition.expected {
                let subject = condition.scope.subject();
                return Err(WorkError::new(
                    Reason::VersionConflict,
                    "reviewed related record collection changed",
                )
                .with_record(subject.kind, &subject.id));
            }
        }
        Ok(())
    }

    fn approved_unlocked(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        let current = self
            .read_preview_unlocked(id)?
            .ok_or_else(|| WorkError::new(Reason::NotFound, "working Preview not found"))?;
        if current.digest != digest {
            return Err(WorkError::new(
                Reason::ApprovalMismatch,
                "approved Preview digest differs",
            ));
        }
        self.check_dependencies_unlocked(&expected.records, &expected.collections)
    }

    fn write_unlocked(&self, record: &StoredRecord) -> Result<(), WorkError> {
        let latest = self
            .versions_of(record.kind(), record.id())?
            .last()
            .copied()
            .unwrap_or(0);
        let target = self
            .records_dir(record.kind(), record.id())?
            .join(version_name(record.version()));
        if latest.checked_add(1) != Some(record.version()) || physical_entry(&target, false)? {
            return Err(WorkError::new(
                Reason::AlreadyExists,
                format!("published history is immutable: {}", target.display()),
            ));
        }
        let text = match record {
            StoredRecord::Discussion(value) => seal(value)?,
            StoredRecord::Correction(value) => seal(value)?,
            StoredRecord::Task(value) => seal(value)?,
            StoredRecord::Execution(value) => seal(value)?,
            StoredRecord::TaskAcceptance(value) => seal(value)?,
            StoredRecord::RequirementAcceptance(value) => seal(value)?,
        };
        self.clear_temporary()?;
        self.publish(&target, &text, false)
    }

    fn clear_temporary(&self) -> Result<(), WorkError> {
        let path = self.root.join(WRITE_TMP);
        if !physical_entry(&path, false)? {
            return Ok(());
        }
        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(storage(&error, "remove temporary write")),
        }
    }

    // Reserve under the same root lock as Preview CAS. A reservation can leave
    // a gap if publication fails. Keeping it outside the Preview prevents
    // reusing a digest across cleanup and recreation.
    fn reserve_preview_generation(&self) -> Result<u64, WorkError> {
        let path = self.root.join(PREVIEW_GENERATION);
        physical_entry(&path, false)?;
        let previous = match fs::read_to_string(&path) {
            Ok(text) => text
                .parse::<u64>()
                .map_err(|_| WorkError::new(Reason::InvalidRecord, "invalid Preview generation"))?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
            Err(error) => return Err(storage(&error, "read Preview generation")),
        };
        let generation = previous.checked_add(1).ok_or_else(|| {
            WorkError::new(Reason::StorageFailure, "Preview generation exhausted")
        })?;
        self.clear_temporary()?;
        self.publish(&path, &generation.to_string(), previous != 0)?;
        Ok(generation)
    }

    // Caller holds the root exclusive lock. Formal records are published with
    // an atomic non-replacing hard link. Preview files and their generation
    // counter can be replaced with a same-filesystem atomic rename.
    fn publish(&self, target: &Path, text: &str, replace: bool) -> Result<(), WorkError> {
        let temporary = self.root.join(WRITE_TMP);
        #[cfg(test)]
        let fault = if target
            .file_name()
            .is_some_and(|name| name == PREVIEW_GENERATION)
        {
            None
        } else {
            self.fault.get()
        };
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(|e| storage(&e, "create temporary write"))?;
            file.write_all(text.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|e| storage(&e, "sync temporary write"))?;
            drop(file);
            let staged = fs::read_to_string(&temporary)
                .map_err(|e| storage(&e, "verify temporary write"))?;
            if staged != text {
                return Err(WorkError::new(
                    Reason::StorageFailure,
                    "temporary write mismatch",
                ));
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| storage(&e, "create record dir"))?;
            }
            #[cfg(test)]
            if fault == Some(Fault::InterruptBeforePublish) {
                return Err(WorkError::new(
                    Reason::StorageFailure,
                    "interrupted before publication",
                ));
            }
            if replace {
                fs::rename(&temporary, target)
                    .map_err(|error| storage(&error, "replace preview"))?;
            } else {
                fs::hard_link(&temporary, target).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::AlreadyExists {
                        WorkError::new(Reason::AlreadyExists, "published history is immutable")
                    } else {
                        storage(&error, "publish record")
                    }
                })?;
            }
            #[cfg(test)]
            if fault == Some(Fault::InterruptAfterPublish) {
                return Err(WorkError::new(
                    Reason::StorageFailure,
                    "interrupted after publication",
                ));
            }
            let stored = fs::read_to_string(target).map_err(|e| storage(&e, "read back"))?;
            #[cfg(test)]
            let stored = if fault == Some(Fault::CorruptReadback) {
                format!("{stored}!")
            } else {
                stored
            };
            if stored != text {
                return Err(WorkError::new(Reason::StorageFailure, "readback mismatch"));
            }
            Ok(())
        })();
        #[cfg(test)]
        if matches!(
            fault,
            Some(Fault::InterruptBeforePublish | Fault::InterruptAfterPublish)
        ) {
            return result;
        }
        let cleanup = self.clear_temporary();
        result.and(cleanup)
    }
}

impl RecordStore for FsStore {
    fn latest_version(&self, kind: RecordKind, id: &RecordId) -> Result<Option<u32>, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Ok(None);
        };
        Ok(self.versions_of(kind, id)?.last().copied())
    }

    fn read(
        &self,
        kind: RecordKind,
        id: &RecordId,
        version: u32,
    ) -> Result<StoredRecord, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Err(WorkError::new(
                Reason::NotFound,
                format!("{} not found: {}", kind.code(), id.as_str()),
            ));
        };
        self.read_unlocked(kind, id, version)
    }

    fn ids(&self, kind: RecordKind) -> Result<Vec<RecordId>, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Ok(Vec::new());
        };
        self.ids_unlocked(kind)
    }

    fn related_refs(&self, scope: &CollectionScope) -> Result<Vec<RecordRef>, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Ok(Vec::new());
        };
        self.related_refs_unlocked(scope)
    }

    fn preview_ids(&self) -> Result<Vec<RecordId>, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Ok(Vec::new());
        };
        let preview = self.root.join(PREVIEW);
        let tasks = preview.join(RecordKind::Task.code());
        physical_entry(&self.root, true)?;
        physical_entry(&preview, true)?;
        physical_entry(&tasks, true)?;
        let entries = match fs::read_dir(&tasks) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(storage(&error, "list task previews")),
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| storage(&error, "list task preview entry"))?;
            let path = entry.path();
            physical_entry(&path, false)?;
            let id = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".json"))
                .ok_or_else(|| {
                    WorkError::new(Reason::InvalidRecord, "invalid task preview filename")
                })?;
            let id = RecordId::parse(id)
                .map_err(|_| WorkError::new(Reason::InvalidRecord, "invalid task preview ID"))?;
            self.read_preview_unlocked(&id)?
                .ok_or_else(|| WorkError::new(Reason::NotFound, "task preview disappeared"))?;
            ids.push(id);
        }
        ids.sort();
        Ok(ids)
    }

    fn read_preview(&self, id: &RecordId) -> Result<Option<TaskPreviewEnvelope>, WorkError> {
        let Some(_guard) = self.lock(false)? else {
            return Ok(None);
        };
        self.read_preview_unlocked(id)
    }

    fn save_preview(
        &self,
        preview: &TaskPreview,
        expected_digest: Option<&str>,
    ) -> Result<TaskPreviewEnvelope, WorkError> {
        let _guard = self.lock(true)?;
        let current = self.read_preview_unlocked(&preview.id)?;
        if current.as_ref().map(|value| value.digest.as_str()) != expected_digest {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        self.check_dependencies_unlocked(
            &preview.reviewed_dependencies.records,
            &preview.reviewed_dependencies.collections,
        )?;
        let generation = self.reserve_preview_generation()?;
        let envelope = TaskPreviewEnvelope {
            schema: TASK_PREVIEW_FILE_SCHEMA.to_owned(),
            digest: preview_generation_digest(preview, generation)?,
            preview: preview.clone(),
        };
        let target = self.preview_path(&preview.id)?;
        self.clear_temporary()?;
        self.publish(&target, &encode(&envelope)?, current.is_some())?;
        if self.read_preview_unlocked(&preview.id)?.as_ref() != Some(&envelope) {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "preview readback mismatch",
            ));
        }
        Ok(envelope)
    }

    fn remove_preview(&self, id: &RecordId, expected_digest: &str) -> Result<(), WorkError> {
        let _guard = self.lock(true)?;
        let current = self.read_preview_unlocked(id)?;
        if current.as_ref().map(|value| value.digest.as_str()) != Some(expected_digest) {
            return Err(WorkError::new(Reason::VersionConflict, "preview changed"));
        }
        fs::remove_file(self.preview_path(id)?)
            .map_err(|error| storage(&error, "remove preview"))?;
        if self.read_preview_unlocked(id)?.is_some() {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "preview cleanup mismatch",
            ));
        }
        Ok(())
    }

    fn write_with_collections(
        &self,
        record: &StoredRecord,
        preconditions: &[Precondition],
        collections: &[CollectionPrecondition],
    ) -> Result<(), WorkError> {
        let _guard = self.lock(true)?;
        self.check_dependencies_unlocked(preconditions, collections)?;
        self.write_unlocked(record)
    }

    fn check_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        let _guard = self.lock(true)?;
        self.approved_unlocked(id, digest, expected)
    }

    fn write_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
        record: &StoredRecord,
    ) -> Result<(), WorkError> {
        let _guard = self.lock(true)?;
        self.approved_unlocked(id, digest, expected)?;
        self.write_unlocked(record)
    }

    fn remove_approved(
        &self,
        id: &RecordId,
        digest: &str,
        expected: &ReviewedDependencies,
    ) -> Result<(), WorkError> {
        let _guard = self.lock(true)?;
        self.approved_unlocked(id, digest, expected)?;
        fs::remove_file(self.preview_path(id)?)
            .map_err(|error| storage(&error, "remove approved preview"))?;
        if self.read_preview_unlocked(id)?.is_some() {
            return Err(WorkError::new(
                Reason::StorageFailure,
                "preview cleanup mismatch",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
