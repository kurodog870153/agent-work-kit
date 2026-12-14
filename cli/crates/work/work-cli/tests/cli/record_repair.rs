use super::{Dir, ok, run, run_stdin, seed_six};
use std::fs;

#[test]
fn record_repair_uses_actual_formal_records_and_stays_read_only() {
    let dir = Dir::new("repair");
    let root = dir.project("data");
    seed_six(&root);
    for (schema, kind, id) in [
        ("work-discussion", "discussion", "disc-1"),
        ("work-correction", "correction", "cor-1"),
        ("work-task", "task", "task-1"),
        ("work-execution", "execution", "exec-1"),
        ("work-task-acceptance", "task_acceptance", "acc-1"),
        (
            "work-requirement-acceptance",
            "requirement_acceptance",
            "req-1",
        ),
    ] {
        let record_dir = dir.0.join("data/.work").join("records").join(kind).join(id);
        let mut paths = fs::read_dir(&record_dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>();
        paths.sort();
        let input = fs::read_to_string(paths.last().unwrap()).unwrap();
        let validated = run_stdin(&["record", "validate", "--request", "-"], &input);
        assert!(
            ok(&validated).contains("\"digest_status\": \"valid\""),
            "{schema}: {}",
            validated.stdout
        );
        let sealed = run_stdin(&["record", "seal", "--request", "-"], &input);
        assert!(ok(&sealed).contains("\"digest\":"));
        assert!(ok(&run(&["describe", "--contract", schema])).contains(schema));
        #[derive(serde::Deserialize)]
        struct ArtifactIdentity {
            schema: String,
        }
        let parsed: contract_core::schema::TypedEnvelope<
            work_model::RecordEnvelope<ArtifactIdentity>,
            contract_core::schema::ErrorFields,
        > = serde_json::from_str(ok(&sealed)).unwrap();
        let contract_core::schema::TypedEnvelope::Ok { data } = parsed else {
            panic!("expected a sealed artifact");
        };
        assert_eq!(data.schema, schema);
        assert_eq!(data.value.record.schema, schema);
        if schema == "work-discussion" {
            let invalid_version = input.replace("\"version\": 1", "\"version\": 0");
            assert_ne!(input, invalid_version);
            let invalid = run_stdin(&["record", "validate", "--request", "-"], &invalid_version);
            assert!(ok(&invalid).contains("\"valid\": false"));
            assert!(ok(&invalid).contains("\"not_checked\""));
            assert_eq!(
                run_stdin(&["record", "seal", "--request", "-"], &invalid_version).code,
                1
            );
        }
    }
    let invalid = r#"{"record":{"schema":"work-source"}}"#;
    let result = run_stdin(&["record", "validate", "--request", "-"], invalid);
    assert!(ok(&result).contains("\"valid\": false"));
    assert!(ok(&result).contains("\"not_checked\""));
    assert_eq!(
        run_stdin(&["record", "seal", "--request", "-"], invalid).code,
        1
    );
    for flag in ["--kind", "--root", "--project-root", "--output", "--force"] {
        assert_eq!(
            run(&["record", "seal", "--request", "-", flag, "unused"]).code,
            2
        );
    }
}
