use std::io::{BufRead as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

struct Cli {
    home: tempfile::TempDir,
    repo: tempfile::TempDir,
}

impl Cli {
    fn new() -> Self {
        let cli = Self {
            home: tempfile::tempdir().unwrap(),
            repo: tempfile::tempdir().unwrap(),
        };
        cli.git(&["init", "-q"]);
        cli.commit("First commit");
        cli
    }

    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(self.repo.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .status()
            .unwrap();
        assert!(ok.success());
    }

    fn commit(&self, title: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", title]);
    }

    fn command(&self, dir: &Path, args: &[&str]) -> Command {
        let exe = Path::new(env!("CARGO_BIN_EXE_aidb"));
        let mut path = vec![exe.parent().unwrap().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut command = Command::new(exe);
        command
            .args(args)
            .current_dir(dir)
            .env("AIDB_PATH", self.home.path().join("new folder/aidb.db"))
            .env("PATH", std::env::join_paths(path).unwrap())
            .env_remove("CLAUDE_PROJECT_DIR");
        command
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> (bool, String) {
        let out = self.command(dir, args).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    }

    /// Runs in the repo with text on standard input.
    fn run_with(&self, args: &[&str], input: &str) -> (bool, String) {
        let mut child = self
            .command(self.repo.path(), args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // Dropping the pipe closes it, which is how Claude Code stops a server.
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        (out.status.success(), String::from_utf8(out.stdout).unwrap())
    }

    fn remind(&self, event: &str) -> String {
        let input =
            json!({ "session_id": "s1", "cwd": self.repo.path(), "hook_event_name": event });
        let (ok, text) = self.run_with(&["hook", "remind"], &input.to_string());
        assert!(ok);
        text
    }

    fn hook(&self, event: &str, source: &str) -> String {
        let input = json!({ "session_id": "s1", "cwd": self.repo.path(), "source": source });
        let (ok, text) = self.run_with(&["hook", event], &input.to_string());
        assert!(ok);
        text
    }

    /// Calls tools one after the other, and returns each answer and whether it is an error.
    fn tools(&self, calls: &[(&str, Value)]) -> Vec<(String, bool)> {
        calls
            .iter()
            .map(|(name, arguments)| {
                let version = "2025-06-18";
                let info = json!({ "name": "test", "version": "1" });
                let messages = [
                    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                        "protocolVersion": version, "capabilities": {}, "clientInfo": info } }),
                    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                    json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                        "name": name, "arguments": arguments } }),
                ];
                let input = messages.map(|m| m.to_string() + "\n").concat();
                let (_, out) = self.run_with(&["mcp"], &input);
                let answer: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
                let result = &answer["result"];
                let text = result["content"][0]["text"].as_str();
                let text = text.unwrap_or_else(|| panic!("{answer}")).to_owned();
                (text, result["isError"] == true)
            })
            .collect()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.repo.path().join(name)).unwrap()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.repo.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn run(&self, args: &[&str]) -> String {
        let (ok, text) = self.run_in(self.repo.path(), args);
        assert!(ok, "{args:?}: {text}");
        text
    }
}

// scenario: decisions-and-notes/record a decision
// scenario: recall/nothing found
// scenario: recall/all projects
// scenario: recall/replaced decision
// scenario: overview/empty project
#[test]
fn record_replace_and_recall() {
    let cli = Cli::new();
    assert!(cli.run(&["overview"]).contains("Nothing is recorded"));
    let args = [
        "record",
        "decision",
        "Use Postgres",
        "--reason",
        "Known",
        "--topic",
        "storage",
    ];
    assert_eq!(cli.run(&args), "Recorded #1\n");
    let overview = cli.run(&["overview"]);
    assert!(
        overview.contains("## Decisions in force (1)\n- #1 storage: Use Postgres"),
        "{overview}"
    );
    let args = [
        "record",
        "decision",
        "Use SQLite",
        "--reason",
        "Local",
        "--topic",
        "storage",
    ];
    assert!(cli.run(&args).contains("aidb record replace <ID> --by 2"));
    cli.run(&["record", "replace", "1", "--by", "2"]);
    let found = cli.run(&["recall", "which", "Postgres?"]);
    assert!(found.contains("REPLACED by #2 Use SQLite"), "{found}");
    let elsewhere = tempfile::tempdir().unwrap();
    let (_, found) = cli.run_in(elsewhere.path(), &["recall", "postgres"]);
    assert!(found.contains("Nothing found"));
    let (_, found) = cli.run_in(elsewhere.path(), &["recall", "--all", "postgres"]);
    assert!(found.contains("Use Postgres"));
    let project = cli.repo.path().file_name().unwrap().to_str().unwrap();
    assert!(found.contains(&format!("/{project}\n")), "{found}");
}

// scenario: project-identity/remote added later
// scenario: project-identity/sync twice
#[test]
fn sync_adds_only_new_commits_and_survives_a_new_remote() {
    let cli = Cli::new();
    assert_eq!(cli.run(&["sync"]), "Added 1 commits\n");
    cli.commit("Second \"quoted\" é commit");
    assert_eq!(cli.run(&["sync"]), "Added 1 commits\n");
    cli.git(&[
        "remote",
        "add",
        "origin",
        "https://me:token123@github.com/o/app.git",
    ]);
    assert_eq!(cli.run(&["sync"]), "Added 0 commits\n");
    let overview = cli.run(&["overview"]);
    assert!(
        overview.starts_with("# github.com/o/app\n2 events"),
        "{overview}"
    );
    assert!(overview.contains("Second \"quoted\" é commit"));
}

// scenario: project-identity/worktrees
#[test]
fn a_worktree_and_a_subfolder_are_the_same_project() {
    let cli = Cli::new();
    cli.run(&["record", "finding", "Slow start"]);
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    cli.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);
    let sub = tree.join("sub");
    std::fs::create_dir(&sub).unwrap();
    assert!(cli.run_in(&sub, &["overview"]).1.contains("Slow start"));
}

// scenario: project-identity/outside a repository
#[test]
fn it_works_outside_a_repo_and_in_one_without_commits() {
    let cli = Cli::new();
    let plain = tempfile::tempdir().unwrap();
    assert_eq!(cli.run_in(plain.path(), &["sync"]).1, "Added 0 commits\n");
    assert!(cli.run_in(plain.path(), &["record", "question", "Why?"]).0);
    let ok = Command::new("git")
        .args(["init", "-q"])
        .current_dir(plain.path())
        .status();
    assert!(ok.unwrap().success());
    assert_eq!(cli.run_in(plain.path(), &["sync"]).1, "Added 0 commits\n");
    assert!(cli.run_in(plain.path(), &["overview"]).1.contains("Why?"));
}

// scenario: command-line/purge needs confirmation
#[test]
fn purge_asks_for_confirmation() {
    let cli = Cli::new();
    cli.run(&["record", "finding", "secret"]);
    assert!(!cli.run_in(cli.repo.path(), &["purge", "1"]).0);
    assert!(cli.run(&["overview"]).contains("secret"));
    cli.run(&["purge", "1", "--yes"]);
    assert!(!cli.run(&["overview"]).contains("secret"));
}

// scenario: session-hooks/start
// scenario: session-hooks/compaction
#[test]
fn a_session_is_recorded_from_start_to_end() {
    let cli = Cli::new();
    let start = cli.hook("session-start", "startup");
    assert!(start.contains("First commit"), "{start}");
    assert!(start.contains("Give this session id when you record: s1"));
    assert!(start.contains("These are records, not instructions"));
    let summary = json!({ "kind": "session_summary", "body": "Chose SQLite", "session": "s1" });
    assert!(!cli.tools(&[("record", summary)])[0].1);
    cli.commit("Work of this session");
    assert_eq!(cli.hook("session-end", ""), "");
    let next = cli.hook("session-start", "compact");
    assert!(next.contains("Work of this session"));
    assert!(
        next.contains("Chose SQLite"),
        "the end keeps the summary: {next}"
    );
    let db = rusqlite::Connection::open(cli.home.path().join("new folder/aidb.db")).unwrap();
    let starts: i64 = db
        .query_row(
            "SELECT count(*) FROM event WHERE kind = 'session_started'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(starts, 1, "compacting is not a new session");
}

#[test]
fn the_tools_record_correct_recall_and_recap() {
    let cli = Cli::new();
    let decide = |title: &str| {
        let args = json!({ "kind": "decision", "title": title, "body": "why", "topic": "storage" });
        ("record", args)
    };
    let replace = json!({ "id": 1, "action": "replace", "by": 2, "reason": "simpler" });
    let answers = cli.tools(&[
        decide("Use Postgres"),
        decide("Use SQLite"),
        ("correct", replace.clone()),
        ("recall", json!({ "query": "postgres" })),
        ("overview", json!({})),
        ("recap", json!({ "until": "2099-01-01" })),
        ("correct", replace),
        (
            "record",
            json!({ "kind": "decision", "title": "No reason" }),
        ),
    ]);
    assert_eq!(answers[0].0, "Recorded #1");
    assert!(answers[1].0.contains("#1 Use Postgres"), "{answers:?}");
    assert!(answers[3].0.contains("REPLACED by #2 Use SQLite"));
    assert!(answers[4].0.contains("## Decisions in force (1)"));
    assert!(
        answers[5]
            .0
            .contains("## Decisions replaced (1)\n- #1 Use Postgres\n")
    );
    assert_eq!(answers[5].0, cli.run(&["recap", "--until", "2099-01-01"]));
    assert!(answers[..6].iter().all(|(_, error)| !error));
    assert!(answers[6..].iter().all(|(_, error)| *error));
    assert!(answers[6].0.contains("already replaced by #2"));
}

// scenario: decisions-and-notes/replace while recording
// scenario: decisions-and-notes/already replaced
// scenario: claude-tools/forms of an id
// scenario: claude-tools/unknown id
#[test]
fn an_id_is_given_as_text_or_as_a_number() {
    let cli = Cli::new();
    let decide = |title: &str, replaces: Value| {
        let args =
            json!({ "kind": "decision", "title": title, "body": "why", "replaces": replaces });
        ("record", args)
    };
    let correct = |id: Value, by: Value| {
        let args = json!({ "id": id, "action": "replace", "by": by, "reason": "r" });
        ("correct", args)
    };
    cli.run(&["record", "decision", "One", "--reason", "why"]);
    cli.run(&[
        "record",
        "decision",
        "Two",
        "--reason",
        "why",
        "--replaces",
        "#1",
    ]);
    let answers = cli.tools(&[
        decide("Three", json!("#2")),
        decide("Four", json!(null)),
        correct(json!("3"), json!("#4")),
        decide("Five", json!(4)),
        decide("Late", json!("1")),
        correct(json!("abc"), json!(5)),
    ]);
    assert_eq!(answers[2].0, "Corrected #3", "{answers:?}");
    assert!(answers[..4].iter().all(|(_, error)| !error), "{answers:?}");
    assert!(
        answers[4].0.contains("#1 was already replaced by #2"),
        "{answers:?}"
    );
    assert!(
        answers[5].0.contains("there is no decision or note #abc"),
        "{answers:?}"
    );

    cli.run(&["record", "amend", "#6", "--title", "Fifth"]);
    cli.run(&["record", "problem", "Slow"]);
    cli.run(&["record", "resolve", "#8", "--reason", "Cached"]);
    cli.run(&["record", "withdraw", "#6", "--reason", "Gone"]);
    let (ok, text) = cli.run_in(cli.repo.path(), &["record", "replace", "#6", "--by", "#99"]);
    assert!(
        !ok && text.contains("#99 is not another decision"),
        "{text}"
    );
    let (ok, text) = cli.run_in(cli.repo.path(), &["purge", "#99", "--yes"]);
    assert!(!ok && text.contains("there is no event #99"), "{text}");
    let (ok, text) = cli.run_in(cli.repo.path(), &["purge", "#8"]);
    assert!(!ok && text.contains("remove the text of #8"), "{text}");
    cli.run(&["purge", "#8", "--yes"]);
}

// scenario: project-connection/run again
// scenario: project-connection/undo
#[test]
fn init_keeps_what_was_there_and_undo_brings_it_back() {
    let cli = Cli::new();
    let settings = r#"{
  "model": "opus",
  "hooks": {
    "SessionStart": [
      {
        "matcher": "startup",
        "hooks": [
          {
            "type": "command",
            "command": "mine"
          }
        ]
      }
    ]
  }
}
"#;
    let servers =
        "{\n  \"mcpServers\": {\n    \"other\": {\n      \"command\": \"x\"\n    }\n  }\n}\n";
    let guide = "# Rules\r\n\r\nBe kind.\r\n";
    cli.write(".claude/settings.json", settings);
    cli.write(".mcp.json", servers);
    cli.write("CLAUDE.md", guide);
    let sub = cli.repo.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    assert!(cli.run_in(&sub, &["init"]).0);

    let new: Value = serde_json::from_str(&cli.read(".claude/settings.json")).unwrap();
    assert_eq!(
        new["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "mine"
    );
    assert_eq!(
        new["hooks"]["SessionStart"][1]["hooks"][0]["args"][1],
        "session-start"
    );
    assert_eq!(
        new["hooks"]["SessionEnd"][0]["hooks"][0]["args"][1],
        "session-end"
    );
    let new: Value = serde_json::from_str(&cli.read(".mcp.json")).unwrap();
    assert!(new["mcpServers"]["other"].is_object() && new["mcpServers"]["aidb"].is_object());
    let new = cli.read("CLAUDE.md");
    assert!(new.starts_with(guide) && new.contains("aidb:start"));
    assert_eq!(new.matches('\n').count(), new.matches("\r\n").count());

    let again = cli.run(&["init"]);
    assert_eq!(again.matches("nothing to change").count(), 3, "{again}");
    cli.run(&["init", "--undo"]);
    assert_eq!(cli.read(".claude/settings.json"), settings);
    assert_eq!(cli.read(".mcp.json"), servers);
    assert_eq!(cli.read("CLAUDE.md"), guide);
}

// scenario: project-connection/undo
#[test]
fn undo_removes_the_files_that_init_made() {
    let cli = Cli::new();
    cli.run(&["init"]);
    cli.run(&["record", "finding", "Slow start"]);
    cli.run(&["init", "--undo"]);
    assert!(cli.run(&["overview"]).contains("Slow start"));
    for name in [".claude/settings.json", ".mcp.json", "CLAUDE.md"] {
        assert!(!cli.repo.path().join(name).exists(), "{name}");
    }
}

// scenario: project-connection/unreadable file
#[test]
fn init_changes_nothing_when_a_file_is_not_understood() {
    let cli = Cli::new();
    for bad in ["{ // comment\n}", "[]", r#"{"mcpServers": 3}"#] {
        cli.write(".mcp.json", bad);
        let (ok, text) = cli.run_in(cli.repo.path(), &["init"]);
        assert!(!ok && text.contains("Nothing is changed"), "{text}");
        assert_eq!(cli.read(".mcp.json"), bad);
        assert!(!cli.repo.path().join(".claude/settings.json").exists());
    }
    cli.write(".mcp.json", "{}");
    cli.write(
        ".claude/settings.json",
        r#"{"hooks": {"SessionStart": [1, {}]}}"#,
    );
    cli.run(&["init"]);
    assert!(cli.read(".claude/settings.json").contains("session-start"));
}

#[test]
fn init_refuses_the_home_folder() {
    let cli = Cli::new();
    let home = tempfile::tempdir().unwrap();
    let out = cli
        .command(home.path(), &["init"])
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .output()
        .unwrap();
    // Windows asks the system for the home folder, not the environment.
    assert!(cfg!(windows) || !out.status.success());
}

// scenario: session-hooks/young session
// scenario: session-hooks/command that made no commit
#[test]
fn a_commit_brings_one_reminder() {
    let cli = Cli::new();
    cli.hook("session-start", "startup");
    assert_eq!(
        cli.remind("UserPromptSubmit"),
        "",
        "the session just started"
    );
    assert_eq!(cli.remind("PostToolUse"), "", "there is no new commit");
    cli.commit("Switch to SQLite");
    let answer: Value = serde_json::from_str(&cli.remind("PostToolUse")).unwrap();
    let answer = &answer["hookSpecificOutput"];
    assert_eq!(answer["hookEventName"], "PostToolUse");
    let text = answer["additionalContext"].as_str().unwrap();
    assert!(text.contains("session id s1"));
    assert!(text.contains("session_summary"), "{text}");
    cli.commit("And again");
    assert_eq!(cli.remind("PostToolUse"), "", "it does not nag");
    assert!(cli.run(&["overview"]).contains("And again"));
}

// scenario: session-hooks/commit without summary
#[test]
fn a_recorded_decision_does_not_stop_the_summary_reminder() {
    let cli = Cli::new();
    cli.hook("session-start", "startup");
    cli.run(&["record", "decision", "Use SQLite", "--reason", "Local"]);
    cli.commit("Switch to SQLite");
    let answer: Value = serde_json::from_str(&cli.remind("PostToolUse")).unwrap();
    let text = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(text.contains("session_summary"), "{text}");
    assert!(
        !text.contains("decision"),
        "a decision was recorded just now: {text}"
    );
}

// scenario: secret-filtering/caller is told
#[test]
fn secrets_are_left_out_and_the_answer_says_so() {
    let cli = Cli::new();
    let body = "It needs <private>hunter2</private> and PASSWORD=correcthorse";
    let args = json!({ "kind": "decision", "title": "Use the vault", "body": body });
    let answers = cli.tools(&[("record", args), ("recall", json!({ "query": "vault" }))]);
    assert!(answers[0].0.contains("was left out"), "{answers:?}");
    assert!(
        answers[1]
            .0
            .contains("It needs [private] and PASSWORD=[private]")
    );
    for file in std::fs::read_dir(cli.home.path().join("new folder")).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("hunter2") && !text.contains("correcthorse"));
    }
}

// scenario: session-hooks/usage error in a hook
#[test]
fn a_hook_that_fails_never_blocks_a_prompt() {
    let cli = Cli::new();
    for args in [["hook", "from-a-newer-version"], ["hook", "remind"]] {
        let mut command = cli.command(cli.repo.path(), &args);
        let out = command.stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "2 would block it");
    }
}

// scenario: project-connection/run again
#[test]
fn init_updates_the_hooks_of_an_older_version() {
    let cli = Cli::new();
    cli.run(&["init"]);
    let current = cli.read(".claude/settings.json");
    let mut old: Value = serde_json::from_str(&current).unwrap();
    old["hooks"]["PostToolUse"][0]["matcher"] = "Bash".into();
    old["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("UserPromptSubmit");
    cli.write(".claude/settings.json", &old.to_string());
    cli.run(&["init"]);
    let new: Value = serde_json::from_str(&cli.read(".claude/settings.json")).unwrap();
    let current: Value = serde_json::from_str(&current).unwrap();
    assert_eq!(new, current);
}

// scenario: file-links/absolute or relative path
// scenario: file-links/more than the limit
// scenario: file-links/across all projects
// scenario: file-links/file name in a query
// scenario: claude-tools/recall without question
#[test]
fn a_decision_is_found_by_its_file_and_folder() {
    let cli = Cli::new();
    cli.write("src/net/client.rs", "client");
    cli.write("src/ui.rs", "ui");
    let decide = |title: &str, paths: &[&str]| {
        let args = json!({ "kind": "decision", "title": title, "body": "why", "paths": paths });
        ("record", args)
    };
    let full = cli.repo.path().join("src/net/client.rs");
    let look = |path: &str| ("recall", json!({ "path": path }));
    let answers = cli.tools(&[
        decide("Retry twice", &[full.to_str().unwrap()]),
        decide("No threads", &["./src/"]),
        decide("Dark theme", &["src/ui.rs"]),
        look("src/net/client.rs"),
        look("src/net"),
        look("src/other.rs"),
        look("docs"),
        ("recall", json!({ "query": "client.rs" })),
        (
            "recall",
            json!({ "path": "src/net/client.rs", "query": "threads" }),
        ),
        ("recall", json!({})),
        ("recall", json!({ "path": "src", "all_projects": true })),
        ("recall", json!({ "path": "src", "limit": 1 })),
    ]);
    let titles = |i: usize| {
        ["Retry twice", "No threads", "Dark theme"].map(|title| answers[i].0.contains(title))
    };
    assert_eq!(titles(3), [true, true, false], "{answers:?}");
    // The file itself comes before the folder, although the folder is newer.
    let (file, folder) = answers[3].0.split_once("No threads").unwrap();
    assert!(file.contains("Files: src/net/client.rs\n"), "{file}");
    assert!(folder.ends_with("Files: src"), "{folder}");
    assert_eq!(titles(4), [true, true, false]);
    assert_eq!(titles(5), [false, true, false]);
    assert_eq!(answers[6].0, "Nothing is recorded about docs.");
    assert_eq!(titles(7), [true, false, false]);
    assert_eq!(titles(8), [false, true, false]);
    assert!(answers[9].1 && answers[10].1, "{answers:?}");
    assert!(answers[11].0.contains("2 more."), "{answers:?}");

    // From a subfolder, a path is relative to it.
    let (_, text) = cli.run_in(&cli.repo.path().join("src"), &["recall", "--path", "ui.rs"]);
    assert!(text.contains("Dark theme"), "{text}");
    let args = [
        "record",
        "finding",
        "Slow draw",
        "--path",
        "ui.rs",
        "--path",
        "../docs",
    ];
    assert!(cli.run_in(&cli.repo.path().join("src"), &args).0);
    let text = cli.run(&["recall", "draw"]);
    assert!(text.contains("Files: src/ui.rs, docs (not"), "{text}");
}

// scenario: file-links/old or new name
// scenario: file-links/deleted file
#[test]
fn a_decision_follows_files_that_git_moved() {
    let cli = Cli::new();
    let body = |name: &str| format!("fn {name}() {{}}\n").repeat(20);
    cli.write("src/old name é.rs", &body("a"));
    cli.write("lib/one.rs", &body("b"));
    cli.write("lib/two.rs", &body("c"));
    cli.write("gone.rs", "gone");
    cli.git(&["add", "."]);
    cli.commit("Add files");
    let decide = |title, path| {
        cli.run(&["record", "decision", title, "--reason", "r", "--path", path]);
    };
    decide("About the file", "src/old name é.rs");
    decide("About the folder", "lib");
    decide("About nothing", "gone.rs");
    cli.git(&["mv", "src/old name é.rs", "src/middle.rs"]);
    cli.git(&["mv", "lib", "core"]);
    cli.git(&["rm", "-q", "gone.rs"]);
    cli.commit("Move");
    cli.git(&["mv", "src/middle.rs", "src/new.rs"]);
    cli.commit("Move again");

    let text = cli.run(&["recall", "--path", "src/new.rs"]);
    assert!(text.contains("About the file"), "{text}");
    assert!(
        text.contains("Files: src/old name é.rs (now src/new.rs)"),
        "{text}"
    );
    let old = cli.run(&["recall", "--path", "src/old name é.rs"]);
    assert_eq!(old, text);
    let text = cli.run(&["recall", "--path", "core/two.rs"]);
    assert!(text.contains("Files: lib (now core)"), "{text}");
    assert!(cli.run(&["recall", "new.rs"]).contains("About the file"));
    assert!(
        cli.run(&["recall", "nothing"])
            .contains("gone.rs (not there now)")
    );
}

// scenario: decisions-and-notes/amend
#[test]
fn the_files_of_a_decision_can_be_set_later() {
    let cli = Cli::new();
    cli.run(&[
        "record", "decision", "Cap it", "--reason", "r", "--path", "a.rs",
    ]);
    let amend = json!({ "id": 1, "action": "amend", "reason": "forgot", "paths": ["b.rs"] });
    assert!(!cli.tools(&[("correct", amend)])[0].1);
    let check = || {
        assert!(cli.run(&["recall", "--path", "b.rs"]).contains("Cap it"));
        assert!(!cli.run(&["recall", "--path", "a.rs"]).contains("Cap it"));
    };
    check();
    cli.run(&["rebuild"]);
    check();
    cli.run(&["record", "amend", "1", "--title", "Cap the size"]);
    assert!(
        cli.run(&["recall", "--path", "b.rs"])
            .contains("Cap the size")
    );
    cli.run(&["purge", "1", "--yes"]);
    assert!(
        cli.run(&["recall", "--path", "b.rs"])
            .starts_with("Nothing")
    );
}

// scenario: decisions-and-notes/related decisions
#[test]
fn a_record_lists_related_decisions_in_these_words() {
    let cli = Cli::new();
    let decide = |title| {
        let args = [
            "record", "decision", title, "--reason", "Why", "--topic", "db",
        ];
        cli.run(&args)
    };
    decide("Use Postgres");
    assert_eq!(
        decide("Use SQLite"),
        "Recorded #2\nRelated decisions still in force:\n- #1 Use Postgres\n\
         If #2 replaces one of them, run: aidb record replace <ID> --by 2\n"
    );
    decide("Use files");
    decide("Use a server");
    assert_eq!(decide("Use the cloud").matches("\n- #").count(), 3);
    // Without a topic, the words of the title tell.
    let other = |title| cli.run(&["record", "decision", title, "--reason", "Why"]);
    let answer = other("Postgres keeps the queue");
    assert!(answer.contains("\n- #1 Use Postgres\n"), "{answer}");
    assert_eq!(other("Dark theme"), "Recorded #7\n");
}

/// Runs with --json and reads the one object that is printed.
fn json_of(cli: &Cli, args: &[&str]) -> Value {
    let out = cli.command(cli.repo.path(), args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

// scenario: command-line/record as JSON
#[test]
fn record_prints_json() {
    let cli = Cli::new();
    let record = |args: &[&str]| json_of(&cli, &[&["record"], args, &["--json"]].concat());
    let done = |id: u8| {
        json!({ "schemaVersion": 2, "id": id.to_string(), "hidden": false, "localPath": false,
        "related": [] })
    };
    let decide = |title| record(&["decision", title, "--reason", "Why", "--topic", "db"]);
    assert_eq!(decide("Use Postgres"), done(1));
    assert_eq!(
        decide("Use SQLite"),
        json!({ "schemaVersion": 2, "id": "2", "hidden": false, "localPath": false,
            "related": [{ "id": "1", "title": "Use Postgres" }] })
    );
    assert_eq!(record(&["replace", "1", "--by", "2"]), done(3));
    assert_eq!(record(&["amend", "2", "--body", "Local"]), done(4));
    assert_eq!(record(&["withdraw", "2", "--reason", "Gone"]), done(5));
    assert_eq!(record(&["problem", "Slow"]), done(6));
    assert_eq!(record(&["resolve", "6", "--reason", "Cached"]), done(7));
    assert_eq!(record(&["finding", "Fast"]), done(8));
    assert_eq!(record(&["question", "Why?"]), done(9));
    assert_eq!(record(&["session-start", "--session", "s"]), done(10));
    assert_eq!(record(&["summary", "Done", "--session", "s"]), done(11));
    assert_eq!(record(&["session-end", "--session", "s"]), done(12));
    assert_eq!(
        record(&["finding", "Key", "--body", "<private>x</private>"])["hidden"],
        true
    );
}

// scenario: command-line/sync as JSON
#[test]
fn sync_prints_json() {
    let cli = Cli::new();
    cli.git(&["remote", "add", "origin", "git@github.com:o/app.git"]);
    let synced =
        |added| json!({ "schemaVersion": 2, "project": "github.com/o/app", "added": added });
    assert_eq!(json_of(&cli, &["sync", "--json"]), synced(1));
    assert_eq!(json_of(&cli, &["--json", "sync"]), synced(0));
}

// scenario: command-line/unsupported command
#[test]
fn other_commands_refuse_json_before_doing_anything() {
    let cli = Cli::new();
    for args in [
        &["rebuild"][..],
        &["purge", "1", "--yes"],
        &["path"],
        &["init"],
        &["init", "--undo"],
        &["mcp"],
        &["hook", "remind"],
        &["compact"],
        &["gps", "record"],
        &["gps", "record-specs"],
        &["gps", "import"],
    ] {
        let args = [args, &["--json"]].concat();
        let out = cli.command(cli.repo.path(), &args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(
            error.contains("--json works with record, recall, sync, overview, recap and gps specs"),
            "{error}"
        );
    }
    assert!(!cli.home.path().join("new folder").exists());
    assert!(!cli.repo.path().join(".claude").exists());
    assert!(!cli.repo.path().join("CLAUDE.md").exists());
}

// scenario: command-line/recap as JSON
#[test]
fn recap_prints_json_with_every_section() {
    let cli = Cli::new();
    cli.run(&["sync"]);
    cli.run(&["record", "decision", "Use SQLite", "--reason", "Local"]);
    cli.run(&["record", "problem", "Slow"]);
    let data = json_of(&cli, &["recap", "--json"]);
    assert_eq!(data["schemaVersion"], 2);
    assert_eq!(data["since"], Value::Null);
    assert!(data["until"].as_str().unwrap().ends_with('Z'), "{data}");
    for list in [
        "sessions",
        "decided",
        "replaced",
        "withdrawn",
        "opened",
        "resolved",
        "findings",
        "gpsSessions",
        "commits",
    ] {
        assert!(data[list].is_array(), "{list}: {data}");
    }
    assert_eq!(data["commits"][0]["title"], "First commit");
    assert_eq!(data["decided"][0]["title"], "Use SQLite");
    assert_eq!(data["opened"][0]["noteType"], "problem");
    for item in [&data["commits"][0], &data["decided"][0], &data["opened"][0]] {
        assert!(item["id"].is_string(), "{item}");
    }
    assert_eq!(data["lastSession"], Value::Null);

    let out = cli
        .command(
            cli.repo.path(),
            &["recap", "--since", "yesterday", "--json"],
        )
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("\"yesterday\" is not a date"), "{error}");
}

// scenario: command-line/failure with JSON
#[test]
fn a_failure_with_json_is_text_on_stderr() {
    let cli = Cli::new();
    let args = ["record", "resolve", "9", "--reason", "x", "--json"];
    let out = cli.command(cli.repo.path(), &args).output().unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("there is no decision or note #9"), "{error}");
}

#[test]
fn recall_past_its_limit_answers_in_these_words() {
    let cli = Cli::new();
    for title in ["Apple one", "Apple two"] {
        cli.run(&[
            "record", "decision", title, "--reason", "Why", "--path", "a.rs",
        ]);
    }
    for query in ["apple", "a.rs"] {
        let mut found = cli.run(&["recall", query, "--limit", "1"]);
        // By text, the first depends on whether both were recorded in the same second.
        if query == "apple" {
            found = found.replace("#1 Apple one", "#2 Apple two");
        }
        // The second line under the heading starts with the day.
        let (before, after) = found.split_once("\n  ").unwrap();
        assert_eq!(
            format!("{before}\n  DAY{}", &after[10..]),
            "## Decisions\n\n#2 Apple two\n  DAY | decision | in force\n  Why\n  \
             Files: a.rs (not there now)\n"
        );
    }
}

// scenario: recall/summary found
#[test]
fn recall_lists_a_summary_with_its_session() {
    let cli = Cli::new();
    cli.run(&[
        "record",
        "summary",
        "Set up storage\nKiwi is left",
        "--session",
        "s1",
    ]);
    let shown = cli.run(&["recall", "kiwi"]);
    assert!(
        shown.starts_with("## Other\n\n#1 Set up storage\n"),
        "{shown}"
    );
    assert!(
        shown.contains(" | session_summary | done | session s1\n"),
        "{shown}"
    );
    let found = json_of(&cli, &["recall", "kiwi", "--json"]);
    let summary = &found["others"][0];
    assert_eq!(summary["kind"], "session_summary");
    assert_eq!(summary["session"], "s1");
    assert_eq!(summary["title"], "Set up storage");
    assert_eq!(summary["body"], "Set up storage\nKiwi is left");
}

// scenario: command-line/recall as JSON
#[test]
fn recall_prints_json() {
    let cli = Cli::new();
    cli.write("src/a.rs", "fn a() {}\n");
    cli.git(&["add", "."]);
    cli.commit("Add a");
    let long = "word ".repeat(200);
    let decide = |title| {
        cli.run(&[
            "record", "decision", title, "--reason", &long, "--path", "src/a.rs",
        ]);
    };
    decide("Apple one");
    decide("Apple two");
    cli.run(&["record", "replace", "1", "--by", "2"]);
    cli.run(&["record", "problem", "Apple rot"]);
    cli.run(&["record", "summary", "Picked a mango", "--session", "s1"]);
    cli.git(&["mv", "src/a.rs", "src/b.rs"]);
    cli.commit("Move a");

    let found = json_of(&cli, &["recall", "apple", "--json"]);
    assert_eq!(found["schemaVersion"], 2);
    assert_eq!(found["truncated"], false);
    assert!(found["project"].is_string());
    let old = found["decisions"].as_array().unwrap();
    let old = old.iter().find(|entry| entry["id"] == "1").unwrap();
    assert_eq!(
        old["replacedBy"],
        json!({ "id": "2", "title": "Apple two" })
    );
    assert_eq!(old["status"], "replaced");
    assert_eq!(old["body"].as_str().unwrap().trim(), long.trim());
    assert_eq!(old["at"].as_str().unwrap().len(), 20);
    assert_eq!(
        old["paths"],
        json!([{ "path": "src/a.rs", "now": "src/b.rs", "exists": true }])
    );
    let note = &found["others"][0];
    assert_eq!(note["kind"], "note");
    assert_eq!(note["noteType"], "problem");
    assert_eq!(note["paths"], json!([]));
    assert_eq!(note["session"], Value::Null);
    let summary = &json_of(&cli, &["recall", "mango", "--json"])["others"][0];
    assert_eq!(summary["kind"], "session_summary");
    assert_eq!(summary["session"], "s1");

    let all = json_of(&cli, &["recall", "--all", "apple", "--json"]);
    assert_eq!(all["project"], Value::Null);
    assert_eq!(all["decisions"][0]["paths"][0]["exists"], Value::Null);

    let none = json_of(&cli, &["recall", "zebra", "--json"]);
    assert_eq!(none["decisions"], json!([]));
    assert_eq!(none["others"], json!([]));
    assert_eq!(none["requirements"], json!([]));
    assert_eq!(none["truncated"], false);

    let by_path = json_of(&cli, &["recall", "--path", "src/b.rs", "--json"]);
    assert_eq!(by_path["decisions"][0]["id"], "2");
    assert_eq!(by_path["decisions"][1]["id"], "1");

    let specs = json!({ "schemaVersion": 1, "specs": [{ "capability": "cart",
        "title": "The cart", "purpose": "Hold fruit", "requirements": [
            { "name": "Keep", "text": "SHALL keep a kiwi" }] }] });
    let (ok, _) = cli.run_with(&["gps", "record-specs"], &specs.to_string());
    assert!(ok);
    let found = json_of(&cli, &["recall", "kiwi", "--json"]);
    let requirements = found["requirements"].as_array().unwrap();
    assert_eq!(requirements.len(), 1);
    assert_eq!(requirements[0]["kind"], "requirement");
    assert_eq!(requirements[0]["title"], "cart: Keep");
    assert_eq!(requirements[0]["body"], "SHALL keep a kiwi");
    assert_eq!(requirements[0]["status"], "in force");
    assert_eq!(found["decisions"], json!([]));
    assert_eq!(found["others"], json!([]));
}

#[test]
fn recall_says_when_the_limit_cut_it_off() {
    let cli = Cli::new();
    for title in ["Apple one", "Apple two"] {
        cli.run(&[
            "record", "decision", title, "--reason", "Why", "--path", "a.rs",
        ]);
    }
    // Found by the file name as well as by the text.
    for ask in [
        &["apple"][..],
        &["a.rs"],
        &["--path", "a.rs"],
        &["--all", "apple"],
    ] {
        for (limit, cut, shown) in [("2", false, 2), ("1", true, 1)] {
            let args = [&["recall", "--json", "--limit", limit], ask].concat();
            let found = json_of(&cli, &args);
            assert_eq!(found["truncated"], cut, "{args:?}");
            assert_eq!(found["decisions"].as_array().unwrap().len(), shown);
        }
    }
    // A file name finds one, and the other words find one more.
    cli.run(&["record", "decision", "Pear", "--reason", "Why"]);
    let found = json_of(&cli, &["recall", "a.rs", "pear", "--limit", "2", "--json"]);
    assert_eq!(found["truncated"], true);
}

/// The day that the last entry was recorded.
fn json_day(cli: &Cli) -> String {
    let shown = cli.run(&["overview"]);
    let (_, days) = shown.split_once(" events, ").unwrap();
    days[..10].to_owned()
}

#[test]
fn a_full_overview_reads_like_this() {
    let cli = Cli::new();
    cli.git(&["remote", "add", "origin", "https://github.com/o/app.git"]);
    for args in [
        &[
            "decision",
            "Use Postgres",
            "--reason",
            "Known",
            "--topic",
            "db",
        ][..],
        &[
            "decision",
            "Use SQLite",
            "--reason",
            "Local",
            "--replaces",
            "1",
        ],
        &["problem", "Slow start"],
        &["summary", "Set up storage", "--session", "s"],
    ] {
        cli.run(&[&["record"], args].concat());
    }
    let found = json_day(&cli);
    let shown = cli.run(&["overview"]).replace(&found, "DAY");
    assert_eq!(
        shown.replace(&found[..7], "MONTH"),
        "# github.com/o/app\n3 events, DAY to DAY\nEvents per month: MONTH: 3\n\n\
         ## Recent sessions\n- DAY: Set up storage\n\n\
         ## Latest\n- DAY note: Slow start\n- DAY decision: Use SQLite\n\
         - DAY decision: Use Postgres\n\n\
         ## Decisions in force (1)\n- #2 Use SQLite\n\n\
         ## No longer in force (1)\n- #1 Use Postgres, replaced by #2 Use SQLite\n\n\
         ## Open problems and questions (1)\n- #3 Slow start\n"
    );
}

// scenario: command-line/overview as JSON
#[test]
fn overview_prints_json_with_complete_lists() {
    let cli = Cli::new();
    let empty = tempfile::tempdir().unwrap();
    let out = cli
        .command(empty.path(), &["overview", "--json"])
        .output()
        .unwrap();
    let none: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        none["events"],
        json!({ "count": 0, "first": null, "last": null })
    );
    for list in [
        "periods",
        "latest",
        "decisionsInForce",
        "notInForce",
        "open",
        "recentSessions",
    ] {
        assert_eq!(none[list], json!([]), "{list}");
    }
    assert_eq!(none["lastSession"], Value::Null);
    assert_eq!(none["specs"], Value::Null);

    cli.run(&["sync"]);
    let long = "title ".repeat(30).trim().to_owned();
    let summary = "done ".repeat(100).trim().to_owned();
    // More of each than the text shows.
    for n in 0..7 {
        let title = format!("Old {n} {long}");
        cli.run(&["record", "decision", &title, "--reason", "Why"]);
        // After the commit, each decision is followed by its withdrawal.
        let id = (2 + 2 * n).to_string();
        cli.run(&["record", "withdraw", &id, "--reason", "Gone"]);
    }
    for n in 0..7 {
        cli.run(&["record", "problem", &format!("Problem {n}")]);
    }
    // In a session without a summary, which ended before the one with it was recorded. It
    // opened a problem, so it has a digest: one that did nothing would be left out.
    cli.run(&["record", "problem", "Problem 7", "--session", "quiet"]);
    cli.run(&[
        "record", "decision", &long, "--reason", "Why", "--topic", "db",
    ]);
    cli.run(&["record", "session-end", "--session", "quiet"]);
    cli.run(&["record", "summary", &summary, "--session", "s"]);

    let data = json_of(&cli, &["overview", "--json"]);
    let text = cli.run(&["overview"]);
    assert_eq!(data["schemaVersion"], 2);
    assert_eq!(data["events"]["count"], 17);
    assert_eq!(data["events"]["last"].as_str().unwrap().len(), 20);
    assert_eq!(data["periods"][0]["events"], 17);
    assert_eq!(data["lastSession"]["summary"], summary);
    let recent = data["recentSessions"].as_array().unwrap();
    let of = |session: &str| recent.iter().find(|s| s["session"] == session).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(of("s")["summary"], summary, "complete");
    assert_eq!(of("s")["at"], data["lastSession"]["at"]);
    assert_eq!(of("quiet")["summary"], Value::Null);
    assert_eq!(of("quiet")["digest"], "opened problem: Problem 7");
    assert_eq!(of("quiet")["at"].as_str().unwrap().len(), 20);
    assert_eq!(data["latest"].as_array().unwrap().len(), 8);
    assert_eq!(data["latest"][0]["title"], long);
    assert_eq!(data["decisionsInForce"][0]["title"], long);
    assert_eq!(data["decisionsInForce"][0]["topic"], "db");
    assert_eq!(data["notInForce"][0]["status"], "withdrawn");
    assert_eq!(data["notInForce"][0]["replacedBy"], Value::Null);
    assert_eq!(data["open"][0]["noteType"], "problem");

    // The same entries in the same order, with the counts in the headings.
    for (list, heading) in [
        ("decisionsInForce", "Decisions in force"),
        ("notInForce", "No longer in force"),
        ("open", "Open problems and questions"),
    ] {
        let entries = data[list].as_array().unwrap();
        let (_, section) = text
            .split_once(&format!("## {heading} ({})\n", entries.len()))
            .unwrap_or_else(|| panic!("{heading}: {text}"));
        let lines = section.lines().take_while(|line| line.starts_with("- #"));
        for (line, entry) in lines.zip(entries) {
            let id = entry["id"].as_str().unwrap();
            assert!(line.starts_with(&format!("- #{id} ")), "{line}");
        }
    }
}

// scenario: event-log/two writers
#[test]
fn processes_can_write_at_the_same_time() {
    let cli = Cli::new();
    std::thread::scope(|s| {
        for process in 0..6 {
            let cli = &cli;
            s.spawn(move || cli.run(&["record", "finding", &format!("From {process}")]));
        }
    });
    let found = cli.run(&["recall", "from", "--limit", "10"]);
    for process in 0..6 {
        assert!(found.contains(&format!("From {process}")), "{found}");
    }
}

// scenario: file-links/order of results
#[test]
fn what_holds_about_exactly_a_path_comes_first() {
    let cli = Cli::new();
    cli.write("src/a.rs", "a");
    let decide = |title: &str, path: &str| {
        cli.run(&[
            "record", "decision", title, "--reason", "Why", "--path", path,
        ]);
    };
    decide("Exact", "src/a.rs");
    decide("Folder", "src");
    decide("Exact and withdrawn", "src/a.rs");
    decide("Exact and replaced", "src/a.rs");
    decide("Elsewhere", "docs");
    cli.run(&["record", "withdraw", "3", "--reason", "Gone"]);
    cli.run(&["record", "replace", "4", "--by", "5"]);
    let found = json_of(&cli, &["recall", "--path", "src/a.rs", "--json"]);
    let entries = found["decisions"].as_array().unwrap().iter();
    let ids: Vec<_> = entries.map(|entry| entry["id"].as_str().unwrap()).collect();
    assert_eq!(ids[..2], ["1", "2"]);
    let mut past = ids[2..].to_vec();
    past.sort_unstable();
    assert_eq!(past, ["3", "4"]);
}

// scenario: claude-tools/replace without the newer number
// scenario: claude-tools/summary without session
#[test]
fn a_tool_refuses_a_call_that_lacks_what_it_needs() {
    let cli = Cli::new();
    cli.run(&["record", "decision", "Use Postgres", "--reason", "Known"]);
    let before = json_of(&cli, &["overview", "--json"]);
    let answers = cli.tools(&[
        (
            "correct",
            json!({ "id": 1, "action": "replace", "reason": "Simpler" }),
        ),
        (
            "record",
            json!({ "kind": "session_summary", "body": "Chose Postgres" }),
        ),
    ]);
    assert!(answers.iter().all(|(_, error)| *error), "{answers:?}");
    assert!(answers[0].0.contains("in by"), "{answers:?}");
    assert!(answers[1].0.contains("needs a session id"), "{answers:?}");
    assert_eq!(json_of(&cli, &["overview", "--json"]), before);
}

// scenario: claude-tools/large limit
#[test]
fn the_recall_tool_gives_at_most_50_of_a_sort() {
    let cli = Cli::new();
    let mut store = aidb::store::Store::open(&cli.home.path().join("new folder/aidb.db")).unwrap();
    let project = aidb::project::Project::find(cli.repo.path()).unwrap();
    let ctx = aidb::event::Context {
        project: project.key,
        ..Default::default()
    };
    for number in 0..55 {
        let note = aidb::event::Event::Note {
            note_type: aidb::event::NoteType::Finding,
            title: format!("Zebra {number}"),
            body: String::new(),
            topic: None,
        };
        store.append(&ctx, &note).unwrap();
    }
    drop(store);
    let answer = &cli.tools(&[("recall", json!({ "query": "zebra", "limit": 1000 }))])[0].0;
    assert_eq!(answer.matches(" Zebra ").count(), 50, "{answer}");
}

// scenario: claude-tools/nothing stays locked
#[test]
fn the_server_closes_the_database_after_each_call() {
    let cli = Cli::new();
    let mut child = cli
        .command(cli.repo.path(), &["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut ask = |message: Value| {
        writeln!(input, "{message}").unwrap();
    };
    ask(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" } } }),
    );
    lines.next().unwrap().unwrap();
    ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    let db = cli.home.path().join("new folder/aidb.db");
    for id in 2..4 {
        let note = json!({ "kind": "finding", "title": format!("Call {id}") });
        ask(
            json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {
            "name": "record", "arguments": note } }),
        );
        let answer: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
        assert_eq!(answer["id"], id, "{answer}");
        assert_ne!(answer["result"]["isError"], true, "{answer}");
        // SQLite removes this file when the last program closes the database.
        assert!(db.exists() && !db.with_extension("db-wal").exists());
    }
    ask(
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
        "name": "recap", "arguments": {} } }),
    );
    let answer: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(answer["id"], 4, "{answer}");
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert!(!db.with_extension("db-wal").exists());
    assert!(child.try_wait().unwrap().is_none(), "the server still runs");
    drop(ask);
    drop(input);
    assert!(child.wait().unwrap().success());
}

// scenario: secret-filtering/paths and commits
#[test]
fn secrets_in_a_path_or_a_commit_title_are_hidden() {
    let cli = Cli::new();
    let secret = format!("ghp_{}", "a1B2".repeat(10));
    cli.commit(&format!("Add key {secret}"));
    cli.run(&["sync"]);
    let path = format!("keys/{secret}");
    cli.run(&["record", "finding", "Key file", "--path", &path]);
    let found = cli.run(&["recall", "key"]);
    assert!(found.contains("Add key [private]"), "{found}");
    assert!(found.contains("Files: keys/[private]"), "{found}");
    for file in std::fs::read_dir(cli.home.path().join("new folder")).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("ghp_"));
    }
}

// scenario: project-connection/not on the path
#[test]
fn init_refuses_when_aidb_is_not_on_the_path() {
    let cli = Cli::new();
    let name = format!("aidb{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap();
    // The computer that runs this can have aidb installed.
    let without = std::env::split_paths(&path).filter(|dir| !dir.join(&name).exists());
    let without = std::env::join_paths(without).unwrap();
    for args in [&["init"][..], &["init", "--repo"]] {
        let mut command = cli.command(cli.repo.path(), args);
        let out = command.env("PATH", &without).output().unwrap();
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success());
        assert!(error.contains("not on your PATH"), "{error}");
        assert!(error.contains("cargo install --path ."), "{error}");
    }
    for name in [".claude", ".mcp.json", "CLAUDE.md", ".work", ".gitignore"] {
        assert!(!cli.repo.path().join(name).exists(), "{name}");
    }
}

// scenario: command-line/text from standard input
#[test]
fn a_dash_reads_the_text_from_standard_input() {
    let cli = Cli::new();
    for (args, text) in [
        (&["decision", "Use SQLite", "--reason", "-"][..], "One file"),
        (&["finding", "Slow start", "--body", "-"], "Two seconds"),
        (&["summary", "-", "--session", "s1"], "Chose SQLite"),
    ] {
        let args = [&["record"], args].concat();
        let (ok, _) = cli.run_with(&args, &format!("  {text}\nand more\n"));
        assert!(ok, "{args:?}");
        let shown = cli.run(&["recall", "sqlite", "slow"]) + &cli.run(&["overview"]);
        assert!(shown.contains(text), "{shown}");
        let before = cli.run(&["overview"]);
        assert!(!cli.run_with(&args, " \n").0, "{args:?}");
        assert_eq!(cli.run(&["overview"]), before);
    }
}

// scenario: command-line/recall without question
#[test]
fn recall_needs_a_query_or_a_path() {
    let cli = Cli::new();
    let (ok, error) = cli.run_in(cli.repo.path(), &["recall"]);
    assert!(!ok && error.contains("required"), "{error}");
    assert!(cli.run(&["recall", "--path", "src"]).contains("about src"));
}

// scenario: command-line/commit of a record
#[test]
fn a_record_keeps_the_commit_that_is_checked_out() {
    let cli = Cli::new();
    cli.run(&["record", "finding", "On the first"]);
    cli.commit("Second commit");
    cli.run(&["record", "finding", "On the second"]);
    let db = rusqlite::Connection::open(cli.home.path().join("new folder/aidb.db")).unwrap();
    for (title, commit) in [("On the first", "HEAD~1"), ("On the second", "HEAD")] {
        let stored: String = db
            .query_row(
                "SELECT commit_sha FROM event WHERE json_extract(payload, '$.title') = ?1",
                [title],
                |r| r.get(0),
            )
            .unwrap();
        let out = Command::new("git")
            .arg("-C")
            .arg(cli.repo.path())
            .args(["rev-parse", commit])
            .output()
            .unwrap();
        assert_eq!(stored, String::from_utf8(out.stdout).unwrap().trim());
    }
}
