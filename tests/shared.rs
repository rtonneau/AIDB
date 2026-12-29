//! A project that keeps its memory in the repository, in `.work/aidb/`.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::{Value, json};

const REMOTE: &str = "https://github.com/some-owner/some-app.git";

struct Repo {
    /// Holds the checkout, its clones and the per-user database.
    dir: tempfile::TempDir,
    checkout: PathBuf,
}

impl Repo {
    /// A repository with one commit, and a repo database when `shared`.
    fn new(shared: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir(&checkout).unwrap();
        let repo = Self { dir, checkout };
        repo.git(&["init", "-q"]);
        repo.git(&["remote", "add", "origin", REMOTE]);
        repo.commit("First commit");
        if shared {
            aidb::shared::create(&repo.checkout).unwrap();
        }
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.checkout)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, title: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", title]);
    }

    /// Commits the committed file and gives a clone of the repository.
    fn clone(&self) -> Self {
        self.git(&["add", ".work/aidb/aidb.db"]);
        self.commit("Share the memory");
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("clone");
        self.git(&["clone", "-q", ".", checkout.to_str().unwrap()]);
        let clone = Self { dir, checkout };
        clone.git(&["remote", "set-url", "origin", REMOTE]);
        clone
    }

    fn per_user(&self) -> PathBuf {
        self.dir.path().join("user/aidb.db")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.checkout.join(".work/aidb").join(name)
    }

    /// The bytes of the committed file.
    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.file("aidb.db")).unwrap()
    }

    fn committed(&self) -> Connection {
        Connection::open(self.file("aidb.db")).unwrap()
    }

    fn forget_local(&self) {
        for name in ["local.db", "local.db-wal", "local.db-shm"] {
            let _ = std::fs::remove_file(self.file(name));
        }
        assert!(!self.file("local.db").exists());
    }

    fn try_run(&self, args: &[&str], input: &str) -> (bool, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aidb"))
            .args(args)
            .current_dir(&self.checkout)
            .env("AIDB_PATH", self.per_user())
            .env_remove("CLAUDE_PROJECT_DIR")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A command that doesn't read its input can be gone already.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let out = child.wait_with_output().unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn run(&self, args: &[&str]) -> String {
        let (ok, out, error) = self.try_run(args, "");
        assert!(ok, "{args:?}: {error}");
        out
    }

    fn fails(&self, args: &[&str]) -> String {
        let (ok, out, error) = self.try_run(args, "");
        assert!(!ok, "{args:?}: {out}");
        error
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.run(&[args, &["--json"]].concat())).unwrap()
    }

    /// Records with these arguments and gives the id.
    fn record(&self, args: &[&str]) -> String {
        let done = self.json(&[&["record"], args].concat());
        done["id"].as_str().unwrap().to_owned()
    }

    fn decide(&self, title: &str) -> String {
        self.record(&["decision", title, "--reason", "Why"])
    }

    fn hook(&self, moment: &str, event: &str) -> String {
        let input = json!({ "session_id": "s1", "cwd": self.checkout, "hook_event_name": event });
        let (ok, out, error) = self.try_run(&["hook", moment], &input.to_string());
        assert!(ok, "{error}");
        out
    }

    fn tool(&self, name: &str, arguments: Value) -> String {
        let messages = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" } } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                "name": name, "arguments": arguments } }),
        ];
        let input = messages.map(|m| m.to_string() + "\n").concat();
        let (_, out, _) = self.try_run(&["mcp"], &input);
        let answer: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
        assert_ne!(answer["result"]["isError"], true, "{answer}");
        answer["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// What a person sees. Entries of the same second are sorted, because a commit and a decision
    /// have no order between them.
    fn seen(&self) -> (Value, Value) {
        let mut overview = self.json(&["overview"]);
        let mut found = self.json(&["recall", "why", "commit", "--limit", "50"]);
        for list in [&mut overview["latest"], &mut found["others"]] {
            let list = list.as_array_mut().unwrap();
            list.sort_by_key(|entry| entry["id"].to_string());
        }
        (overview, found)
    }
}

/// Reads one column of every row.
fn column<T: rusqlite::types::FromSql>(db: &Connection, sql: &str) -> Vec<T> {
    db.prepare(sql)
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn is_random_id(id: &str) -> bool {
    id.len() == 8
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

// scenario: command-line/show the path
#[test]
fn a_repo_database_is_used_everywhere_instead_of_the_per_user_one() {
    let repo = Repo::new(true);
    let id = repo.decide("From the command line");
    let other = repo.per_user().with_file_name("other.db");
    repo.run(&[
        "--db",
        other.to_str().unwrap(),
        "record",
        "finding",
        "With --db",
    ]);
    let start = repo.hook("session-start", "SessionStart");
    assert!(start.contains(&format!("#{id} From the command line")));
    assert!(start.contains("First commit") && start.contains("With --db"));
    repo.tool(
        "record",
        json!({ "kind": "decision", "title": "From a tool", "body": "Why" }),
    );
    let answer = repo.tool(
        "correct",
        json!({ "id": id, "action": "withdraw", "reason": "Test" }),
    );
    assert_eq!(answer, format!("Corrected #{id}"));
    assert!(
        repo.tool("recall", json!({ "query": "tool" }))
            .contains("From a tool")
    );
    assert!(!repo.per_user().exists() && !other.exists());

    // The path is of the local file, where any SQLite client finds the views.
    let path = PathBuf::from(repo.run(&["path"]).trim());
    assert_eq!(
        path.canonicalize().unwrap(),
        repo.file("local.db").canonicalize().unwrap()
    );
    let local = Connection::open(path).unwrap();
    let withdrawn = column::<String>(&local, "SELECT id FROM decisions WHERE in_force = 0");
    assert_eq!(withdrawn, [id]);
    let titles = column::<String>(&local, "SELECT title FROM history ORDER BY title");
    assert_eq!(
        titles,
        [
            "First commit",
            "From a tool",
            "From the command line",
            "With --db"
        ]
    );

    // All projects are in the per-user database.
    let plain = Repo::new(false);
    plain.decide("Elsewhere");
    let user = plain.per_user();
    let all = [
        "--db",
        user.to_str().unwrap(),
        "recall",
        "--all",
        "elsewhere",
        "tool",
    ];
    let found = repo.run(&all);
    assert!(
        found.contains("Elsewhere") && !found.contains("From a tool"),
        "{found}"
    );
    let ask = json!({ "query": "tool", "all_projects": true });
    assert!(repo.tool("recall", ask).contains("Nothing found"));
}

// scenario: shared-database/repo without opting in
#[test]
fn a_project_without_a_repo_database_uses_the_per_user_one() {
    let repo = Repo::new(false);
    assert_eq!(repo.decide("Use SQLite"), "1");
    assert_eq!(
        repo.run(&["path"]).trim(),
        repo.per_user().display().to_string()
    );
    assert!(repo.per_user().exists());
    assert!(!repo.checkout.join(".work").exists());
}

#[test]
fn the_committed_file_holds_authored_events_that_name_each_other_by_id() {
    let repo = Repo::new(true);
    repo.hook("session-start", "SessionStart");
    let old = repo.decide("Use Postgres");
    let new = repo.record(&[
        "decision",
        "Use SQLite",
        "--reason",
        "Why",
        "--replaces",
        &old,
    ]);
    let newest = repo.decide("Use files");
    repo.record(&["replace", &new, "--by", &newest]);
    repo.record(&["problem", "Slow start"]);
    repo.record(&["summary", "Chose storage", "--session", "s1"]);
    repo.hook("session-end", "SessionEnd");

    let db = repo.committed();
    let ids = column::<String>(&db, "SELECT id FROM event ORDER BY seq");
    assert!(ids.iter().all(|id| is_random_id(id)), "{ids:?}");
    assert_eq!(ids[..3], [old.clone(), new.clone(), newest.clone()]);
    assert_eq!(
        column::<i64>(&db, "SELECT seq FROM event ORDER BY seq"),
        [1, 2, 3, 4, 5, 6]
    );
    assert_eq!(column::<i64>(&db, "SELECT DISTINCT purged FROM event"), [0]);
    assert_eq!(
        column::<String>(&db, "SELECT kind FROM event ORDER BY seq"),
        [
            "decision",
            "decision",
            "decision",
            "correction",
            "note",
            "session_summary"
        ]
    );
    let payloads = column::<String>(&db, "SELECT payload FROM event ORDER BY seq");
    let payload = |n: usize| serde_json::from_str::<Value>(&payloads[n]).unwrap();
    assert_eq!(payload(1)["replaces"], old);
    assert_eq!(payload(3)["target"], new);
    assert_eq!(payload(3)["change"]["by"], newest);
    assert!(db.execute("DELETE FROM event", []).is_err());
    drop(db);

    let mut files: Vec<_> = std::fs::read_dir(repo.file(""))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("aidb"))
        .collect();
    files.sort();
    assert_eq!(files, ["aidb.db"], "no journal and no WAL files");
}

// scenario: shared-database/nothing local published
#[test]
fn what_aidb_writes_in_the_committed_file_names_no_folder_and_no_project() {
    let repo = Repo::new(true);
    let checkout = repo.checkout.canonicalize().unwrap();
    let checkout = checkout.to_str().unwrap().trim_start_matches(r"\\?\");
    let home = std::env::home_dir().unwrap();
    let home = home.to_str().unwrap();
    let inside = format!("{checkout}/src/a.rs");
    let outside = format!("{home}/notes.txt");
    let address = format!("file:///{outside}");
    let id = repo.record(&[
        "decision",
        "Move it",
        "--reason",
        "Why",
        "--path",
        &inside,
        "--path",
        &outside,
        "--path",
        &address,
        "--path",
        "../elsewhere",
        "--path",
        "root/home/me/app",
        "--path",
        &format!("@{checkout}/src/a.rs"),
        "--path",
        &format!("\"{home}/b.txt\""),
    ]);
    repo.record(&["session-end", "--session", "s", "--summary", "Moved it"]);
    // Only a path outside the project is nothing to change.
    let error = repo.fails(&["record", "amend", &id, "--path", &outside]);
    assert!(error.contains("the correction changes nothing"), "{error}");
    // The id of a session is committed with its summary.
    for folder in [checkout, home] {
        let session = format!("{folder}/s2");
        let error = repo.fails(&["record", "summary", "Done", "--session", &session]);
        assert!(error.contains("the session id holds a folder"), "{error}");
    }
    // The project gets another key.
    let remote = "https://github.com/some-owner/renamed.git";
    repo.git(&["remote", "set-url", "origin", remote]);
    repo.run(&["sync"]);
    let overview = repo.run(&["overview"]);
    assert!(
        overview.starts_with("# github.com/some-owner/renamed\n2 events"),
        "{overview}"
    );

    let text = String::from_utf8_lossy(&repo.bytes()).to_lowercase();
    for local in [checkout, home, "github.com/some-owner", "project_linked"] {
        for spelling in [
            local.to_owned(),
            local.replace('\\', "/"),
            local.replace('\\', r"\\"),
        ] {
            assert!(!text.contains(&spelling.to_lowercase()), "{spelling}");
        }
    }
    assert!(!text.contains("elsewhere") && !text.contains("notes.txt"));
    let paths = column::<String>(&repo.committed(), "SELECT paths FROM event WHERE seq = 1");
    assert_eq!(paths, [r#"["src/a.rs","root/home/me/app"]"#]);
}

// scenario: shared-database/nothing local published
#[test]
fn a_text_that_mentions_a_local_folder_is_kept_and_reported() {
    const WARNING: &str = ". A text mentions a local folder path, which will be published with \
                           the committed file";
    let repo = Repo::new(true);
    let checkout = repo.git(&["rev-parse", "--show-toplevel"]);
    let home = std::env::home_dir().unwrap();
    let home = home.to_str().unwrap();
    let title = format!("Build with -I{checkout}/include");
    let args = ["decision", &title, "--reason", "See src/app"];
    let done = repo.json(&[&["record"][..], &args].concat());
    assert_eq!(done["localPath"], true);
    let id = done["id"].as_str().unwrap();
    let found = repo.json(&["recall", "build"]);
    assert_eq!(found["decisions"][0]["title"], title);

    let shouted = home.to_uppercase();
    for (args, text) in [
        (&["finding", "a", "--body"][..], home),
        (&["problem", "b", "--topic"], home),
        (&["amend", id, "--body"], &shouted),
        (&["withdraw", id, "--reason"], &home.replace('\\', "/")),
        (&["summary", "--session", "s"], home),
        (&["session-end", "--session", "s", "--summary"], home),
    ] {
        let shown = repo.run(&[&["record"], args, &[text]].concat());
        assert!(shown.trim_end().ends_with(WARNING), "{args:?}: {shown}");
    }
    let payloads = column::<String>(&repo.committed(), "SELECT payload FROM event");
    let body = |payload: &String| serde_json::from_str::<Value>(payload).unwrap()["body"].clone();
    assert!(payloads.iter().any(|payload| body(payload) == home));

    let correct = |reason: &str| {
        let args = json!({ "id": id, "action": "amend", "title": "Build", "reason": reason });
        repo.tool("correct", args)
    };
    assert_eq!(correct(home), format!("Corrected #{id}{WARNING}"));
    assert_eq!(correct("Shorter"), format!("Corrected #{id}"));
    let note = |body: &str| {
        let args = json!({ "kind": "finding", "title": "From a tool", "body": body });
        repo.tool("record", args)
    };
    assert!(note(home).ends_with(WARNING));
    // What was left out is not published.
    assert!(!note(&format!("<private>{home}</private>")).contains(WARNING));

    // Nothing is published from the per-user database.
    let plain = Repo::new(false);
    let done = plain.json(&["record", "finding", home]);
    assert_eq!(done["localPath"], false);
    assert_eq!(plain.run(&["record", "finding", home]), "Recorded #2\n");
}

// scenario: shared-database/commits stay local
#[test]
fn commits_sessions_and_reminders_leave_the_committed_file_alone() {
    let repo = Repo::new(true);
    let decision = repo.decide("Use SQLite");
    // So that the reminder is due.
    let local = Connection::open(repo.file("local.db")).unwrap();
    local
        .execute_batch(
            "DROP TRIGGER event_no_update;
             UPDATE event SET recorded_at = '2026-01-01T00:00:00Z';",
        )
        .unwrap();
    let before = repo.bytes();
    repo.commit("Second commit");
    assert_eq!(repo.json(&["sync"])["added"], 1);
    repo.hook("session-start", "SessionStart");
    repo.commit("Third commit");
    assert!(repo.hook("remind", "PostToolUse").contains("AIDB reminder"));
    repo.hook("session-end", "SessionEnd");
    repo.run(&["recall", "sqlite"]);
    repo.run(&["rebuild"]);
    assert_eq!(repo.bytes(), before);

    let count = |sql: &str| column::<i64>(&local, sql)[0];
    assert_eq!(
        count("SELECT count(*) FROM history WHERE kind = 'commit'"),
        3
    );
    let ended = "SELECT count(*) FROM session WHERE id = 's1' AND ended_at IS NOT NULL";
    assert_eq!(count(ended), 1);
    assert_eq!(count("SELECT count(*) FROM reminder"), 1);
    let search = "SELECT count(*) FROM entry_text WHERE entry_text MATCH 'sqlite OR third'";
    assert_eq!(count(search), 2);

    // What git recorded can't be corrected, and its id is known.
    let commit = repo.git(&["rev-parse", "--short=12", "HEAD"]);
    let error = repo.fails(&["record", "replace", &commit, "--by", &decision]);
    assert!(
        error.contains(&format!("#{commit} is a commit, not a decision")),
        "{error}"
    );
}

#[test]
fn a_session_end_with_a_summary_is_committed_as_a_summary() {
    let repo = Repo::new(true);
    repo.record(&["session-start", "--session", "s1"]);
    let end = [
        "session-end",
        "--session",
        "s1",
        "--summary",
        "Chose SQLite",
    ];
    let id = repo.record(&end);
    let row = repo.committed().query_row(
        "SELECT id, kind, session, payload FROM event",
        [],
        |r| -> rusqlite::Result<[String; 4]> { Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]) },
    );
    let [stable, kind, session, payload] = row.unwrap();
    assert_eq!([stable, kind, session], [&id, "session_summary", "s1"]);
    assert!(payload.contains("Chose SQLite"));
    let local = Connection::open(repo.file("local.db")).unwrap();
    let ended = column::<Option<String>>(&local, "SELECT ended_at FROM session");
    assert!(ended[0].is_some());
    drop(local);

    repo.forget_local();
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["lastSession"]["summary"], "Chose SQLite");
}

// scenario: shared-database/fresh clone
#[test]
fn a_clone_has_the_authored_events_and_reads_its_commits_from_git() {
    let repo = Repo::new(true);
    let old = repo.decide("Use Postgres");
    let new = repo.decide("Use SQLite");
    repo.record(&["replace", &old, "--by", &new]);
    repo.record(&["question", "Why so slow?"]);
    repo.record(&["summary", "Chose storage", "--session", "s1"]);
    let clone = repo.clone();
    assert!(!clone.file("local.db").exists());
    repo.run(&["sync"]);

    let (mine, theirs) = (repo.seen(), clone.seen());
    assert_eq!(theirs, mine);
    assert_eq!(theirs.0["events"]["count"], 5);
    assert_eq!(theirs.0["lastSession"]["summary"], "Chose storage");
    assert_eq!(theirs.0["notInForce"][0]["replacedBy"]["id"], new);
    let commits = |seen: &Value| -> Vec<String> {
        let others = seen["others"].as_array().unwrap().iter();
        others
            .filter(|entry| entry["kind"] == "commit")
            .map(|entry| entry["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let shas = repo.git(&["log", "--format=%H"]);
    let known = commits(&repo.json(&["recall", "commit", "memory"]));
    assert_eq!(known.len(), 2);
    assert!(known.iter().all(|id| shas.contains(id.as_str())), "{shas}");

    // The ids of commits come from git, so they are the same in a new local file.
    repo.forget_local();
    assert_eq!(commits(&repo.json(&["recall", "commit", "memory"])), known);
}

// scenario: shared-database/reference after merge
#[test]
fn an_id_names_the_same_event_after_the_local_file_is_rebuilt() {
    let repo = Repo::new(true);
    repo.run(&["sync"]);
    let first = repo.decide("Use Postgres");
    let second = repo.decide("Use SQLite");
    let problem = repo.record(&["problem", "Slow start"]);
    repo.forget_local();
    repo.record(&["replace", &first, "--by", &format!("#{second}")]);
    repo.forget_local();
    repo.record(&["amend", &second, "--title", "Use SQLite 3"]);
    repo.record(&["resolve", &problem, "--reason", "Cached"]);
    let error = repo.fails(&["record", "replace", &first, "--by", &second]);
    assert!(
        error.contains(&format!("#{first} was already replaced by #{second}")),
        "{error}"
    );
    let error = repo.fails(&["record", "withdraw", "zzzzzzzz", "--reason", "x"]);
    assert!(error.contains("there is no decision or note #zzzzzzzz"));
    // The row numbers of the local file are not ids.
    repo.fails(&["record", "withdraw", "2", "--reason", "x"]);

    let before = repo.seen();
    assert_eq!(before.0["decisionsInForce"][0]["title"], "Use SQLite 3");
    assert_eq!(before.0["notInForce"][0]["id"], first);
    assert_eq!(before.0["open"], json!([]));
    repo.run(&["rebuild"]);
    assert_eq!(repo.seen(), before);
    repo.forget_local();
    assert_eq!(repo.seen(), before);
}

/// Adds an event as a merge of two branches would.
fn put(db: &Connection, seq: i64, id: &str, kind: &str, payload: Value) {
    db.execute(
        "INSERT INTO event (id, seq, at, recorded_at, paths, kind, payload)
         VALUES (?1, ?2, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', '[]', ?3, ?4)",
        rusqlite::params![id, seq, kind, payload.to_string()],
    )
    .unwrap();
}

#[test]
fn events_are_replayed_by_sequence_and_then_by_id() {
    let repo = Repo::new(true);
    let decision = |title: &str, replaces: Value| {
        json!({ "kind": "decision", "title": title, "reason": "Why", "topic": null,
            "replaces": replaces })
    };
    let amend = |title: &str| {
        json!({ "kind": "correction", "target": "azzzzzzz", "reason": "", "change":
            { "action": "amend", "title": title, "body": null, "topic": null } })
    };
    let db = repo.committed();
    // Not in the order that they are replayed in, and all in the same second.
    put(&db, 4, "aaaaaaaa", "correction", amend("Last"));
    put(&db, 3, "bbbbbbbb", "correction", amend("Before"));
    put(
        &db,
        2,
        "zbranch2",
        "decision",
        decision("Two", json!("azzzzzzz")),
    );
    put(
        &db,
        2,
        "abranch1",
        "decision",
        decision("One", json!("azzzzzzz")),
    );
    put(&db, 1, "azzzzzzz", "decision", decision("Old", json!(null)));
    // What it replaces is not in the file.
    put(
        &db,
        5,
        "mmmmmmmm",
        "decision",
        decision("Alone", json!("nowhere1")),
    );
    drop(db);

    let overview = repo.json(&["overview"]);
    let old = &overview["notInForce"][0];
    assert_eq!(old["title"], "Last");
    assert_eq!(
        old["replacedBy"],
        json!({ "id": "zbranch2", "title": "Two" })
    );
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 3);

    // The next event comes after the highest number, whatever the rows are.
    let next = repo.decide("Next");
    let last = column::<String>(
        &repo.committed(),
        "SELECT id FROM event WHERE seq = (SELECT max(seq) FROM event) AND seq = 6",
    );
    assert_eq!(last, [next]);
    let before = repo.seen();
    repo.forget_local();
    assert_eq!(repo.seen(), before);
}

#[test]
fn an_event_that_is_only_in_the_committed_file_is_found_on_the_next_use() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    // As when aidb is stopped after it wrote the committed file.
    let payload = json!({ "kind": "note", "note_type": "problem", "title": "Interrupted",
        "body": "", "topic": null });
    put(&repo.committed(), 2, "interrup", "note", payload);
    repo.record(&["resolve", "interrup", "--reason", "Found"]);
    assert!(
        repo.run(&["recall", "interrupted"])
            .contains("#interrup Interrupted")
    );
}

// scenario: shared-database/fresh clone
#[test]
fn a_first_use_that_fails_names_the_event_and_the_next_one_reads_the_commits() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    repo.forget_local();
    let db = repo.committed();
    // Written by hand, or by a version that didn't raise the number.
    put(&db, 2, "unknown1", "poem", json!({ "kind": "poem" }));
    let error = repo.fails(&["overview"]);
    assert!(error.contains("could not apply event #unknown1"), "{error}");
    assert!(repo.file("local.db").exists());
    db.execute_batch("DROP TRIGGER event_no_delete; DELETE FROM event WHERE id = 'unknown1';")
        .unwrap();
    let overview = repo.run(&["overview"]);
    assert!(
        overview.contains("First commit") && overview.contains("Use SQLite"),
        "{overview}"
    );
}

#[test]
fn a_replacement_that_is_not_in_the_file_does_not_stop_later_commands() {
    let repo = Repo::new(true);
    let id = repo.decide("Use Postgres");
    let payload = json!({ "kind": "correction", "target": id, "reason": "",
        "change": { "action": "replaced_by", "by": "nowhere1" } });
    put(&repo.committed(), 2, "dangling", "correction", payload);
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["notInForce"][0]["status"], "replaced");
    assert_eq!(overview["notInForce"][0]["replacedBy"], Value::Null);
    assert!(repo.run(&["recall", "postgres"]).contains("| replaced"));
    repo.record(&["amend", &id, "--title", "Use Postgres 18"]);
    repo.record(&[
        "decision",
        "Use SQLite",
        "--reason",
        "Why",
        "--replaces",
        &id,
    ]);
    repo.run(&["rebuild"]);
    let shown = repo.run(&["overview"]);
    assert!(shown.contains("Use Postgres 18, replaced by"), "{shown}");
}

#[test]
fn the_files_of_a_repo_database_are_not_taken_for_a_per_user_one() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let plain = Repo::new(false);
    for name in ["aidb.db", "local.db"] {
        let file = repo.file(name);
        let before = std::fs::read(&file).unwrap();
        for command in [&["record", "finding", "x"][..], &["recall", "--all", "x"]] {
            let error = plain.fails(&[&["--db", file.to_str().unwrap()], command].concat());
            assert!(error.contains("belongs to a repo database"), "{error}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), before, "{name}");
        assert!(!repo.file(&format!("{name}-wal")).exists());
    }
    // Nor is a per-user database in the place of the committed file.
    plain.decide("Elsewhere");
    std::fs::copy(plain.per_user(), repo.file("aidb.db")).unwrap();
    let error = repo.fails(&["overview"]);
    assert!(error.contains("is not a repo database"), "{error}");
}

#[test]
fn a_committed_file_from_a_newer_version_is_refused_and_left_alone() {
    let repo = Repo::new(true);
    repo.committed()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let before = repo.bytes();
    for args in [
        &["overview"][..],
        &["record", "finding", "x"],
        &["recall", "x"],
    ] {
        let error = repo.fails(args);
        assert!(
            error.contains("version 99, which needs a newer aidb"),
            "{error}"
        );
    }
    assert_eq!(repo.bytes(), before);
    assert!(!repo.file("local.db").exists() && !repo.per_user().exists());
}

#[test]
fn sessions_can_write_to_one_checkout_at_the_same_time() {
    let repo = Repo::new(true);
    std::thread::scope(|s| {
        for t in 0..4 {
            let repo = &repo;
            s.spawn(move || {
                for n in 0..5 {
                    repo.decide(&format!("{t}-{n}"));
                }
            });
        }
    });
    let numbers = column::<i64>(&repo.committed(), "SELECT seq FROM event ORDER BY seq");
    assert_eq!(numbers, (1..=20).collect::<Vec<_>>());
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 20);
    assert_eq!(overview["events"]["count"], 21, "and one commit");
}

#[test]
fn purge_is_refused_rather_than_done_by_half() {
    let repo = Repo::new(true);
    let id = repo.decide("Use SQLite");
    let error = repo.fails(&["purge", &id, "--yes"]);
    assert!(error.contains("does not work in a repo database yet"));
    assert!(repo.run(&["recall", "sqlite"]).contains("Use SQLite"));
}

#[test]
fn a_linked_worktree_has_its_own_copy() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    repo.git(&["add", ".work/aidb/aidb.db"]);
    repo.commit("Share the memory");
    let tree = repo.dir.path().join("tree");
    repo.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);
    let before = repo.bytes();
    let in_tree = |args: &[&str]| repo.run(&[&["-C", tree.to_str().unwrap()], args].concat());
    in_tree(&["record", "finding", "Only on this branch"]);
    let shown = in_tree(&["overview"]);
    assert!(shown.contains("Only on this branch") && shown.contains("Use SQLite"));
    assert!(!repo.run(&["overview"]).contains("Only on this branch"));
    assert_eq!(repo.bytes(), before);
    assert!(Path::new(&tree).join(".work/aidb/local.db").exists());
}
