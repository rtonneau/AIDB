//! A project that keeps its memory in the repository, in `.work/aidb/`.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher as _};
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
            repo.ignore_local();
        }
        repo
    }

    /// As `init --repo` does, without a file in the checkout.
    fn ignore_local(&self) {
        let exclude = self.checkout.join(".git/info/exclude");
        std::fs::write(exclude, ".work/aidb/local.db*\n").unwrap();
    }

    fn git(&self, args: &[&str]) -> String {
        let (ok, out, error) = self.try_git(args);
        assert!(ok, "{args:?}: {out} {error}");
        out
    }

    fn try_git(&self, args: &[&str]) -> (bool, String, String) {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.checkout)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap().trim().to_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn commit(&self, title: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", title]);
    }

    /// Commits everything on the current branch.
    fn save(&self) {
        self.git(&["add", "-A"]);
        self.commit("Save");
    }

    /// Commits everything and gives a clone of the repository.
    fn clone(&self) -> Self {
        self.git(&["add", "-A"]);
        self.commit("Share the memory");
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("clone");
        self.git(&["clone", "-q", ".", checkout.to_str().unwrap()]);
        let clone = Self { dir, checkout };
        clone.git(&["remote", "set-url", "origin", REMOTE]);
        clone.ignore_local();
        clone
    }

    fn per_user(&self) -> PathBuf {
        self.dir.path().join("user/aidb.db")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.checkout.join(".work/aidb").join(name)
    }

    /// The bytes of every event file, by name.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        let Ok(files) = std::fs::read_dir(self.file("events")) else {
            return BTreeMap::new();
        };
        files
            .map(|file| {
                let file = file.unwrap();
                let name = file.file_name().into_string().unwrap();
                (name, std::fs::read(file.path()).unwrap())
            })
            .collect()
    }

    /// The name of the only event file.
    fn only_file(&self) -> String {
        let files = self.files();
        assert_eq!(files.len(), 1, "{:?}", files.keys());
        files.into_keys().next().unwrap()
    }

    /// Every line of the event files, by the name of the file.
    fn lines(&self) -> Vec<Value> {
        self.files()
            .values()
            .flat_map(|bytes| std::str::from_utf8(bytes).unwrap().lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Adds lines to an event file, as git can bring them.
    fn put(&self, file: &str, lines: &[Value]) {
        std::fs::create_dir_all(self.file("events")).unwrap();
        let path = self.file("events").join(format!("{file}.jsonl"));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    /// The ids of the events in the event files, in the order in which aidb replays them.
    fn replayed(&self) -> Vec<String> {
        self.run(&["overview"]);
        let local = Connection::open(self.file("local.db")).unwrap();
        column(
            &local,
            "SELECT id FROM stable_id WHERE authored = 1 ORDER BY turn",
        )
    }

    fn forget_local(&self) {
        for name in ["local.db", "local.db-wal", "local.db-shm"] {
            let _ = std::fs::remove_file(self.file(name));
        }
        assert!(!self.file("local.db").exists());
    }

    fn try_run(&self, args: &[&str], input: &str) -> (bool, String, String) {
        // `init` looks for aidb on the PATH.
        let mut child = Command::new(env!("CARGO_BIN_EXE_aidb"))
            .env("PATH", path_with_aidb())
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

    fn format(&self) -> String {
        std::fs::read_to_string(self.file("format")).unwrap()
    }

    /// Sends the living specs: one capability, `cart`, with these requirements.
    fn try_send(&self, requirements: &[(&str, &str)], session: Option<&str>) -> (bool, String) {
        let specs = specs(requirements, session).to_string();
        let (ok, out, error) = self.try_run(&["gps", "record-specs"], &specs);
        (ok, if ok { out } else { error })
    }

    fn send(&self, requirements: &[(&str, &str)]) -> String {
        let (ok, answer) = self.try_send(requirements, None);
        assert!(ok, "{answer}");
        answer
    }

    /// The versions of the requirements as the view shows them, by name and text: id, name, text,
    /// status, why, and the version that replaced it.
    fn versions(&self) -> Vec<[Option<String>; 6]> {
        self.run(&["overview"]);
        let local = Connection::open(self.file("local.db")).unwrap();
        local
            .prepare(
                "SELECT id, name, text, status, status_note, replaced_by FROM requirements
                 ORDER BY name, text, status, id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok([
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ])
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    /// The id and the text of every version in force of the requirement with this name.
    fn in_force(&self, name: &str) -> Vec<(String, String)> {
        let versions = self.versions().into_iter();
        versions
            .filter(|v| v[1].as_deref() == Some(name) && v[3].as_deref() == Some("in force"))
            .map(|[id, _, text, ..]| (id.unwrap(), text.unwrap()))
            .collect()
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

fn path_with_aidb() -> std::ffi::OsString {
    let exe = Path::new(env!("CARGO_BIN_EXE_aidb"));
    let mut path = vec![exe.parent().unwrap().to_path_buf()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    std::env::join_paths(path).unwrap()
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

/// The input of `gps record-specs` for one capability.
fn specs(requirements: &[(&str, &str)], session: Option<&str>) -> Value {
    let requirements: Vec<_> = requirements
        .iter()
        .map(|(name, text)| json!({ "name": name, "text": text }))
        .collect();
    json!({ "schemaVersion": 1, "session": session, "specs": [{ "capability": "cart",
        "title": "Cart", "purpose": "Hold what is bought", "requirements": requirements }] })
}

const STORED: &str = "The specs were already stored\n";

fn is_random_id(id: &str) -> bool {
    id.len() == 8
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

const T1: &str = "2026-01-01T00:00:01Z";
const T2: &str = "2026-01-01T00:00:02Z";
const T3: &str = "2026-01-01T00:00:03Z";

/// An event file and what `progress.content` holds for it under the name `a.jsonl`.
const PINNED_LINE: &str = concat!(
    r#"{"id":"a0000000","at":"2026-01-01T00:00:01Z","recorded_at":"2026-01-01T00:00:01Z","#,
    r#""session":null,"commit":null,"paths":[],"event":{"kind":"decision","title":"Pinned","#,
    r#""reason":"Why","topic":null,"replaces":null},"purged":false}"#,
    "\n"
);
const PINNED_HASH: i64 = 5_898_151_477_682_957_301;

/// A line of an event file.
fn line(id: &str, recorded_at: &str, event: Value) -> Value {
    json!({ "id": id, "at": T1, "recorded_at": recorded_at, "session": null, "commit": null,
        "paths": [], "event": event, "purged": false })
}

fn decision(title: &str, replaces: Option<&str>) -> Value {
    json!({ "kind": "decision", "title": title, "reason": "Why", "topic": null,
        "replaces": replaces })
}

fn amend(target: &str, title: &str) -> Value {
    json!({ "kind": "correction", "target": target, "reason": "", "change":
        { "action": "amend", "title": title, "body": null, "topic": null } })
}

fn problem(title: &str) -> Value {
    json!({ "kind": "note", "note_type": "problem", "title": title, "body": "", "topic": null })
}

/// What `progress` keeps to know the event files again.
fn hashes(local: &Connection) -> (i64, Option<i64>) {
    local
        .query_row("SELECT content, written FROM progress", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap()
}

/// FNV-1a of 64 bits, written out here apart from aidb's own.
fn fnv1a(bytes: &[u8]) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash.cast_signed()
}

/// The hash that aidb 0.6.0 and older stored.
fn old_hash<T: Hash + ?Sized>(content: &T) -> i64 {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish().cast_signed()
}

#[test]
fn the_hash_of_the_event_files_is_the_same_in_every_build() {
    let repo = Repo::new(true);
    std::fs::create_dir_all(repo.file("events")).unwrap();
    std::fs::write(repo.file("events/a.jsonl"), PINNED_LINE).unwrap();
    repo.run(&["overview"]);
    let local = Connection::open(repo.file("local.db")).unwrap();
    // FNV-1a of "a.jsonl", a 0, the length as 8 bytes with the lowest first, and the line.
    assert_eq!(hashes(&local), (PINNED_HASH, None));
}

#[test]
fn an_old_hash_of_the_same_files_is_replaced_without_copying_them() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let local = Connection::open(repo.file("local.db")).unwrap();
    let new = hashes(&local);
    let name = repo.only_file();
    // What this checkout wrote last is known by FNV-1a of the file's bytes, in every build.
    assert_eq!(new.1, Some(fnv1a(&repo.files()[&name])));
    let store_old = || {
        let files = repo.files();
        local
            .execute(
                "UPDATE progress SET content = ?1, written = ?2",
                [old_hash(&files), old_hash(&files[&name])],
            )
            .unwrap();
    };
    let titles = || column::<String>(&local, "SELECT title FROM decisions ORDER BY title");

    store_old();
    assert_ne!(hashes(&local), new);
    // A copy or a rebuild would bring the title back.
    local
        .execute_batch("UPDATE entry SET title = 'Not copied' WHERE kind = 'decision'")
        .unwrap();
    repo.run(&["overview"]);
    assert_eq!(hashes(&local), new);
    assert_eq!(titles(), ["Not copied"]);
    // The file that this checkout made is still the one that it adds to.
    store_old();
    repo.decide("Use WAL");
    assert_eq!(repo.only_file(), name);
    assert_eq!(titles(), ["Not copied", "Use WAL"]);

    // Git brings events.
    store_old();
    let brought = line("b0000000", T1, decision("From a branch", None));
    repo.put("2026-01-01-other", &[brought]);
    repo.run(&["overview"]);
    assert_eq!(titles(), ["From a branch", "Use SQLite", "Use WAL"]);

    // Git removes them again.
    let other = repo.file("events/2026-01-01-other.jsonl");
    let there = repo.files();
    local
        .execute("UPDATE progress SET content = ?1", [old_hash(&there)])
        .unwrap();
    std::fs::remove_file(other).unwrap();
    repo.run(&["overview"]);
    assert_eq!(titles(), ["Use SQLite", "Use WAL"]);
}

// scenario: gps-activity/steps stored before
#[test]
fn a_step_in_the_event_files_of_version_0_4_is_linked_to_its_spec_files() {
    let repo = Repo::new(true);
    // As aidb 0.4.0 wrote it: without paths.
    let step = json!({ "kind": "activity", "event": "ticket_done", "phase": "ship",
        "at": "2026-01-01T00:00:01.000000000Z", "detail": {}, "size": null, "design": null,
        "spec": [{ "capability": "cart", "added": ["Add"], "modified": [], "removed": [],
            "renamed": [] }] });
    let mut written = line("s0000001", T1, step);
    written["session"] = "s".into();
    repo.put("2026-01-01-old", &[written]);
    let files = repo.files();
    let linked = || {
        let found = repo.json(&["recall", "--path", ".work/specs/cart/spec.md"]);
        found["others"].as_array().unwrap().len()
    };
    // The first use reads the files.
    assert_eq!(linked(), 1);

    // A local file that 0.4.0 made of them.
    let local = || Connection::open(repo.file("local.db")).unwrap();
    local()
        .execute_batch(
            "UPDATE entry SET paths = '[]'; DROP VIEW requirements; DROP VIEW specs;
             PRAGMA user_version = 3;",
        )
        .unwrap();
    assert_eq!(linked(), 1);
    local()
        .execute_batch("UPDATE entry SET paths = '[]'")
        .unwrap();
    assert_eq!(linked(), 0);
    repo.run(&["rebuild"]);
    assert_eq!(linked(), 1);
    assert_eq!(repo.files(), files);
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

// scenario: shared-database/uncommitted file
#[test]
fn an_event_file_holds_authored_events_that_name_each_other_by_id() {
    let repo = Repo::new(true);
    assert_eq!(std::fs::read_to_string(repo.file("format")).unwrap(), "1\n");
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
    // What is only staged can still grow.
    repo.git(&["add", "-A"]);
    let newest = repo.decide("Use files");
    repo.record(&["replace", &new, "--by", &newest]);
    repo.record(&["problem", "Slow\nstart"]);
    repo.record(&["summary", "Chose storage", "--session", "s1"]);
    repo.hook("session-end", "SessionEnd");

    let name = repo.only_file();
    let id = name.strip_suffix(".jsonl").unwrap();
    assert!(is_random_id(id), "{name}");
    let lines = repo.lines();
    let ids: Vec<_> = lines.iter().map(|l| l["id"].as_str().unwrap()).collect();
    assert!(ids.iter().all(|id| is_random_id(id)), "{ids:?}");
    assert_eq!(ids[..3], [&old, &new, &newest]);
    let kinds: Vec<_> = lines.iter().map(|l| &l["event"]["kind"]).collect();
    assert_eq!(
        kinds,
        [
            "decision",
            "decision",
            "decision",
            "correction",
            "note",
            "session_summary"
        ]
    );
    assert!(lines.iter().all(|line| line["purged"] == false));
    assert_eq!(lines[1]["event"]["replaces"], old);
    assert_eq!(lines[3]["event"]["target"], new);
    assert_eq!(lines[3]["event"]["change"]["by"], newest);
    assert_eq!(lines[5]["session"], "s1");

    let mut others: Vec<_> = std::fs::read_dir(repo.file(""))
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with("local.db"))
        .collect();
    others.sort();
    assert_eq!(others, ["events", "format"]);
}

// scenario: shared-database/committed file
#[test]
fn a_file_that_git_has_or_that_somebody_changed_does_not_grow() {
    let repo = Repo::new(true);
    repo.decide("One");
    let first = repo.only_file();
    repo.save();
    repo.decide("Two");
    repo.decide("Three");
    let files = repo.files();
    assert_eq!(files.len(), 2, "one more for both");
    assert_eq!(repo.git(&["status", "--porcelain", "-uno"]), "");

    // Somebody added a line, or took one away.
    let second = files.keys().find(|name| **name != first).unwrap();
    let id = second.strip_suffix(".jsonl").unwrap();
    repo.put(id, &[line("byhand01", T1, decision("By hand", None))]);
    let changed = repo.files();
    repo.decide("Four");
    let now = repo.files();
    assert_eq!(now.len(), 3);
    assert_eq!(now[second], changed[second]);
    let third = now
        .keys()
        .find(|name| !changed.contains_key(*name))
        .unwrap();
    std::fs::remove_file(repo.file("events").join(third)).unwrap();
    repo.decide("Five");
    assert_eq!(repo.files().len(), 3);
    assert!(
        !repo.files().contains_key(third),
        "the name is not used again"
    );
    assert_eq!(
        titles_in_force(&repo),
        ["By hand", "Five", "One", "Three", "Two"]
    );

    // The same in a new local file, which knows of no file that is its own.
    repo.forget_local();
    repo.decide("Six");
    assert_eq!(repo.files().len(), 4);
}

// scenario: shared-database/nothing local published
// scenario: shared-database/file outside the project
// scenario: shared-database/session id with a folder
#[test]
fn what_aidb_writes_in_event_files_names_no_folder_and_no_project() {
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

    let text = String::from_utf8(repo.files().into_values().flatten().collect())
        .unwrap()
        .to_lowercase();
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
    let paths = &repo.lines()[0]["paths"];
    assert_eq!(*paths, json!(["src/a.rs", "root/home/me/app"]));
}

// scenario: shared-database/nothing local published
#[test]
fn a_text_that_mentions_a_local_folder_is_kept_and_reported() {
    const WARNING: &str = ". A text mentions a local folder path, which will be published with \
                           the event files";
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
    let lines = repo.lines();
    assert!(lines.iter().any(|line| line["event"]["body"] == home));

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
fn commits_sessions_and_reminders_leave_the_event_files_alone() {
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
    let before = repo.files();
    repo.commit("Second commit");
    assert_eq!(repo.json(&["sync"])["added"], 1);
    repo.hook("session-start", "SessionStart");
    repo.commit("Third commit");
    assert!(repo.hook("remind", "PostToolUse").contains("AIDB reminder"));
    repo.hook("session-end", "SessionEnd");
    repo.run(&["recall", "sqlite"]);
    repo.run(&["rebuild"]);
    assert_eq!(repo.files(), before);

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
    let lines = repo.lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], id);
    assert_eq!(lines[0]["session"], "s1");
    let summary = json!({ "kind": "session_summary", "summary": "Chose SQLite" });
    assert_eq!(lines[0]["event"], summary);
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

#[test]
fn an_event_is_replayed_after_those_that_it_names() {
    let repo = Repo::new(true);
    // The names of the files, the ids and the times all say something else than the links.
    repo.put(
        "a0000000",
        &[line("a0000001", T2, decision("Newest", Some("b0000001")))],
    );
    repo.put(
        "b0000000",
        &[line("b0000001", T2, decision("Newer", Some("c0000001")))],
    );
    repo.put(
        "c0000000",
        &[
            line("c0000001", T2, decision("Old", None)),
            line("c0000002", T1, amend("a0000001", "Amended last")),
        ],
    );
    repo.put(
        "d0000000",
        &[
            line("d0000001", T1, amend("a0000001", "Amended first")),
            // What it replaces is in no file.
            line("d0000002", T1, decision("Alone", Some("nowhere1"))),
        ],
    );
    let order = [
        "c0000001", "b0000001", "a0000001", "c0000002", "d0000001", "d0000002",
    ];
    assert_eq!(repo.replayed(), order);
    let overview = repo.json(&["overview"]);
    assert_eq!(titles_in_force(&repo), ["Alone", "Amended first"]);
    let replaced: Vec<_> = overview["notInForce"]
        .as_array()
        .unwrap()
        .iter()
        .map(|old| (&old["title"], &old["replacedBy"]["id"]))
        .collect();
    assert!(replaced.contains(&(&json!("Old"), &json!("b0000001"))));
    assert!(replaced.contains(&(&json!("Newer"), &json!("a0000001"))));
    repo.forget_local();
    assert_eq!(repo.replayed(), order);
}

#[test]
fn replay_finishes_when_files_and_links_disagree_about_the_order() {
    let repo = Repo::new(true);
    let events = [
        line("a0000001", T3, decision("A", None)),
        line("b0000001", T2, decision("B", None)),
        line("c0000001", T1, decision("C", None)),
    ];
    repo.put("a0000000", &events);
    let mut events = events.to_vec();
    events.reverse();
    repo.put("b0000000", &events);
    assert_eq!(repo.replayed(), ["c0000001", "b0000001", "a0000001"]);

    // Two that name each other, and one that is above what it names in its own file.
    repo.put(
        "c0000000",
        &[line("d0000001", T3, decision("D", Some("e0000001")))],
    );
    repo.put(
        "d0000000",
        &[line("e0000001", T3, decision("E", Some("d0000001")))],
    );
    repo.put(
        "e0000000",
        &[
            line("f0000001", T1, amend("g0000001", "Amended")),
            line("g0000001", T2, decision("G", None)),
        ],
    );
    let order = [
        "c0000001", "b0000001", "g0000001", "f0000001", "a0000001", "d0000001", "e0000001",
    ];
    assert_eq!(repo.replayed(), order);
    assert!(titles_in_force(&repo).contains(&"Amended".to_owned()));
    repo.forget_local();
    assert_eq!(repo.replayed(), order);
}

#[test]
fn events_that_two_files_order_differently_keep_their_place_among_the_others() {
    let at = |second: u8| format!("2026-01-01T00:00:0{second}Z");
    let note = |id: &str, second| line(id, &at(second), problem(id));
    // The names of the files don't matter.
    for [left, right] in [["b0000000", "c0000000"], ["c0000000", "b0000000"]] {
        let repo = Repo::new(true);
        repo.put(
            "d0000000",
            &[line("d0000001", &at(0), decision("v1", None))],
        );
        repo.put(
            left,
            &[
                note("x0000001", 1),
                note("y0000001", 2),
                note("x0000002", 3),
                line("k0000001", &at(4), amend("d0000001", "v2")),
            ],
        );
        repo.put(
            right,
            &[
                note("x0000001", 5),
                note("x0000002", 5),
                note("y0000001", 5),
            ],
        );
        repo.put(
            "e0000000",
            &[line("k0000002", &at(9), amend("d0000001", "v3"))],
        );
        let mut order = vec![
            "d0000001", "x0000001", "y0000001", "x0000002", "k0000001", "k0000002",
        ];
        assert_eq!(repo.replayed(), order);
        assert_eq!(titles_in_force(&repo), ["v3"]);
        repo.forget_local();
        assert_eq!(repo.replayed(), order);
        assert_eq!(titles_in_force(&repo), ["v3"]);

        // The line below them comes after both, whatever its time.
        repo.put(right, &[note("z0000001", 1)]);
        order.insert(4, "z0000001");
        assert_eq!(repo.replayed(), order);
    }
}

#[test]
fn what_is_recorded_before_an_event_of_another_clock_takes_its_place_at_once() {
    let repo = Repo::new(true);
    let summary = |text: &str| json!({ "kind": "session_summary", "summary": text });
    let mut ahead = line("ahead001", "2099-01-01T00:00:00Z", summary("From ahead"));
    ahead["session"] = "s1".into();
    repo.put("ahead000", &[ahead]);
    repo.run(&["overview"]);
    let id = repo.record(&["summary", "From here", "--session", "s1"]);
    let last = |repo: &Repo| repo.json(&["overview"])["lastSession"]["summary"].clone();
    assert_eq!(last(&repo), "From ahead");
    assert_eq!(repo.replayed(), [&id, "ahead001"]);
    // Also what follows from it, and what a tool gets back.
    let old = repo.decide("Old");
    let new = repo.decide("New");
    repo.record(&["replace", &old, "--by", &new]);
    let before = (repo.replayed(), repo.seen());
    assert_eq!(before.0.last().unwrap(), "ahead001");
    repo.forget_local();
    assert_eq!((repo.replayed(), repo.seen()), before);
}

#[test]
fn an_event_that_is_only_in_an_event_file_is_found_on_the_next_use() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    // As when aidb is stopped after it wrote the event file.
    let id = repo.only_file();
    let id = id.strip_suffix(".jsonl").unwrap();
    repo.put(id, &[line("interrup", T1, problem("Interrupted"))]);
    repo.record(&["resolve", "interrup", "--reason", "Found"]);
    assert!(
        repo.run(&["recall", "interrupted"])
            .contains("#interrup Interrupted")
    );
}

// scenario: shared-database/unreadable line
#[test]
fn a_line_that_is_not_an_event_is_named_and_stops_everything() {
    let repo = Repo::new(true);
    let id = repo.decide("Use SQLite");
    repo.put(
        "bad00000",
        &[line("before01", T1, decision("Before", None))],
    );
    let before = repo.seen();
    let path = repo.file("events").join("bad00000.jsonl");
    let good = std::fs::read(&path).unwrap();

    let with = |field: &str, value: Value| {
        let mut line = line("wrong001", T1, decision("Wrong", None));
        line[field] = value;
        line.to_string().into_bytes()
    };
    let mut cases = vec![
        b"<<<<<<< HEAD".to_vec(),
        b"=======".to_vec(),
        b"".to_vec(),
        b"\xff".to_vec(),
        b"[1]".to_vec(),
        b"{}".to_vec(),
        with("extra", json!(1)),
        with("id", json!("2")),
        with("at", json!("yesterday")),
        with("recorded_at", json!("2026-01-01T02:00:00+02:00")),
        with("purged", json!(null)),
        with("event", json!({ "kind": "poem" })),
        with("event", json!({ "kind": "commit", "title": "Of git" })),
        with("event", json!({ "kind": "project_linked", "from": "x" })),
        with(
            "event",
            json!({ "kind": "session_summary", "summary": "x" }),
        ),
    ];
    let mut by_row = decision("Wrong", None);
    by_row["replaces"] = 1.into();
    cases.push(with("event", by_row));
    for bad in cases {
        let shown = String::from_utf8_lossy(&bad).into_owned();
        let file = [&good[..], &bad, b"\n", &good].concat();
        std::fs::write(&path, &file).unwrap();
        let files = repo.files();
        for args in [
            &["overview"][..],
            &["record", "finding", "x"],
            &["purge", &id, "--yes"],
        ] {
            let error = repo.fails(args);
            assert!(
                error.contains("bad00000.jsonl, line 2, is not an event"),
                "{shown}: {error}"
            );
        }
        assert_eq!(repo.files(), files, "{shown}");
    }
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("bad00000.jsonl, line 2"), "{error}");
    assert!(!repo.checkout.join("CLAUDE.md").exists());

    std::fs::write(&path, &good).unwrap();
    assert_eq!(repo.seen(), before, "nothing was recorded");
    // The line endings of Windows and a last line without an end are no problem.
    let text = String::from_utf8(good).unwrap();
    let ends = format!("{}\r\n{}", text.trim_end(), text.trim_end());
    std::fs::write(&path, ends).unwrap();
    assert_eq!(repo.seen(), before);
}

// scenario: shared-database/fresh clone
#[test]
fn a_first_use_that_fails_names_the_line_and_the_next_one_reads_the_commits() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    repo.forget_local();
    // Written by hand, or by a version that didn't raise the number.
    repo.put(
        "unknown0",
        &[line("unknown1", T1, json!({ "kind": "poem" }))],
    );
    let error = repo.fails(&["overview"]);
    assert!(error.contains("unknown0.jsonl, line 1"), "{error}");
    std::fs::remove_file(repo.file("events/unknown0.jsonl")).unwrap();
    let overview = repo.run(&["overview"]);
    assert!(
        overview.contains("First commit") && overview.contains("Use SQLite"),
        "{overview}"
    );
}

#[test]
fn a_replacement_that_is_in_no_file_does_not_stop_later_commands() {
    let repo = Repo::new(true);
    let id = repo.decide("Use Postgres");
    let payload = json!({ "kind": "correction", "target": id, "reason": "",
        "change": { "action": "replaced_by", "by": "nowhere1" } });
    repo.put("dangling", &[line("dangling", T1, payload)]);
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
fn the_local_file_of_a_repo_database_is_not_taken_for_a_per_user_one() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let plain = Repo::new(false);
    let file = repo.file("local.db");
    let before = std::fs::read(&file).unwrap();
    for command in [&["record", "finding", "x"][..], &["recall", "--all", "x"]] {
        let error = plain.fails(&[&["--db", file.to_str().unwrap()], command].concat());
        assert!(error.contains("belongs to a repo database"), "{error}");
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert!(!repo.file("local.db-wal").exists());
}

#[test]
fn event_files_of_a_newer_version_are_refused_and_left_alone() {
    let repo = Repo::new(true);
    repo.put("a0000000", &[line("a0000001", T1, decision("A", None))]);
    let before = repo.files();
    for (format, why) in [
        ("3\n", "has version 3, which needs a newer aidb"),
        ("", "holds no version"),
        ("0", "holds no version"),
        ("<<<<<<< HEAD\n1\n", "holds no version"),
    ] {
        std::fs::write(repo.file("format"), format).unwrap();
        for args in [
            &["overview"][..],
            &["record", "finding", "x"],
            &["recall", "x"],
            &["init", "--repo"],
        ] {
            let error = repo.fails(args);
            assert!(error.contains(why), "{format}: {error}");
        }
    }
    assert_eq!(repo.files(), before);
    assert!(!repo.file("local.db").exists() && !repo.per_user().exists());
    assert!(!repo.checkout.join("CLAUDE.md").exists());
    for format in ["1\r\n", "2\n"] {
        std::fs::write(repo.file("format"), format).unwrap();
        assert_eq!(titles_in_force(&repo), ["A"]);
        assert_eq!(
            std::fs::read_to_string(repo.file("format")).unwrap(),
            format
        );
    }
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
    repo.only_file();
    assert_eq!(repo.lines().len(), 20);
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
    assert_eq!(titles(&repo), ["Use SQLite"]);
    let main = repo.git(&["branch", "--show-current"]);

    // More events, by a pull.
    clone.decide("Pulled");
    clone.save();
    let from = clone.checkout.to_str().unwrap();
    repo.git(&["pull", "-q", "--ff-only", from, &main]);
    assert_eq!(titles(&repo), ["Pulled", "Use SQLite"]);

    // Two branches that have the same number of events.
    repo.git(&["checkout", "-q", "-b", "left"]);
    let left = repo.decide("Left");
    repo.save();
    repo.git(&["checkout", "-q", "-b", "right", &main]);
    assert_eq!(titles(&repo), ["Pulled", "Use SQLite"], "fewer");
    repo.record(&["problem", "Right"]);
    repo.save();
    assert_eq!(titles(&repo), ["Pulled", "Right", "Use SQLite"]);
    repo.git(&["checkout", "-q", "left"]);
    assert_eq!(titles(&repo), ["Left", "Pulled", "Use SQLite"], "others");
    assert!(repo.run(&["recall", "right"]).contains("Nothing found"));
    // What came with a branch can be corrected there, and is unknown elsewhere.
    repo.record(&["replace", &first, "--by", &left]);
    repo.save();
    repo.git(&["checkout", "-q", "right"]);
    let error = repo.fails(&["record", "withdraw", &left, "--reason", "x"]);
    assert!(error.contains("there is no decision or note"), "{error}");
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["notInForce"], json!([]));

    // A merge brings them back.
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

/// Changes the event files as git would, between opening them and writing to them.
// scenario: shared-database/files changed meanwhile
#[test]
fn nothing_is_recorded_on_top_of_files_that_git_just_changed() {
    let repo = Repo::new(true);
    repo.decide("Before");
    let path = repo.file("events").join(repo.only_file());
    let old = std::fs::read(&path).unwrap();
    repo.decide("After");
    let new = std::fs::read(&path).unwrap();

    let mut store = open(&repo);
    std::fs::write(&path, &old).unwrap();
    let event = aidb::event::Event::Note {
        note_type: aidb::event::NoteType::Finding,
        title: "Lost?".into(),
        body: String::new(),
        topic: None,
    };
    let error = store.append(&context(), &event).unwrap_err().to_string();
    assert!(error.contains("Try again"), "{error}");
    drop(store);
    assert_eq!(std::fs::read(&path).unwrap(), old);
    repo.only_file();
    assert!(!repo.run(&["overview"]).contains("After"));
    std::fs::write(&path, &new).unwrap();
    assert!(repo.run(&["overview"]).contains("After"));
    repo.record(&["finding", "Now it works"]);

    // A commit in between is seen too.
    let mut store = open(&repo);
    repo.save();
    let before = repo.files();
    store.append(&context(), &event).unwrap();
    let after = repo.files();
    assert_eq!(after.len(), before.len() + 1);
    assert!(before.iter().all(|(name, bytes)| after[name] == *bytes));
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

/// Whether the secret is in any file under `.work/aidb`, journals included.
fn holds_secret(repo: &Repo) -> bool {
    let holds = |bytes: &[u8]| {
        // Search splits text into words and can cut off how a word starts.
        String::from_utf8_lossy(bytes).contains(&SECRET[1..])
    };
    repo.files().values().any(|bytes| holds(bytes))
        || std::fs::read_dir(repo.file("")).unwrap().any(|file| {
            let path = file.unwrap().path();
            path.is_file() && holds(&std::fs::read(path).unwrap())
        })
}

/// The ids of the purged events, sorted.
fn purged(repo: &Repo) -> Vec<String> {
    let lines = repo.lines();
    let purged = lines.iter().filter(|line| line["purged"] == true);
    let mut ids: Vec<_> = purged
        .map(|line| line["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

// scenario: shared-database/git history
#[test]
fn a_purge_removes_the_text_from_every_file() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let first = repo.only_file();
    repo.save();
    repo.decide("Elsewhere");
    repo.save();
    repo.record(&["amend", &id, "--title", SECRET]);
    // The same event in another file, as two branches can store it.
    let copy = repo.lines().into_iter().find(|line| line["id"] == *id);
    repo.put("copy0000", &[copy.unwrap()]);
    let seen = repo.json(&["overview"])["events"]["count"].clone();
    assert!(holds_secret(&repo));
    let before = repo.files();
    assert_eq!(before.len(), 4);
    assert!(
        repo.fails(&["purge", &id])
            .contains(&format!("the text of #{id}"))
    );
    assert_eq!(repo.files(), before);

    let answer = repo.run(&["purge", &format!("#{id}"), "--yes"]);
    assert!(
        answer.starts_with("Removed the text of 4 events\n"),
        "{answer}"
    );
    assert!(answer.contains("Commit .work/aidb/events to share this"));
    assert!(answer.contains("The git history still holds the text"));
    assert!(!holds_secret(&repo));
    assert_eq!(purged(&repo).len(), 4);
    let after = repo.files();
    assert_eq!(after.len(), 4);
    // Only what is about the event changes.
    let same = |name: &String| after[name] == before[name];
    assert_eq!(before.keys().filter(|name| same(name)).count(), 1);
    let kept = |bytes: &[u8]| -> Vec<String> {
        let text = std::str::from_utf8(bytes).unwrap().to_owned();
        let kept = text.lines().filter(|line| line.contains("Filler"));
        kept.map(str::to_owned).collect()
    };
    assert_eq!(kept(&after[&first]).len(), 12);
    assert_eq!(kept(&after[&first]), kept(&before[&first]));

    let overview = repo.json(&["overview"]);
    let decisions = overview["notInForce"].as_array().unwrap();
    assert_eq!(decisions[0]["title"], "[purged]");
    assert_eq!(decisions[0]["status"], "withdrawn");
    assert_eq!(decisions[1]["replacedBy"]["id"], id, "how events relate");
    assert_eq!(overview["events"]["count"], seen);
    let lines = repo.lines();
    let mut gone = lines.iter().filter(|line| line["purged"] == true);
    assert!(gone.all(|line| line["paths"] == json!([])));

    repo.run(&["sync"]);
    let seen = repo.seen();
    repo.run(&["rebuild"]);
    assert_eq!(repo.seen(), seen);
    repo.forget_local();
    assert_eq!(repo.seen(), seen);
    // It can be done again, and does nothing to other events.
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(repo.seen(), seen);
    assert_eq!(repo.files(), after);
    assert!(
        repo.fails(&["purge", "zzzzzzzz", "--yes"])
            .contains("#zzzzzzzz")
    );
}

#[test]
fn a_purge_keeps_the_file_that_the_checkout_adds_to() {
    let repo = Repo::new(true);
    let id = repo.decide(SECRET);
    repo.run(&["purge", &id, "--yes"]);
    repo.decide("Next");
    repo.only_file();
}

#[test]
fn a_purge_pulled_from_git_removes_the_text_here_too() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let clone = repo.clone();
    clone.run(&["overview"]);
    assert!(holds_secret(&clone));
    let before = repo.replayed();
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(repo.replayed(), before);
    repo.git(&["commit", "-q", "-a", "-m", "Purge"]);

    // Another program reads the local file, so its journal can't be emptied yet.
    let reader = Connection::open(clone.file("local.db")).unwrap();
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM event;")
        .unwrap();
    clone.git(&["pull", "-q", "--ff-only", repo.checkout.to_str().unwrap()]);
    let files = clone.files();
    let (ok, shown, warning) = clone.try_run(&["recall", "purged"], "");
    assert!(ok && shown.contains(&format!("#{id} [purged]")), "{shown}");
    assert!(warning.contains("another program is reading it"));
    assert!(holds_secret(&clone));
    drop(reader);
    let (_, _, warning) = clone.try_run(&["overview"], "");
    assert_eq!(warning, "");
    assert!(!holds_secret(&clone));
    assert_eq!(clone.files(), files, "nothing to redact again");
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

    let mut late = amend(&id, SECRET);
    late["reason"] = SECRET.into();
    late["change"]["body"] = SECRET.repeat(400).into();
    late["change"]["topic"] = SECRET.into();
    let replaced = json!({ "kind": "correction", "target": id, "reason": SECRET, "change":
        { "action": "replaced_by", "by": other } });
    repo.put("late0000", &[line("late0001", T1, late)]);
    repo.put("late1000", &[line("late0002", T1, replaced)]);
    assert!(holds_secret(&repo));

    let overview = repo.json(&["overview"]);
    assert!(!holds_secret(&repo));
    let mut want = [id.as_str(), "late0001", "late0002"];
    want.sort_unstable();
    assert_eq!(purged(&repo), want);
    let old = &overview["notInForce"][0];
    assert_eq!(old["title"], "[purged]");
    assert_eq!(old["replacedBy"]["id"], other, "the links are kept");
    let found = repo.json(&["recall", "kept"]);
    assert_eq!(found["decisions"][0]["id"], other);
    // Nothing is left to do.
    let before = repo.files();
    repo.run(&["overview"]);
    assert_eq!(repo.files(), before);
}

// scenario: shared-database/text about a purged event
#[test]
fn text_about_a_purged_event_is_refused_and_its_status_can_still_change() {
    let repo = Repo::new(true);
    let id = repo.record(&["problem", SECRET]);
    repo.run(&["purge", &id, "--yes"]);
    let before = repo.files();
    for args in [
        &["amend", &id, "--title", "x"][..],
        &["amend", &id, "--path", "src"],
        &["resolve", &id, "--reason", "Rotated"],
    ] {
        let error = repo.fails(&[&["record"], args].concat());
        assert!(error.contains(&format!("the text of #{id} was purged")));
    }
    assert_eq!(repo.files(), before);
    let fix = repo.record(&["resolve", &id, "--reason", ""]);
    assert_eq!(repo.json(&["overview"])["open"], json!([]));
    let mut want = [id, fix];
    want.sort();
    assert_eq!(purged(&repo), want);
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

// scenario: shared-database/purge stopped halfway
// scenario: shared-database/file can't be written
#[test]
fn a_purge_that_stops_halfway_changes_nothing_or_is_finished_on_the_next_use() {
    let repo = Repo::new(true);
    let id = record_secret(&repo);
    let first = repo.only_file();
    repo.save();
    repo.record(&["amend", &id, "--title", SECRET]);
    repo.save();
    repo.record(&["amend", &id, "--body", SECRET]);
    let locals = ["local.db", "local.db-wal", "local.db-shm"];
    let read = |name: &str| std::fs::read(repo.file(name)).ok();
    let before = repo.files();
    assert_eq!(before.len(), 3);
    let old = locals.map(read);
    assert!(old[1].is_none(), "no session is open");

    // It can't write a new file, so no file changes.
    let mut store = open(&repo);
    let blocked = repo.file(&format!("local.db-{}.new", std::process::id()));
    std::fs::create_dir(&blocked).unwrap();
    let row = store.resolve(&id.parse().unwrap()).unwrap();
    let error = store.purge(row).unwrap_err().to_string();
    assert!(error.contains("could not write"), "{error}");
    drop(store);
    std::fs::remove_dir(&blocked).unwrap();
    assert_eq!(repo.files(), before);
    assert!(repo.run(&["recall", SECRET]).contains(&id));

    repo.run(&["purge", &id, "--yes"]);
    let after = repo.files();
    // It stops after each file. The one with the event itself is written before the others.
    let others: Vec<_> = before.keys().filter(|name| **name != first).collect();
    for left in 0..=others.len() {
        for rerun in [false, true] {
            repo.forget_local();
            std::fs::write(repo.file("local.db"), old[0].as_ref().unwrap()).unwrap();
            for name in &others[..left] {
                std::fs::write(repo.file("events").join(name), &before[*name]).unwrap();
            }
            // And another session stopped before it renamed what it wrote.
            std::fs::write(repo.file("local.db-1.new"), &before[&first]).unwrap();
            assert!(holds_secret(&repo));
            if rerun {
                repo.run(&["purge", &id, "--yes"]);
            } else {
                repo.run(&["overview"]);
            }
            assert!(!holds_secret(&repo));
            assert!(!repo.file("local.db-1.new").exists());
            assert_eq!(repo.files(), after);
        }
    }
}

#[test]
fn a_purge_writes_the_file_with_the_event_before_those_with_its_corrections() {
    let repo = Repo::new(true);
    repo.put(
        "a0000000",
        &[line("fixed001", T1, amend("event001", SECRET))],
    );
    repo.put("b0000000", &[line("event001", T1, decision(SECRET, None))]);
    repo.put(
        "c0000000",
        &[line("fixed002", T1, amend("event001", SECRET))],
    );
    repo.run(&["purge", "event001", "--yes"]);
    assert_eq!(purged(&repo), ["event001", "fixed001", "fixed002"]);
    let written = |name: &str| {
        let file = repo.file("events").join(name);
        file.metadata().unwrap().modified().unwrap()
    };
    assert!(written("b0000000.jsonl") <= written("a0000000.jsonl"));
    assert!(written("b0000000.jsonl") <= written("c0000000.jsonl"));
}

/// Windows refuses to replace a file that another program has open.
#[cfg(windows)]
#[test]
fn a_program_that_has_an_event_file_open_for_a_moment_is_waited_for() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(repo.file("events").join(repo.only_file()))
        .unwrap();
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(700));
            drop(held);
        });
        repo.decide("Use files");
    });
    repo.only_file();
    assert_eq!(repo.lines().len(), 2);
}

#[test]
fn a_command_goes_on_when_another_session_reads_what_git_brought() {
    use aidb::event::{Change, Event};
    let repo = Repo::new(true);
    let id = repo.decide("Use files");
    repo.save();
    let gone = repo.decide("Gone soon");
    let mut store = open(&repo);
    let row = |id: &str| store.resolve(&id.parse().unwrap()).unwrap();
    let (kept, lost) = (row(&id), row(&gone));

    // Git brings an event that is replayed before those, and takes one away.
    for (name, bytes) in repo.files() {
        if String::from_utf8(bytes).unwrap().contains(&gone) {
            std::fs::remove_file(repo.file("events").join(name)).unwrap();
        }
    }
    repo.put("older000", &[line("older001", T1, problem("Older"))]);
    assert!(repo.run(&["overview"]).contains("Older"));

    let withdraw = |target| Event::Correction {
        target,
        change: Change::Withdraw,
        reason: "Test".into(),
    };
    let done = store.record(&context(), &withdraw(kept)).unwrap();
    assert!(is_random_id(&done.id));
    assert_eq!(store.name(kept).unwrap(), id);
    let before = repo.files();
    let error = store.record(&context(), &withdraw(lost)).unwrap_err();
    assert!(error.to_string().contains("is gone"), "{error}");
    assert_eq!(repo.files(), before);
    drop(store);

    let overview = repo.json(&["overview"]);
    assert_eq!(overview["notInForce"][0]["id"], id);
    assert_eq!(repo.replayed(), ["older001", &id, &done.id]);
    repo.run(&["rebuild"]);
    assert_eq!(repo.json(&["overview"]), overview);
}

// scenario: shared-database/purge a commit
#[test]
fn a_commit_or_a_session_in_a_repo_database_can_not_be_purged() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    let start = repo.record(&["session-start", "--session", "s1"]);
    let end = repo.record(&["session-end", "--session", "s1"]);
    let before = repo.files();
    let commit = repo.git(&["rev-parse", "--short=12", "HEAD"]);
    let error = repo.fails(&["purge", &commit, "--yes"]);
    assert!(
        error.contains("is a commit. Its text is in git, where aidb would read it again"),
        "{error}"
    );
    for id in [start, end] {
        let error = repo.fails(&["purge", &id, "--yes"]);
        assert!(error.contains("has no text to purge"), "{error}");
    }
    assert_eq!(repo.files(), before);
    assert!(repo.run(&["recall", "commit"]).contains("First commit"));
}

#[test]
fn a_linked_worktree_has_its_own_copy() {
    let repo = Repo::new(true);
    repo.decide("Use SQLite");
    repo.save();
    let tree = repo.dir.path().join("tree");
    repo.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);
    let before = repo.files();
    let in_tree = |args: &[&str]| repo.run(&[&["-C", tree.to_str().unwrap()], args].concat());
    in_tree(&["record", "finding", "Only on this branch"]);
    let shown = in_tree(&["overview"]);
    assert!(shown.contains("Only on this branch") && shown.contains("Use SQLite"));
    assert!(!repo.run(&["overview"]).contains("Only on this branch"));
    assert_eq!(repo.files(), before);
    assert!(Path::new(&tree).join(".work/aidb/local.db").exists());
}

const NOTHING_COPIED: &str = "Copied from the per-user database: decisions: 0, notes: 0, \
                              corrections: 0, session summaries: 0\n";

/// The id and what follows of every event in the event files, one after the other.
fn copies(repo: &Repo) -> Vec<(String, Value)> {
    let lines = repo.lines().into_iter();
    lines
        .map(|line| {
            let id = line["id"].as_str().unwrap().to_owned();
            (id, line["event"].clone())
        })
        .collect()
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
// scenario: project-connection/git settings
// scenario: project-connection/report of the copy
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
    assert!(shown.contains("event files: 1\n"), "{shown}");
    assert!(shown.contains("before you commit .work/aidb,"));
    assert_eq!(std::fs::read(repo.per_user()).unwrap(), before);
    assert!(repo.checkout.join(".claude/settings.json").exists());
    assert!(repo.checkout.join("CLAUDE.md").exists());

    repo.only_file();
    let lines = repo.lines();
    let ids: Vec<_> = lines.iter().map(|l| l["id"].as_str().unwrap()).collect();
    assert!(ids.iter().all(|id| is_random_id(id)), "{ids:?}");
    let kinds: Vec<_> = lines.iter().map(|l| &l["event"]["kind"]).collect();
    assert_eq!(
        kinds,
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
    let payload = |n: usize| &lines[n]["event"];
    assert_eq!(payload(1)["replaces"], ids[0]);
    assert_eq!(payload(3)["target"], ids[2]);
    assert_eq!(payload(6)["target"], ids[1]);
    assert_eq!(payload(6)["change"]["by"], ids[5]);
    assert_eq!(payload(4)["body"], body, "texts are kept as written");
    assert_eq!(lines[4]["paths"], json!(["src/a.rs"]));
    assert_eq!(lines[7]["session"], "s1");
    assert!(is_random_id(lines[8]["session"].as_str().unwrap()));
    let overview = repo.json(&["overview"]);
    assert_eq!(overview["decisionsInForce"].as_array().unwrap().len(), 2);
    assert_eq!(overview["notInForce"].as_array().unwrap().len(), 2);
    assert_eq!(overview["open"], json!([]));
    assert_eq!(overview["events"]["count"], 7, "with the commit");

    assert_eq!(
        std::fs::read_to_string(repo.checkout.join(".gitignore")).unwrap(),
        ".work/aidb/local.db*\n"
    );
    for name in ["local.db", "local.db-wal", "local.db-shm", "local.db-1.new"] {
        repo.git(&["check-ignore", "-q", &format!(".work/aidb/{name}")]);
    }
    let untracked = repo.git(&["status", "--porcelain", "--untracked-files=all"]);
    assert!(
        untracked.contains(".work/aidb/format")
            && untracked.contains(".work/aidb/events/")
            && !untracked.contains("local.db"),
        "{untracked}"
    );

    let files = repo.files();
    let again = repo.run(&["init", "--repo"]);
    assert!(again.contains(NOTHING_COPIED), "{again}");
    assert!(!again.contains("mention a local"), "{again}");
    assert_eq!(repo.files(), files);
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
    assert!(!repo.file("format").exists());
    repo.run(&["init", "--repo"]);
    assert_eq!(copies(&repo), left);
    assert_eq!(
        std::fs::read_to_string(repo.checkout.join(".gitignore")).unwrap(),
        "/target\n.work/aidb/local.db*\n"
    );

    // A purge of the original doesn't change the id of its copy.
    std::fs::remove_dir_all(repo.checkout.join(".work")).unwrap();
    repo.run(&["purge", &problem, "--yes"]);
    repo.run(&["init", "--repo"]);
    let ids = |copies: Vec<(String, Value)>| -> Vec<String> {
        copies.into_iter().map(|(id, _)| id).collect()
    };
    let known = ids(left);
    assert_eq!(ids(copies(&repo)), known);
    assert_eq!(purged(&repo), [known[2].as_str()]);

    // Only what is new is added, and text about a purged event is not published.
    repo.run(&["purge", &known[1], "--yes"]);
    repo.run(&["-C", &other, "record", "amend", &new, "--body", SECRET]);
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("decisions: 0, notes: 0, corrections: 1"));
    assert_eq!(copies(&repo).len(), 4);
    assert!(!holds_secret(&repo));
}

// scenario: project-connection/event files not shared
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
    for (rule, ignored) in [
        ("*.jsonl\n", ".work/aidb/events/"),
        ("events/\n", ".work/aidb/events/"),
        ("format\n", ".work/aidb/format"),
        (".work/\n", ".work/aidb/format"),
    ] {
        std::fs::write(&ignore, rule).unwrap();
        let error = repo.fails(&["init", "--repo"]);
        assert!(error.contains(&format!("git ignores {ignored}")), "{error}");
        assert!(!written(&repo.checkout));
        assert_eq!(std::fs::read_to_string(&ignore).unwrap(), rule);
    }
    std::fs::remove_file(&ignore).unwrap();

    let servers = repo.checkout.join(".mcp.json");
    std::fs::write(&servers, "[]").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("Nothing is changed"), "{error}");
    std::fs::remove_file(&servers).unwrap();
    assert!(!written(&repo.checkout) && !ignore.exists());

    // Neither a per-user database that can't be read, nor such event files.
    let history = std::fs::read(repo.per_user()).unwrap();
    std::fs::write(repo.per_user(), "not a database").unwrap();
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("could not read"), "{error}");
    assert!(!written(&repo.checkout) && !ignore.exists());
    std::fs::write(repo.per_user(), history).unwrap();
    // Left from before, without the file that marks a repo database.
    repo.put("a0000000", &[json!("not an event")]);
    let error = repo.fails(&["init", "--repo"]);
    assert!(error.contains("a0000000.jsonl, line 1"), "{error}");
    assert!(!repo.file("format").exists());
    assert!(!repo.checkout.join("CLAUDE.md").exists() && !ignore.exists());

    repo.fails(&["init", "--repo", "--undo"]);
}

// scenario: project-connection/undo with a repo database
#[test]
fn plain_init_keeps_the_repo_database_and_undo_leaves_it_in_place() {
    let repo = Repo::new(false);
    assert!(repo.run(&["init", "--repo"]).contains(NOTHING_COPIED));
    assert!(!repo.per_user().exists());
    repo.run(&["init"]);
    let id = repo.decide("Use SQLite");
    assert!(is_random_id(&id) && !repo.per_user().exists());
    let before = repo.files();

    let shown = repo.run(&["init", "--undo"]);
    assert!(shown.contains(".work/aidb/: left in place"), "{shown}");
    assert_eq!(repo.files(), before);
    assert!(!repo.checkout.join("CLAUDE.md").exists());
    // Without them git would take the local file.
    repo.git(&["check-ignore", "-q", ".work/aidb/local.db"]);
    assert!(repo.run(&["recall", "sqlite"]).contains(&id));
}

/// A project that opted in with a decision, which has the returned id, and committed all of it.
fn opted_in() -> (Repo, String) {
    let repo = Repo::new(false);
    repo.run(&["init", "--repo"]);
    let id = repo.decide("Shared");
    repo.save();
    (repo, id)
}

fn titles_in_force(repo: &Repo) -> Vec<String> {
    let overview = repo.json(&["overview"]);
    let mut titles: Vec<_> = overview["decisionsInForce"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["title"].as_str().unwrap().to_owned())
        .collect();
    titles.sort();
    titles
}

/// Merges two branches with git, in both directions. Leaves the result in the checkout.
fn merge_both_ways(repo: &Repo, one: &str, other: &str) {
    let merge = |ours: &str, theirs: &str| {
        repo.git(&["checkout", "-q", "-B", "merged", ours]);
        repo.git(&["merge", "-q", "--no-edit", theirs]);
        let parents = repo.git(&["log", "-1", "--format=%P"]);
        assert_eq!(parents.split(' ').count(), 2, "{parents}");
        let status = repo.git(&["status", "--porcelain", "--untracked-files=all"]);
        assert_eq!(status, "", "no files are left");
        repo.files()
    };
    let first = merge(one, other);
    assert!(
        first == merge(other, one),
        "the direction changes the files"
    );
}

/// The ids of the events that the event files hold, sorted.
fn ids(repo: &Repo) -> Vec<String> {
    let mut ids: Vec<_> = copies(repo).into_iter().map(|(id, _)| id).collect();
    ids.sort();
    ids
}

// scenario: shared-database/both sides recorded
// scenario: shared-database/reference after merge
#[test]
fn git_merges_rebases_and_squashes_branches_that_each_recorded() {
    let (repo, shared) = opted_in();
    repo.git(&["checkout", "-q", "-b", "left"]);
    let left = repo.decide("Left");
    repo.record(&["replace", &shared, "--by", &left]);
    repo.save();
    repo.git(&["checkout", "-q", "-b", "right", "HEAD~"]);
    let right = repo.decide("Right 1");
    repo.save();
    repo.record(&["amend", &right, "--title", "Right one"]);
    repo.decide("Right 2");
    repo.save();
    let titles = ["Left", "Right 2", "Right one"];

    merge_both_ways(&repo, "left", "right");
    let merged = repo.files();
    let (all, order) = (ids(&repo), repo.replayed());
    assert_eq!((all.len(), order.len()), (6, 6));
    assert_eq!(titles_in_force(&repo), titles);

    // Two commits, so git goes through the files twice.
    repo.git(&["checkout", "-q", "-B", "rebased", "right"]);
    repo.git(&["rebase", "-q", "left"]);
    assert_eq!(repo.git(&["rev-list", "--count", "left..rebased"]), "2");
    assert!(repo.files() == merged);

    repo.git(&["checkout", "-q", "-B", "squashed", "right"]);
    repo.git(&["merge", "-q", "--squash", "left"]);
    repo.commit("Squash");
    assert!(repo.files() == merged);
    assert_eq!(repo.replayed(), order);

    // The ids still name the same events.
    repo.record(&["withdraw", &right, "--reason", "Test"]);
    assert_eq!(titles_in_force(&repo), ["Left", "Right 2"]);
    repo.save();
    // The branch that was squashed can go on and come again.
    repo.git(&["checkout", "-q", "left"]);
    repo.decide("Left again");
    repo.save();
    merge_both_ways(&repo, "squashed", "left");
    assert_eq!(ids(&repo).len(), 8);
    assert_eq!(titles_in_force(&repo), ["Left", "Left again", "Right 2"]);
    repo.run(&["sync"]);
    let before = repo.seen();
    repo.forget_local();
    assert_eq!(repo.seen(), before);

    // All of it without any setup.
    let (_, settings, _) = repo.try_git(&["config", "--local", "--get-regexp", r"^merge\."]);
    assert_eq!(settings, "");
}

/// The file that the squash brought must not grow, or git could not merge its branch later.
#[test]
fn what_is_recorded_between_a_squash_and_its_commit_is_in_another_file() {
    let (repo, _) = opted_in();
    let main = repo.git(&["branch", "--show-current"]);
    repo.git(&["checkout", "-q", "-b", "left"]);
    repo.decide("Left");
    repo.save();
    repo.git(&["checkout", "-q", &main]);
    repo.commit("On main");
    repo.git(&["merge", "-q", "--squash", "left"]);
    repo.decide("Before the commit");
    assert_eq!(repo.files().len(), 3);
    repo.save();
    repo.git(&["merge", "-q", "--no-edit", "left"]);
    assert_eq!(
        titles_in_force(&repo),
        ["Before the commit", "Left", "Shared"]
    );
    assert_eq!(ids(&repo).len(), 3);
}

// scenario: shared-database/committed file
#[test]
fn a_switch_or_a_stash_between_two_records_gives_two_files_that_git_merges() {
    let (repo, _) = opted_in();
    let main = repo.git(&["branch", "--show-current"]);
    repo.git(&["checkout", "-q", "-b", "a"]);
    repo.decide("On A");
    repo.save();
    let on_a = repo.files();
    repo.git(&["checkout", "-q", "-b", "b", &main]);
    repo.decide("On B");
    let on_b = repo.files();
    assert_eq!((on_a.len(), on_b.len()), (2, 2));
    repo.save();
    merge_both_ways(&repo, "a", "b");
    assert_eq!(repo.files().len(), 3);
    assert_eq!(ids(&repo).len(), 3);
    assert_eq!(titles_in_force(&repo), ["On A", "On B", "Shared"]);

    repo.decide("Stashed");
    repo.git(&["stash", "-q", "-u"]);
    assert_eq!(repo.files().len(), 3);
    repo.decide("Meanwhile");
    let before = repo.files();
    repo.git(&["stash", "pop", "-q"]);
    let after = repo.files();
    assert_eq!(after.len(), 5);
    assert!(before.iter().all(|(name, bytes)| after[name] == *bytes));
    assert_eq!(
        titles_in_force(&repo),
        ["Meanwhile", "On A", "On B", "Shared", "Stashed"]
    );
    assert_eq!(ids(&repo).len(), 5);
}

// scenario: shared-database/both sides recorded
#[test]
fn git_merges_branches_that_each_opted_in() {
    let repo = Repo::new(false);
    let old = repo.decide("Old");
    repo.decide("Copied");
    repo.record(&["withdraw", &old, "--reason", "Test"]);
    for branch in ["left", "right"] {
        repo.git(&["checkout", "-q", "-b", branch, "HEAD"]);
        repo.run(&["init", "--repo"]);
        repo.decide(branch);
        repo.save();
        repo.git(&["checkout", "-q", "--detach", "HEAD~"]);
    }
    merge_both_ways(&repo, "left", "right");
    // The copied events are in the file of each side.
    assert_eq!(repo.lines().len(), 8);
    assert_eq!(repo.replayed().len(), 5);
    assert_eq!(titles_in_force(&repo), ["Copied", "left", "right"]);

    repo.git(&["checkout", "-q", "right"]);
    repo.git(&["rebase", "-q", "left"]);
    assert_eq!(titles_in_force(&repo), ["Copied", "left", "right"]);
    assert_eq!(repo.replayed().len(), 5);
}

// scenario: shared-database/same event in two files
#[test]
fn of_two_versions_of_an_event_the_purged_one_or_else_the_first_one_counts() {
    let version = |recorded_at: &str, title: &str, purged: bool| {
        let mut line = line("same0001", recorded_at, decision(title, None));
        line["purged"] = purged.into();
        line
    };
    let versions = [
        // The purged one, also when it was recorded later.
        (version(T2, "[purged]", true), version(T1, SECRET, false)),
        (version(T1, "Z", false), version(T2, "A", false)),
        (version(T1, "A", false), version(T1, "Z", false)),
        (version(T1, "A", false), version(T1, "A", false)),
    ];
    for (stays, goes) in versions {
        // The names of the files don't matter.
        for (one, other) in [(&stays, &goes), (&goes, &stays)] {
            let repo = Repo::new(true);
            repo.put("a0000000", std::slice::from_ref(one));
            repo.put("b0000000", std::slice::from_ref(other));
            let overview = repo.json(&["overview"]);
            assert_eq!(overview["events"]["count"], 2, "and a commit");
            let title = &overview["decisionsInForce"][0]["title"];
            assert_eq!(*title, stays["event"]["title"]);
            assert!(!holds_secret(&repo));
            assert_eq!(repo.replayed(), ["same0001"]);
        }
    }
}

// scenario: shared-database/purged on one side
// scenario: shared-database/purged and corrected elsewhere
#[test]
fn a_purge_on_one_branch_wins_over_the_text_on_the_other() {
    let (repo, _) = opted_in();
    let id = record_secret(&repo);
    repo.save();
    repo.git(&["checkout", "-q", "-b", "kept"]);
    repo.decide("Kept");
    repo.save();
    repo.git(&["checkout", "-q", "-b", "corrected"]);
    let body = format!("{SECRET} ").repeat(300);
    let args = ["amend", &id, "--title", SECRET, "--body", &body];
    let correction = repo.record(&[&args[..], &["--path", SECRET]].concat());
    repo.save();
    repo.git(&["checkout", "-q", "-b", "purged", "kept~"]);
    repo.run(&["purge", &id, "--yes"]);
    repo.save();

    for (branch, count) in [("kept", 3), ("corrected", 4)] {
        merge_both_ways(&repo, "purged", branch);
        assert!(titles_in_force(&repo).contains(&"Kept".to_owned()));
        let gone = purged(&repo);
        assert_eq!(gone.len(), count);
        assert!(gone.contains(&id));
        assert_eq!(gone.contains(&correction), branch == "corrected");
        assert!(!holds_secret(&repo));
        // What is redacted here is the same in every clone, and is left to commit.
        let before = repo.files();
        repo.run(&["overview"]);
        assert!(repo.files() == before, "nothing is left to redact");
        repo.save();
    }
}

// scenario: shared-database/unreadable line
#[test]
fn two_purges_in_one_file_give_a_conflict_that_aidb_points_at() {
    let (repo, _) = opted_in();
    let main = repo.git(&["branch", "--show-current"]);
    let one = repo.decide("One secret");
    let two = repo.decide("Two secret");
    repo.save();
    for (branch, id) in [("left", &one), ("right", &two)] {
        repo.git(&["checkout", "-q", "-b", branch, &main]);
        repo.run(&["purge", id, "--yes"]);
        repo.save();
    }
    let (ok, shown, _) = repo.try_git(&["merge", "--no-edit", "left"]);
    assert!(!ok && shown.contains("CONFLICT"), "{shown}");
    let conflict = repo.files();
    let (name, bytes) = conflict
        .iter()
        .find(|(_, bytes)| {
            bytes.starts_with(b"<<<<<<<") || bytes.windows(8).any(|w| w == b"\n<<<<<<<")
        })
        .unwrap();
    let text = std::str::from_utf8(bytes).unwrap();
    let line = 1 + text.lines().position(|l| l.starts_with("<<<<<<<")).unwrap();
    let error = repo.fails(&["record", "finding", "x"]);
    let want = format!("{name}, line {line}, is not an event");
    assert!(error.contains(&want), "{error}");
    assert_eq!(repo.files(), conflict);

    // All lines without the marks: what is purged wins.
    let marks = ["<<<<<<<", "|||||||", "=======", ">>>>>>>"];
    let lines = text
        .lines()
        .filter(|l| !marks.iter().any(|m| l.starts_with(m)));
    let resolved: String = lines.map(|line| format!("{line}\n")).collect();
    std::fs::write(repo.file("events").join(name), resolved).unwrap();
    assert_eq!(titles_in_force(&repo).len(), 3);
    assert!(
        repo.files()
            .values()
            .all(|bytes| { !String::from_utf8_lossy(bytes).contains("secret") })
    );
}

// scenario: project-connection/git settings
// scenario: project-connection/undo with a repo database
#[test]
fn opting_in_tells_git_to_leave_the_event_files_as_they_are() {
    let repo = Repo::new(false);
    let file = repo.checkout.join(".gitattributes");
    std::fs::write(&file, "* text=auto eol=crlf\n*.jsonl filter=lfs").unwrap();
    repo.run(&["init", "--repo"]);
    let want = "* text=auto eol=crlf\n*.jsonl filter=lfs\n\
                .work/aidb/events/*.jsonl -text -filter\n";
    assert_eq!(std::fs::read_to_string(&file).unwrap(), want);
    repo.decide("Use SQLite");
    let before = repo.files();
    let path = format!(".work/aidb/events/{}", repo.only_file());
    let shown = repo.git(&["check-attr", "text", "merge", "filter", "--", &path]);
    assert!(
        shown.contains("text: unset")
            && shown.contains("merge: unspecified")
            && shown.contains("filter: unset"),
        "{shown}"
    );
    repo.save();
    std::fs::remove_dir_all(repo.checkout.join(".work")).unwrap();
    repo.git(&["checkout", "-q", "--", "."]);
    assert_eq!(repo.files(), before);
    assert_eq!(titles_in_force(&repo), ["Use SQLite"]);
    repo.run(&["init", "--repo"]);
    repo.run(&["init", "--undo"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), want);

    // A copy of the files that is not a git repository can be read.
    std::fs::remove_dir_all(repo.checkout.join(".git")).unwrap();
    let (ok, _, error) = repo.try_run(&["overview"], "");
    assert!(ok && error.is_empty(), "{error}");
}

/// An opted-in project on `main` with events in several files, two of which disagree about their
/// order, one event in two files and one that is purged. All committed. Gives the purged id.
fn to_compact() -> (Repo, String) {
    let (repo, _) = opted_in();
    repo.git(&["branch", "-M", "main"]);
    let id = record_secret(&repo);
    repo.save();
    repo.decide("Later");
    repo.save();
    let notes = [
        line("x0000001", T1, problem("X")),
        line("y0000001", T2, problem("Y")),
        line("same0001", T3, problem("Twice")),
    ];
    repo.put("b0000000", &notes);
    repo.put(
        "c0000000",
        &[notes[1].clone(), notes[0].clone(), notes[2].clone()],
    );
    repo.run(&["purge", &id, "--yes"]);
    repo.save();
    (repo, id)
}

// scenario: shared-database/compact
#[test]
fn compact_writes_every_event_once_to_one_file_and_shows_the_same_history() {
    let (repo, id) = to_compact();
    assert!(repo.files().len() > 3);
    // A rebuilt local file reads every commit, so this one must have them too.
    repo.run(&["sync"]);
    let before = (repo.replayed(), repo.seen());
    let gone = purged(&repo);
    assert!(gone.contains(&id));
    let head = repo.git(&["rev-parse", "HEAD"]);

    let said = repo.run(&["compact"]);
    let name = repo.only_file();
    assert!(said.contains(&name) && said.contains("Commit"), "{said}");
    let written: Vec<_> = repo
        .lines()
        .iter()
        .map(|line| line["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(written, before.0);
    assert_eq!(purged(&repo), gone);
    assert!(!holds_secret(&repo));
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head, "nothing committed");
    assert_eq!((repo.replayed(), repo.seen()), before);
    repo.forget_local();
    assert_eq!((repo.replayed(), repo.seen()), before);

    // As when it is stopped before it removed the others: every event is there twice.
    let compacted = repo.files();
    repo.git(&["checkout", "-q", "HEAD", "--", ".work/aidb/events"]);
    assert!(repo.files().len() > compacted.len());
    assert_eq!(repo.replayed().len(), before.0.len());
    assert_eq!(repo.seen(), before.1);

    // What is recorded next doesn't grow a committed file, and one file is not rewritten.
    repo.git(&["reset", "-q", "--hard"]);
    repo.run(&["compact"]);
    // A plain commit takes the new file with the removals.
    repo.git(&["commit", "-q", "-m", "Compact"]);
    let committed = repo.git(&["ls-tree", "--name-only", "HEAD", ".work/aidb/events/"]);
    assert_eq!(
        committed.trim(),
        format!(".work/aidb/events/{}", repo.only_file())
    );
    let compacted = repo.files();
    assert_eq!(repo.run(&["compact"]).trim(), "Nothing to compact");
    assert_eq!(repo.files(), compacted);
    repo.decide("After");
    assert_eq!(repo.files().len(), 2);
}

// scenario: shared-database/other branch
#[test]
fn compact_works_on_the_default_branch_only() {
    let (repo, _) = opted_in();
    repo.git(&["branch", "-M", "main"]);
    repo.decide("Another");
    repo.save();
    let files = repo.files();
    let refused = |default: &str| {
        let error = repo.fails(&["compact"]);
        let want = format!("default branch, which here is {default}");
        assert!(error.contains(&want), "{error}");
        assert_eq!(repo.files(), files);
    };
    repo.git(&["checkout", "-q", "-b", "other"]);
    refused("main");
    repo.git(&["checkout", "-q", "--detach"]);
    refused("main");

    repo.git(&["checkout", "-q", "-b", "trunk"]);
    repo.git(&["update-ref", "refs/remotes/origin/trunk", "HEAD"]);
    let head = "refs/remotes/origin/HEAD";
    repo.git(&["symbolic-ref", head, "refs/remotes/origin/trunk"]);
    repo.git(&["checkout", "-q", "main"]);
    refused("trunk");
    repo.git(&["checkout", "-q", "trunk"]);
    repo.run(&["compact"]);
    repo.only_file();

    // Without `origin/HEAD` and `main`, it is `master`.
    repo.git(&["reset", "-q", "--hard"]);
    repo.git(&["symbolic-ref", "--delete", head]);
    repo.git(&["branch", "-q", "-D", "main"]);
    repo.git(&["branch", "-m", "master"]);
    repo.run(&["compact"]);
    repo.only_file();
}

// scenario: shared-database/uncommitted events
#[test]
fn compact_is_refused_while_an_event_file_is_not_committed() {
    let (repo, id) = opted_in();
    repo.git(&["branch", "-M", "main"]);
    repo.decide("Another");
    repo.save();
    let refused = || {
        let files = repo.files();
        let error = repo.fails(&["compact"]);
        assert!(error.contains("commit the event files first"), "{error}");
        assert_eq!(repo.files(), files);
    };
    let restore = || {
        repo.git(&["reset", "-q", "--hard"]);
        repo.git(&["clean", "-q", "-f", "-x", ".work/aidb/events"]);
    };
    // New, then staged.
    repo.decide("New");
    refused();
    repo.git(&["add", "-A"]);
    refused();
    restore();
    // Changed.
    repo.run(&["purge", &id, "--yes"]);
    refused();
    restore();
    // Removed.
    let name = repo.files().into_keys().next().unwrap();
    std::fs::remove_file(repo.file("events").join(name)).unwrap();
    refused();
    restore();
    // Ignored by git, so in no commit.
    let exclude = repo.checkout.join(".git/info/exclude");
    std::fs::write(exclude, ".work/\n").unwrap();
    repo.put("a0000000", &[line("a0000001", T1, problem("Ignored"))]);
    refused();
    // A rule added after the files were committed would only hide the new file.
    restore();
    let exclude = repo.checkout.join(".git/info/exclude");
    std::fs::write(exclude, "*.jsonl\n").unwrap();
    let files = repo.files();
    let error = repo.fails(&["compact"]);
    assert!(error.contains("git ignores new files"), "{error}");
    assert_eq!(repo.files(), files);
}

// scenario: shared-database/merge after compaction
#[test]
fn a_branch_that_only_recorded_merges_after_a_compaction() {
    let (repo, _) = opted_in();
    repo.git(&["branch", "-M", "main"]);
    repo.decide("Before");
    repo.save();
    repo.git(&["checkout", "-q", "-b", "left"]);
    repo.decide("Left");
    repo.save();
    repo.git(&["checkout", "-q", "main"]);
    repo.decide("Main");
    repo.save();
    repo.run(&["compact"]);
    repo.save();

    merge_both_ways(&repo, "main", "left");
    assert_eq!(repo.files().len(), 2);
    assert_eq!(repo.lines().len(), 4);
    assert_eq!(repo.replayed().len(), 4);
    assert_eq!(titles_in_force(&repo), ["Before", "Left", "Main", "Shared"]);
}

#[test]
fn compact_is_refused_when_one_file_would_show_another_history() {
    let repo = Repo::new(true);
    repo.git(&["branch", "-M", "main"]);
    // Two that name each other, and between them two whose order only their file says.
    let pair = |id: &str, second: u8, names: &str| {
        let at = format!("2026-01-01T00:00:0{second}Z");
        line(id, &at, decision(id, Some(names)))
    };
    repo.put("a0000000", &[pair("x0000001", 1, "y0000001")]);
    repo.put(
        "b0000000",
        &[
            line("w0000001", T3, problem("W")),
            line("z0000001", T2, problem("Z")),
        ],
    );
    repo.put("c0000000", &[pair("y0000001", 5, "x0000001")]);
    repo.save();
    assert_eq!(
        repo.replayed(),
        ["x0000001", "w0000001", "z0000001", "y0000001"]
    );
    let files = repo.files();
    let error = repo.fails(&["compact"]);
    assert!(error.contains("name each other in a circle"), "{error}");
    assert_eq!(repo.files(), files);
}

// scenario: command-line/compact from the command line
#[test]
fn compact_needs_a_repo_database_and_its_help_says_how_it_works() {
    let repo = Repo::new(false);
    let error = repo.fails(&["compact"]);
    assert!(error.contains("no repo database"), "{error}");
    assert!(!repo.per_user().exists());
    assert!(!repo.checkout.join(".work").exists());
    let help = repo.run(&["help", "compact"]);
    assert!(
        help.contains("default branch") && help.contains("leaves the commit to you"),
        "{help}"
    );
}

// scenario: shared-database/uncommitted file
// scenario: shared-database/committed file
// scenario: shared-database/requirements raise the format version
#[test]
fn requirements_are_kept_in_event_files_by_the_rules_for_other_events() {
    let repo = Repo::new(true);
    repo.decide("Before");
    assert_eq!(repo.format(), "1\n", "aidb 0.4.0 can still read it");
    let answer = repo.send(&[("Add", "One"), ("Drop", "Two")]);
    assert!(answer.contains("Requirements: 2 added"), "{answer}");
    assert_eq!(repo.format(), "2\n");
    repo.send(&[("Add", "Changed")]);

    repo.only_file();
    let lines = repo.lines();
    let kinds: Vec<_> = lines.iter().map(|l| &l["event"]["kind"]).collect();
    assert_eq!(
        kinds,
        [
            "decision",
            "capability",
            "requirement",
            "requirement",
            "requirement",
            "correction"
        ]
    );
    let ids: Vec<_> = lines.iter().map(|l| l["id"].as_str().unwrap()).collect();
    assert_eq!(
        lines[4]["event"],
        json!({ "kind": "requirement", "capability": "cart", "title": "Add", "text": "Changed",
            "replaces": ids[2], "follows": null })
    );
    assert_eq!(lines[4]["paths"], json!([".work/specs/cart/spec.md"]));
    assert_eq!(lines[5]["event"]["target"], ids[3]);
    assert_eq!(lines[5]["event"]["change"]["action"], "withdraw");
    let row = |values: [Option<&str>; 6]| values.map(|value| value.map(str::to_owned));
    let changed = row([
        Some(ids[4]),
        Some("Add"),
        Some("Changed"),
        Some("in force"),
        None,
        None,
    ]);
    let old = row([
        Some(ids[2]),
        Some("Add"),
        Some("One"),
        Some("replaced"),
        None,
        Some(ids[4]),
    ]);
    let gone = row([
        Some(ids[3]),
        Some("Drop"),
        Some("Two"),
        Some("withdrawn"),
        Some("Removed from the spec"),
        None,
    ]);
    assert_eq!(repo.versions(), [changed, old, gone]);
    let local = Connection::open(repo.file("local.db")).unwrap();
    let specs = "SELECT capability || title || purpose || requirements FROM specs";
    assert_eq!(
        column::<String>(&local, specs),
        ["cartCartHold what is bought1"]
    );

    repo.save();
    let committed = repo.files();
    let both = [("Add", "Changed"), ("Drop", "Two")];
    repo.send(&both);
    let files = repo.files();
    assert_eq!(files.len(), 2);
    assert!(committed.iter().all(|(name, bytes)| files[name] == *bytes));
    let lines = repo.lines();
    let back = lines
        .iter()
        .find(|line| line["event"]["follows"] != json!(null) && line["event"]["text"] == "Two");
    assert_eq!(back.unwrap()["event"]["follows"], ids[3]);
    assert_eq!(repo.send(&both), STORED);
    assert_eq!(repo.files(), files);
}

#[test]
fn a_send_that_fails_leaves_the_event_files_and_the_format_as_they_were() {
    let repo = Repo::new(true);
    repo.run(&["overview"]);
    let state = || (repo.format(), repo.files());
    let local = Connection::open(repo.file("local.db")).unwrap();
    let first = [("Add", "One"), ("Drop", "Two")];

    // The first send stops after the capability, the second one after the changed requirement.
    for (kind, requirements) in [
        ("requirement", &first[..]),
        ("correction", &[("Add", "Changed")]),
    ] {
        let before = state();
        let trigger = format!(
            "CREATE TRIGGER stop BEFORE INSERT ON event WHEN NEW.kind = '{kind}'
             BEGIN SELECT RAISE(ABORT, 'stopped by the test'); END;"
        );
        local.execute_batch(&trigger).unwrap();
        let (ok, error) = repo.try_send(requirements, None);
        assert!(!ok && error.contains("stopped by the test"), "{error}");
        assert_eq!(state(), before);
        local.execute_batch("DROP TRIGGER stop").unwrap();

        let session = format!("{}/s1", std::env::home_dir().unwrap().display());
        let (ok, error) = repo.try_send(requirements, Some(&session));
        assert!(!ok && error.contains("the session id holds a folder"));
        assert_eq!(state(), before);

        repo.send(requirements);
        assert_eq!(repo.send(requirements), STORED);
    }
    repo.only_file();
}

// scenario: shared-database/opt in
#[test]
fn opting_in_copies_the_versions_of_requirements_with_their_links() {
    let repo = Repo::new(false);
    repo.send(&[("Add", "One"), ("Drop", "Two")]);
    repo.send(&[("Add", "Changed")]);
    let last = [("Add", "Changed"), ("Drop", "Two")];
    repo.send(&last);
    let seen = |db: &Path| {
        let sql = "SELECT json_array(v.name, v.text, v.status, v.status_note, n.text)
                   FROM requirements v LEFT JOIN requirements n ON n.id = v.replaced_by ORDER BY 1";
        column::<String>(&Connection::open(db).unwrap(), sql)
    };
    let versions = seen(&repo.per_user());
    assert_eq!(versions.len(), 4);
    let before = std::fs::read(repo.per_user()).unwrap();

    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("notes: 0, corrections: 1,"), "{shown}");
    assert!(
        shown.contains("Versions of requirements and capabilities: 5\n"),
        "{shown}"
    );
    assert_eq!(repo.format(), "2\n");
    assert_eq!(std::fs::read(repo.per_user()).unwrap(), before);
    assert_eq!(seen(&repo.file("local.db")), versions);
    let lines = repo.lines();
    let link = |text: &str, link: &str| {
        let line = lines
            .iter()
            .find(|l| l["event"]["text"] == text && l["event"][link] != json!(null));
        let named = line.unwrap()["event"][link].clone();
        let old = lines.iter().find(|line| line["id"] == named);
        old.unwrap()["event"]["text"].clone()
    };
    assert_eq!(link("Changed", "replaces"), "One");
    assert_eq!(link("Two", "follows"), "Two");

    let files = repo.files();
    assert_eq!(repo.send(&last), STORED);
    let again = repo.run(&["init", "--repo"]);
    assert!(again.contains(NOTHING_COPIED) && !again.contains("Versions of"));
    assert_eq!(repo.files(), files);
}

#[test]
fn opting_in_keeps_a_version_in_force_that_two_projects_had_before_they_became_one() {
    let repo = Repo::new(false);
    let same = [("Add", "One")];
    repo.send(&same);
    repo.git(&["remote", "remove", "origin"]);
    assert!(repo.send(&same).contains("1 added"));
    repo.git(&["remote", "add", "origin", REMOTE]);
    assert!(repo.send(&same).contains("1 changed"));
    repo.run(&["init", "--repo"]);
    assert_eq!(repo.versions().len(), 1);
    assert_eq!(repo.in_force("Add").len(), 1);
    assert_eq!(repo.send(&same), STORED);
}

// scenario: shared-database/fresh clone
#[test]
fn a_clone_shows_the_same_requirements_in_force_replaced_and_withdrawn() {
    let repo = Repo::new(true);
    repo.send(&[("Add", "One"), ("Drop", "Two")]);
    repo.save();
    let last = [("Add", "Changed"), ("New", "Three")];
    repo.send(&last);
    let versions = repo.versions();
    let statuses: Vec<_> = versions.iter().map(|v| v[3].as_deref().unwrap()).collect();
    assert_eq!(statuses, ["in force", "replaced", "withdrawn", "in force"]);

    let clone = repo.clone();
    assert!(!clone.file("local.db").exists());
    assert_eq!(clone.versions(), versions);
    assert_eq!(clone.send(&last), STORED);
    assert_eq!(clone.files(), repo.files());
}

// scenario: gps-activity/specs stored on two branches
#[test]
fn a_version_that_two_branches_stored_is_there_once_after_a_merge() {
    let (repo, _) = opted_in();
    let main = repo.git(&["branch", "--show-current"]);
    for branch in ["left", "right"] {
        repo.git(&["checkout", "-q", "-b", branch, &main]);
        assert_eq!(repo.format(), "1\n");
        repo.send(&[("Add", "One"), ("Drop", "Two")]);
        repo.send(&[("Add", "Changed")]);
        repo.save();
    }
    let versions = repo.versions();
    assert_eq!(versions.len(), 3);
    merge_both_ways(&repo, "left", "right");
    assert_eq!(repo.lines().len(), 1 + 2 * 5, "each side has its own lines");
    assert_eq!(repo.format(), "2\n");
    assert_eq!(repo.versions(), versions);
    assert_eq!(repo.send(&[("Add", "Changed")]), STORED);
}

// scenario: gps-activity/changed on two branches
#[test]
fn the_next_send_after_a_merge_leaves_one_version_the_same_in_every_clone() {
    for text in ["Left", "Right", "Both"] {
        let (repo, _) = opted_in();
        repo.send(&[("Add", "One")]);
        repo.save();
        for (branch, text) in [("left", "Left"), ("right", "Right")] {
            repo.git(&["checkout", "-q", "-b", branch]);
            repo.send(&[("Add", text)]);
            repo.save();
            repo.git(&["checkout", "-q", "--detach", "HEAD~"]);
        }
        merge_both_ways(&repo, "left", "right");
        let texts: Vec<_> = repo.in_force("Add").into_iter().map(|v| v.1).collect();
        assert_eq!(texts, ["Left", "Right"]);

        let clone = repo.clone();
        for repo in [&repo, &clone] {
            let answer = repo.send(&[("Add", text)]);
            let want = "Requirements: 0 added, 1 changed, 0 removed";
            assert!(answer.contains(want), "{answer}");
            let [(_, left)] = &repo.in_force("Add")[..] else {
                panic!("{:?}", repo.versions());
            };
            assert_eq!(left, text);
            assert_eq!(repo.send(&[("Add", text)]), STORED);
            repo.save();
        }
        let versions = repo.versions();
        assert_eq!(clone.versions(), versions);
        // Also once each has what the other one stored.
        let from = clone.checkout.to_str().unwrap();
        repo.git(&["pull", "-q", "--no-rebase", "--no-edit", from, "merged"]);
        assert_eq!(repo.versions(), versions);
        assert_eq!(repo.send(&[("Add", text)]), STORED);
    }
}

#[test]
fn versions_of_requirements_can_be_compacted_and_purged() {
    let (repo, _) = opted_in();
    repo.git(&["branch", "-M", "main"]);
    repo.send(&[("Add", "One"), ("Drop", "Two")]);
    repo.save();
    let last = [("Add", SECRET)];
    repo.send(&last);
    repo.save();
    let versions = repo.versions();
    repo.run(&["compact"]);
    repo.only_file();
    assert_eq!(repo.versions(), versions);
    repo.forget_local();
    assert_eq!(repo.versions(), versions);
    assert_eq!(repo.send(&last), STORED);
    repo.git(&["commit", "-q", "-m", "Compact"]);
    repo.git(&["branch", "kept"]);

    let (id, _) = repo.in_force("Add").remove(0);
    let file = repo.only_file();
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(repo.only_file(), file);
    assert!(!holds_secret(&repo));
    assert_eq!(purged(&repo), [id.as_str()]);
    let line = repo.lines().into_iter().find(|line| line["id"] == *id);
    let event = &line.unwrap()["event"];
    assert_eq!(event["capability"], json!(null));
    assert_ne!(event["replaces"], json!(null), "the link is kept");
    assert!(repo.in_force("Add").is_empty());
    let files = repo.files();
    assert_eq!(repo.send(&last), STORED);
    assert_eq!(repo.files(), files);
    assert!(!holds_secret(&repo));
    repo.save();

    // Another branch still has the text, and the merge doesn't bring it back.
    repo.git(&["checkout", "-q", "kept"]);
    repo.decide("Kept");
    repo.save();
    merge_both_ways(&repo, "main", "kept");
    assert_eq!(repo.send(&last), STORED);
    assert!(!holds_secret(&repo));
    let answer = repo.send(&[("Add", "Another")]);
    assert!(
        answer.contains("Requirements: 1 added, 0 changed, 0 removed"),
        "{answer}"
    );
    assert_eq!(repo.in_force("Add")[0].1, "Another");
    let versions = repo.versions();
    assert_eq!(repo.clone().versions(), versions);
}

// scenario: gps-activity/purged version
#[test]
fn a_purged_version_does_not_come_back_while_another_branch_has_one_in_force() {
    // The purged version is the one that is replayed first, and then the other one.
    for (purged, other) in [("Left", "Right"), ("Right", "Left")] {
        let (repo, _) = opted_in();
        repo.send(&[("Add", "One")]);
        repo.save();
        for text in ["Left", "Right"] {
            repo.git(&["checkout", "-q", "-b", text]);
            repo.send(&[("Add", text)]);
            repo.save();
            repo.git(&["checkout", "-q", "--detach", "HEAD~"]);
        }
        merge_both_ways(&repo, "Left", "Right");
        let mut both = repo.in_force("Add").into_iter();
        let (id, _) = both.find(|version| version.1 == purged).unwrap();
        repo.run(&["purge", &id, "--yes"]);
        assert_eq!(repo.in_force("Add")[0].1, other);

        let same = [("Add", purged)];
        let answer = repo.send(&same);
        let want = "Requirements: 0 added, 0 changed, 1 removed";
        assert!(answer.contains(want), "{answer}");
        assert!(repo.in_force("Add").is_empty());
        let files = repo.files();
        assert_eq!(repo.send(&same), STORED);
        assert_eq!(repo.files(), files);
        let lines = repo.lines();
        assert!(lines.iter().all(|line| line["event"]["text"] != purged));

        assert!(repo.send(&[("Add", "Changed")]).contains("1 added"));
        assert_eq!(repo.in_force("Add")[0].1, "Changed");
        let versions = repo.versions();
        repo.save();
        assert_eq!(repo.clone().versions(), versions);
    }
}

// scenario: shared-database/nothing local published
#[test]
fn the_lines_of_requirements_name_no_folder_and_a_text_that_does_is_reported() {
    const REPORT: &str = ". A text mentions a local folder path, which will be published with \
                          the event files\n";
    let repo = Repo::new(true);
    let checkout = repo.git(&["rev-parse", "--show-toplevel"]);
    let home = std::env::home_dir().unwrap();
    let home = home.to_str().unwrap();
    for folder in [home, &checkout] {
        let text = format!("SHALL build in {folder}/out");
        let answer = repo.send(&[("Build", &text), ("Add", "One")]);
        assert!(answer.ends_with(REPORT), "{answer}");
        assert_eq!(repo.in_force("Build")[0].1, text, "it is kept");
        // Only what is stored is reported.
        let answer = repo.send(&[("Build", &text), ("Add", folder)]);
        assert!(answer.ends_with(REPORT), "{answer}");
        let answer = repo.send(&[("Build", &text), ("Add", "Two")]);
        assert!(!answer.contains("folder"), "{answer}");
    }
    for mut line in repo.lines() {
        // The rest is what aidb wrote.
        line["event"]["text"] = "".into();
        let line = line.to_string().to_lowercase().replace(r"\\", "/");
        for local in [home, &checkout, "github.com/some-owner"] {
            let local = local.to_lowercase().replace('\\', "/");
            assert!(!line.contains(&local), "{line}");
        }
    }

    // Nothing is published from the per-user database.
    let plain = Repo::new(false);
    assert!(!plain.send(&[("Build", home)]).contains("folder"));
}

/// A version that comes back after it was withdrawn replaces none, so without a link of its own
/// only the clocks would say which one came first.
#[test]
fn a_requirement_can_come_back_whatever_the_clocks_say() {
    let repo = Repo::new(true);
    let one = [("Add", "One")];
    repo.send(&one);
    repo.save();
    repo.send(&[]);
    repo.save();
    let before = repo.files();
    repo.send(&one);
    // As from a clone whose clock is behind.
    let files = repo.files();
    let (name, bytes) = files
        .iter()
        .find(|(n, _)| !before.contains_key(*n))
        .unwrap();
    let mut line: Value = serde_json::from_slice(bytes).unwrap();
    line["recorded_at"] = T1.into();
    std::fs::write(repo.file("events").join(name), format!("{line}\n")).unwrap();
    repo.save();

    for _ in 0..2 {
        assert_eq!(repo.in_force("Add").len(), 1);
        assert_eq!(repo.send(&one), STORED);
        assert!(repo.send(&[]).contains("1 removed"));
        assert!(repo.in_force("Add").is_empty());
        repo.save();
        assert!(repo.send(&one).contains("1 added"));
        repo.save();
    }
    let (id, _) = repo.in_force("Add").remove(0);
    repo.run(&["purge", &id, "--yes"]);
    assert_eq!(repo.send(&one), STORED);
}
