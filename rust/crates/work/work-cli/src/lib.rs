//! Work CLI: public entry, input/output boundary and dependency assembly.
//!
//! The command tree, Help and parsing all derive from the contract registry
//! this crate assembles from the command tree and the `work-model` contracts,
//! so the public contract exists exactly once.

use std::fs;
use std::io::Read;

use clap::ArgMatches;
use contract_core::clap_tree;
use contract_core::query::{self, ListScope};
use serde::Serialize;
use serde::de::DeserializeOwned;
use work_infrastructure::FsStore;
use work_model::{
    Envelope, ErrorData, Reason, RecordId, RecordKind, SourceContent, SourceCreateRequest,
    WorkError,
};

mod commands;

pub use commands::registry;

/// Exit code and captured output of one invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

const OK: u8 = 0;
const FAILED: u8 = 1;
const USAGE: u8 = 2;

fn emit<T: Serialize>(envelope: &Envelope<T>) -> Output {
    let (code, text) = match serde_json::to_string_pretty(envelope) {
        Ok(text) => (
            if matches!(envelope, Envelope::Ok { .. }) {
                OK
            } else {
                FAILED
            },
            text,
        ),
        Err(error) => (
            FAILED,
            format!(
                "{{\"status\":\"error\",\"error\":{{\"reason\":\"serialize\",\"message\":{error:?}}}}}"
            ),
        ),
    };
    Output {
        code,
        stdout: format!("{text}\n"),
        stderr: String::new(),
    }
}

fn success<T: Serialize>(data: T) -> Output {
    emit(&Envelope::Ok { data })
}

fn compact<T: Serialize>(data: T) -> Output {
    match serde_json::to_string(&Envelope::Ok { data }) {
        Ok(text) => Output {
            code: OK,
            stdout: format!("{text}\n"),
            stderr: String::new(),
        },
        Err(error) => failure(ErrorData {
            reason: "serialize".to_owned(),
            message: error.to_string(),
            diagnostic: None,
        }),
    }
}

fn failure(error: ErrorData) -> Output {
    emit::<()>(&Envelope::Error { error })
}

fn work_failure(error: &WorkError) -> Output {
    failure(ErrorData {
        reason: error.reason.code().to_owned(),
        message: error.message.clone(),
        diagnostic: error.diagnostic.clone(),
    })
}

fn contract_failure(error: &contract_core::ContractError) -> Output {
    failure(ErrorData {
        reason: error.reason().to_owned(),
        message: error.message().to_owned(),
        diagnostic: error.diagnostic().map(|value| Box::new(value.clone())),
    })
}

fn text<'a>(matches: &'a ArgMatches, name: &str) -> Option<&'a str> {
    matches.get_one::<String>(name).map(String::as_str)
}

fn required<'a>(matches: &'a ArgMatches, name: &str) -> Result<&'a str, WorkError> {
    text(matches, name)
        .ok_or_else(|| WorkError::new(Reason::InvalidRequest, format!("--{name} is required")))
}

fn record_id(matches: &ArgMatches) -> Result<RecordId, WorkError> {
    RecordId::parse(required(matches, "id")?).map_err(|error| {
        WorkError::from(error).with_diagnostic(contract_core::error::Diagnostic::request(
            "--id".to_owned(),
            "Non-empty ASCII letters, digits, hyphen or underscore; use the actual record ID.",
        ))
    })
}

fn record_kind(matches: &ArgMatches) -> Result<RecordKind, WorkError> {
    let code = required(matches, "kind")?;
    RecordKind::parse(code)
        .filter(|kind| *kind != RecordKind::Correction)
        .ok_or_else(|| WorkError::new(Reason::InvalidRequest, format!("unknown --kind: {code}")))
}

fn version(matches: &ArgMatches) -> Result<Option<u32>, WorkError> {
    text(matches, "version")
        .map(|value| {
            value
                .parse::<u32>()
                .ok()
                .filter(|version| *version > 0)
                .ok_or_else(|| {
                    WorkError::new(
                        Reason::InvalidRequest,
                        "--version must be a positive integer",
                    ).with_diagnostic(contract_core::error::Diagnostic::request(
                        "--version".to_owned(),
                        "Positive u32 integer (1 through 4294967295); use an actual published version.",
                    ))
                })
        })
        .transpose()
}

fn read_request<T: DeserializeOwned>(
    path: &str,
    stdin: &mut dyn FnMut() -> String,
) -> Result<T, WorkError> {
    let body = if path == "-" {
        stdin()
    } else {
        fs::read_to_string(path).map_err(|error| {
            WorkError::new(
                Reason::InvalidRequest,
                format!("Cannot read request file: {:?}", error.kind()),
            )
            .with_diagnostic(contract_core::error::Diagnostic::request(
                "--request".to_owned(),
                "Readable JSON request file, or - for standard input.",
            ))
        })?
    };
    serde_json::from_str(&body).map_err(|error| {
        use serde_json::error::Category;
        let location = format!("JSON line {}, column {}", error.line(), error.column());
        let mut message = match error.classify() {
            Category::Io => "Cannot read request JSON.",
            Category::Syntax => "Invalid JSON syntax.",
            Category::Eof => "Incomplete request JSON.",
            Category::Data => "JSON does not match the request contract.",
        };
        // Report an actual missing declared field without echoing arbitrary invalid values.
        let detail = error.to_string();
        let missing = detail
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split_once('`'))
            .map(|(field, _)| field);
        if missing.is_some() {
            message = "Missing required JSON field.";
        }
        let expected = missing.map_or_else(
            || {
                "A JSON request matching the selected command's declared schema and fields."
                    .to_owned()
            },
            |field| format!("Required field: {field}"),
        );
        WorkError::new(Reason::InvalidRequest, format!("{message} {location}")).with_diagnostic(
            contract_core::error::Diagnostic::request(location, &expected),
        )
    })
}

/// Run the CLI with explicit arguments (first element is the program name).
pub fn execute(args: &[String], stdin: &mut dyn FnMut() -> String) -> Output {
    let registry = match registry() {
        Ok(registry) => registry,
        Err(error) => return contract_failure(&error),
    };
    let Some(root) = registry.command("work") else {
        return failure(ErrorData {
            reason: "missing_root_command".to_owned(),
            message: "the work command is not declared".to_owned(),
            diagnostic: None,
        });
    };
    let command = clap_tree::build(&root.node)
        .version(env!("CARGO_PKG_VERSION"))
        .disable_help_subcommand(true);
    let matches = match command.try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => {
            let rendered = error.render().to_string();
            return if error.use_stderr() {
                Output {
                    code: USAGE,
                    stdout: String::new(),
                    stderr: rendered,
                }
            } else {
                Output {
                    code: OK,
                    stdout: rendered,
                    stderr: String::new(),
                }
            };
        }
    };
    let Some((name, sub)) = matches.subcommand() else {
        return work_failure(&WorkError::new(
            Reason::InvalidRequest,
            "a command is required",
        ));
    };
    match name {
        "list" => {
            let scope = match text(sub, "scope") {
                Some("commands") => ListScope::Commands,
                Some("contracts") => ListScope::Contracts,
                _ => ListScope::All,
            };
            success(query::list(&registry, scope, text(sub, "prefix")))
        }
        "describe" => match (text(sub, "command"), text(sub, "contract")) {
            (Some(path), None) => query::describe_command(&registry, path)
                .map_or_else(|error| contract_failure(&error), success),
            (None, Some(id)) => query::describe_contract(&registry, id)
                .map_or_else(|error| contract_failure(&error), success),
            _ => work_failure(&WorkError::new(
                Reason::InvalidRequest,
                "describe needs exactly one of --command or --contract",
            )),
        },
        "scaffold" => {
            let branches: Vec<String> = sub
                .get_many::<String>("branch")
                .map(|values| values.cloned().collect())
                .unwrap_or_default();
            match required(sub, "contract") {
                Ok(id) => query::scaffold_query(&registry, id, &branches)
                    .map_or_else(|error| contract_failure(&error), success),
                Err(error) => work_failure(&error),
            }
        }
        _ => run_record_command(name, sub, stdin).unwrap_or_else(|error| work_failure(&error)),
    }
}

fn run_record_command(
    name: &str,
    sub: &ArgMatches,
    stdin: &mut dyn FnMut() -> String,
) -> Result<Output, WorkError> {
    match name {
        "status" => Ok(success(work_flow::status(&store(sub)?)?)),
        "trace" => Ok(success(work_flow::trace(
            &store(sub)?,
            record_kind(sub)?,
            &record_id(sub)?,
        )?)),
        group => {
            let Some((leaf, leaf_matches)) = sub.subcommand() else {
                return Err(WorkError::new(
                    Reason::InvalidRequest,
                    format!("unknown command: {group}"),
                ));
            };
            let store = store(leaf_matches)?;
            let request = || required(leaf_matches, "request");
            Ok(match (group, leaf) {
                ("source", "create") => {
                    let mut source: SourceCreateRequest = read_request(request()?, stdin)?;
                    if let Some(path) = text(leaf_matches, "from-file") {
                        if source.content.is_some() {
                            return Err(WorkError::new(
                                Reason::InvalidRequest,
                                "--from-file requires the request to omit content",
                            )
                            .with_diagnostic(
                                contract_core::error::Diagnostic::request(
                                    "/content".to_owned(),
                                    "Omit content when --from-file supplies the attachment.",
                                ),
                            ));
                        }
                        let bytes = fs::read(path).map_err(|error| {
                            WorkError::new(
                                Reason::InvalidRequest,
                                format!("Cannot read Source attachment file: {:?}", error.kind()),
                            )
                            .with_diagnostic(
                                contract_core::error::Diagnostic::request(
                                    "--from-file".to_owned(),
                                    "Readable file containing the actual attachment bytes.",
                                ),
                            )
                        })?;
                        source.content = Some(SourceContent::Binary { bytes });
                    }
                    success(work_flow::source_create(&store, source)?)
                }
                ("source", "show") => success(work_flow::source_show(
                    &store,
                    &record_id(leaf_matches)?,
                    version(leaf_matches)?,
                )?),
                ("discussion", "create") => success(work_flow::discussion_create(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("discussion", "round") => success(work_flow::discussion_round(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("discussion", "show") => success(work_flow::discussion_show(
                    &store,
                    &record_id(leaf_matches)?,
                    version(leaf_matches)?,
                )?),
                ("discussion", "item") => compact(work_flow::discussion_item(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("discussion", "history") => success(work_flow::discussion_history(
                    &store,
                    &record_id(leaf_matches)?,
                )?),
                ("discussion", "progress") => compact(work_flow::discussion_progress(
                    &store,
                    &record_id(leaf_matches)?,
                )?),
                ("correction", "preview") => success(work_flow::correction_preview(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("correction", "apply") => success(work_flow::correction_apply(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("correction", "list") => success(work_flow::correction_list(
                    &store,
                    record_kind(leaf_matches)?,
                    &record_id(leaf_matches)?,
                )?),
                ("task", "plan") => compact(work_flow::task_plan(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "planning-context") => compact(work_flow::planning_context(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "preview-context") => compact(work_flow::preview_context(
                    &store,
                    &record_id(leaf_matches)?,
                )?),
                ("task", "context") => {
                    compact(work_flow::task_context(&store, &record_id(leaf_matches)?)?)
                }
                ("acceptance", "requirement-context") => compact(work_flow::requirement_context(
                    &store,
                    &record_id(leaf_matches)?,
                )?),
                ("task", "preview-show") => success(work_flow::task_preview_show(
                    &store,
                    &record_id(leaf_matches)?,
                )?),
                ("task", "preview") => success(work_flow::task_preview(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "apply") => success(work_flow::task_apply(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "complete") => success(work_flow::task_complete(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "show") => success(work_flow::task_show(
                    &store,
                    &record_id(leaf_matches)?,
                    version(leaf_matches)?,
                )?),
                ("execution", "record") => success(work_flow::execution_record(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("execution", "show") => success(work_flow::execution_show(
                    &store,
                    &record_id(leaf_matches)?,
                    version(leaf_matches)?,
                )?),
                ("acceptance", "task-record") => success(work_flow::task_acceptance_record(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("acceptance", "task-show") => success(work_flow::task_acceptance_show(
                    &store,
                    &record_id(leaf_matches)?,
                    version(leaf_matches)?,
                )?),
                ("acceptance", "requirement-record") => {
                    success(work_flow::requirement_acceptance_record(
                        &store,
                        read_request(request()?, stdin)?,
                    )?)
                }
                ("acceptance", "requirement-show") => {
                    success(work_flow::requirement_acceptance_show(
                        &store,
                        &record_id(leaf_matches)?,
                        version(leaf_matches)?,
                    )?)
                }
                _ => {
                    return Err(WorkError::new(
                        Reason::InvalidRequest,
                        format!("unknown command: {group} {leaf}"),
                    ));
                }
            })
        }
    }
}

fn store(matches: &ArgMatches) -> Result<FsStore, WorkError> {
    Ok(FsStore::open(required(matches, "root")?))
}

/// Read all of standard input; used only when a request path is `-`.
pub fn read_stdin() -> String {
    let mut body = String::new();
    let _ = std::io::stdin().read_to_string(&mut body);
    body
}

#[cfg(test)]
mod tests;
