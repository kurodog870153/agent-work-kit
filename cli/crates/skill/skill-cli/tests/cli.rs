//! CLI contract tests: Parser, Help, Schema and Serde stay consistent, and the
//! runtime commands behave end to end on temporary trees built by the test.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use contract_core::clap_tree;
use contract_core::model::ContractValue;
use contract_core::query;
use skill_cli::{Output, execute, registry};
use skill_flow::into_request;
use skill_model::{RESOLVE_REQUEST, RequestDto, SelectionDto};

struct Dir(PathBuf);

impl Dir {
    fn new(label: &str) -> Self {
        static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "skill-cli-{label}-{}-{}-{}",
            std::process::id(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        fs::create_dir(&path).expect("unique temp dir");
        Self(path)
    }

    fn put(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        fs::write(path, text).expect("write");
    }

    fn path(&self, relative: &str) -> String {
        self.0.join(relative).to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    let mut all = vec!["skill".to_owned()];
    all.extend(args.iter().map(|item| (*item).to_owned()));
    execute(&all, &mut || Ok(String::new()))
}

fn run_stdin(args: &[&str], input: &str) -> Output {
    let mut all = vec!["skill".to_owned()];
    all.extend(args.iter().map(|item| (*item).to_owned()));
    let input = input.to_owned();
    execute(&all, &mut || Ok(input.clone()))
}

fn node(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: 適用時使用。\nmetadata:\n  tags:\n    - capability\n---\n\n- [Required] 遵守。\n"
    )
}

fn install() -> Dir {
    let dir = Dir::new("install");
    dir.put("install/shared/bootstrap.md", "- [Required] 解析入口。\n");
    dir.put("install/work/instructions/instructions.md", &node("根"));
    dir.put(
        "install/work/instructions/task/instructions.md",
        &node("任務"),
    );
    dir
}

fn install_arg(dir: &Dir) -> String {
    dir.path("install")
}

#[test]
fn resolve_rejects_reader_errors_and_positional_objects() {
    let dir = install();
    let root = install_arg(&dir);
    let args = ["skill", "resolve", "--install", &root, "--request", "-"];
    let valid = format!(
        r#"{{"schema":"{RESOLVE_REQUEST}","selections":[{{"skill":"work","nodes":["task"]}}]}}"#
    );
    let output = execute(&args.map(str::to_owned), &mut || {
        Err(std::io::Error::other("read failed after valid JSON prefix"))
    });
    assert_eq!(output.code, 1);
    assert!(
        output.stdout.contains("\"reason\": \"unreadable\""),
        "{}",
        output.stdout
    );
    assert!(!output.stdout.contains("\"data\""));

    for invalid in [
        format!(r#"["{RESOLVE_REQUEST}",[{{"skill":"work"}}],[]]"#),
        format!(r#"{{"schema":"{RESOLVE_REQUEST}","selections":[["work",[],[]]]}}"#),
        format!(
            r#"{{"schema":"{RESOLVE_REQUEST}","selections":[{{"skill":"work","references":[["","example.md"]]}}]}}"#
        ),
        "{".to_owned(),
    ] {
        let output = run_stdin(&args[1..], &invalid);
        assert_eq!(output.code, 1);
        assert!(
            output.stdout.contains("\"reason\": \"invalid_request\""),
            "{}",
            output.stdout
        );
        assert!(!output.stdout.contains("\"data\""));
    }
    assert_eq!(run_stdin(&args[1..], &format!(" \r\n{valid}\r\n")).code, 0);
}

#[test]
fn binary_rejects_invalid_utf8_without_resolving_a_selection() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let dir = install();
    let root = install_arg(&dir);
    let mut child = Command::new(env!("CARGO_BIN_EXE_skill"))
        .args(["resolve", "--install", &root, "--request", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut request =
        format!(r#"{{"schema":"{RESOLVE_REQUEST}","selections":[{{"skill":"work"}}]}}"#)
            .into_bytes();
    request.push(0xff);
    child.stdin.take().unwrap().write_all(&request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(response.contains(r#""reason": "unreadable""#), "{response}");
    assert!(response.contains("Cannot read request standard input"));
    assert!(!response.contains(r#""data""#));
}

#[test]
fn switch_transports_produce_the_same_result_and_dual_stdin_never_reads() {
    let dir = install();
    let root = install_arg(&dir);
    let active = dir.path("active.json");
    let next = dir.path("next.json");
    let next_request = r#"{"schema":"skill-resolve-request","selections":[{"skill":"work"}]}"#;
    fs::write(&active, REQUEST).unwrap();
    fs::write(&next, next_request).unwrap();
    let args = |active: &str, next: &str| {
        [
            "skill",
            "switch",
            "--install",
            &root,
            "--active",
            active,
            "--next",
            next,
        ]
        .map(str::to_owned)
    };
    let files = execute(&args(&active, &next), &mut || {
        panic!("file inputs must not read stdin")
    });
    assert_eq!(files.code, 0, "{}", files.stdout);
    assert!(files.stdout.contains(r#""reset": false"#));
    assert!(
        files
            .stdout
            .contains("skill(work):instructions/task/instructions.md")
    );
    for (active_arg, next_arg, body) in [
        ("-", next.as_str(), REQUEST),
        (active.as_str(), "-", next_request),
    ] {
        let mut reads = 0;
        let output = execute(&args(active_arg, next_arg), &mut || {
            reads += 1;
            Ok(body.to_owned())
        });
        assert_eq!(reads, 1);
        assert_eq!(output, files);
    }

    for install in [&root, &dir.path("absent-install")] {
        let args = [
            "skill",
            "switch",
            "--install",
            install,
            "--active",
            "-",
            "--next",
            "-",
        ];
        let rejected = execute(&args.map(str::to_owned), &mut || {
            panic!("dual stdin must not read")
        });
        assert_eq!(rejected.code, 1);
        assert!(rejected.stderr.is_empty());
        assert!(
            rejected
                .stdout
                .contains(r#""schema": "skill-error-response""#),
            "{}",
            rejected.stdout
        );
        assert!(rejected.stdout.contains(r#""reason": "invalid_request""#));
        assert!(rejected.stdout.contains("--active and --next"));
        assert!(
            rejected
                .stdout
                .contains("Supply at least one request as a file.")
        );
        assert!(!rejected.stdout.contains(r#""data""#));
    }
    assert!(!dir.0.join(".work").exists());
    assert!(!dir.0.join("install/.work").exists());
}

#[test]
fn switch_help_and_describe_advertise_the_same_stdin_limit() {
    let help = run(&["switch", "--help"]);
    let describe = run(&["describe", "--command", "skill switch"]);
    for output in [help, describe] {
        assert_eq!(output.code, 0);
        assert_eq!(
            output
                .stdout
                .matches("only one of --active and --next may use -")
                .count(),
            2
        );
    }
}

#[test]
fn switch_replaces_an_invalid_old_tree_with_a_valid_independent_skill() {
    let dir = install();
    dir.put(
        "install/tooling/instructions/instructions.md",
        &node("工具"),
    );
    let active = dir.path("active.json");
    let next = dir.path("next.json");
    fs::write(&active, REQUEST).unwrap();
    fs::write(
        &next,
        r#"{"schema":"skill-resolve-request","selections":[{"skill":"tooling"}]}"#,
    )
    .unwrap();
    let install = install_arg(&dir);
    let args = [
        "switch",
        "--install",
        &install,
        "--active",
        &active,
        "--next",
        &next,
    ];
    #[derive(serde::Deserialize)]
    struct Replacement {
        reset: bool,
        reset_reason: skill_model::ErrorData,
        reused: Vec<String>,
        added: Vec<String>,
        dropped: Vec<String>,
    }
    // Real old files can become unreadable or invalid after successful loading.
    for missing in [false, true] {
        let old = dir.path("install/work/instructions/task/instructions.md");
        if missing {
            fs::remove_file(&old).unwrap();
        } else {
            fs::write(&old, "broken").unwrap();
        }
        let output = run(&args);
        assert_eq!(output.code, 0, "{}", output.stdout);
        let typed: contract_core::schema::TypedEnvelope<Replacement, skill_model::ErrorData> =
            serde_json::from_str(&output.stdout).unwrap_or_else(|_| panic!("{}", output.stdout));
        let contract_core::schema::TypedEnvelope::Ok { data } = typed else {
            panic!("expected replacement")
        };
        assert_eq!(data.schema, "skill-switch-response");
        assert_eq!(
            data.value.reset_reason.common.reason,
            if missing {
                "ancestor_missing"
            } else {
                "missing_frontmatter"
            }
        );
        assert_eq!(data.value.reset_reason.selection.as_deref(), Some("work"));
        assert!(data.value.reset && data.value.reused.is_empty() && data.value.dropped.is_empty());
        assert_eq!(
            data.value.added,
            [
                "shared:bootstrap.md",
                "skill(tooling):instructions/instructions.md"
            ]
        );
    }
}

const REQUEST: &str =
    r#"{"schema":"skill-resolve-request","selections":[{"skill":"work","nodes":["task"]}]}"#;

#[test]
fn the_clap_tree_is_consistent_with_the_registry_declaration() {
    let registry = registry().unwrap();
    let root = &registry.command("skill").unwrap().node;
    let tree = clap_tree::build(root);
    tree.clone().debug_assert();
    for child in &root.children {
        let found = tree.find_subcommand(&child.name).expect(&child.name);
        for argument in &child.arguments {
            let present = found
                .get_arguments()
                .any(|candidate| candidate.get_id().as_str() == argument.name);
            assert!(present, "{} --{}", child.name, argument.name);
        }
    }
}

#[test]
fn help_is_derived_from_the_declared_commands() {
    let output = run(&["--help"]);
    assert_eq!(output.code, 0);
    for name in [
        "discover", "resolve", "switch", "validate", "list", "describe",
    ] {
        assert!(output.stdout.contains(name), "help lacks {name}");
    }
    let sub = run(&["resolve", "--help"]);
    assert_eq!(sub.code, 0);
    assert!(sub.stdout.contains("--install") && sub.stdout.contains("--request"));
}

#[test]
fn parser_rejects_bad_usage_with_exit_code_two() {
    for args in [
        vec![],
        vec!["unknown"],
        vec!["resolve"],
        vec!["list", "--scope", "everything"],
        vec!["describe", "--command", "x", "--contract", "y"],
        vec!["describe", "--contract", "x", "--field", "/id"],
        vec!["describe", "--contract", "x", "--variant", "a"],
        vec!["example"],
    ] {
        let output = run(&args);
        assert_eq!(output.code, 2, "{args:?}");
        assert!(
            output.stdout.is_empty() && !output.stderr.is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn list_and_describe_query_the_current_skill_contract() {
    let listed = run(&["list"]);
    assert_eq!(listed.code, 0);
    assert!(listed.stdout.contains("skill resolve"));
    assert!(!listed.stdout.contains("skill-resolve-request"));
    assert_eq!(run(&["list", "--scope", "commands"]).code, 2);
    let command = run(&["describe", "--command", "skill resolve"]);
    assert_eq!(command.code, 0);
    assert!(command.stdout.contains("skill-resolve-request"));
    let contract = run(&["describe", "--contract", "skill-resolve-request"]);
    assert_eq!(contract.code, 0);
    let envelope: contract_core::schema::TypedEnvelope<
        contract_core::discovery::ContractDescription,
        skill_model::ErrorData,
    > = serde_json::from_str(&contract.stdout).unwrap();
    let contract_core::schema::TypedEnvelope::Ok { data } = envelope else {
        panic!("expected request description");
    };
    let fields = data.value.fields.unwrap();
    let selections = fields
        .into_iter()
        .find(|field| field.name == "selections")
        .unwrap();
    let object_id = selections.shape.items.unwrap().shape.object_id.unwrap();
    let object = run(&["describe", "--object", &object_id]);
    assert_eq!(object.code, 0, "{}", object.stdout);
    assert!(
        object
            .stdout
            .contains("contract-object-description-response")
    );
}

#[test]
fn unknown_targets_map_to_stable_error_reasons() {
    for (args, reason) in [
        (
            vec!["describe", "--command", "skill ghost"],
            "unknown_command",
        ),
        (
            vec!["describe", "--contract", "ghost"],
            "unknown_contract_id",
        ),
        (vec!["describe", "--object", "ghost"], "unknown_object_id"),
    ] {
        let output = run(&args);
        assert_eq!(output.code, 1, "{args:?}");
        assert!(
            output.stdout.contains(&format!("\"reason\": \"{reason}\"")),
            "{args:?}: {}",
            output.stdout
        );
        assert!(output.stdout.contains("\"status\": \"error\""));
    }
}

#[test]
fn the_declared_request_is_accepted_by_resolve() {
    let dir = install();
    let request = dir.path("request.json");
    fs::write(&request, REQUEST).unwrap();
    let output = run(&[
        "resolve",
        "--install",
        &install_arg(&dir),
        "--request",
        &request,
    ]);
    assert_eq!(output.code, 0, "{}", output.stdout);
    assert!(
        output
            .stdout
            .contains("skill(work):instructions/task/instructions.md")
    );
}

#[test]
fn runtime_commands_work_end_to_end_on_a_real_tree() {
    let dir = install();
    let root = install_arg(&dir);

    let validate = run(&["validate", "--install", &root]);
    assert_eq!(validate.code, 0, "{}", validate.stdout);
    assert!(validate.stdout.contains("\"valid\": true"));

    let discovered = run(&["discover", "--install", &root, "--skill", "work"]);
    assert_eq!(discovered.code, 0);
    assert!(discovered.stdout.contains("\"node\": \"task\""));

    let resolved = run_stdin(&["resolve", "--install", &root, "--request", "-"], REQUEST);
    assert_eq!(resolved.code, 0, "{}", resolved.stdout);
    assert!(resolved.stdout.contains("shared:bootstrap.md"));

    let active = dir.path("active.json");
    fs::write(&active, REQUEST).unwrap();
    let next = dir.path("next.json");
    fs::write(&next, REQUEST.replace("task", "")).unwrap();
    let switched = run(&[
        "switch",
        "--install",
        &root,
        "--active",
        &active,
        "--next",
        &next,
    ]);
    assert_eq!(switched.code, 0, "{}", switched.stdout);
    assert!(
        switched.stdout.contains("\"dropped\"") && switched.stdout.contains("task/instructions.md")
    );

    fs::write(&next, REQUEST.replace("task", "ghost")).unwrap();
    let rejected = run(&[
        "switch",
        "--install",
        &root,
        "--active",
        &active,
        "--next",
        &next,
    ]);
    assert_eq!(rejected.code, 1, "{}", rejected.stdout);
    assert!(rejected.stdout.contains("ancestor_missing") || rejected.stdout.contains("unreadable"));
    for (output, id) in [
        (validate, "skill-validate-response"),
        (discovered, "skill-discover-response"),
        (resolved, "skill-resolve-response"),
        (switched, "skill-switch-response"),
    ] {
        use contract_core::schema::TypedEnvelope;
        let response: TypedEnvelope<serde::de::IgnoredAny, skill_model::ErrorData> =
            serde_json::from_str(&output.stdout).unwrap();
        let TypedEnvelope::Ok { data } = response else {
            panic!("expected typed success for {id}");
        };
        assert_eq!(data.schema, id);
    }
}

#[test]
fn runtime_failures_report_reason_scope_and_source() {
    let dir = install();
    let root = install_arg(&dir);
    dir.put("install/work/instructions/task/instructions.md", "broken");

    let resolved = run_stdin(&["resolve", "--install", &root, "--request", "-"], REQUEST);
    assert_eq!(resolved.code, 1);
    assert!(
        resolved
            .stdout
            .contains("\"reason\": \"missing_frontmatter\""),
        "{}",
        resolved.stdout
    );
    assert!(resolved.stdout.contains("\"scope\": \"branch\""));
    assert!(
        resolved
            .stdout
            .contains("skill(work):instructions/task/instructions.md")
    );

    let validate = run(&["validate", "--install", &root]);
    assert_eq!(validate.code, 1);
    assert!(validate.stdout.contains("\"valid\": false"));

    let bad_json = run_stdin(
        &["resolve", "--install", &root, "--request", "-"],
        "{not json",
    );
    assert!(bad_json.stdout.contains("invalid_request"));
    assert!(bad_json.stdout.contains("JSON line") && bad_json.stdout.contains("diagnostic"));
    let wrong_schema = run_stdin(
        &["resolve", "--install", &root, "--request", "-"],
        r#"{"schema":"other","selections":[]}"#,
    );
    assert!(wrong_schema.stdout.contains("invalid_request"));
    let missing = run(&["validate", "--install", &dir.path("absent")]);
    assert_eq!(missing.code, 1);
    assert!(missing.stdout.contains("unreadable"));
}

fn dto(nodes: &[&str]) -> RequestDto {
    RequestDto {
        schema: RESOLVE_REQUEST.to_owned(),
        selections: vec![SelectionDto {
            skill: "work".to_owned(),
            nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
            references: Vec::new(),
        }],
        modules: Vec::new(),
    }
}

#[test]
fn the_skill_registry_is_structurally_valid_and_lists_its_surface() {
    let registry = registry().expect("registry builds");
    let listed = query::list_commands(&registry);
    for path in [
        "skill discover",
        "skill resolve",
        "skill switch",
        "skill validate",
    ] {
        assert!(
            listed.commands.iter().any(|entry| entry.command == path),
            "{path}"
        );
    }
    let index = registry.discovery().unwrap();
    for id in [
        "skill-error-response",
        "skill-discover-response",
        "skill-resolve-request",
        "skill-resolve-response",
        "skill-switch-response",
        "skill-validate-response",
        "contract-list-response",
        "contract-command-description-response",
        "contract-data-description-response",
        "contract-object-description-response",
    ] {
        assert_eq!(index.contract(id).unwrap().contract_id, id);
        let response = run(&["describe", "--contract", id]);
        assert_eq!(response.code, 0, "{}", response.stdout);
        assert!(
            response
                .stdout
                .contains(&format!(r#""contract_id": "{id}""#))
        );
    }
}

#[test]
fn the_declared_request_contract_matches_the_serde_type() {
    let registry = registry().unwrap();
    let described = registry.contract(RESOLVE_REQUEST).unwrap();
    let contract_core::schema::StandardSchema::Object(root) = described.schema.keywords() else {
        panic!("request must have an object schema");
    };
    let declared: Vec<_> = root.properties.keys().cloned().collect();
    let serialized = serialized_keys(&dto(&["task"]));
    for name in &declared {
        assert!(
            serialized.contains(name),
            "{name} is declared but not serialized"
        );
    }
    for name in &serialized {
        assert!(
            declared.contains(name),
            "{name} is serialized but not declared"
        );
    }
    for (scenario, text) in [
        ("default", REQUEST),
        (
            "reference",
            r#"{"schema":"skill-resolve-request","selections":[{"skill":"work","nodes":["technical/programming-language/java"],"references":[{"node":"technical/programming-language/java","name":"lombok.md"}]}]}"#,
        ),
    ] {
        let value: ContractValue = serde_json::from_str(text).unwrap();
        contract_core::validation::validate_value(&registry, RESOLVE_REQUEST, &value).unwrap();
        let parsed: RequestDto =
            serde_json::from_str(text).unwrap_or_else(|error| panic!("{scenario}: {error}"));
        let value: ContractValue =
            serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
        contract_core::validation::validate_value(&registry, RESOLVE_REQUEST, &value).unwrap();
        assert!(into_request(parsed).is_ok());
    }
}

/// Top-level field names of a serialized value, without a dynamic JSON type.
fn serialized_keys<T: serde::Serialize>(value: &T) -> Vec<String> {
    let text = serde_json::to_string(value).unwrap();
    let mut keys = Vec::new();
    let mut depth = 0;
    let mut token = String::new();
    let mut in_string = false;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' if in_string => {
                in_string = false;
                if depth == 1 && chars.peek() == Some(&':') {
                    keys.push(token.clone());
                }
                token.clear();
            }
            '"' => in_string = true,
            _ if in_string => token.push(character),
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            _ => {}
        }
    }
    keys
}

#[test]
fn model_serde_preserves_the_public_skill_wire_shape() {
    use contract_core::schema::{TypedData, TypedEnvelope};
    use skill_model::{ErrorData, Reason};

    assert!(
        serde_json::from_str::<RequestDto>(r#"{"schema":"x","selections":[],"extra":1}"#).is_err()
    );
    let ok = TypedEnvelope::<_, ErrorData>::Ok {
        data: TypedData::new("test-response", "ready"),
    };
    assert_eq!(
        serde_json::to_string(&ok).unwrap(),
        r#"{"status":"ok","data":{"schema":"test-response","value":"ready"}}"#
    );

    let error = ErrorData {
        common: contract_core::schema::ErrorFields {
            reason: Reason::InvalidUtf8.code().to_owned(),
            message: "cannot read source".to_owned(),
        },
        source: Some("work/root".to_owned()),
        scope: None,
        selection: None,
        diagnostic: None,
    };
    let failure = TypedEnvelope::<(), _>::Error {
        error: TypedData::new("skill-error-response", error),
    };
    assert_eq!(
        serde_json::to_string(&failure).unwrap(),
        r#"{"status":"error","error":{"schema":"skill-error-response","value":{"reason":"invalid_utf8","message":"cannot read source","source":"work/root"}}}"#
    );
}

#[test]
fn describe_includes_required_groups_and_nested_reference_contract() {
    let output = run(&["describe", "--command", "skill describe"]);
    assert_eq!(output.code, 0, "{}", output.stdout);
    assert!(output.stdout.contains("exactly_one") && output.stdout.contains("--object"));
    let output = run(&["describe", "--command", "skill switch"]);
    assert_eq!(output.code, 0, "{}", output.stdout);
    assert!(output.stdout.contains("skill-resolve-request"));
}

#[test]
fn invalid_node_and_query_diagnostics_do_not_echo_rejected_values() {
    let dir = install();
    let sentinel = "private:test-value";
    let output = run(&[
        "discover",
        "--install",
        &install_arg(&dir),
        "--skill",
        "work",
        "--node",
        sentinel,
    ]);
    assert_eq!(output.code, 1, "{}", output.stdout);
    assert!(output.stdout.contains("node path") && output.stdout.contains("expected"));
    assert!(!output.stdout.contains(sentinel));
    let output = run(&["describe", "--contract", sentinel]);
    assert_eq!(output.code, 1);
    assert!(output.stdout.contains("--contract") && output.stdout.contains("expected"));
    assert!(!output.stdout.contains(sentinel));
}

#[test]
fn undeclared_skill_sources_do_not_echo_untrusted_names() {
    let dir = install();
    let root = install_arg(&dir);
    let sentinel = "private:test-value";
    for (input, location, expected_reason) in [
        (
            format!(
                r#"{{"schema":"skill-resolve-request","selections":[{{"skill":"{sentinel}"}}]}}"#
            ),
            "selections[].skill",
            "unknown_root",
        ),
        (
            format!(
                r#"{{"schema":"skill-resolve-request","modules":["{sentinel}"],"selections":[{{"skill":"work"}}]}}"#
            ),
            "modules",
            "undeclared_source",
        ),
        (
            format!(
                r#"{{"schema":"skill-resolve-request","selections":[{{"skill":"work","references":[{{"node":"{sentinel}","name":"ghost.md"}}]}}]}}"#
            ),
            "selections[].references[].node",
            "undeclared_source",
        ),
        (
            format!(
                r#"{{"schema":"skill-resolve-request","selections":[{{"skill":"work","references":[{{"node":"","name":"{sentinel}"}}]}}]}}"#
            ),
            "selections[].references[].name",
            "undeclared_source",
        ),
    ] {
        let output = run_stdin(&["resolve", "--install", &root, "--request", "-"], &input);
        assert_eq!(output.code, 1, "{location}: {}", output.stdout);
        assert!(
            output.stdout.contains(expected_reason),
            "{location}: {}",
            output.stdout
        );
        assert!(output.stdout.contains(location) && output.stdout.contains("expected"));
        assert!(!output.stdout.contains(sentinel));
    }
    let output = run(&["discover", "--install", &root, "--skill", sentinel]);
    assert_eq!(output.code, 1);
    assert!(output.stdout.contains("unknown_root") && output.stdout.contains("--skill"));
    assert!(!output.stdout.contains(sentinel));
}
