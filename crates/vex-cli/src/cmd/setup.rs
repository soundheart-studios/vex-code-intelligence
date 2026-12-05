//! `vex init` at a terminal: ask which agent harness to wire to vex
//! (without `--agent`), instead of leaving it to a flag the person has to
//! know, and when a long embed is ahead, when to run it.

use std::io::{BufRead, IsTerminal, Write};
use vex_app::agent::{Agent, Via};
use vex_app::project::{EmbedChoice, EmbedEstimate};

/// Embeds expected to take less than this run without asking.
pub const ASK_EMBED_OVER: std::time::Duration = std::time::Duration::from_secs(120);

/// The embed menu, in order: (choice, label, what it means).
const EMBED_CHOICES: [(EmbedChoice, &str, &str); 3] = [
    (
        EmbedChoice::Now,
        "Now",
        "search is fully ready when this finishes",
    ),
    (
        EmbedChoice::Background,
        "In the background",
        "keyword search works now; meaning-based results fill in as the daemon catches up",
    ),
    (EmbedChoice::Later, "Later", "run `vex embed` when you like"),
];

/// The menu, in order: (label, agents).
const CHOICES: [(&str, &[Agent]); 4] = [
    ("Claude Code", &[Agent::Claude]),
    ("Codex", &[Agent::Codex]),
    ("Both", &[Agent::Claude, Agent::Codex]),
    ("Neither", &[]),
];

/// Whether to ask: a person at a terminal, no `--json`, no `--agent`, and
/// a harness on this machine not yet wired to vex in this project.
pub fn should_ask(json: bool, agents: &[Agent], root: Option<&std::path::Path>) -> bool {
    !json
        && agents.is_empty()
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
        && unwired(&wired(root), on_path("claude"), on_path("codex"))
}

/// How `agent` already reaches vex in the project, if it is wired.
pub fn mode(root: Option<&std::path::Path>, agent: Agent) -> Option<Via> {
    root.and_then(|r| vex_app::agent::mode(r, agent))
}

/// The second menu, in order: (choice, label, what it means).
const VIA_CHOICES: [(Via, &str, &str); 2] = [
    (
        Via::Mcp,
        "MCP tools",
        "the harness starts `vex mcp`; the agent calls vex as tools",
    ),
    (
        Via::Cli,
        "Command line",
        "no MCP server; the agent runs `vex` commands in its shell",
    ),
];

/// A reply to the via menu: a number, a name, or empty for MCP.
pub(crate) fn parse_via_choice(reply: &str) -> Option<Via> {
    match reply.trim().to_ascii_lowercase().as_str() {
        "" | "1" | "mcp" | "tools" => Some(Via::Mcp),
        "2" | "cli" | "command line" | "shell" => Some(Via::Cli),
        _ => None,
    }
}

/// Ask how the chosen agents reach vex; MCP on end of input or after three
/// replies that are not on the menu.
pub fn ask_via() -> Via {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "How should it reach vex?");
    for (i, (_, label, what)) in VIA_CHOICES.iter().enumerate() {
        let _ = writeln!(err, "  {}) {label}: {what}", i + 1);
    }
    let stdin = std::io::stdin();
    for _ in 0..3 {
        let _ = write!(err, "Choice [1]: ");
        let _ = err.flush();
        let mut reply = String::new();
        if stdin.lock().read_line(&mut reply).unwrap_or(0) == 0 {
            let _ = writeln!(err);
            return Via::Mcp;
        }
        if let Some(v) = parse_via_choice(&reply) {
            return v;
        }
        let _ = writeln!(err, "Type 1 or 2.");
    }
    Via::Mcp
}

/// The harnesses already wired to vex in the project, if there is one.
pub fn wired(root: Option<&std::path::Path>) -> Vec<Agent> {
    root.map(vex_app::agent::configured).unwrap_or_default()
}

/// Whether there is a harness left to wire: nothing is wired yet, or one
/// that is installed is not. Wiring one never hides the other.
pub(crate) fn unwired(wired: &[Agent], claude: bool, codex: bool) -> bool {
    wired.is_empty()
        || (claude && !wired.contains(&Agent::Claude))
        || (codex && !wired.contains(&Agent::Codex))
}

/// The menu default: the installed harnesses not yet wired.
pub(crate) fn unwired_default(wired: &[Agent], claude: bool, codex: bool) -> usize {
    default_choice(
        claude && !wired.contains(&Agent::Claude),
        codex && !wired.contains(&Agent::Codex),
    )
}

/// Whether a long embed may be put to the person: at a terminal, no
/// `--json`.
pub fn should_ask_embed(json: bool) -> bool {
    !json && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// The menu entry offered as the default (0-based): what is installed.
pub(crate) fn default_choice(claude: bool, codex: bool) -> usize {
    match (claude, codex) {
        (true, true) => 2,
        (false, true) => 1,
        _ => 0,
    }
}

/// A reply to the menu: a number, a name, or empty for the default.
pub(crate) fn parse_choice(reply: &str, default: usize) -> Option<usize> {
    match reply.trim().to_ascii_lowercase().as_str() {
        "" => Some(default),
        "1" | "claude" | "claude code" => Some(0),
        "2" | "codex" => Some(1),
        "3" | "both" | "all" => Some(2),
        "4" | "neither" | "none" | "n" | "no" => Some(3),
        _ => None,
    }
}

/// Ask on stderr, read stdin; Neither on end of input or after three
/// replies that are not on the menu. Harnesses already `wired` stay wired.
pub fn ask(wired: &[Agent]) -> Vec<Agent> {
    let default = unwired_default(wired, on_path("claude"), on_path("codex"));
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "Which agent should use vex in this project?");
    if !wired.is_empty() {
        let names: Vec<&str> = wired.iter().map(|a| a.name()).collect();
        let _ = writeln!(err, "  (already wired: {})", names.join(", "));
    }
    for (i, (label, _)) in CHOICES.iter().enumerate() {
        let _ = writeln!(err, "  {}) {label}", i + 1);
    }
    let stdin = std::io::stdin();
    for _ in 0..3 {
        let _ = write!(err, "Choice [{}]: ", default + 1);
        let _ = err.flush();
        let mut reply = String::new();
        if stdin.lock().read_line(&mut reply).unwrap_or(0) == 0 {
            let _ = writeln!(err);
            return Vec::new();
        }
        if let Some(i) = parse_choice(&reply, default) {
            return CHOICES[i].1.to_vec();
        }
        let _ = writeln!(err, "Type 1-4.");
    }
    Vec::new()
}

/// A reply to the embed menu: a number, a name, or empty for Background.
pub(crate) fn parse_embed_choice(reply: &str) -> Option<EmbedChoice> {
    match reply.trim().to_ascii_lowercase().as_str() {
        "1" | "now" => Some(EmbedChoice::Now),
        "" | "2" | "background" | "bg" => Some(EmbedChoice::Background),
        "3" | "later" => Some(EmbedChoice::Later),
        _ => None,
    }
}

/// Ask when to embed what a sample says will take long; Background on end
/// of input or after three replies that are not on the menu.
pub fn ask_embed(e: &EmbedEstimate) -> EmbedChoice {
    let mut err = std::io::stderr().lock();
    let _ = writeln!(
        err,
        "Embedding the remaining {} chunks will take {}.",
        e.pending,
        crate::cmd::progress::rough(e.estimate)
    );
    for (i, (_, label, meaning)) in EMBED_CHOICES.iter().enumerate() {
        let _ = writeln!(err, "  {}) {label:<18} {meaning}", i + 1);
    }
    let stdin = std::io::stdin();
    for _ in 0..3 {
        let _ = write!(err, "Choice [2]: ");
        let _ = err.flush();
        let mut reply = String::new();
        if stdin.lock().read_line(&mut reply).unwrap_or(0) == 0 {
            let _ = writeln!(err);
            return EmbedChoice::Background;
        }
        if let Some(c) = parse_embed_choice(&reply) {
            return c;
        }
        let _ = writeln!(err, "Type 1-3.");
    }
    EmbedChoice::Background
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_follows_what_is_installed() {
        assert_eq!(default_choice(true, false), 0);
        assert_eq!(default_choice(false, true), 1);
        assert_eq!(default_choice(true, true), 2);
        assert_eq!(default_choice(false, false), 0);
    }

    #[test]
    fn replies_by_number_name_or_enter() {
        assert_eq!(parse_choice("\n", 2), Some(2));
        assert_eq!(parse_choice(" 1 \n", 2), Some(0));
        assert_eq!(parse_choice("Codex", 0), Some(1));
        assert_eq!(parse_choice("both", 0), Some(2));
        assert_eq!(parse_choice("all", 0), Some(2));
        assert_eq!(parse_choice("4", 0), Some(3));
        assert_eq!(parse_choice("none", 0), Some(3));
        assert_eq!(parse_choice("5", 0), None);
        assert_eq!(parse_choice("yes", 0), None);
    }

    #[test]
    fn embed_replies_by_number_name_or_enter() {
        use vex_app::project::EmbedChoice::*;
        assert_eq!(parse_embed_choice("\n"), Some(Background));
        assert_eq!(parse_embed_choice("1"), Some(Now));
        assert_eq!(parse_embed_choice("now"), Some(Now));
        assert_eq!(parse_embed_choice(" 2 "), Some(Background));
        assert_eq!(parse_embed_choice("background"), Some(Background));
        assert_eq!(parse_embed_choice("3"), Some(Later));
        assert_eq!(parse_embed_choice("later"), Some(Later));
        assert_eq!(parse_embed_choice("4"), None);
    }

    #[test]
    fn an_installed_harness_left_unwired_is_asked_about() {
        use Agent::*;
        // Nothing wired: always ask, as before.
        assert!(unwired(&[], false, false));
        assert!(unwired(&[], true, true));
        // Codex wired, Claude installed but not wired: ask, offering Claude.
        assert!(unwired(&[Codex], true, true));
        assert_eq!(unwired_default(&[Codex], true, true), 0);
        assert!(unwired(&[Claude], true, true));
        assert_eq!(unwired_default(&[Claude], true, true), 1);
        // Every installed harness is wired: do not ask again.
        assert!(!unwired(&[Codex], false, true));
        assert!(!unwired(&[Claude, Codex], true, true));
        // Nothing wired yet and both installed: Both.
        assert_eq!(unwired_default(&[], true, true), 2);
    }

    #[test]
    fn via_replies_by_number_name_or_enter() {
        assert_eq!(parse_via_choice(""), Some(Via::Mcp));
        assert_eq!(parse_via_choice("1"), Some(Via::Mcp));
        assert_eq!(parse_via_choice(" 2\n"), Some(Via::Cli));
        assert_eq!(parse_via_choice("CLI"), Some(Via::Cli));
        assert_eq!(parse_via_choice("3"), None);
    }

    #[test]
    fn the_menu_maps_to_agents() {
        assert_eq!(CHOICES[0].1, &[Agent::Claude]);
        assert_eq!(CHOICES[1].1, &[Agent::Codex]);
        assert_eq!(CHOICES[2].1, &[Agent::Claude, Agent::Codex]);
        assert!(CHOICES[3].1.is_empty());
    }
}
