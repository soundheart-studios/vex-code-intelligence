# Change exposure: spec

Status: **draft, not started** (2026-12-05). Pick up from "Build order".

## Goal

For a branch's diff, vex reports the **structural facts** of what the change touches, and
**where its call graph is blind**, for every changed symbol. It does not decide policy, merge
gates or overall risk. Whoever consumes the output (a CI step, a reviewer, an agent) combines
these facts with its own signals.

The primary reader is an **agent**: people will usually ask an agent to explain the output, so the
JSON must explain itself (every flag carries a reason; anything vex cannot decide says `unknown`).
A short markdown rendering serves a PR comment.

## The four questions, per changed symbol

1. **Boundary:** did the signature or public contract change, was the symbol deleted, or was only
   the body edited?
2. **Ripple:** how many callers depend on it, how deep, across how many modules, and does the
   chain reach an entry point (HTTP route, CLI command, worker, `main`, public export)?
3. **Test reach:** does any test reach it through the call graph?
4. **Blind spots and tags:** is the symbol or file somewhere the call graph cannot see (dynamic
   dispatch, reflection, config, SQL, IaC, weakly supported language), and which repo-defined
   sensitivity tags (auth, money, migrations, infra…) apply?

### Non-goals

- No merge gates, approval tiers or reviewer routing.
- No process signals (retries, out-of-scope edits, new dependencies).
- No single opaque risk number for the branch; a per-symbol reach score plus reasons, and a
  rollup that is a max, not a sum.

## Where it starts from (as of 127852d)

`crates/vex-app/src/changes.rs` (`vex changes`, MCP `detect_changes`) already has:

- Changed files and lines from `git diff` against `--base`, or the staged tree.
- `symbol_shapes`: per changed symbol `added | removed | moved | body-edited | signature-edited`,
  when a base is given.
- `detect_changes`: changed symbols, upstream callers by BFS (`graph::bfs`, `DEFAULT_MAX_DEPTH = 2`,
  `AFFECTED_CAP = 30`), confidence per hit, and a crude `risk_level` (`low` if no callers,
  `medium` if ≤ 3 callers at confidence ≥ 0.7, else `high`).

Limits found:

- "Signature" is the symbol's **first line only**; a multi-line signature edit reads as
  `body-edited`.
- No notion of public/exported, entry point (only Bash extraction emits kind `entrypoint`), or
  test file/symbol.
- Calls are stored by callee **name** (`calls` table) and resolved at query time, so common names
  inflate fan-in; confidence is the guard.

Key design consequence: because resolution happens at query time, questions 1–4 can mostly be
answered **at query time from the existing index**: no schema change (`SCHEMA_VERSION = 1`
stays), no extraction change, no golden re-baseline. Only full entry-point detection needs new
extraction.

## Output

An additive `exposure` block in `vex changes --json` / `detect_changes` (stays `"schema": 1`;
fields are added, none removed). Existing `risk_level` stays for compatibility; mark it
deprecated in the tool description.

```jsonc
"exposure": {
  "rollup": {
    "max_reach": 0.82,               // max of per-symbol reach, not a sum
    "top": ["pkg.auth.verify_token", "..."],   // up to 3 symbols to look at first
    "blind_spot_files": 2,
    "stranded_callers": 5,
    "unknowns": ["entry_reach: 3 symbols (no detector for kotlin)"]
  },
  "symbols": [
    {
      "symbol": "pkg.auth.verify_token",
      "file": "src/auth/token.py",
      "language": "python",
      "graph_quality": "strong",     // strong | untuned | known-gaps (from docs/grammars.md)
      "shape": "signature-edited",   // from symbol_shapes; "unknown" without a base
      "boundary": {
        "public": "yes|no|unknown",
        "deleted": false,
        "signature_changed": true,
        "stranded_callers": [        // callers of a changed signature/deleted symbol not touched by the diff
          {"symbol": "pkg.api.login", "file": "src/api/login.py", "confidence": 0.9}
        ]
      },
      "ripple": {
        "callers_high": 12,          // confidence >= 0.7
        "callers_low": 4,
        "max_depth": 3,
        "modules_crossed": 4,
        "entry_reach": "yes|no|unknown",
        "entry_points": ["pkg.api.routes.login"],
        "truncated": false           // BFS or cap cut short
      },
      "tests": {
        "reach": "yes|no|unknown",
        "nearest": [{"symbol": "tests.test_auth.test_expired", "depth": 1}]
      },
      "blind": [
        {"kind": "low-confidence-calls", "why": "3 of 7 calls out of this symbol resolved below 0.7"}
      ],
      "tags": [
        {"tag": "auth", "why": "path src/auth/** (rule auth-paths)"}
      ],
      "reach_score": 0.82,
      "reasons": [
        "signature changed with 5 callers not updated in this branch",
        "reaches entry point pkg.api.routes.login",
        "no test reaches it",
        "tagged auth"
      ]
    }
  ],
  "files": [
    // changed files with no symbols: SQL, YAML, Terraform, etc.
    {"file": "migrations/0042_add_index.sql", "blind": [{"kind": "no-symbols", "why": "indexed as line chunks; call graph cannot see it"}], "tags": [{"tag": "migrations", "why": "path migrations/**"}]}
  ],
  "note": "facts, not a verdict; 'unknown' is not 'safe'"
}
```

Rules:

- **`unknown` is a value.** If vex has no detector for a language (entry points, test markers,
  visibility), it says `unknown`, never `no`/`false`.
- **Every flag has a `why`.** `reasons` is a human-readable list ordered by weight; an agent can
  quote it.
- **Report truncation.** If a cap or depth limit cut the BFS short, say so.

### Reach score

Per symbol, in `[0, 1]`, deterministic and documented, explainable from `reasons`. First cut
(tune later against real PRs):

```
base   = saturating(callers_high, k=10) * 0.4
       + saturating(modules_crossed, k=4) * 0.2
       + entry_reach (yes 0.2, unknown 0.1, no 0)
boost  = +0.2 if stranded_callers > 0 (or deleted with callers)
       + 0.1 if signature_changed or public == yes
untest = * 1.25 if tests.reach == no ; * 1.1 if unknown
score  = min(1, (base + boost) * untest)
```

Tags and blind spots do **not** feed the score (it measures reach only); they are reported next to
it so a zero-reach migration is not read as safe. Weights live in one constant table in code.

## Pieces

### P1: Test reach

- Classify a file as test at query time by path/name: `tests/`, `test/`, `__tests__/`, `spec/`,
  `*_test.go`, `test_*.py`, `*_test.py`, `*.test.{ts,tsx,js}`, `*.spec.{ts,tsx,js}`,
  `*Test.java`, `*Tests.cs`, `*_spec.rb`, … (one table, per language).
- Rust inline tests: symbols inside `mod tests` / `#[cfg(test)]` modules; detect by qualified
  name segment `tests` as a first pass.
- Walk upstream from each changed symbol (deeper than the ripple BFS, e.g. depth 4) and stop at
  the first test caller; record nearest test symbols. Callers recorded as `file:<path>` (top-level
  code, e.g. JS `describe` blocks) count when the path is a test file.
- Overridable via tag rules (P4: a `test` tag).
- **Check first:** confirm test files are indexed like other code (the call-name stoplist in
  `index.rs` drops `describe`/`it`/`test` as *callee* names, which is fine, but verify nothing
  excludes test paths).

### P2: Blind spots

Flags, each with `why`:

- `no-symbols`: changed file has no symbols (Markdown/YAML/TOML/SQL/HCL chunks, unknown
  extensions).
- `low-confidence-calls`: share of calls into/out of the symbol resolved below 0.7, or not
  resolved at all.
- `weak-language`: language listed as untuned or with known gaps (C#, JavaScript, Kotlin, PHP,
  Ruby today; take from `docs/grammars.md`).
- `dynamic`: optional later: symbol body uses reflection/dynamic dispatch markers per language
  (`getattr`, `eval`, `reflect.`, `Class.forName`, `send(`…). Start without it.

### P3: Ripple extensions + stranded callers

- `modules_crossed`: distinct module prefixes among callers (directory of the file, or the first
  N path parts; make N a constant, crate/package roots where detectable).
- `stranded_callers`: for `signature-edited` and `removed` symbols, callers whose lines are
  **not** in the branch's changed-line map. This is the single most useful fact.
- Split caller counts into high/low confidence.

### P4: Tag rules

- Repo-owned file `.vex/tags.toml` (committed). Example:

```toml
[[rule]]
id = "auth-paths"
tag = "auth"
paths = ["src/auth/**", "**/middleware/auth*"]

[[rule]]
id = "money"
tag = "money"
symbols = ["*.charge*", "*.refund*", "*Payment*"]

[[rule]]
id = "migrations"
tag = "migrations"
paths = ["migrations/**", "**/*.sql"]

[[rule]]
id = "test-override"
tag = "test"           # reserved: marks files as tests for P1
paths = ["qa/**"]
```

- Globs for paths, simple wildcards for qualified names. Applied to changed files and symbols
  only. Missing file = no tags, no error. Bad file = clear error naming the rule.

### P5: Better signature detection

- Signature = from symbol start up to the start of its body (tree-sitter `body` field where the
  grammar has one; else first line as today). Lives in `changes.rs` only; extraction is unchanged.

### P6: Entry points and visibility

- **v0, query time (2–3 days):** `main`/`Main`; files under `cmd/`, `bin/`, `scripts/`;
  route/handler path conventions (`routes/`, `handlers/`, `controllers/`, `api/`); Bash
  `entrypoint` kind; symbols with zero in-repo callers that are public by name convention
  (Go capitalised, Python no leading `_`). Anything else → `unknown`. Visibility from simple
  source checks on the signature (`pub`, `export`, `public`).
- **v1, extraction (1–3 days per language):** route decorators/registrations (Flask/FastAPI,
  Express, Spring, net/http, axum…), CLI framework commands, `pub`/`export`. Requires golden
  re-baseline (`golden/REVISION`) per language. Order: TypeScript, Go, Rust, Python, Java.

### P7: Surfaces

- CLI: `vex changes --base REF [--json]`; new `--format md` renders the rollup, top 3 symbols with
  reasons, blind-spot files, and unknowns (a short PR-comment-sized block).
- MCP: `detect_changes` returns the same `exposure`; update its description in
  `crates/vex-mcp/src/tools.json`.
- Skill: add `resources/vex-code-context/references/exposure.md` teaching agents to read it:
  stranded callers outweigh caller count; `unknown` is not safe; zero reach plus a tag is still
  worth a look; blind-spot files need a human or a different tool; quote `reasons`.
- Branch use: works today with `--base origin/main`. An optional `vex hook install --pre-push`
  that prints the md summary (never blocks) can come later.

## Build order and effort

| # | Piece | Effort (focused days) | Notes |
|---|---|---|---|
| 0 | Verify test files are indexed; fixture repo with tests, a migration, a multi-line signature | 0.5 | Unblocks the rest |
| 1 | P1 Test reach | 1–2 | |
| 2 | P2 Blind spots (without `dynamic`) | 1–2 | |
| 3 | P3 Modules crossed + stranded callers | 1–2 | |
| 4 | P5 Signature detection | 1–2 | |
| 5 | P4 Tag rules | 1–2 | |
| 6 | Output block, reach score, P7 surfaces | 2–3 | |
| 7 | P6 v0 entry points | 2–3 | |
| 8 | P6 v1 per-language extraction | 1–3 per language | ~2–3 weeks for top five |

Steps 0–7: about **2 weeks**. With step 8 for five languages: about **4–5 weeks**.

## Testing

- Fixture repos under `tests/fixtures/` (small, multi-language) with a known expected `exposure`
  JSON, checked byte for byte like other contract tests.
- Cases: body-only edit with many callers; signature edit with all callers updated (no stranded);
  signature edit with stranded callers; deletion; SQL-only change (zero reach, blind + tag);
  symbol reached only by tests; symbol reached by nothing; weak-language symbol; truncated BFS.
- Existing golden parity must stay green through steps 0–7 (no extraction change).
- Performance: a 200-file branch on a large repo stays within a few seconds; caps reported.

## Risks

- **Reach is not comparable across languages.** Graph quality differs; always ship
  `graph_quality` next to the score.
- **Name-based resolution inflates fan-in** for common names; count high-confidence callers in
  the score, show low-confidence separately.
- **Path-based test detection misses unusual layouts**; the tag-rule override covers it.
- **Score weights are guesses** until checked against real PRs where review caught something.
  Collect a handful before tuning.

## Open questions

1. Module boundary: directory depth constant, or detect package roots (Cargo.toml, package.json,
   go.mod, pyproject)? Package roots are better; cost is small.
2. Should `.vex/tags.toml` also allow marking paths as entry points, as a stopgap before P6 v1?
3. Test-reach depth: fixed (4) or configurable?
4. Deprecate `risk_level` now or keep it indefinitely?
5. Should the no-MCP install mode (separate ask) land first, so the skill's exposure guidance is
   written once for both CLI and MCP?
