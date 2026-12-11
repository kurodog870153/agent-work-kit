//! Errors produced by registry construction and discovery.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Optional, factual information that helps the caller diagnose a failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    /// Argument, field path or input location associated with the diagnostic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Expected structure or applicable constraint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Information that helps correct the request or inspect the source.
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
            "Use describe --command for the current operation and follow its request contract ID before correcting the request.",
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
                    "Use the actual command path with describe --command; use list if the path is unknown.",
                )),
                "unknown_contract_id" => Some(Diagnostic::at(
                    "--contract",
                    "A declared contract identifier of this CLI.",
                    "Use describe --command to find the contract IDs linked to a command.",
                )),
                "unknown_object_id" => Some(Diagnostic::at(
                    "--object",
                    "An object identifier returned by this CLI.",
                    "Use describe --object with an object_id returned by a contract or object description.",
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
