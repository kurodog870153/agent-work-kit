use super::{DISCUSSION, Dir, listed_ids, ok, reason};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;
use work_cli::Output;

fn run_binary(cwd: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_work"))
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    Output {
        code: u8::try_from(output.status.code().unwrap()).unwrap(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

#[test]
fn project_root_binary_resolves_relative_paths_and_isolates_storage_and_locks() {
    let dir = Dir::new("project-root");
    let name = "專案 root";
    let root = dir.project(name);
    let other = dir.project("other");
    let outer = dir.0.join(".work");
    fs::write(&outer, "parent sentinel").unwrap();

    ok(&run_binary(&dir.0, &["status", "--project-root", name], ""));
    let data = Path::new(&root).join(".work");
    assert!(!data.exists());
    ok(&run_binary(
        &dir.0,
        &[
            "discussion",
            "create",
            "--project-root",
            name,
            "--request",
            "-",
        ],
        DISCUSSION,
    ));
    assert!(data.join("records/discussion/disc-1/v0001.json").is_file());
    assert!(data.join("lock").is_file());
    assert!(!data.join("write.tmp").exists());
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    assert_eq!(fs::read(&outer).unwrap(), b"parent sentinel");

    let absolute_list = run_binary(&dir.0, &["discussion", "list", "--project-root", &root], "");
    assert_eq!(
        listed_ids(&absolute_list),
        [work_model::RecordId::parse("disc-1").unwrap()]
    );

    let holder = fs::OpenOptions::new()
        .write(true)
        .open(data.join("lock"))
        .unwrap();
    holder.lock().unwrap();
    let equivalent = format!("{name}/./");
    assert_eq!(
        reason(&run_binary(
            &dir.0,
            &["status", "--project-root", &equivalent],
            ""
        )),
        "locked"
    );
    let version = "records/discussion/disc-1/v0001.json";
    let other_project = Path::new(&other);
    let outside_store = other_project.join(version);
    let original = fs::read(data.join(version)).unwrap();
    fs::create_dir_all(outside_store.parent().unwrap()).unwrap();
    fs::write(&outside_store, &original).unwrap();
    fs::write(other_project.join("preview"), b"ordinary file").unwrap();
    assert!(
        listed_ids(&run_binary(
            &dir.0,
            &["discussion", "list", "--project-root", &other],
            "",
        ))
        .is_empty()
    );
    assert!(!other_project.join(".work").exists());
    let new_record = DISCUSSION.replace("disc-1", "disc-2");
    ok(&run_binary(
        &dir.0,
        &[
            "discussion",
            "create",
            "--project-root",
            &other,
            "--request",
            "-",
        ],
        &new_record,
    ));
    assert_eq!(
        listed_ids(&run_binary(
            &dir.0,
            &["discussion", "list", "--project-root", &other],
            "",
        )),
        [work_model::RecordId::parse("disc-2").unwrap()]
    );
    assert_eq!(fs::read(&outside_store).unwrap(), original);
    assert_eq!(
        fs::read(other_project.join("preview")).unwrap(),
        b"ordinary file"
    );
    assert!(!other_project.join("lock").exists());
    assert!(!other_project.join("records/discussion/disc-2").exists());
    assert!(
        other_project
            .join(".work/records/discussion/disc-2/v0001.json")
            .is_file()
    );
    drop(holder);
    ok(&run_binary(
        &dir.0,
        &["status", "--project-root", &equivalent],
        "",
    ));
    assert!(data.join("lock").is_file());

    fs::write(dir.0.join("ordinary-file"), "").unwrap();
    for invalid in [
        "",
        "missing",
        "ordinary-file",
        &format!("{name}/.work"),
        &format!("{name}/.work/./"),
    ] {
        let result = run_binary(&dir.0, &["status", "--project-root", invalid], "");
        assert_eq!(reason(&result), "invalid_request", "{invalid}");
    }
    assert!(!dir.0.join("missing").exists());
    assert!(!data.join(".work").exists());
}
