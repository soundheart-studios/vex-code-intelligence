//! `.toolschema.json`: the repo-root index of what local developer and
//! agent tools own (spec v0.1, a working draft). `vex init` creates it when
//! it is missing and keeps `tools.vex` up to date; every other key, and
//! every other tool's entry, keeps its exact text.
//!
//! vex keeps its index in `~/.vex`, not in the repository, so its entry has
//! no `root` and advertises command outputs, each with a JSON Schema that
//! `vex schema <kind>` prints.

use crate::agent::{
    AgentError, indent, json_string, nested_object, read_object, top_object, write_atomic,
};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::value::RawValue;
use std::path::{Path, PathBuf};

/// The manifest's file name, at the repository root.
pub const FILE: &str = ".toolschema.json";
/// The spec version vex writes.
pub const SPEC_VERSION: &str = "0.1";
const TOOL: &str = "vex";

/// The JSON Schemas `vex schema` prints: kind, schema.
const SCHEMAS: &[(&str, &str)] = &[
    (
        "changes",
        include_str!("../../../resources/schemas/changes.schema.json"),
    ),
    (
        "status",
        include_str!("../../../resources/schemas/status.schema.json"),
    ),
];

/// The meta-schema `.toolschema.json` itself follows (v0.1 draft).
pub const META_SCHEMA: &str =
    include_str!("../../../resources/schemas/toolschema-v0.1.schema.json");

/// The kinds `vex schema` knows.
pub fn kinds() -> Vec<&'static str> {
    SCHEMAS.iter().map(|s| s.0).collect()
}

/// The JSON Schema for `kind`'s `--json` output.
pub fn schema(kind: &str) -> Option<&'static str> {
    SCHEMAS.iter().find(|s| s.0 == kind).map(|s| s.1)
}

#[derive(Serialize)]
struct Entry {
    description: &'static str,
    version: &'static str,
    artifacts: Vec<Artifact>,
}

#[derive(Serialize)]
struct Artifact {
    kind: &'static str,
    description: &'static str,
    command: &'static str,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    params: IndexMap<&'static str, Param>,
    format: &'static str,
    schema_command: &'static str,
    exit_codes: IndexMap<&'static str, ExitCode>,
}

#[derive(Serialize)]
struct Param {
    description: &'static str,
    default: &'static str,
}

#[derive(Serialize)]
struct ExitCode {
    meaning: &'static str,
    output: bool,
}

/// What every vex query's exit code means; `stale` only for commands that
/// can exit 3.
fn exit_codes(stale: bool) -> IndexMap<&'static str, ExitCode> {
    let mut codes = IndexMap::new();
    let code = |meaning, output| ExitCode { meaning, output };
    codes.insert("0", code("ok", true));
    codes.insert(
        "1",
        code("usage error; stdout holds an error document", false),
    );
    codes.insert(
        "2",
        code(
            "no index: run `vex init`; stdout holds an error document",
            false,
        ),
    );
    if stale {
        codes.insert(
            "3",
            code(
                "the index is behind the working tree; the artifact is still printed, with a freshness block",
                true,
            ),
        );
    }
    codes.insert(
        "4",
        code("runtime error; stdout holds an error document", false),
    );
    codes
}

/// vex's entry under `tools`.
fn entry() -> Entry {
    let mut base = IndexMap::new();
    base.insert(
        "base",
        Param {
            description: "the git ref the branch is compared against",
            default: "origin/main",
        },
    );
    Entry {
        description: "Local code intelligence: symbols, call graph, and what a change touches and may break. The index lives in ~/.vex, not in the repository.",
        version: env!("CARGO_PKG_VERSION"),
        artifacts: vec![
            Artifact {
                kind: "changes",
                description: "Changed symbols since {base}, the upstream callers they may break with confidence, each symbol's change shape (added, removed, moved, body- or signature-edited), and the conditionals the change introduced.",
                command: "vex changes --base {base} --json",
                params: base,
                format: "json",
                schema_command: "vex schema changes",
                exit_codes: exit_codes(true),
            },
            Artifact {
                kind: "status",
                description: "What the index holds (files, symbols, edges, embedded chunks), the git HEAD it was built at, and whether it is behind the working tree.",
                command: "vex status --json",
                params: IndexMap::new(),
                format: "json",
                schema_command: "vex schema status",
                exit_codes: exit_codes(false),
            },
        ],
    }
}

/// What `install` did.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub path: PathBuf,
    /// `added` (the file was created), `updated`, `unchanged`, or
    /// `refused` (the file could not be edited safely and was left as it
    /// was; `reason` says why).
    pub action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Create `.toolschema.json` at `root`, or bring its `tools.vex` up to date.
/// Never fails: a file vex cannot edit safely is reported as `refused`.
pub fn install(root: &Path) -> Report {
    let path = root.join(FILE);
    match write(&path) {
        Ok(action) => Report {
            path,
            action,
            reason: None,
        },
        Err(e) => Report {
            path,
            action: "refused",
            reason: Some(e.to_string()),
        },
    }
}

fn write(path: &Path) -> Result<&'static str, AgentError> {
    let unparseable = |reason: String| AgentError::Unparseable {
        path: path.to_path_buf(),
        reason,
    };
    let entry = entry();
    let entry_text = serde_json::to_string_pretty(&entry).expect("entry serialises");
    let wanted: serde_json::Value = serde_json::from_str(&entry_text).expect("entry parses");
    let existing = read_object(path)?;
    let created = existing.is_none();
    let mut top = existing.unwrap_or_default();
    let mut tools: IndexMap<String, Box<RawValue>> = match top.get("tools") {
        None => IndexMap::new(),
        Some(raw) => serde_json::from_str(raw.get())
            .map_err(|e| unparseable(format!("tools is not an object ({e})")))?,
    };
    if let Some(raw) = tools.get(TOOL) {
        let current: serde_json::Value = serde_json::from_str(raw.get())
            .map_err(|e| unparseable(format!("unreadable tools.vex ({e})")))?;
        if current == wanted && top.contains_key("version") {
            return Ok("unchanged");
        }
    }
    if !top.contains_key("version") {
        // `version` leads, as the spec shows it.
        let version = RawValue::from_string(json_string(SPEC_VERSION)).expect("valid JSON");
        top.shift_insert(0, "version".to_string(), version);
    }
    tools.insert(
        TOOL.to_string(),
        RawValue::from_string(indent(&entry_text, "    ")).expect("valid JSON"),
    );
    top.insert("tools".to_string(), nested_object(&tools));
    write_atomic(path, &top_object(&top))?;
    Ok(if created { "added" } else { "updated" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vex-toolschema-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_missing_manifest_is_created_and_a_rerun_changes_nothing() {
        let root = scratch("new");
        assert_eq!(install(&root).action, "added");
        let text = std::fs::read_to_string(root.join(FILE)).unwrap();
        assert!(text.starts_with("{\n  \"version\": \"0.1\",\n  \"tools\": {\n    \"vex\": {"));
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            doc["tools"]["vex"]["artifacts"][0]["schema_command"],
            "vex schema changes"
        );
        assert_eq!(install(&root).action, "unchanged");
        assert_eq!(std::fs::read_to_string(root.join(FILE)).unwrap(), text);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn other_tools_keep_their_exact_text() {
        let root = scratch("siblings");
        let gmod = "{\"root\": \".gmod\",   \"description\": \"jobs\", \"artifacts\": []}";
        std::fs::write(
            root.join(FILE),
            format!(
                "{{\"version\": \"0.1\", \"x-note\": [1,2],\n \"tools\": {{\"gmod\": {gmod}, \"vex\": {{\"description\": \"old\", \"artifacts\": []}}}}}}"
            ),
        )
        .unwrap();
        assert_eq!(install(&root).action, "updated");
        let text = std::fs::read_to_string(root.join(FILE)).unwrap();
        assert!(text.contains(&format!("\"gmod\": {gmod}")), "{text}");
        assert!(text.contains("\"x-note\": [1,2]"), "{text}");
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["tools"]["vex"]["version"], env!("CARGO_PKG_VERSION"));
        // gmod stays first: an entry is replaced where it stands.
        let keys: Vec<&String> = doc["tools"].as_object().unwrap().keys().collect();
        assert_eq!(keys.len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_vex_cannot_edit_is_refused_untouched() {
        let root = scratch("bad");
        for bad in ["not json", "{\"tools\": [1]}"] {
            std::fs::write(root.join(FILE), bad).unwrap();
            let r = install(&root);
            assert_eq!(r.action, "refused");
            assert!(r.reason.is_some());
            assert_eq!(std::fs::read_to_string(root.join(FILE)).unwrap(), bad);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_schema_and_the_entry_parse() {
        for kind in kinds() {
            let s: serde_json::Value = serde_json::from_str(schema(kind).unwrap()).unwrap();
            assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
        }
        let _: serde_json::Value = serde_json::from_str(META_SCHEMA).unwrap();
        for a in entry().artifacts {
            let kind = a.schema_command.strip_prefix("vex schema ").unwrap();
            assert!(schema(kind).is_some(), "{kind}");
            assert!(a.command.starts_with("vex "));
        }
    }
}
