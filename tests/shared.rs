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
        // `init` looks for aidb on the PATH.
        let exe = Path::new(env!("CARGO_BIN_EXE_aidb"));
        let mut path = vec![exe.parent().unwrap().to_path_buf()];
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        let mut child = Command::new(exe)
            .env("PATH", std::env::join_paths(path).unwrap())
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
    std::fs::write(repo.file("aidb.db"), "").unwrap();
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
fn events_that_git_brings_appear_and_those_of_another_branch_disappear() {
    let repo = Repo::new(true);
    let first = repo.decide("Use SQLite");
    let clone = repo.clone();
    let titles = |repo: &Repo| -> Vec<String> {
        let overview = repo.json(&["overview"]);
        let mut titles: Vec<_> = ["decisionsInForce", "notInForce", "open"]
            .iter()
            .flat_map(|list| overview[*list].as_array().unwrap())
            .map(|entry| entry["title"].as_str().unwrap().to_owned())
            .collect();
        titles.sort();
        titles
    };
    let share = |repo: &Repo| {
        repo.git(&["add", ".work/aidb/aidb.db"]);
        repo.commit("Share the memory");
    };
    assert_eq!(titles(&repo), ["Use SQLite"]);
    let main = repo.git(&["branch", "--show-current"]);

    // More events, by a pull.
    clone.decide("Pulled");
    share(&clone);
    let from = clone.checkout.to_str().unwrap();
    repo.git(&["pull", "-q", "--ff-only", from, &main]);
    assert_eq!(titles(&repo), ["Pulled", "Use SQLite"]);

    // Two branches that have the same number of events, and the same numbers.
    repo.git(&["checkout", "-q", "-b", "left"]);
    let left = repo.decide("Left");
    share(&repo);
    repo.git(&["checkout", "-q", "-b", "right", &main]);
    assert_eq!(titles(&repo), ["Pulled", "Use SQLite"], "fewer");
    repo.record(&["problem", "Right"]);
    share(&repo);
    assert_eq!(titles(&repo), ["Pulled", "Right", "Use SQLite"]);
    repo.git(&["checkout", "-q", "left"]);
    assert_eq!(titles(&repo), ["Left", "Pulled", "Use SQLite"], "others");
    assert!(repo.run(&["recall", "right"]).contains("Nothing found"));
    // What came with a branch can be corrected there, and is unknown elsewhere.
    repo.record(&["replace", &first, "--by", &left]);
    share(&repo);
    repo.git(&["checkout", "-q", "right"]);
    let error = repo.fails(&["record", "withdraw", &left, "--reason", "x"]);
    assert!(error.contains("there is no decision or note"), "{error}");
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["notInForce"], json!([]));

    // A merge that takes the file of one side.
    repo.git(&["checkout", "-q", &main]);
    repo.commit("On main");
    repo.git(&["merge", "-q", "--no-edit", "left"]);
    assert_eq!(titles(&repo), ["Left", "Pulled", "Use SQLite"]);
    let seen = repo.seen();
    repo.forget_local();
    repo.run(&["sync"]);
    // The commits of the other branch stay known, as in the per-user database.
    assert_eq!(repo.seen().0["notInForce"], seen.0["notInForce"]);
}

/// Changes the committed file as git would, between opening it and writing to it.
#[test]
fn nothing_is_recorded_on_top_of_a_file_that_git_just_changed() {
    let repo = Repo::new(true);
    repo.decide("Before");
    let old = repo.bytes();
    repo.decide("After");
    let new = repo.bytes();

    let mut store = open(&repo);
    std::fs::write(repo.file("aidb.db"), &old).unwrap();
    let event = aidb::event::Event::Note {
        note_type: aidb::event::NoteType::Finding,
        title: "Lost?".into(),
        body: String::new(),
        topic: None,
    };
    let error = store.append(&context(), &event).unwrap_err().to_string();
    assert!(error.contains("Try again"), "{error}");
    drop(store);
    assert_eq!(repo.bytes(), old);
    assert!(!repo.run(&["overview"]).contains("After"));
    std::fs::write(repo.file("aidb.db"), &new).unwrap();
    assert!(repo.run(&["overview"]).contains("After"));
    repo.record(&["finding", "Now it works"]);
}

const SECRET: &str = "hunter2correcthorse";

/// Records a decision with the secret in every place that a text can be in, and enough around it
/// to fill several pages. Gives its id.
fn record_secret(repo: &Repo) -> String {
    let old = repo.decide("Old");
    let title = format!("Key is {SECRET}");
    let id = repo.record(&[
        "decision",
        &title,
        "--reason",
        SECRET,
        "--topic",
        SECRET,
        "--path",
        &format!("src/{SECRET}.rs"),
        "--replaces",
        &old,
    ]);
    for n in 0..12 {
        repo.record(&["finding", "Filler", "--body", &format!("{n} ").repeat(400)]);
    }
    let body = format!("{SECRET} ").repeat(300);
    repo.record(&["amend", &id, "--body", &body, "--reason", SECRET]);
    repo.record(&["withdraw", &id, "--reason", SECRET]);
    id
}

/// Whether the secret is in any file of the repo database, journals included.
fn holds_secret(repo: &Repo) -> bool {
    std::fs::read_dir(repo.file("")).unwrap().any(|file| {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        // Search splits text into words and can cut off how a word starts.
        String::from_utf8_lossy(&bytes).contains(&SECRET[1..])
    })
}

/// The ids of the purged events, by sequence.
fn purged(repo: &Repo) -> Vec<String> {
    column(
        &repo.committed(),
        "SELECT id FROM event WHERE purged = 1 ORDER BY seq",
    )
}

#[test]
fn a_purge_removes_the_text_from_both_files() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    assert!(holds_secret(&repo));
    let before = repo.bytes();
    assert!(
        repo.fails(&["purge", &id])
            .contains(&format!("the text of #{id}"))
    );
    assert_eq!(repo.bytes(), before);

    let answer = repo.run(&["purge", &format!("#{id}"), "--yes"]);
    assert!(answer.starts_with("Removed the text of 3 events\n"));
    assert!(answer.contains("The git history still holds the text"));
    assert!(!holds_secret(&repo));
    assert_eq!(purged(&repo).len(), 3);
    let overview = repo.json(&["overview"]);
    let decisions = overview["notInForce"].as_array().unwrap();
    assert_eq!(decisions[0]["title"], "[purged]");
    assert_eq!(decisions[0]["status"], "withdrawn");
    assert_eq!(decisions[1]["replacedBy"]["id"], id, "how events relate");
    assert_eq!(overview["events"]["count"], 15);

    let db = repo.committed();
    assert!(db.execute("DELETE FROM event", []).is_err());
    let paths = "SELECT DISTINCT paths FROM event WHERE purged = 1";
    assert_eq!(column::<String>(&db, paths), ["[]"]);
    drop(db);
    let seen = repo.seen();
    repo.run(&["rebuild"]);
    assert_eq!(repo.seen(), seen);
    repo.forget_local();
    assert_eq!(repo.seen(), seen);
    // It can be done again, and does nothing to other events.
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(repo.seen(), seen);
    assert!(
        repo.fails(&["purge", "zzzzzzzz", "--yes"])
            .contains("#zzzzzzzz")
    );
}

#[test]
fn a_purge_pulled_from_git_removes_the_text_here_too() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let clone = repo.clone();
    clone.run(&["overview"]);
    assert!(holds_secret(&clone));
    let ids = "SELECT id FROM event ORDER BY seq";
    let before = column::<String>(&repo.committed(), ids);
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(column::<String>(&repo.committed(), ids), before);
    repo.git(&["commit", "-q", "-a", "-m", "Purge"]);

    // Another program reads the local file, so its journal can't be emptied yet.
    let reader = Connection::open(clone.file("local.db")).unwrap();
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM event;")
        .unwrap();
    clone.git(&["pull", "-q", "--ff-only", repo.checkout.to_str().unwrap()]);
    let committed = clone.bytes();
    let (ok, shown, warning) = clone.try_run(&["recall", "purged"], "");
    assert!(ok && shown.contains(&format!("#{id} [purged]")), "{shown}");
    assert!(warning.contains("another program is reading it"));
    assert!(holds_secret(&clone));
    drop(reader);
    let (_, _, warning) = clone.try_run(&["overview"], "");
    assert_eq!(warning, "");
    assert!(!holds_secret(&clone));
    assert_eq!(clone.bytes(), committed, "nothing to redact again");
    assert_eq!(clone.seen().0["notInForce"], repo.seen().0["notInForce"]);
}

#[test]
fn sessions_can_start_at_the_same_time_after_a_purge_is_pulled() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let clone = repo.clone();
    clone.run(&["overview"]);
    repo.run(&["purge", &id, "--yes"]);
    repo.git(&["commit", "-q", "-a", "-m", "Purge"]);
    clone.git(&["pull", "-q", "--ff-only", repo.checkout.to_str().unwrap()]);
    std::thread::scope(|s| {
        for t in 0..6 {
            let clone = &clone;
            s.spawn(move || clone.decide(&format!("Session {t}")));
        }
    });
    let overview = clone.json(&["overview"]);
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 6);
    assert!(!holds_secret(&clone));
}

#[test]
fn a_correction_of_a_purged_event_that_arrives_later_is_redacted() {
    let repo = Repo::new(true);
    let id = repo.decide(&format!("Key is {SECRET}"));
    // Somebody can write this without having purged anything.
    let other = repo.decide("[purged]");
    repo.record(&["amend", &other, "--body", "Kept"]);
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(purged(&repo), [id.as_str()]);

    let amend = |target: &str| {
        json!({ "kind": "correction", "target": target, "reason": SECRET, "change":
            { "action": "amend", "title": SECRET, "body": SECRET.repeat(400), "topic": SECRET } })
    };
    let withdraw = json!({ "kind": "correction", "target": id, "reason": SECRET, "change":
        { "action": "replaced_by", "by": other } });
    let db = repo.committed();
    put(&db, 4, "late0001", "correction", amend(&id));
    put(&db, 5, "late0002", "correction", withdraw);
    drop(db);
    assert!(holds_secret(&repo));

    let overview = repo.json(&["overview"]);
    assert!(!holds_secret(&repo));
    assert_eq!(purged(&repo), [id.as_str(), "late0001", "late0002"]);
    let old = &overview["notInForce"][0];
    assert_eq!(old["title"], "[purged]");
    assert_eq!(old["replacedBy"]["id"], other, "the links are kept");
    let found = repo.json(&["recall", "kept"]);
    assert_eq!(found["decisions"][0]["id"], other);
    // Nothing is left to do.
    let before = repo.bytes();
    repo.run(&["overview"]);
    assert_eq!(repo.bytes(), before);
}

#[test]
fn text_about_a_purged_event_is_refused_and_its_status_can_still_change() {
    let repo = Repo::new(true);
    let id = repo.record(&["problem", SECRET]);
    repo.run(&["purge", &id, "--yes"]);
    let before = repo.bytes();
    for args in [
        &["amend", &id, "--title", "x"][..],
        &["amend", &id, "--path", "src"],
        &["resolve", &id, "--reason", "Rotated"],
    ] {
        let error = repo.fails(&[&["record"], args].concat());
        assert!(error.contains(&format!("the text of #{id} was purged")));
    }
    assert_eq!(repo.bytes(), before);
    let fix = repo.record(&["resolve", &id, "--reason", ""]);
    assert_eq!(repo.json(&["overview"])["open"], json!([]));
    assert_eq!(purged(&repo), [id, fix]);
}

/// Opens the repo database in this process, where a test can act between two steps.
fn open(repo: &Repo) -> aidb::store::Store {
    aidb::shared::open(&repo.per_user(), &repo.checkout).unwrap()
}

fn context() -> aidb::event::Context {
    aidb::event::Context {
        project: "github.com/some-owner/some-app".into(),
        ..Default::default()
    }
}

#[test]
fn a_purge_that_stops_halfway_changes_nothing_or_is_finished_on_the_next_use() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let locals = ["local.db", "local.db-wal", "local.db-shm"];
    let read = |name: &str| std::fs::read(repo.file(name)).ok();
    let before = repo.bytes();
    let old = locals.map(read);
    assert!(old[1].is_none(), "no session is open");

    // It can't write the new file, so neither file changes.
    let mut store = open(&repo);
    let blocked = repo.file(&format!("local.db-{}.new", std::process::id()));
    std::fs::create_dir(&blocked).unwrap();
    let row = store.resolve(&id.parse().unwrap()).unwrap();
    let error = store.purge(row).unwrap_err().to_string();
    assert!(error.contains("could not write"), "{error}");
    drop(store);
    std::fs::remove_dir(&blocked).unwrap();
    assert_eq!(repo.bytes(), before);
    assert!(repo.run(&["recall", SECRET]).contains(&id));

    // It stops after the committed file, which has no trace of the text by then.
    repo.run(&["purge", &id, "--yes"]);
    let after = repo.bytes();
    assert!(!String::from_utf8_lossy(&after).contains(&SECRET[1..]));
    repo.forget_local();
    std::fs::write(repo.file("local.db"), old[0].as_ref().unwrap()).unwrap();
    // And another session stopped before it renamed what it wrote.
    std::fs::write(repo.file("local.db-1.new"), &before).unwrap();
    assert!(holds_secret(&repo));
    repo.run(&["overview"]);
    assert!(!holds_secret(&repo));
    assert!(!repo.file("local.db-1.new").exists());
    assert_eq!(repo.bytes(), after);
}

#[test]
fn a_leftover_journal_is_not_applied_to_a_file_that_git_put_there() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let swapped = repo.bytes();
    let id = repo.decide("Use files");
    let db = repo.committed();
    // Without waiting for the disk, the journal is complete from its first page on.
    db.execute_batch(
        "PRAGMA synchronous = OFF; BEGIN; DROP TRIGGER event_no_update;
         UPDATE event SET payload = 'half';",
    )
    .unwrap();
    let journal = std::fs::read(repo.file("aidb.db-journal")).unwrap();
    db.execute_batch("ROLLBACK").unwrap();
    drop(db);
    let leave = |dir: &Path| {
        std::fs::write(dir.join("aidb.db"), &swapped).unwrap();
        std::fs::write(dir.join("aidb.db-journal"), &journal).unwrap();
    };
    // SQLite itself changes the file, so the journal is a real one.
    let elsewhere = tempfile::tempdir().unwrap();
    leave(elsewhere.path());
    let file = elsewhere.path().join("aidb.db");
    let _ = Connection::open(&file)
        .unwrap()
        .query_row("SELECT count(*) FROM event", [], |r| r.get::<_, i64>(0));
    assert_ne!(std::fs::read(&file).unwrap(), swapped);

    leave(&repo.file(""));
    for args in [
        &["overview"][..],
        &["record", "finding", "x"],
        &["purge", &id, "--yes"],
    ] {
        let error = repo.fails(args);
        assert!(error.contains("delete the journal"), "{error}");
        assert_eq!(repo.bytes(), swapped);
    }
    assert!(repo.file("aidb.db-journal").exists());
    std::fs::remove_file(repo.file("aidb.db-journal")).unwrap();
    let overview = repo.run(&["overview"]);
    assert!(overview.contains("Use SQLite") && !overview.contains("Use files"));
}

#[test]
fn a_committed_file_that_another_program_put_in_wal_mode_still_works() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let db = repo.committed();
    db.pragma_update(None, "journal_mode", "WAL").unwrap();
    db.close().unwrap();
    assert_eq!(repo.bytes()[18..20], [2, 2]);
    repo.decide("Use files");
    assert_eq!(repo.bytes()[18..20], [1, 1]);
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 2);
}

#[test]
fn a_program_that_has_the_committed_file_open_for_a_moment_is_waited_for() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let db = repo.committed();
    // Only then is the file really open.
    assert_eq!(column::<i64>(&db, "SELECT seq FROM event"), [1]);
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(700));
            drop(db);
        });
        repo.decide("Use files");
    });
    let seqs = "SELECT seq FROM event ORDER BY seq";
    assert_eq!(column::<i64>(&repo.committed(), seqs), [1, 2]);
}

#[test]
fn a_command_goes_on_when_another_session_reads_what_git_brought() {
    use aidb::event::{Change, Event};
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let id = repo.decide("Use files");
    let gone = repo.decide("Gone soon");
    let mut store = open(&repo);
    let row = |id: &str| store.resolve(&id.parse().unwrap()).unwrap();
    let (kept, lost) = (row(&id), row(&gone));

    // Git brings an event that is replayed before those, and takes one away.
    let db = repo.committed();
    let note = json!({ "kind": "note", "note_type": "problem", "title": "Older", "body": "",
        "topic": null });
    put(&db, 1, "aaaaaaaa", "note", note);
    db.execute_batch("DROP TRIGGER event_no_delete;").unwrap();
    db.execute("DELETE FROM event WHERE id = ?1", [&gone])
        .unwrap();
    drop(db);
    assert!(repo.run(&["overview"]).contains("Older"));

    let withdraw = |target| Event::Correction {
        target,
        change: Change::Withdraw,
        reason: "Test".into(),
    };
    let done = store.record(&context(), &withdraw(kept)).unwrap();
    assert!(is_random_id(&done.id));
    assert_eq!(store.name(kept).unwrap(), id);
    let before = repo.bytes();
    let error = store.record(&context(), &withdraw(lost)).unwrap_err();
    assert!(error.to_string().contains("is gone"), "{error}");
    assert_eq!(repo.bytes(), before);
    drop(store);

    let overview = repo.json(&["overview"]);
    assert_eq!(overview["notInForce"][0]["id"], id);
    let replayed = "SELECT s.id FROM stable_id s WHERE s.seq IS NOT NULL ORDER BY s.turn LIMIT 2";
    let local = Connection::open(repo.file("local.db")).unwrap();
    assert_eq!(column::<String>(&local, replayed)[0], "aaaaaaaa");
    drop(local);
    repo.run(&["rebuild"]);
    assert_eq!(repo.json(&["overview"]), overview);
}

#[test]
fn a_commit_or_a_session_in_a_repo_database_can_not_be_purged() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let start = repo.record(&["session-start", "--session", "s1"]);
    let before = repo.bytes();
    let commit = repo.git(&["rev-parse", "--short=12", "HEAD"]);
    let error = repo.fails(&["purge", &commit, "--yes"]);
    assert!(
        error.contains("is a commit. Its text is in git, where aidb would read it again"),
        "{error}"
    );
    let error = repo.fails(&["purge", &start, "--yes"]);
    assert!(error.contains("has no text to purge"), "{error}");
    assert_eq!(repo.bytes(), before);
    assert!(repo.run(&["recall", "commit"]).contains("First commit"));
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

const NOTHING_COPIED: &str = "Copied from the per-user database: decisions: 0, notes: 0, \
                              corrections: 0, session summaries: 0\n";

/// The id and the payload of every committed event, in their order.
fn copies(repo: &Repo) -> Vec<String> {
    column(
        &repo.committed(),
        "SELECT json_array(id, payload) FROM event ORDER BY seq",
    )
}

/// A clone that has no repo database and uses the same per-user database as `repo`.
fn other_checkout(repo: &Repo) -> String {
    let other = repo.dir.path().join("other");
    let other = other.to_str().unwrap().to_owned();
    repo.git(&["clone", "-q", ".", &other]);
    repo.git(&["-C", &other, "remote", "set-url", "origin", REMOTE]);
    other
}

// scenario: shared-database/opt in
// scenario: shared-database/nothing local published
#[test]
fn opting_in_copies_the_authored_events_in_order_with_their_links() {
    let repo = Repo::new(false);
    let checkout = repo.git(&["rev-parse", "--show-toplevel"]);
    let old = repo.decide("Use Postgres");
    let new = repo.record(&[
        "decision",
        "Use SQLite",
        "--reason",
        "Why",
        "--replaces",
        &old,
    ]);
    let problem = repo.record(&["problem", "Slow start"]);
    repo.record(&["resolve", &problem, "--reason", "Cached"]);
    let body = format!("Build in {checkout}/out");
    let outside = repo.dir.path().join("elsewhere.txt");
    repo.record(&[
        "finding",
        "Where it builds",
        "--body",
        &body,
        "--path",
        "src/a.rs",
        "--path",
        outside.to_str().unwrap(),
    ]);
    let third = repo.decide("Use files");
    repo.record(&["replace", &new, "--by", &third]);
    repo.record(&["session-start", "--session", "s1"]);
    repo.record(&["summary", "Chose storage", "--session", "s1"]);
    repo.record(&["session-end", "--session", "s1"]);
    let session = format!("{checkout}/s2");
    repo.record(&[
        "session-end",
        "--session",
        &session,
        "--summary",
        "Tried it",
    ]);
    repo.run(&["sync"]);
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_str().unwrap();
    repo.run(&["-C", folder, "record", "finding", "Of another project"]);
    // Recorded before the project had its remote, and not used since.
    repo.git(&["remote", "remove", "origin"]);
    repo.decide("Before the remote");
    repo.git(&["remote", "add", "origin", REMOTE]);
    let before = std::fs::read(repo.per_user()).unwrap();

    let shown = repo.run(&["init", "--repo"]);
    assert!(
        shown.contains(
            "Copied from the per-user database: decisions: 4, notes: 2, corrections: 2, \
             session summaries: 2\n"
        ),
        "{shown}"
    );
    assert!(shown.contains("committed file: 1\n"), "{shown}");
    assert!(shown.contains("before you commit .work/aidb/aidb.db"));
    assert_eq!(std::fs::read(repo.per_user()).unwrap(), before);
    assert!(repo.checkout.join(".claude/settings.json").exists());
    assert!(repo.checkout.join("CLAUDE.md").exists());

    let db = repo.committed();
    let ids = column::<String>(&db, "SELECT id FROM event ORDER BY seq");
    assert!(ids.iter().all(|id| is_random_id(id)), "{ids:?}");
    assert_eq!(
        column::<String>(&db, "SELECT kind FROM event ORDER BY seq"),
        [
            "decision",
            "decision",
            "note",
            "correction",
            "note",
            "decision",
            "correction",
            "session_summary",
            "session_summary",
            "decision",
        ]
    );
    let payloads = column::<String>(&db, "SELECT payload FROM event ORDER BY seq");
    let payload = |n: usize| serde_json::from_str::<Value>(&payloads[n]).unwrap();
    assert_eq!(payload(1)["replaces"], ids[0]);
    assert_eq!(payload(3)["target"], ids[2]);
    assert_eq!(payload(6)["target"], ids[1]);
    assert_eq!(payload(6)["change"]["by"], ids[5]);
    assert_eq!(payload(4)["body"], body, "texts are kept as written");
    let paths = column::<String>(&db, "SELECT paths FROM event WHERE seq = 5");
    assert_eq!(paths, [r#"["src/a.rs"]"#]);
    let sessions = column::<String>(&db, "SELECT session FROM event WHERE seq IN (8, 9)");
    assert_eq!(sessions[0], "s1");
    assert!(is_random_id(&sessions[1]), "{sessions:?}");
    drop(db);
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 2);
    assert_eq!(overview["notInForce"].as_array().unwrap().len(), 2);
    assert_eq!(overview["open"], json!([]));
    assert_eq!(overview["events"]["count"], 7, "with the commit");

    assert_eq!(
        std::fs::read_to_string(repo.checkout.join(".gitignore")).unwrap(),
        ".work/aidb/local.db*\n.work/aidb/aidb.db-journal\n"
    );
    for name in [
        "local.db",
        "local.db-wal",
        "local.db-shm",
        "local.db-1.new",
        "aidb.db-journal",
    ] {
        repo.git(&["check-ignore", "-q", &format!(".work/aidb/{name}")]);
    }
    let untracked = repo.git(&["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        untracked.contains(".work/aidb/aidb.db") && !untracked.contains("local.db"),
        "{untracked}"
    );

    let committed = repo.bytes();
    let again = repo.run(&["init", "--repo"]);
    assert!(again.contains(NOTHING_COPIED), "{again}");
    assert!(!again.contains("mention a local"), "{again}");
    assert_eq!(repo.bytes(), committed);
}

// scenario: shared-database/opt in
#[test]
fn opting_in_again_or_on_another_branch_gives_each_event_the_same_id() {
    let repo = Repo::new(false);
    std::fs::write(repo.checkout.join(".gitignore"), "/target").unwrap();
    repo.git(&["add", ".gitignore"]);
    repo.commit("Ignore the build");
    let main = repo.git(&["branch", "--show-current"]);
    let old = repo.decide("Use Postgres");
    let new = repo.record(&[
        "decision",
        "Use SQLite",
        "--reason",
        "Why",
        "--replaces",
        &old,
    ]);
    let problem = repo.record(&["problem", "Slow start"]);
    let other = other_checkout(&repo);

    repo.git(&["checkout", "-q", "-b", "left"]);
    repo.run(&["init", "--repo"]);
    let left = copies(&repo);
    assert_eq!(left.len(), 3);
    repo.git(&["add", "-A"]);
    repo.commit("Share the memory");

    repo.git(&["checkout", "-q", "-b", "right", &main]);
    assert!(!repo.file("aidb.db").exists());
    repo.run(&["init", "--repo"]);
    assert_eq!(copies(&repo), left);
    assert_eq!(
        std::fs::read_to_string(repo.checkout.join(".gitignore")).unwrap(),
        "/target\n.work/aidb/local.db*\n.work/aidb/aidb.db-journal\n"
    );

    // A purge of the original doesn't change the id of its copy.
    std::fs::remove_dir_all(repo.checkout.join(".work")).unwrap();
    repo.run(&["purge", &problem, "--yes"]);
    repo.run(&["init", "--repo"]);
    let ids = |copies: &[String]| -> Vec<Value> {
        let id = |copy: &String| serde_json::from_str::<Value>(copy).unwrap()[0].clone();
        copies.iter().map(id).collect()
    };
    assert_eq!(ids(&copies(&repo)), ids(&left));
    let marked: Vec<String> = repo
        .committed()
        .prepare("SELECT kind FROM event WHERE purged = 1")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(marked, ["note"]);

    // Only what is new is added, and text about a purged event is not published.
    let purged_here = ids(&left)[1].as_str().unwrap().to_owned();
    repo.run(&["purge", &purged_here, "--yes"]);
    repo.run(&["-C", &other, "record", "amend", &new, "--body", SECRET]);
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("decisions: 0, notes: 0, corrections: 1"));
    assert_eq!(copies(&repo).len(), 4);
    assert!(!holds_secret(&repo));
}

#[test]
fn opting_in_is_refused_before_anything_is_written() {
    let repo = Repo::new(false);
    repo.decide("Use SQLite");
    let written = |dir: &Path| {
        [".work", ".claude", ".mcp.json", "CLAUDE.md"]
            .iter()
            .any(|name| dir.join(name).exists())
    };

    let outside = tempfile::tempdir().unwrap();
    let at = outside.path().to_str().unwrap();
    let error = repo.fails(&["-C", at, "init", "--repo"]);
    assert!(error.contains("needs a git repository"), "{error}");
    assert!(!written(outside.path()) && !outside.path().join(".gitignore").exists());

    let ignore = repo.checkout.join(".gitignore");
    std::fs::write(&ignore, "*.db\n").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("git ignores .work/aidb/aidb.db"), "{error}");
    assert!(!written(&repo.checkout));
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "*.db\n");
    std::fs::remove_file(&ignore).unwrap();

    let servers = repo.checkout.join(".mcp.json");
    std::fs::write(&servers, "[]").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("Nothing is changed"), "{error}");
    std::fs::remove_file(&servers).unwrap();
    assert!(!written(&repo.checkout) && !ignore.exists());

    // Neither a per-user database that can't be read, nor such a committed file.
    let history = std::fs::read(repo.per_user()).unwrap();
    std::fs::write(repo.per_user(), "not a database").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("could not read"), "{error}");
    assert!(!written(&repo.checkout) && !ignore.exists());
    std::fs::write(repo.per_user(), history).unwrap();
    std::fs::create_dir_all(repo.file("")).unwrap();
    std::fs::write(repo.file("aidb.db"), "").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("is not a repo database"), "{error}");
    assert!(!repo.checkout.join("CLAUDE.md").exists() && !ignore.exists());

    repo.fails(&["init", "--repo", "--undo"]);
}

#[test]
fn plain_init_keeps_the_repo_database_and_undo_leaves_it_in_place() {
    let repo = Repo::new(false);
    assert!(repo.run(&["init", "--repo"]).contains(NOTHING_COPIED));
    assert!(!repo.per_user().exists());
    repo.run(&["init"]);
    let id = repo.decide("Use SQLite");
    assert!(is_random_id(&id) && !repo.per_user().exists());
    let before = repo.bytes();

    let shown = repo.run(&["init", "--undo"]);
    assert!(shown.contains(".work/aidb/: left in place"), "{shown}");
    assert_eq!(repo.bytes(), before);
    assert!(!repo.checkout.join("CLAUDE.md").exists());
    // Without them git would take the local file.
    repo.git(&["check-ignore", "-q", ".work/aidb/local.db"]);
    assert!(repo.run(&["recall", "sqlite"]).contains(&id));
}
