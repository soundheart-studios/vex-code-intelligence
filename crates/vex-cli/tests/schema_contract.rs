//! `vex schema <kind>` is the contract for `--json`: real `vex changes`
//! and `vex status` output, in every state they can be in (clean, edited,
//! stale, against a base, staged, no index), validates against the schema
//! the binary itself prints. And the `.toolschema.json` that `vex init`
//! writes validates against the v0.1 meta-schema, with every command it
//! advertises running and every schema it names resolving.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use vex_test_support::TestHome;
use vex_test_support::jsonschema::validate;

struct Env {
    home: TestHome,
    root: PathBuf,
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::write(dest, std::fs::read(entry.path()).unwrap()).unwrap();
        }
    }
}

impl Env {
    /// The qa fixture plus the graph overlay, committed and indexed.
    fn new() -> Env {
        let home = TestHome::new();
        let root = home.vex_home().join("qa");
        std::fs::create_dir_all(&root).unwrap();
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        copy_tree(&manifest.join("../../tests/fixtures/repos/qa/base"), &root);
        copy_tree(
            &manifest.join("../vex-app/tests/fixtures/graph/overlay"),
            &root,
        );
        let root = vex_app::relpath::canonicalize(&root).unwrap();
        let env = Env { home, root };
        env.git(&["init", "-q", "-b", "main"]);
        env.git(&["add", "-A"]);
        env.git(&["commit", "-q", "-m", "base"]);
        let (code, out) = env.vex(&env.root, &["init"]);
        assert_eq!(code, 0, "vex init: {out}");
        env
    }

    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(&self.root)
            .args(["-c", "user.name=t", "-c", "user.email=t@localhost"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    /// `vex <args>` in `cwd`: exit code and stdout.
    fn vex(&self, cwd: &Path, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_vex"))
            .args(args)
            .current_dir(cwd)
            .env("VEX_EMBED_BACKEND", "none")
            .env("VEX_DAEMON_AUTOSTART", "never")
            .env("VEX_HOME", self.home.vex_home().join("vexhome"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).unwrap(),
        )
    }

    /// The schema `vex schema <kind>` prints.
    fn schema(&self, kind: &str) -> Value {
        let (code, out) = self.vex(&self.root, &["schema", kind]);
        assert_eq!(code, 0, "vex schema {kind}");
        serde_json::from_str(&out).unwrap()
    }

    /// Run `vex <args>` in `cwd`, check its exit code and its output
    /// against `schema`, and return the output.
    fn valid(&self, cwd: &Path, schema: &Value, args: &[&str], code: i32) -> Value {
        let (got, out) = self.vex(cwd, args);
        assert_eq!(got, code, "exit code of vex {args:?}: {out}");
        let doc: Value = serde_json::from_str(&out)
            .unwrap_or_else(|e| panic!("vex {args:?} is not JSON ({e}): {out}"));
        let errors = validate(schema, &doc);
        assert!(
            errors.is_empty(),
            "vex {args:?} breaks its schema:\n{}\n{out}",
            errors.join("\n")
        );
        doc
    }

    fn edit_hub(&self) {
        let hub = self.root.join("graphpkg/hub.py");
        let text = std::fs::read_to_string(&hub).unwrap();
        let text = text.replace(
            "def hub(x):\n    \"\"\"The shared helper.\"\"\"\n    return x",
            "def hub(x, y=0):\n    \"\"\"The shared helper.\"\"\"\n    if y:\n        return y\n    return x",
        );
        std::fs::write(hub, text).unwrap();
    }
}

#[test]
fn changes_and_status_output_match_their_schemas() {
    let env = Env::new();
    let changes = env.schema("changes");
    let status = env.schema("status");
    let root = env.root.clone();

    // Clean.
    let doc = env.valid(&root, &status, &["status", "--json"], 0);
    assert_eq!(doc["freshness"]["stale"], false);
    let doc = env.valid(&root, &changes, &["changes", "--json"], 0);
    assert!(doc["summary"].is_string());

    // Edited, before the index catches up: stale, still a report.
    env.edit_hub();
    env.valid(&root, &status, &["status", "--json"], 0);
    let doc = env.valid(&root, &changes, &["changes", "--json"], 3);
    assert_eq!(doc["freshness"]["index_stale"], true);

    // Caught up: callers, and against a base, shapes and constructs.
    assert_eq!(env.vex(&root, &["sync", "--wait"]).0, 0);
    let doc = env.valid(&root, &changes, &["changes", "--json"], 0);
    assert!(!doc["affected"].as_array().unwrap().is_empty(), "{doc}");
    let doc = env.valid(&root, &changes, &["changes", "--base", "HEAD", "--json"], 0);
    assert!(
        !doc["symbol_shapes"].as_array().unwrap().is_empty(),
        "{doc}"
    );
    assert!(!doc["constructs"].as_array().unwrap().is_empty(), "{doc}");
    let doc = env.valid(
        &root,
        &changes,
        &["changes", "--base", "no-such-ref", "--json"],
        0,
    );
    assert!(doc["shape_abstention"].is_string(), "{doc}");

    // Staged.
    env.git(&["add", "-A"]);
    let doc = env.valid(&root, &changes, &["changes", "--staged", "--json"], 0);
    assert!(!doc["changed"].as_array().unwrap().is_empty(), "{doc}");

    // No index: an error document, which the schemas admit too.
    let elsewhere = env.home.vex_home().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let doc = env.valid(&elsewhere, &status, &["status", "--json"], 2);
    assert_eq!(doc["error"], "no_index");
    env.valid(&elsewhere, &changes, &["changes", "--json"], 2);
}

#[test]
fn init_advertises_vex_in_toolschema_json() {
    let env = Env::new();
    let text = std::fs::read_to_string(env.root.join(".toolschema.json")).unwrap();
    let manifest: Value = serde_json::from_str(&text).unwrap();
    let meta: Value = serde_json::from_str(vex_app::toolschema::META_SCHEMA).unwrap();
    let errors = validate(&meta, &manifest);
    assert!(errors.is_empty(), "{}\n{text}", errors.join("\n"));

    // The meta-schema holds the spec's conditional rules.
    let bad = serde_json::json!({"version": "0.1", "tools": {"t": {"description": "d", "artifacts": [
        {"kind": "config", "path": ".t/a.toml", "format": "toml"}
    ]}}});
    assert!(!validate(&meta, &bad).is_empty(), "path without committed");
    let empty = serde_json::json!({"version": "0.1", "tools": {"t": {"description": "d", "artifacts": []}}});
    assert!(!validate(&meta, &empty).is_empty(), "no artifacts");

    // Indexing skips it, so writing it leaves the index fresh.
    let (_, out) = env.vex(&env.root, &["status", "--json"]);
    let status: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(status["freshness"]["stale"], false, "{out}");

    // Every advertised command and schema runs as written: argv[0] is the
    // tool, no shell needed, placeholders filled from their defaults.
    let vex = &manifest["tools"]["vex"];
    assert_eq!(vex["version"], env!("CARGO_PKG_VERSION"));
    for artifact in vex["artifacts"].as_array().unwrap() {
        let mut command = artifact["command"].as_str().unwrap().to_string();
        if let Some(params) = artifact["params"].as_object() {
            for (name, p) in params {
                let default = match p["default"].as_str().unwrap() {
                    // The fixture has no remote; its branch stands in.
                    "origin/main" => "main",
                    d => d,
                };
                command = command.replace(&format!("{{{name}}}"), default);
            }
        }
        let argv: Vec<&str> = command.split_whitespace().collect();
        assert_eq!(argv[0], "vex");
        let schema_argv: Vec<&str> = artifact["schema_command"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(schema_argv[..2], ["vex", "schema"]);
        let schema = env.schema(schema_argv[2]);
        let (code, out) = env.vex(&env.root, &argv[1..]);
        assert!(
            artifact["exit_codes"][code.to_string()]["output"] == true,
            "{command} exited {code}: {out}"
        );
        let doc: Value = serde_json::from_str(&out).unwrap();
        let errors = validate(&schema, &doc);
        assert!(errors.is_empty(), "{command}: {}", errors.join("\n"));
    }

    // A re-run changes nothing.
    assert_eq!(env.vex(&env.root, &["init"]).0, 0);
    assert_eq!(
        std::fs::read_to_string(env.root.join(".toolschema.json")).unwrap(),
        text
    );
}

#[test]
fn the_spec_example_follows_the_meta_schema() {
    let spec = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/toolschema-spec.md"),
    )
    .unwrap();
    let start = spec.find("~~~json\n").expect("the spec has an example") + "~~~json\n".len();
    let end = start + spec[start..].find("~~~").unwrap();
    let example: Value = serde_json::from_str(&spec[start..end]).unwrap();
    let meta: Value = serde_json::from_str(vex_app::toolschema::META_SCHEMA).unwrap();
    let errors = validate(&meta, &example);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
