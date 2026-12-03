//! Errors produced by registry construction, queries and scaffolding.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Optional, factual information that helps the caller diagnose a failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn hint(hint: &str) -> Box<Self> {
        Box::new(Self {
            location: None,
            expected: None,
            hint: Some(hint.to_owned()),
        })
    }

    pub fn at(location: impl Into<String>, expected: &str, hint: &str) -> Box<Self> {
        Box::new(Self {
            location: Some(location.into()),
            expected: Some(expected.to_owned()),
            hint: Some(hint.to_owned()),
        })
    }

    pub fn request(location: String, expected: &str) -> Box<Self> {
        Self::at(
            location,
            expected,
            "Inspect the current command's complete Describe contract before correcting the request.",
        )
    }
}

/// Structural or query failure. Reason codes are stable public contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractError {
    reason: &'static str,
    message: String,
    diagnostic: Option<Box<Diagnostic>>,
}

impl ContractError {
    pub fn new(reason: &'static str, message: impl Into<String>) -> Self {
        Self {
            reason,
            message: message.into(),
            diagnostic: match reason {
                "unknown_command" => Some(Diagnostic::at(
                    "--command",
                    "A declared command path of this CLI.",
                    "Use list to find the actual command path, then describe --command.",
                )),
                "unknown_contract_id" => Some(Diagnostic::at(
                    "--contract",
                    "A declared contract identifier of this CLI.",
                    "Use list to find a contract of this CLI.",
                )),
                "invalid_branch" | "unknown_variant" | "missing_branch" | "duplicate_branch"
                | "invalid_pointer" => Some(Diagnostic::at(
                    "--branch",
                    "A declared RFC 6901 field pointer and valid variant in pointer=variant form.",
                    "Inspect the complete contract definition before choosing the branch.",
                )),
                "generated_request_not_caller_constructible" => Some(Diagnostic::hint(
                    "Obtain the request from its formal generation flow; do not construct it from a scaffold or example.",
                )),
                _ => None,
            },
        }
    }

    pub fn reason(&self) -> &'static str {
        self.reason
    }

    pub fn diagnostic(&self) -> Option<&Diagnostic> {
        self.diagnostic.as_deref()
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ContractError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.reason, self.message)
    }
}

impl std::error::Error for ContractError {}

pub type ContractResult<T> = Result<T, ContractError>;
