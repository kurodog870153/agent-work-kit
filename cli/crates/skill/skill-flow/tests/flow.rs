//! Flow behaviour and contract consistency tests (in-memory store, no files).

use std::collections::BTreeMap;

use skill_feature::{DirEntry, SourceContent, SourceStore};
use skill_flow::{discover, into_request, resolve, switch, validate};
use skill_model::{
    RESOLVE_REQUEST, Reason, RequestDto, SelectionDto, SkillError, SourceId, SourceRef, SourceRoot,
};

#[derive(Default)]
struct Store(BTreeMap<(String, String), String>);

impl Store {
    fn put(&mut self, root: &str, path: &str, text: &str) {
        self.0
            .insert((root.to_owned(), path.to_owned()), text.to_owned());
    }
}

fn key(root: &SourceRoot) -> String {
    match root {
        SourceRoot::Shared => "@shared".to_owned(),
        SourceRoot::Skill(name) => name.clone(),
    }
}

impl SourceStore for Store {
    fn skills(&self) -> Result<Vec<String>, SkillError> {
        Ok(vec!["work".to_owned()])
    }

    fn read(&self, source: &SourceRef) -> Result<SourceContent, SkillError> {
        let at = (key(&source.root), source.path.clone());
        let text = self
            .0
            .get(&at)
            .ok_or_else(|| SkillError::new(Reason::Unreadable, "missing"))?;
        Ok(SourceContent {
            id: SourceId::new(format!("{}/{}", at.0, at.1)),
            text: text.clone(),
        })
    }

    fn entries(&self, root: &SourceRoot, dir: &str) -> Result<Vec<DirEntry>, SkillError> {
        let root = key(root);
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut found: BTreeMap<String, bool> = BTreeMap::new();
        for (owner, path) in self.0.keys() {
            if *owner != root {
                continue;
            }
            if let Some(rest) = path.strip_prefix(&prefix) {
                match rest.split_once('/') {
                    Some((head, _)) => {
                        found.insert(head.to_owned(), true);
                    }
                    None => {
                        found.entry(rest.to_owned()).or_insert(false);
                    }
                }
            }
        }
        Ok(found
            .into_iter()
            .map(|(name, is_dir)| DirEntry { name, is_dir })
            .collect())
    }
}

fn node(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: 適用時使用。\nmetadata:\n  tags:\n    - capability\n---\n\n- [Required] 遵守。\n"
    )
}

fn store() -> Store {
    let mut store = Store::default();
    store.put("@shared", "bootstrap.md", "- [Required] 解析入口。\n");
    store.put("work", "instructions/instructions.md", &node("根"));
    store.put("work", "instructions/task/instructions.md", &node("任務"));
    store.put(
        "work",
        "instructions/execute/instructions.md",
        &node("執行"),
    );
    store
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
fn wrong_request_schemas_are_rejected_by_the_flow() {
    let mut wrong = dto(&[""]);
    wrong.schema = "other".to_owned();
    assert_eq!(
        into_request(wrong).unwrap_err().reason,
        Reason::InvalidRequest
    );
}

#[test]
fn use_cases_report_children_sources_switches_and_validation() {
    let store = store();
    let found = discover(&store, "work", "").unwrap();
    let nodes: Vec<_> = found
        .children
        .iter()
        .map(|child| child.node.as_str())
        .collect();
    assert_eq!(nodes, ["execute", "task"]);

    let resolved = resolve(&store, dto(&["task"])).unwrap();
    assert_eq!(resolved.sources.len(), 3);
    assert_eq!(resolved.sources[0].kind, "bootstrap");

    let report = validate(&store).unwrap();
    assert!(report.valid, "{:?}", report.failures);
}

#[test]
fn an_invalid_next_set_rejects_the_switch() {
    let mut broken = store();
    broken.put("work", "instructions/execute/instructions.md", "broken");
    let error = switch(&broken, dto(&["task"]), dto(&["execute"])).unwrap_err();
    assert_eq!(error.reason, Reason::MissingFrontmatter);
    assert_eq!(error.reason.code(), "missing_frontmatter");
}

#[test]
fn invalid_old_sources_are_reported_as_a_full_context_reset() {
    let mut store = store();
    store.put("work", "instructions/task/instructions.md", "broken");
    let switched = switch(&store, dto(&["task"]), dto(&["execute"])).unwrap();
    assert!(switched.reset && switched.reused.is_empty() && switched.dropped.is_empty());
    let reason = switched.reset_reason.unwrap();
    assert_eq!(reason.common.reason, "missing_frontmatter");
    assert_eq!(reason.scope.as_deref(), Some("branch"));
    assert_eq!(reason.selection.as_deref(), Some("work"));
    assert_eq!(
        reason.source.as_deref(),
        Some("skill(work):instructions/task/instructions.md")
    );
    assert_eq!(
        switched.added,
        [
            "shared:bootstrap.md",
            "skill(work):instructions/instructions.md",
            "skill(work):instructions/execute/instructions.md"
        ]
    );
    let mut wrong = dto(&["task"]);
    wrong.schema = "wrong-schema".to_owned();
    assert_eq!(
        switch(&store, wrong, dto(&["execute"])).unwrap_err().reason,
        Reason::InvalidRequest
    );
}

#[test]
fn independent_technical_dimensions_and_references_survive_phase_switch() {
    let mut store = store();
    let language = format!(
        "{}\n## References\n\n| Reference | Load condition |\n| --- | --- |\n| extra.md | When applicable |\n",
        node("語言")
    );
    store.put(
        "work",
        "instructions/technical/instructions.md",
        &node("技術"),
    );
    store.put(
        "work",
        "instructions/technical/language/instructions.md",
        &language,
    );
    store.put(
        "work",
        "instructions/technical/language/references/extra.md",
        &node("補充"),
    );
    store.put(
        "work",
        "instructions/technical/domain/instructions.md",
        &node("領域"),
    );
    let mut active = dto(&["task", "technical/language", "technical/domain"]);
    active.selections[0]
        .references
        .push(skill_model::ReferenceDto {
            node: "technical/language".to_owned(),
            name: "extra.md".to_owned(),
        });

    let resolved = resolve(&store, active.clone()).unwrap();
    let sources: Vec<_> = resolved.sources.iter().map(|s| s.source.as_str()).collect();
    assert_eq!(
        sources,
        [
            "shared:bootstrap.md",
            "skill(work):instructions/instructions.md",
            "skill(work):instructions/task/instructions.md",
            "skill(work):instructions/technical/instructions.md",
            "skill(work):instructions/technical/language/instructions.md",
            "skill(work):instructions/technical/domain/instructions.md",
            "skill(work):instructions/technical/language/references/extra.md",
        ]
    );

    let found = discover(&store, "work", "execute").unwrap();
    assert!(found.children.is_empty() && found.failures.is_empty());
    let mut next = active.clone();
    next.selections[0].nodes[0] = "execute".to_owned();
    let switched = switch(&store, active, next.clone()).unwrap();
    assert!(!switched.reset);
    assert_eq!(
        switched.reused,
        [
            "shared:bootstrap.md",
            "skill(work):instructions/instructions.md",
            "skill(work):instructions/technical/instructions.md",
            "skill(work):instructions/technical/language/instructions.md",
            "skill(work):instructions/technical/domain/instructions.md",
            "skill(work):instructions/technical/language/references/extra.md",
        ]
    );
    assert_eq!(
        switched.added,
        ["skill(work):instructions/execute/instructions.md"]
    );
    assert_eq!(
        switched.dropped,
        ["skill(work):instructions/task/instructions.md"]
    );
    let changed_scope = switch(&store, next, dto(&["execute"])).unwrap();
    assert!(!changed_scope.reset);
    assert!(changed_scope.added.is_empty());
    assert_eq!(
        changed_scope.dropped,
        [
            "skill(work):instructions/technical/instructions.md",
            "skill(work):instructions/technical/language/instructions.md",
            "skill(work):instructions/technical/domain/instructions.md",
            "skill(work):instructions/technical/language/references/extra.md",
        ]
    );
}

#[test]
fn full_validation_rejects_references_outside_the_instruction_tree() {
    let mut store = store();
    store.put("work", "references/stray.md", &node("補充"));
    let report = validate(&store).unwrap();
    assert!(!report.valid);
    assert!(
        report
            .failures
            .iter()
            .any(|error| error.common.reason == Reason::BoundaryViolation.code())
    );
}
