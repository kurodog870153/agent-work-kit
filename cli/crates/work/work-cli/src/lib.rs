//! Work CLI: public entry, input/output boundary and dependency assembly.
//!
//! The command tree, Help and parsing all derive from the contract registry
//! this crate assembles from the command tree and the `work-model` contracts,
//! so the public contract exists exactly once.

use std::fs;
use std::io::Read;
use std::path::Path;

use clap::ArgMatches;
use contract_core::clap_tree;
use contract_core::model::PublicContract;
use contract_core::query;
use contract_core::schema::{TypedData, TypedEnvelope};
use serde::Serialize;
use serde::de::DeserializeOwned;
use work_infrastructure::FsStore;
use work_model::{ErrorData, Reason, RecordDiagnostic, RecordKind, WorkError};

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

fn emit<T: Serialize>(envelope: &TypedEnvelope<T, ErrorData>, pretty: bool) -> Output {
    let (ok, text) = envelope.render(pretty);
    let code = if ok { OK } else { FAILED };
    Output {
        code,
        stdout: format!("{text}\n"),
        stderr: String::new(),
    }
}

fn success<T: Serialize + PublicContract>(value: T) -> Output {
    emit(
        &TypedEnvelope::Ok {
            data: TypedData::new(T::ID, value),
        },
        true,
    )
}

fn success_with_id<T: Serialize>(schema: &str, value: T) -> Output {
    emit(
        &TypedEnvelope::Ok {
            data: TypedData::new(schema, value),
        },
        true,
    )
}

fn compact<T: Serialize + PublicContract>(value: T) -> Output {
    compact_with_id(T::ID, value)
}

fn compact_with_id<T: Serialize>(schema: &str, value: T) -> Output {
    emit(
        &TypedEnvelope::Ok {
            data: TypedData::new(schema, value),
        },
        false,
    )
}

fn failure(value: ErrorData) -> Output {
    emit::<()>(
        &TypedEnvelope::Error {
            error: TypedData::new(ErrorData::ID, value),
        },
        true,
    )
}

fn work_failure(error: &WorkError) -> Output {
    use std::fmt::Write;

    let mut message = error.message.clone();
    for record in &error.records {
        let _ = write!(message, " [{} {}]", record.kind.code(), record.id.as_str());
    }
    failure(ErrorData {
        common: contract_core::schema::ErrorFields {
            reason: error.reason.code().to_owned(),
            message,
        },
        diagnostic: error.diagnostic.clone(),
    })
}

fn record_failure(error: RecordDiagnostic) -> Output {
    failure(ErrorData {
        common: contract_core::schema::ErrorFields {
            reason: error.code.as_str().to_owned(),
            message: error.message,
        },
        diagnostic: error.path.map(|path| {
            contract_core::error::Diagnostic::request(path, "Current formal record contract.")
        }),
    })
}

fn contract_failure(error: &contract_core::ContractError) -> Output {
    failure(ErrorData {
        common: contract_core::schema::ErrorFields {
            reason: error.reason().to_owned(),
            message: error.message().to_owned(),
        },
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

fn request_text(
    path: &str,
    stdin: &mut dyn FnMut() -> std::io::Result<String>,
) -> Result<String, WorkError> {
    let (source, body) = if path == "-" {
        ("standard input", stdin())
    } else {
        ("file", fs::read_to_string(path))
    };
    let body = body.map_err(|error| {
        WorkError::new(
            Reason::InvalidRequest,
            format!("Cannot read request {source}: {:?}", error.kind()),
        )
        .with_diagnostic(contract_core::error::Diagnostic::request(
            "--request".to_owned(),
            "Readable JSON request file, or - for standard input.",
        ))
    })?;
    Ok(body)
}

fn read_request<T: DeserializeOwned>(
    path: &str,
    stdin: &mut dyn FnMut() -> std::io::Result<String>,
) -> Result<T, WorkError> {
    let body = request_text(path, stdin)?;
    contract_core::serde_object::from_str(&body).map_err(|error| {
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
pub fn execute(args: &[String], stdin: &mut dyn FnMut() -> std::io::Result<String>) -> Output {
    let registry = match registry() {
        Ok(registry) => registry,
        Err(error) => return contract_failure(&error),
    };
    let Some(root) = registry.command("work") else {
        return failure(ErrorData {
            common: contract_core::schema::ErrorFields {
                reason: "missing_root_command".to_owned(),
                message: "the work command is not declared".to_owned(),
            },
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
        "list" => success(query::list_commands(&registry)),
        "describe" => match (
            text(sub, "command"),
            text(sub, "contract"),
            text(sub, "object"),
        ) {
            (Some(path), None, None) => query::describe_leaf(&registry, path)
                .map_or_else(|error| contract_failure(&error), success),
            (None, Some(id), None) => registry
                .discovery()
                .and_then(|index| index.contract(id).cloned())
                .map_or_else(|error| contract_failure(&error), success),
            (None, None, Some(id)) => registry
                .discovery()
                .and_then(|index| index.object(id).cloned())
                .map_or_else(|error| contract_failure(&error), success),
            _ => unreachable!("Clap requires exactly one discovery selector"),
        },
        _ => run_record_command(name, sub, stdin).unwrap_or_else(|error| work_failure(&error)),
    }
}

fn run_record_command(
    name: &str,
    sub: &ArgMatches,
    stdin: &mut dyn FnMut() -> std::io::Result<String>,
) -> Result<Output, WorkError> {
    match name {
        "record" => {
            let (leaf, args) = sub.subcommand().ok_or_else(|| {
                WorkError::new(Reason::InvalidRequest, "record needs validate or seal")
            })?;
            let body = request_text(required(args, "request")?, stdin)?;
            match leaf {
                "validate" => Ok(success(work_flow::record_validate(&body))),
                "seal" => Ok(
                    work_flow::record_seal(&body).map_or_else(record_failure, |value| {
                        success_with_id(value.artifact_id(), &value)
                    }),
                ),
                _ => Err(WorkError::new(
                    Reason::InvalidRequest,
                    "unknown record command",
                )),
            }
        }
        "status" => Ok(compact(work_flow::status(&store(sub)?)?)),
        group => {
            let Some((leaf, leaf_matches)) = sub.subcommand() else {
                return Err(WorkError::new(
                    Reason::InvalidRequest,
                    format!("unknown command: {group}"),
                ));
            };
            let store = store(leaf_matches)?;
            let query_kind = match group {
                "discussion" => Some(RecordKind::Discussion),
                "correction" => Some(RecordKind::Correction),
                "task" => Some(RecordKind::Task),
                "execution" => Some(RecordKind::Execution),
                "task-acceptance" => Some(RecordKind::TaskAcceptance),
                "requirement-acceptance" => Some(RecordKind::RequirementAcceptance),
                _ => None,
            };
            if let Some(kind) = query_kind {
                match leaf {
                    "list" => {
                        let status = if matches!(
                            kind,
                            RecordKind::Discussion | RecordKind::Task | RecordKind::Execution
                        ) {
                            text(leaf_matches, "status")
                        } else {
                            None
                        };
                        let mut filters = work_model::RecordListFilters::default();
                        match kind {
                            RecordKind::Task => {
                                filters.discussion_ids = text(leaf_matches, "discussion-ids");
                                filters.dependency_ids = text(leaf_matches, "dependency-ids");
                                filters.dependent_ids = text(leaf_matches, "dependent-ids");
                                filters.transitive = leaf_matches.get_flag("transitive");
                            }
                            RecordKind::Execution | RecordKind::TaskAcceptance => {
                                filters.task_ids = text(leaf_matches, "task-ids")
                            }
                            RecordKind::RequirementAcceptance => {
                                filters.discussion_ids = text(leaf_matches, "discussion-ids")
                            }
                            RecordKind::Correction => {
                                filters.target_kind = text(leaf_matches, "target-kind")
                                    .map(|value| {
                                        RecordKind::parse(value).ok_or_else(|| {
                                            WorkError::new(
                                                Reason::InvalidRequest,
                                                "Invalid correction target kind.",
                                            )
                                        })
                                    })
                                    .transpose()?;
                                filters.target_ids = text(leaf_matches, "target-ids");
                            }
                            _ => {}
                        }
                        let request = work_model::RecordListRequest::parse(kind, status)?
                            .with_filters(filters)?;
                        return Ok(compact(work_flow::record_list(&store, request)?));
                    }
                    "get" => {
                        let request = work_model::RecordGetRequest::parse(
                            kind,
                            required(leaf_matches, "ids")?,
                            required(leaf_matches, "version")?,
                            required(leaf_matches, "fields")?,
                        )?;
                        return Ok(compact_with_id(
                            work_model::record_get_response_id(kind),
                            work_flow::record_get(&store, request)?,
                        ));
                    }
                    _ => {}
                }
            }
            let request = || required(leaf_matches, "request");
            Ok(match (group, leaf) {
                ("discussion", "create") => success(work_flow::discussion_create(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("discussion", "round") => success(work_flow::discussion_round(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("correction", "preview") => success(work_flow::correction_preview(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("correction", "apply") => success(work_flow::correction_apply(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task-preview", "list") => compact(work_flow::task_preview_list(&store)?),
                ("task-preview", "get") => {
                    let request = work_model::TaskPreviewGetRequest::parse(
                        required(leaf_matches, "ids")?,
                        required(leaf_matches, "fields")?,
                    )?;
                    compact_with_id(
                        work_model::TASK_PREVIEW_GET_RESPONSE,
                        work_flow::task_preview_get(&store, request)?,
                    )
                }
                ("task-preview", "save") => success(work_flow::task_preview_save(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task-preview", "apply") => success(work_flow::task_preview_apply(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task", "complete") => success(work_flow::task_complete(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("execution", "record") => success(work_flow::execution_record(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("task-acceptance", "record") => success(work_flow::task_acceptance_record(
                    &store,
                    read_request(request()?, stdin)?,
                )?),
                ("requirement-acceptance", "record") => {
                    success(work_flow::requirement_acceptance_record(
                        &store,
                        read_request(request()?, stdin)?,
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
    let supplied = Path::new(required(matches, "project-root")?);
    let invalid_root = |detail: &str| {
        WorkError::new(
            Reason::InvalidRequest,
            format!("--project-root {}: {detail}", supplied.display()),
        )
    };
    if supplied.as_os_str().is_empty() {
        return Err(invalid_root("an existing project directory is required"));
    }
    let project_root = supplied
        .canonicalize()
        .map_err(|error| invalid_root(&error.to_string()))?;
    const DATA_DIRECTORY: &str = ".work";
    for path in [supplied, &project_root] {
        if path.file_name().is_some_and(|name| {
            if cfg!(windows) {
                name.eq_ignore_ascii_case(DATA_DIRECTORY)
            } else {
                name == DATA_DIRECTORY
            }
        }) {
            return Err(invalid_root("specify the project directory, not .work"));
        }
    }
    fs::read_dir(&project_root).map_err(|error| invalid_root(&error.to_string()))?;
    Ok(FsStore::open(project_root.join(DATA_DIRECTORY)))
}

/// Read all of standard input; used only when a request path is `-`.
pub fn read_stdin() -> std::io::Result<String> {
    let mut body = String::new();
    std::io::stdin().read_to_string(&mut body)?;
    Ok(body)
}

#[cfg(test)]
mod tests;
