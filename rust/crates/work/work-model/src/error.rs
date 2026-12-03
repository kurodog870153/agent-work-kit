//! Public failure shape shared by every Work layer above the model.

use contract_core::error::Diagnostic;

/// Stable reason codes of the public error contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    InvalidRequest,
    InvalidRecord,
    NotFound,
    AlreadyExists,
    VersionConflict,
    ApprovalMismatch,
    RuleViolation,
    Locked,
    StorageFailure,
}

impl Reason {
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::InvalidRecord => "invalid_record",
            Self::NotFound => "not_found",
            Self::AlreadyExists => "already_exists",
            Self::VersionConflict => "version_conflict",
            Self::ApprovalMismatch => "approval_mismatch",
            Self::RuleViolation => "rule_violation",
            Self::Locked => "locked",
            Self::StorageFailure => "storage_failure",
        }
    }
}

/// Failure carried from lower layers to the CLI error mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkError {
    pub reason: Reason,
    pub message: String,
    pub diagnostic: Option<Box<Diagnostic>>,
    pub records: Vec<crate::ConflictRecord>,
}

impl WorkError {
    pub fn new(reason: Reason, message: impl Into<String>) -> Self {
        Self {
            reason,
            records: Vec::new(),
            message: message.into(),
            diagnostic: match reason {
                Reason::InvalidRequest => Some(Diagnostic::hint(
                    "Check the current command contract and actual request values.",
                )),
                Reason::NotFound => Some(Diagnostic::hint(
                    "Query actual records and versions; do not invent an ID.",
                )),
                Reason::AlreadyExists | Reason::VersionConflict => Some(Diagnostic::hint(
                    "Read the actual formal state and version before deciding whether a new operation is appropriate.",
                )),
                Reason::ApprovalMismatch => Some(Diagnostic::hint(
                    "Review the exact current candidate and obtain the required approval; do not guess a digest.",
                )),
                Reason::Locked | Reason::StorageFailure => Some(Diagnostic::hint(
                    "Confirm the actual persisted state and any partial or uncertain result before considering a safe retry.",
                )),
                _ => None,
            },
        }
    }
    #[must_use]
    pub fn with_record(mut self, kind: crate::RecordKind, id: &crate::RecordId) -> Self {
        self.records.push(crate::ConflictRecord {
            kind,
            id: id.clone(),
        });
        self
    }
    #[must_use]
    pub fn with_diagnostic(mut self, diagnostic: Box<Diagnostic>) -> Self {
        self.diagnostic = Some(diagnostic);
        self
    }
}

impl std::fmt::Display for WorkError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.reason.code(), self.message)
    }
}

impl std::error::Error for WorkError {}

impl From<crate::ModelError> for WorkError {
    fn from(error: crate::ModelError) -> Self {
        let diagnostic = match &error {
            crate::ModelError::EmptyId | crate::ModelError::InvalidId(_) => Diagnostic::request(
                "record ID".to_owned(),
                "Non-empty ASCII letters, digits, hyphen or underscore.",
            ),
            crate::ModelError::EmptyText(field) => {
                Diagnostic::request((*field).to_owned(), "Non-blank text.")
            }
        };
        Self::new(Reason::InvalidRequest, error.to_string()).with_diagnostic(diagnostic)
    }
}
