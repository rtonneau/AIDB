//! Databases of released schema versions, in `tests/fixtures/db/`, as this aidb upgrades them.
//! See docs/migrations.md.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use aidb::event::{Change, Context, Event, NoteType};
use aidb::store::{Commit, Id, Store};
use aidb::{gps, shared, specs};
use anyhow::{Result, ensure};
use rusqlite::Connection;
use rusqlite::types::Value;
use tempfile::TempDir;

const REMOTE: &str = "https://github.com/some-owner/some-app.git";
/// The key of the project that has that remote.
const PROJECT: &str = "github.com/some-owner/some-app";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/db")
}

/// The folder and the schema version of every fixture.
fn versions() -> Vec<(PathBuf, i64)> {
    let versions: Vec<_> = std::fs::read_dir(fixtures())
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (
                entry.path(),
                name.strip_prefix('v').unwrap().parse().unwrap(),
            )
        })
        .collect();
    assert!(!versions.is_empty());
    versions
}

fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A git repository with one commit and a fixed `origin`.
fn checkout(dir: &Path, name: &str) -> PathBuf {
    let top = dir.join(name);
    std::fs::create_dir(&top).unwrap();
    for args in [
        &["init", "-q"][..],
        &["remote", "add", "origin", REMOTE],
        &["commit", "-q", "--allow-empty", "-m", "First commit"],
    ] {
        let status = Command::new("git")
            .arg("-C")
            .arg(&top)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }
    top
}

/// Records at least one event for every branch of `apply()`, in the database of the project in
/// `top`: its repo database when it has one, otherwise the per-user one at `per_user`.
fn record_events(per_user: &Path, top: &Path) -> Result<()> {
    let mut store = shared::open(per_user, top)?;
    let mut minute = 0;
    let mut add = |store: &mut Store, project: &str, session: &str, paths: &[&str], event| {
        minute += 1;
        let ctx = Context {
            at: Some(format!("2026-01-01T09:{minute:02}:00Z")),
            project: project.into(),
            session: Some(session.into()),
            commit: None,
            paths: paths.iter().map(|&path| path.into()).collect(),
        };
        store.append(&ctx, &event)
    };
    let decision = |title: &str, replaces| Event::Decision {
        title: title.into(),
        reason: format!("Because of {title}"),
        topic: Some("storage".into()),
        replaces,
    };
    let note = |note_type, title: &str| Event::Note {
        note_type,
        title: title.into(),
        body: format!("About {title}"),
        topic: None,
    };
    let correction = |target, change| Event::Correction {
        target,
        change,
        reason: "It changed".into(),
    };
    let summary = |summary: &str| Event::SessionSummary {
        summary: summary.into(),
    };
    let ended = |summary: &str| Event::SessionEnded {
        summary: summary.into(),
    };

    // The project is renamed twice. This comes first, because opening a repo database again moves
    // its events to the key of the project.
    let (older, old) = ("older-name", "old-name");
    add(&mut store, older, "s0", &[], Event::SessionStarted)?;
    add(
        &mut store,
        older,
        "s0",
        &[],
        decision("Keep the history", None),
    )?;
    ensure!(store.link_project(older, old)?, "the first link");
    ensure!(store.link_project(old, PROJECT)?, "the second link");

    let s = &mut store;
    add(s, PROJECT, "s1", &[], Event::SessionStarted)?;
    add(s, PROJECT, "s1", &[], summary("First summary"))?;
    let first = decision("Use SQLite", None);
    let first = add(s, PROJECT, "s1", &["src/store.rs"], first)?;
    let second = decision("Use WAL mode", Some(first));
    let second = add(s, PROJECT, "s1", &[], second)?;
    let third = add(s, PROJECT, "s1", &[], decision("Write plain files", None))?;
    let fourth = add(s, PROJECT, "s1", &[], decision("Write JSON lines", None))?;
    let finding = note(NoteType::Finding, "Writes are fast");
    let finding = add(s, PROJECT, "s1", &[], finding)?;
    let problem = note(NoteType::Problem, "Slow start");
    let problem = add(s, PROJECT, "s1", &[], problem)?;
    add(
        s,
        PROJECT,
        "s1",
        &[],
        note(NoteType::Question, "Which port"),
    )?;
    let amend = Change::Amend {
        title: Some("Use WAL".into()),
        body: Some("Sessions write at once".into()),
        topic: Some("database".into()),
    };
    add(
        s,
        PROJECT,
        "s1",
        &["src/shared.rs"],
        correction(second, amend),
    )?;
    add(s, PROJECT, "s1", &[], correction(finding, Change::Withdraw))?;
    add(s, PROJECT, "s1", &[], correction(problem, Change::Resolve))?;
    let replaced = correction(third, Change::ReplacedBy { by: fourth });
    add(s, PROJECT, "s1", &[], replaced)?;
    add(s, PROJECT, "s1", &[], ended("Chose SQLite\nand WAL mode"))?;
    // A session that ends without a summary, goes on and ends again.
    for _ in 0..2 {
        add(s, PROJECT, "s2", &[], Event::SessionStarted)?;
        add(s, PROJECT, "s2", &[], ended(""))?;
    }
    store.append_commits(
        PROJECT,
        &[Commit {
            sha: "0123456789abcdef0123456789abcdef01234567".into(),
            at: "2026-01-01T10:00:00Z".into(),
            title: "Add the store".into(),
        }],
    )?;

    // Steps of gps. The first one brings a decision under a derived id, the second amends it.
    for (minute, event, reason) in [
        (1, "grill_written", "One file to look after"),
        (2, "ticket_done", "One file, and any client reads it"),
    ] {
        let step = serde_json::json!({
            "schemaVersion": 1,
            "session": "s1",
            "event": event,
            "at": format!("2026-01-01T11:{minute:02}:00Z"),
            "phase": "ship",
            "detail": { "ticket": "01-store" },
            "size": "Standard",
            "design": { "title": "Keep one database", "reason": reason },
            "spec": [{ "capability": "appearance", "added": ["Dark mode"] }],
        });
        gps::record(per_user, top, &step.to_string())?;
    }
    // Two versions of the living specs: the second changes the purpose and one requirement, and
    // removes another.
    let requirement = |name: &str, text: &str| serde_json::json!({ "name": name, "text": text });
    let font = requirement("Font size", "The size SHALL be adjustable.");
    for (minute, purpose, requirements) in [
        (
            1,
            "How it looks.",
            vec![
                requirement("Dark mode", "It SHALL follow the system."),
                requirement("Colours", "It SHALL use two colours."),
                font.clone(),
            ],
        ),
        (
            2,
            "How the application looks.",
            vec![
                requirement("Dark mode", "It SHALL follow the system theme."),
                font.clone(),
            ],
        ),
    ] {
        let specs = serde_json::json!({
            "schemaVersion": 1,
            "session": "s1",
            "at": format!("2026-01-01T12:{minute:02}:00Z"),
            "specs": [{
                "capability": "appearance",
                "title": "Appearance",
                "purpose": purpose,
                "requirements": requirements,
            }],
        });
        specs::record(per_user, top, &specs.to_string())?;
    }
    let font = store
        .capability(PROJECT, "appearance")?
        .requirements
        .into_iter()
        .find(|requirement| requirement.name == "Font size")
        .expect("the requirement that is purged");
    let font = store.resolve(&Id::Text(font.id))?;
    store.purge(font)?;
    drop(store);
    // As the next use leaves it.
    shared::open(per_user, top)?;
    Ok(())
}

/// Makes a fixture of the current schema version in `folder`, which must not exist yet: the
/// per-user database `aidb.db` and, in `repo`, the files of a repo database.
fn regenerate(folder: &Path) -> Result<()> {
    ensure!(
        !folder.exists(),
        "{} exists already, so nothing was written",
        folder.display()
    );
    let temp = tempfile::tempdir()?;
    let per_user = temp.path().join("aidb.db");
    record_events(&per_user, &checkout(temp.path(), "plain"))?;
    let repo = checkout(temp.path(), "repo");
    shared::create(&repo)?;
    record_events(&temp.path().join("unused.db"), &repo)?;
    // Closing a database puts what is in its WAL into the file.
    for db in [&per_user, &repo.join(".work/aidb/local.db")] {
        let mut wal = db.as_os_str().to_owned();
        wal.push("-wal");
        ensure!(!Path::new(&wal).exists(), "{} is still open", db.display());
    }
    copy_folder(&repo.join(".work"), &folder.join("repo/.work"))?;
    std::fs::copy(per_user, folder.join("aidb.db"))?;
    Ok(())
}

/// The schema version that this aidb makes.
fn current_version() -> i64 {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidb.db");
    Store::open(&path).unwrap();
    user_version(&path)
}

#[test]
#[ignore = "writes a new fixture in tests/fixtures/db/, see docs/migrations.md"]
fn regenerate_fixture() {
    regenerate(&fixtures().join(format!("v{}", current_version()))).unwrap();
}

#[test]
fn the_fixture_helper_refuses_an_existing_folder() {
    let dir = tempfile::tempdir().unwrap();
    let error = regenerate(dir.path()).unwrap_err().to_string();
    assert!(error.contains("exists already"), "{error}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

fn user_version(db: &Path) -> i64 {
    Connection::open(db)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

fn rows(db: &Connection, query: &str) -> Vec<Vec<Value>> {
    let mut statement = db.prepare(query).unwrap();
    let columns = statement.column_count();
    statement
        .query_map([], |r| (0..columns).map(|i| r.get(i)).collect())
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

fn names(db: &Connection, query: &str) -> Vec<String> {
    db.prepare(query)
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

/// The rows of every table that holds what is worked out from the events, each ordered by its key.
fn derived_state(db: &Path) -> BTreeMap<String, Vec<Vec<Value>>> {
    let db = Connection::open(db).unwrap();
    let tables = names(
        &db,
        "SELECT name FROM sqlite_schema WHERE type = 'table'
         AND name NOT IN ('event', 'stable_id', 'progress', 'reminder')
         AND name NOT GLOB 'sqlite_*' AND name NOT GLOB 'entry_text_*'",
    );
    for table in ["entry", "session", "project_link", "entry_text"] {
        assert!(tables.iter().any(|name| name == table), "{tables:?}");
    }
    tables
        .into_iter()
        .map(|table| {
            let key = names(
                &db,
                &format!("SELECT name FROM pragma_table_info('{table}') WHERE pk > 0 ORDER BY pk"),
            );
            // The search index has no key: its rows are known by their number.
            let query = if key.is_empty() {
                format!("SELECT rowid, * FROM {table} ORDER BY rowid")
            } else {
                format!("SELECT * FROM {table} ORDER BY {}", key.join(", "))
            };
            let rows = rows(&db, &query);
            (table, rows)
        })
        .collect()
}

fn check_equals_rebuild(mut store: Store, db: &Path) {
    assert_eq!(user_version(db), current_version());
    let migrated = derived_state(db);
    assert!(migrated.values().all(|rows| !rows.is_empty()));
    store.rebuild().unwrap();
    assert_eq!(migrated, derived_state(db), "{}", db.display());
}

// scenario: event-log/migrate without replay
#[test]
fn a_per_user_fixture_is_migrated_to_what_a_rebuild_gives() {
    for (folder, version) in versions() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("aidb.db");
        std::fs::copy(folder.join("aidb.db"), &db).unwrap();
        assert_eq!(user_version(&db), version);
        check_equals_rebuild(Store::open(&db).unwrap(), &db);
    }
}

/// A copy of the repo fixture in a git repository, and where its local file is.
fn repo_copy(folder: &Path) -> (TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let top = checkout(dir.path(), "checkout");
    copy_folder(&folder.join("repo"), &top).unwrap();
    let local = top.join(".work/aidb/local.db");
    (dir, top, local)
}

/// What a copy of the event files would change in the local file.
fn copied(local: &Path) -> (Vec<Vec<Value>>, Vec<Vec<Value>>) {
    let db = Connection::open(local).unwrap();
    let progress = rows(&db, "SELECT content, commits_read FROM progress");
    let events = rows(
        &db,
        "SELECT id, at, recorded_at, project, session, commit_sha, paths, kind, payload,
                derived_id
         FROM event ORDER BY id",
    );
    (progress, events)
}

// scenario: event-log/migrate without replay
#[test]
fn a_repo_fixture_is_migrated_to_what_a_rebuild_gives_without_copying_the_event_files() {
    for (folder, version) in versions() {
        let (dir, top, local) = repo_copy(&folder);
        assert_eq!(user_version(&local), version);
        let before = copied(&local);
        assert_eq!(before.0[0][1], Value::Integer(1), "commits_read");
        let store = shared::open(&dir.path().join("unused.db"), &top).unwrap();
        assert_eq!(copied(&local), before);
        check_equals_rebuild(store, &local);
    }
}

#[test]
fn the_fixtures_hold_every_sort_of_event() {
    let sorts = [
        ("session start", "kind = 'session_started'"),
        (
            "session end without summary",
            "kind = 'session_ended' AND payload ->> 'summary' = ''",
        ),
        ("summary", "kind = 'session_summary'"),
        ("commit", "kind = 'commit'"),
        (
            "decision",
            "kind = 'decision' AND payload ->> 'replaces' IS NULL",
        ),
        (
            "decision that replaces",
            "kind = 'decision' AND payload ->> 'replaces' IS NOT NULL",
        ),
        ("finding", "payload ->> 'note_type' = 'finding'"),
        ("problem", "payload ->> 'note_type' = 'problem'"),
        ("question", "payload ->> 'note_type' = 'question'"),
        ("amend", "payload ->> '$.change.action' = 'amend'"),
        ("withdraw", "payload ->> '$.change.action' = 'withdraw'"),
        ("resolve", "payload ->> '$.change.action' = 'resolve'"),
        ("replace", "payload ->> '$.change.action' = 'replaced_by'"),
        ("project link", "kind = 'project_linked'"),
        ("gps step", "kind = 'activity'"),
        ("requirement version", "kind = 'requirement'"),
        ("capability version", "kind = 'capability'"),
        // The design of a gps session is stored under an id that comes from what it says.
        (
            "derived event",
            "kind = 'decision' AND payload ->> 'topic' = 'gps'",
        ),
        ("purge", "payload ->> 'title' = '[purged]'"),
    ];
    // A repo database stores it as an end without one and a summary.
    let per_user_only = (
        "session end with summary",
        "kind = 'session_ended' AND payload ->> 'summary' <> ''",
    );
    for (folder, _) in versions() {
        let (_dir, _, local) = repo_copy(&folder);
        let temp = tempfile::tempdir().unwrap();
        let per_user = temp.path().join("aidb.db");
        std::fs::copy(folder.join("aidb.db"), &per_user).unwrap();
        let all: Vec<_> = sorts.iter().chain([&per_user_only]).collect();
        for (path, sorts) in [(per_user, all), (local, sorts.iter().collect())] {
            let db = Connection::open(&path).unwrap();
            for (sort, condition) in sorts {
                let query = format!("SELECT 1 FROM event WHERE {condition}");
                let found = db.prepare(&query).unwrap().exists([]).unwrap();
                assert!(found, "{sort} in {}", path.display());
            }
        }
    }
}
