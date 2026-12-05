# `.toolschema.json` specification (v0.1, working draft)

Status: **draft**. It stays v0.1 and may change until at least two tools (vex and gmod) produce and
consume it in real runs. Meta-schema:
[`resources/schemas/toolschema-v0.1.schema.json`](../resources/schemas/toolschema-v0.1.schema.json)
(JSON Schema draft 2020-12), kept here until the spec has a home of its own.

## 1. What

`.toolschema.json` is a JSON manifest at the repository root that advertises what local developer
and agent tools (such as `vex`, `gmod` and `adr`) own in the repository: their folders, their
configuration files, and the read-only commands that print their reports.

Each tool keeps its own layout and data model, and registers one self-describing entry under
`tools.<name>`. A consumer (an agent, a CI gate, another tool) learns from that entry which
artifacts exist, which are committed and which are throwaway, how to run an emitter safely, which
exit codes still carry valid output, and which JSON Schema validates each payload.

## 2. Why

- **Discovery without a shared data model.** Call graphs, job scopes and decision records have
  different shapes. Advertising schemas avoids a lowest-common-denominator format.
- **Less guessing for agents.** Agents and gates read one manifest instead of crawling dotfolders
  and inferring formats.
- **No schema drift.** A tool can publish its schema as a command (`vex schema changes`), so the
  schema always matches the installed binary and the repository carries no copy to go stale.
- **Source of truth vs runtime state.** Committed files (`committed: true`) are separated from
  throwaway files and from live command output.

## 3. Manifest

### 3.1 Top level

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `version` | string | yes | Spec version: `"0.1"`. |
| `tools` | object | yes | Tool name to tool entry. |

Other top-level keys are allowed and are preserved by every producer.

### 3.2 `tools.<name>`

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `description` | string | yes | One line: the facts this tool owns. |
| `artifacts` | array | yes | At least one artifact. |
| `version` | string | no | Version of the tool that wrote the entry, so a consumer can spot an old one. |
| `root` | string | no | The tool's folder in the repository, if it has one (e.g. `".gmod"`). Omitted by tools that keep their state elsewhere (vex keeps its index in `~/.vex`). |

### 3.3 Artifact

Every artifact has `path`, `command`, or both (a command that also writes a known file).

| Field | Type | Required | Description |
| :--- | :--- | :--- | :--- |
| `kind` | string | yes | Open vocabulary naming the artifact's role, e.g. `changes`, `status`, `config`, `job_scope`, `decisions`. |
| `format` | string | yes | `json`, `toml`, `yaml`, `markdown`, ... |
| `description` | string | no | What it holds and when to read it. |
| `path` | string | one of | Repo-relative path or glob of a file artifact. |
| `committed` | boolean | with `path` | `true` if tracked in git, `false` if ephemeral or ignored. Required when `path` is present; meaningless for a command alone. |
| `command` | string | one of | Read-only command that prints the artifact on stdout. May contain `{param}` placeholders. See §5.3. |
| `params` | object | no | Placeholder name to `{"description": string, "default": string}`. |
| `exit_codes` | object | no | Exit code (as a string, `"0"`) to `{"meaning": string, "output": boolean}`. `output: true` means stdout still holds a valid artifact that matches its schema, even on a non-zero exit. |
| `schema` | string | no | Repo-relative path to the artifact's JSON Schema (draft 2020-12). |
| `schema_command` | string | no | Read-only command that prints the artifact's JSON Schema on stdout. Same execution rules as `command`. |

`schema` and `schema_command` are separate fields so a consumer never has to guess whether a
string is a path or a command.

## 4. Example

This is what `vex init` writes (abridged: vex lists every exit code).

~~~json
{
  "version": "0.1",
  "tools": {
    "vex": {
      "description": "Local code intelligence: symbols, call graph, and what a change touches and may break. The index lives in ~/.vex, not in the repository.",
      "version": "0.1.0",
      "artifacts": [
        {
          "kind": "changes",
          "description": "Changed symbols since {base}, the upstream callers they may break, each symbol's change shape, and the conditionals the change introduced.",
          "command": "vex changes --base {base} --json",
          "params": {
            "base": { "description": "the git ref the branch is compared against", "default": "origin/main" }
          },
          "format": "json",
          "schema_command": "vex schema changes",
          "exit_codes": {
            "0": { "meaning": "ok", "output": true },
            "2": { "meaning": "no index: run `vex init`; stdout holds an error document", "output": false },
            "3": { "meaning": "the index is behind the working tree; the artifact is still printed, with a freshness block", "output": true }
          }
        },
        {
          "kind": "status",
          "description": "What the index holds, the git HEAD it was built at, and whether it is behind the working tree.",
          "command": "vex status --json",
          "format": "json",
          "schema_command": "vex schema status",
          "exit_codes": {
            "0": { "meaning": "ok", "output": true },
            "2": { "meaning": "no index: run `vex init`; stdout holds an error document", "output": false }
          }
        }
      ]
    },
    "gmod": {
      "root": ".gmod",
      "description": "Planned jobs: their file scopes and red-to-green history",
      "artifacts": [
        {
          "kind": "plan",
          "path": ".gmod/plan.json",
          "format": "json",
          "committed": true
        }
      ]
    }
  }
}
~~~

(`vex status` reports staleness in its `freshness` field and exits 0; it never exits 3.)

## 5. Rules

### 5.1 Producers

1. **Own entry only.** A tool creates or changes only `tools.<its name>`, and `version` when the
   file has none. The text of every other tool's entry and of every other top-level value is kept
   exactly. The whitespace between keys may be rewritten.
2. **Create when missing.** A tool may create the file; it then writes `version` first.
3. **Never overwrite what it cannot read.** If the file is not valid JSON, or `tools` is not an
   object, or the tool's own entry cannot be read, the tool MUST leave the file unchanged and say
   why. It MUST NOT fail the rest of its work over it (vex reports `refused` and finishes `init`).
4. **Idempotent.** Re-running with nothing new changes no byte.
5. **Advertise only what exists.** No artifact for a feature the installed version does not have.

### 5.2 Indexers and watchers

Code indexers and file watchers SHOULD skip `.toolschema.json`: it is metadata, not code, and a
tool writing it would otherwise make every index look stale. (vex skips it.)

### 5.3 Consumers: running commands

`.toolschema.json` is committed, so a pull request can change it. Consumers MUST treat its commands
as untrusted input:

1. Split `command` and `schema_command` on whitespace. There is no quoting, so no argument
   contains a space.
2. Run a command only if its first word (`argv[0]`) equals the tool's name exactly.
3. Replace each `{param}` with exactly one argument: the caller's value or `params.<param>.default`.
   Refuse values that are empty, start with `-` (option injection) or contain whitespace.
4. Run the command directly (`execve`, `Command::new`), never through a shell.
5. Commands are read-only by contract; a consumer that cannot verify that should run them in a
   sandbox.

### 5.4 Consumers: reading output

1. Look up the exit code in `exit_codes`. If `output` is `true`, stdout is a valid artifact even
   on a non-zero exit (vex's exit 3: stale index, report still printed). If `false` or the code is
   not listed, treat stdout as diagnostic only.
2. Validate the artifact against `schema` or `schema_command` before relying on fields beyond the
   ones it needs. vex's schemas also describe its error document, so error output validates too.

## 6. Open questions

- A shared vocabulary for `kind`, once more than one tool emits the same role.
- Whether `params` needs types beyond strings.
- Where the spec and meta-schema live once a second tool adopts them.
