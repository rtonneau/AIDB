use aidb::event::{Change, Context, Event, NoteType};
use aidb::recall::Scope;
use aidb::reminder::Occasion;
use aidb::store::{Commit, Store};
use jiff::{SignedDuration, Timestamp};
use rusqlite::Connection;
use tempfile::TempDir;

struct Db {
    dir: TempDir,
    store: Store,
}

fn db() -> Db {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("aidb.db")).unwrap();
    Db { dir, store }
}

fn ctx(project: &str) -> Context {
    Context {
        project: project.into(),
        ..Context::default()
    }
}

fn decision(title: &str, replaces: Option<i64>) -> Event {
    Event::Decision {
        title: title.into(),
        reason: format!("because of {title}"),
        topic: Some("storage".into()),
        replaces,
    }
}

fn withdraw(target: i64) -> Event {
    Event::Correction {
        target,
        change: Change::Withdraw,
        reason: "no longer needed".into(),
    }
}

impl Db {
    /// What any SQLite client sees from outside.
    fn outside(&self) -> Connection {
        Connection::open(self.dir.path().join("aidb.db")).unwrap()
    }

    fn state(&self) -> Vec<String> {
        let db = self.outside();
        let mut all = Vec::new();
        for table in ["entry", "session", "project_link", "entry_text"] {
            let mut stmt = db
                .prepare(&format!("SELECT rowid, * FROM {table} ORDER BY rowid"))
                .unwrap();
            let columns = stmt.column_count();
            let rows = stmt
                .query_map([], |r| {
                    (0..columns)
                        .map(|i| r.get::<_, rusqlite::types::Value>(i))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap();
            all.extend(rows.map(|r| format!("{table} {:?}", r.unwrap())));
        }
        all
    }

    fn events(&self) -> i64 {
        self.outside()
            .query_row("SELECT count(*) FROM event", [], |r| r.get(0))
            .unwrap()
    }

    fn status(&self, id: i64) -> String {
        self.outside()
            .query_row("SELECT status FROM history WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }
}

// scenario: event-log/direct change refused
#[test]
fn the_database_refuses_to_edit_or_delete_events() {
    let mut db = db();
    db.store
        .append(&ctx("p"), &decision("Use SQLite", None))
        .unwrap();
    let outside = db.outside();
    let edit = outside.execute("UPDATE event SET payload = '{}'", []);
    assert!(edit.unwrap_err().to_string().contains("never edited"));
    let delete = outside.execute("DELETE FROM event", []);
    assert!(delete.unwrap_err().to_string().contains("never deleted"));
}

#[test]
fn a_replaced_decision_is_no_longer_in_force() {
    let mut db = db();
    let old = db
        .store
        .append(&ctx("p"), &decision("Use Postgres", None))
        .unwrap();
    let new = db
        .store
        .append(&ctx("p"), &decision("Use SQLite", Some(old)))
        .unwrap();
    let in_force: Vec<i64> = db
        .outside()
        .prepare("SELECT id FROM decisions WHERE in_force = 1")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(in_force, [new]);

    let overview = db.store.overview("p").unwrap();
    let (current, past) = overview.split_once("## No longer in force").unwrap();
    let current = current.split_once("## Decisions in force").unwrap().1;
    assert!(current.contains("Use SQLite") && !current.contains("Use Postgres"));
    assert!(
        past.contains("Use Postgres, replaced by #2 Use SQLite"),
        "{past}"
    );

    let hits = db
        .store
        .recall(Some("p"), "postgres?", Scope::Decisions, 5)
        .unwrap();
    assert_eq!(
        hits[0].replaced_by,
        Some((new.to_string(), "Use SQLite".into()))
    );
}

#[test]
fn replacing_needs_a_decision_of_this_project_that_is_not_replaced_yet() {
    let mut db = db();
    let old = db.store.append(&ctx("p"), &decision("One", None)).unwrap();
    db.store
        .append(&ctx("p"), &decision("Two", Some(old)))
        .unwrap();
    let again = db.store.append(&ctx("p"), &decision("Three", Some(old)));
    assert!(
        again
            .unwrap_err()
            .to_string()
            .contains("Replace #2 instead")
    );
    assert!(
        db.store
            .append(&ctx("p"), &decision("Three", Some(99)))
            .is_err()
    );
    assert!(
        db.store
            .append(&ctx("other"), &decision("Three", Some(2)))
            .is_err()
    );
    let events: i64 = db
        .outside()
        .query_row("SELECT count(*) FROM event", [], |r| r.get(0))
        .unwrap();
    assert_eq!(events, 2, "a refused event leaves nothing behind");
}

// scenario: decisions-and-notes/replaced by a recorded decision
#[test]
fn a_replacement_can_be_recorded_later() {
    let mut db = db();
    let old = db
        .store
        .append(&ctx("p"), &decision("Use Postgres", None))
        .unwrap();
    let new = db
        .store
        .append(&ctx("p"), &decision("Use SQLite", None))
        .unwrap();
    let replace = |target, by| Event::Correction {
        target,
        change: Change::ReplacedBy { by },
        reason: String::new(),
    };
    assert!(db.store.append(&ctx("p"), &replace(old, old)).is_err());
    let elsewhere = db
        .store
        .append(&ctx("other"), &decision("Use files", None))
        .unwrap();
    assert!(
        db.store
            .append(&ctx("p"), &replace(old, elsewhere))
            .is_err()
    );
    assert_eq!(db.status(old), "in force");
    db.store.append(&ctx("p"), &replace(old, new)).unwrap();
    assert_eq!(db.status(old), "replaced");
    assert!(
        db.store.append(&ctx("p"), &replace(new, old)).is_err(),
        "no circles"
    );
}

// scenario: decisions-and-notes/amend
// scenario: decisions-and-notes/withdraw
#[test]
fn corrections_change_the_state_and_the_search() {
    let mut db = db();
    let id = db
        .store
        .append(&ctx("p"), &decision("Use Postgers", None))
        .unwrap();
    let amend = Event::Correction {
        target: id,
        change: Change::Amend {
            title: Some("Use Postgres".into()),
            body: None,
            topic: None,
        },
        reason: "typo".into(),
    };
    db.store.append(&ctx("p"), &amend).unwrap();
    let find = |db: &Db, q: &str| db.store.recall(Some("p"), q, Scope::Decisions, 5).unwrap();
    assert_eq!(find(&db, "postgres")[0].title, "Use Postgres");
    assert_eq!(find(&db, "postgres")[0].body, "because of Use Postgers");
    assert_eq!(find(&db, "postgres")[0].topic.as_deref(), Some("storage"));

    db.store.append(&ctx("p"), &withdraw(id)).unwrap();
    assert_eq!(db.status(id), "withdrawn");
    let why = find(&db, "postgres")[0].status_note.clone();
    assert_eq!(why.as_deref(), Some("no longer needed"));
    assert!(
        !db.store
            .overview("p")
            .unwrap()
            .contains("Decisions in force")
    );
}

#[test]
fn questions_stay_open_until_resolved() {
    let mut db = db();
    let question = Event::Note {
        note_type: NoteType::Question,
        title: "Which licence?".into(),
        body: String::new(),
        topic: None,
    };
    let id = db.store.append(&ctx("p"), &question).unwrap();
    assert!(
        db.store
            .overview("p")
            .unwrap()
            .contains("Open problems and questions (1)")
    );
    let resolve = |target| Event::Correction {
        target,
        change: Change::Resolve,
        reason: "MIT".into(),
    };
    db.store.append(&ctx("p"), &resolve(id)).unwrap();
    assert!(!db.store.overview("p").unwrap().contains("Open problems"));
    let decision = db.store.append(&ctx("p"), &decision("D", None)).unwrap();
    assert!(db.store.append(&ctx("p"), &resolve(decision)).is_err());
}

// scenario: event-log/rebuild
#[test]
fn rebuild_gives_exactly_the_same_state() {
    let mut db = db();
    let session = Context {
        session: Some("s1".into()),
        ..ctx("/work/app")
    };
    db.store.append(&session, &Event::SessionStarted).unwrap();
    let a = db.store.append(&session, &decision("A", None)).unwrap();
    db.store.append(&session, &decision("B", Some(a))).unwrap();
    let c = db.store.append(&session, &decision("C", None)).unwrap();
    db.store.append(&session, &withdraw(c)).unwrap();
    let summary = "chose B".into();
    db.store
        .append(&session, &Event::SessionEnded { summary })
        .unwrap();
    db.store
        .link_project("/work/app", "github.com/o/app")
        .unwrap();
    db.store
        .append(&ctx("/work/app"), &decision("D", None))
        .unwrap();

    let before = db.state();
    assert!(before.len() > 8);
    db.store.rebuild().unwrap();
    assert_eq!(db.state(), before);
}

// scenario: project-identity/remote added later
#[test]
fn a_new_remote_does_not_split_the_history() {
    let mut db = db();
    let old = db
        .store
        .append(&ctx("/work/app"), &decision("Before", None))
        .unwrap();
    assert!(
        db.store
            .link_project("/work/app", "github.com/o/app")
            .unwrap()
    );
    assert!(
        !db.store
            .link_project("/work/app", "github.com/o/app")
            .unwrap()
    );
    db.store
        .append(&ctx("github.com/o/app"), &decision("After", Some(old)))
        .unwrap();
    let projects: Vec<String> = db
        .outside()
        .prepare("SELECT project FROM projects")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(projects, ["github.com/o/app"]);
}

// scenario: event-log/purge an event
// scenario: event-log/unknown event
#[test]
fn a_purged_secret_is_nowhere_in_the_files() {
    const SECRET: &str = "hunter2correcthorse";
    let mut db = db();
    let old = db.store.append(&ctx("p"), &decision("Old", None)).unwrap();
    let about = Context {
        paths: vec!["src/key.rs".into()],
        ..ctx("p")
    };
    let id = db
        .store
        .append(&about, &decision(&format!("Key is {SECRET}"), Some(old)))
        .unwrap();
    let amend = Event::Correction {
        target: id,
        change: Change::Amend {
            title: None,
            body: Some(format!("really {SECRET}")),
            topic: None,
        },
        reason: SECRET.into(),
    };
    db.store.append(&ctx("p"), &amend).unwrap();
    for i in 0..200 {
        db.store
            .append(&ctx("p"), &decision(&format!("Filler {i}"), None))
            .unwrap();
    }
    assert_eq!(db.store.purge(id).unwrap(), 2);
    for file in std::fs::read_dir(db.dir.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains(SECRET) && !text.contains("hunter2"));
    }
    assert_eq!(
        db.status(old),
        "replaced",
        "purging keeps how events relate"
    );
    assert!(db.outside().execute("DELETE FROM event", []).is_err());
    let shown: (String, String) = db
        .outside()
        .query_row("SELECT title, paths FROM entry WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(shown, ("[purged]".into(), "[]".into()));
    let before = db.state();
    let error = db.store.purge(9999).unwrap_err().to_string();
    assert!(error.contains("there is no event #9999"), "{error}");
    assert_eq!(db.state(), before);
}

#[test]
fn sessions_can_write_at_the_same_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aidb.db");
    std::thread::scope(|s| {
        for t in 0..4 {
            let path = &path;
            s.spawn(move || {
                let mut store = Store::open(path).unwrap();
                for i in 0..25 {
                    store
                        .append(&ctx("p"), &decision(&format!("{t}-{i}"), None))
                        .unwrap();
                }
            });
        }
    });
    let count: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT decisions_in_force FROM projects", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 100);
}

#[test]
fn commits_are_added_once_per_project() {
    let mut db = db();
    let commit = |sha: &str| Commit {
        sha: sha.into(),
        at: "2026-01-02T23:30:00-05:00".into(),
        title: "Fix it".into(),
    };
    assert_eq!(
        db.store
            .append_commits("p", &[commit("a"), commit("b")])
            .unwrap(),
        2
    );
    assert_eq!(
        db.store
            .append_commits("p", &[commit("b"), commit("c")])
            .unwrap(),
        1
    );
    assert_eq!(db.store.append_commits("fork", &[commit("a")]).unwrap(), 1);
    assert!(
        db.store
            .overview("p")
            .unwrap()
            .contains("- 2026-01-03 Fix it")
    );
}

// scenario: recall/operators in a query
#[test]
fn any_text_is_a_valid_search() {
    let mut db = db();
    db.store
        .append(&ctx("p"), &decision("Use the C++ \"fast\" path", None))
        .unwrap();
    for query in [
        "\"",
        "fast AND",
        "NEAR(",
        "a* OR -b",
        "",
        "???",
        "what is it",
        "col:umn",
        "é 数据",
    ] {
        db.store
            .recall(Some("p"), query, Scope::Decisions, 5)
            .unwrap();
    }
    let hits = db
        .store
        .recall(None, "\"fast\" (path", Scope::Decisions, 5)
        .unwrap();
    assert_eq!(hits.len(), 1);
}

#[test]
fn a_new_decision_points_at_related_ones() {
    let mut db = db();
    let old = db
        .store
        .append(&ctx("p"), &decision("Use Postgres", None))
        .unwrap();
    let new = db
        .store
        .append(&ctx("p"), &decision("Use SQLite", None))
        .unwrap();
    let related = db.store.related(new, 3).unwrap();
    assert_eq!(
        related.iter().map(|r| &r.id).collect::<Vec<_>>(),
        [&old.to_string()]
    );
}

// scenario: overview/many decisions
#[test]
fn the_overview_fits_and_counts_what_it_leaves_out() {
    for count in [1, 5, 40, 2_000] {
        let mut db = db();
        let long = "x".repeat(300);
        let events: Vec<Event> = (0..count)
            .flat_map(|i| {
                let topic = Some(format!("a-rather-long-topic-name-{}", i % 40));
                [
                    Event::Decision {
                        title: format!("{i} é {long}"),
                        reason: "r".into(),
                        topic: topic.clone(),
                        replaces: None,
                    },
                    Event::Note {
                        note_type: NoteType::Problem,
                        title: format!("{i} {long}"),
                        body: String::new(),
                        topic,
                    },
                ]
            })
            .collect();
        for event in &events {
            db.store.append(&ctx("p"), event).unwrap();
        }
        for id in (1..=count.min(20)).step_by(2) {
            db.store.append(&ctx("p"), &withdraw(id)).unwrap();
        }
        let overview = db.store.overview("p").unwrap();
        assert!(
            overview.chars().count() <= 4_000,
            "{count}: {}",
            overview.chars().count()
        );
        if count > 40 {
            let section = overview.split_once("## Decisions in force").unwrap().1;
            let section = section.split_once("\n\n").unwrap().0;
            let total: usize = section[2..section.find(')').unwrap()].parse().unwrap();
            let shown = section.lines().filter(|l| l.starts_with("- #")).count();
            let last = section.lines().last().unwrap();
            let hidden: usize = last[2..].split(' ').next().unwrap().parse().unwrap();
            assert_eq!(shown + hidden, total);
            let first = section.lines().nth(1).unwrap();
            assert!(first.contains(&format!(": {} é", count - 1)), "{first}");
            assert!(last.contains("recall: a-rather-long-top"), "{last}");
            assert!(shown > 0);
        }
    }
}

// scenario: event-log/newer database
#[test]
fn a_database_from_a_newer_version_is_left_alone() {
    let db = db();
    db.outside()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let error = Store::open(&db.dir.path().join("aidb.db")).err().unwrap();
    assert!(error.to_string().contains("needs a newer aidb"), "{error}");
}

#[test]
fn reminders_wait_ten_minutes_after_a_start_a_record_or_a_reminder() {
    let mut db = db();
    let session = Context {
        session: Some("s1".into()),
        ..ctx("p")
    };
    db.store.append(&session, &Event::SessionStarted).unwrap();
    let start = Timestamp::now();
    let mut due = |session: &str, minutes: i64| {
        let now = start + SignedDuration::from_mins(minutes);
        db.store
            .reminder_due("p", session, Occasion::Prompt, now)
            .unwrap()
    };
    assert!(!due("s1", 5));
    assert!(due("s1", 11));
    assert!(!due("s1", 20));
    assert!(due("s2", 20), "each session has its own reminders");
    assert!(due("s1", 22));
    let other = Context {
        session: Some("s2".into()),
        ..ctx("p")
    };
    db.store.append(&other, &decision("A", None)).unwrap();
    let mut due = |s: &str| {
        db.store
            .reminder_due("p", s, Occasion::Commit, start)
            .unwrap()
    };
    assert!(!due("s2"));
    assert!(due("s3"), "a record of another session does not count");
}

#[test]
fn a_database_from_version_1_is_upgraded() {
    let mut old = db();
    old.store
        .append(&ctx("p"), &decision("Kept", None))
        .unwrap();
    let outside = old.outside();
    outside
        .execute_batch(
            "DROP VIEW requirements; DROP VIEW specs; DROP TABLE reminder; DROP INDEX event_derived;
             ALTER TABLE event DROP COLUMN derived_id; PRAGMA user_version = 1;",
        )
        .unwrap();
    let mut store = Store::open(&old.dir.path().join("aidb.db")).unwrap();
    assert!(store.overview("p").unwrap().contains("Kept"));
    let now = Timestamp::now() + SignedDuration::from_hours(1);
    assert!(store.reminder_due("p", "s", Occasion::Prompt, now).unwrap());
}

// scenario: recall/summary replaced
#[test]
fn only_the_latest_summary_of_a_session_is_found_and_a_purge_clears_it() {
    const SECRET: &str = "hunter2correcthorse";
    let mut db = db();
    let session = Context {
        session: Some("s1".into()),
        ..ctx("p")
    };
    let first = Event::SessionSummary {
        summary: "Tried Postgres".into(),
    };
    db.store.append(&session, &first).unwrap();
    let summary = format!("\nChose SQLite\nKey is {SECRET}");
    let id = db
        .store
        .append(&session, &Event::SessionEnded { summary })
        .unwrap();
    // An end without a summary leaves it.
    let summary = String::new();
    db.store
        .append(&session, &Event::SessionEnded { summary })
        .unwrap();

    let found = |db: &Db, query: &str| -> Vec<(String, String)> {
        let hits = db.store.recall(Some("p"), query, Scope::Others, 5);
        hits.unwrap()
            .into_iter()
            .map(|hit| (hit.kind, hit.title))
            .collect()
    };
    let latest = [("session_summary".to_owned(), "Chose SQLite".to_owned())];
    assert_eq!(found(&db, "postgres"), []);
    assert_eq!(found(&db, "sqlite"), latest);
    let before = db.state();
    db.store.rebuild().unwrap();
    assert_eq!(db.state(), before);

    db.store.purge(id).unwrap();
    assert_eq!(found(&db, "sqlite postgres hunter2correcthorse"), []);
    assert!(!db.state().join("\n").contains(SECRET));
    for file in std::fs::read_dir(db.dir.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(SECRET));
    }
}

#[test]
fn a_database_from_version_4_is_upgraded_and_finds_its_summaries() {
    let mut old = db();
    let session = Context {
        session: Some("s1".into()),
        ..ctx("p")
    };
    let summary = Event::SessionSummary {
        summary: "Chose SQLite".into(),
    };
    old.store.append(&session, &summary).unwrap();
    // As version 4 left it, with the summary in the session only.
    old.outside()
        .execute_batch("DELETE FROM entry; DELETE FROM entry_text; PRAGMA user_version = 4;")
        .unwrap();
    let store = Store::open(&old.dir.path().join("aidb.db")).unwrap();
    let hits = store.recall(Some("p"), "sqlite", Scope::Others, 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session.as_deref(), Some("s1"));
    assert!(old.dir.path().join("aidb.db.v4.bak").is_file());
}

// scenario: event-log/atomic append
#[test]
fn an_event_whose_state_can_not_be_saved_is_not_logged() {
    let mut db = db();
    let outside = db.outside();
    outside
        .execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON entry BEGIN SELECT RAISE(ABORT, 'stopped'); END;",
        )
        .unwrap();
    let event = decision("Use SQLite", None);
    let error = db.store.append(&ctx("p"), &event).unwrap_err();
    assert!(format!("{error:#}").contains("stopped"), "{error:#}");
    assert_eq!(db.events(), 0);
    outside.execute_batch("DROP TRIGGER stop").unwrap();
    db.store.append(&ctx("p"), &event).unwrap();
    assert_eq!(db.events(), 1);
}

// scenario: event-log/invalid event refused
// scenario: decisions-and-notes/empty amendment
#[test]
fn an_event_that_lacks_what_it_needs_is_refused_and_named() {
    let mut db = db();
    let id = db
        .store
        .append(&ctx("p"), &decision("Use SQLite", None))
        .unwrap();
    let before = db.state();
    let decide = |title: &str, reason: &str| Event::Decision {
        title: title.into(),
        reason: reason.into(),
        topic: None,
        replaces: None,
    };
    let note = Event::Note {
        note_type: NoteType::Finding,
        title: " ".into(),
        body: "Text".into(),
        topic: None,
    };
    let amend = |title: Option<&str>| Event::Correction {
        target: id,
        change: Change::Amend {
            title: title.map(str::to_owned),
            body: None,
            topic: None,
        },
        reason: "Why".into(),
    };
    for (event, want) in [
        (decide(" ", "Why"), "a decision needs a title"),
        (decide("Title", ""), "a decision needs a reason"),
        (note, "a note needs a title"),
        (Event::SessionStarted, "needs a session id"),
        (amend(None), "the correction changes nothing"),
        (amend(Some(" ")), "the corrected title is empty"),
    ] {
        let error = db.store.append(&ctx("p"), &event).unwrap_err().to_string();
        assert!(error.contains(want), "{error}");
    }
    let late = Context {
        at: Some("yesterday".into()),
        ..ctx("p")
    };
    let error = db.store.append(&late, &decide("Title", "Why")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("\"yesterday\" is not a valid time"),
        "{error}"
    );
    assert_eq!(db.events(), 1);
    assert_eq!(db.state(), before);
}

// scenario: event-log/database in use
#[test]
fn a_purge_says_when_another_program_keeps_a_copy_of_the_text() {
    let mut db = db();
    let id = db
        .store
        .append(&ctx("p"), &decision("hunter2correcthorse", None))
        .unwrap();
    let reader = db.outside();
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM event;")
        .unwrap();
    let error = db.store.purge(id).unwrap_err().to_string();
    assert!(error.contains("a copy may remain on disk"), "{error}");
    assert!(error.contains("run the purge again"), "{error}");
    drop(reader);
    db.store.purge(id).unwrap();
    for file in std::fs::read_dir(db.dir.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("hunter2"));
    }
}

// scenario: decisions-and-notes/note status
// scenario: decisions-and-notes/resolve
#[test]
fn a_finding_is_noted_and_only_a_problem_or_a_question_is_open_and_resolved() {
    let mut db = db();
    for (note_type, status) in [
        (NoteType::Finding, "noted"),
        (NoteType::Problem, "open"),
        (NoteType::Question, "open"),
    ] {
        let note = Event::Note {
            note_type,
            title: "Slow start".into(),
            body: String::new(),
            topic: None,
        };
        let id = db.store.append(&ctx("p"), &note).unwrap();
        assert_eq!(db.status(id), status);
        let resolve = Event::Correction {
            target: id,
            change: Change::Resolve,
            reason: "Cached".into(),
        };
        let done = db.store.append(&ctx("p"), &resolve);
        if status == "open" {
            done.unwrap();
            assert_eq!(db.status(id), "resolved");
        } else {
            let error = done.unwrap_err().to_string();
            assert!(error.contains("only a problem or a question"), "{error}");
            assert_eq!(db.status(id), status);
        }
    }
}

// scenario: decisions-and-notes/wrong target
#[test]
fn a_correction_needs_a_decision_or_note_of_the_same_project() {
    let mut db = db();
    let elsewhere = db
        .store
        .append(&ctx("other"), &decision("Use files", None))
        .unwrap();
    let commit = Commit {
        sha: "a".into(),
        at: "2026-01-02T23:30:00Z".into(),
        title: "Fix it".into(),
    };
    db.store.append_commits("p", &[commit]).unwrap();
    let commit = elsewhere + 1;
    let before = db.state();
    for (target, want) in [
        (99, "there is no decision or note #99"),
        (elsewhere, "belongs to other"),
        (commit, "neither a decision nor a note"),
    ] {
        let error = db.store.append(&ctx("p"), &withdraw(target)).unwrap_err();
        assert!(error.to_string().contains(want), "{error}");
    }
    assert_eq!(db.state(), before);
}

// scenario: decisions-and-notes/last summary counts
// scenario: decisions-and-notes/end without summary
// scenario: decisions-and-notes/resumed session
#[test]
fn a_session_keeps_its_last_summary_and_can_go_on_after_its_end() {
    let mut db = db();
    let session = Context {
        session: Some("s1".into()),
        ..ctx("p")
    };
    let mut add = |event: Event| {
        db.store.append(&session, &event).unwrap();
        db.outside()
            .query_row("SELECT summary, ended_at FROM session", [], |r| {
                Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.is_some()))
            })
            .unwrap()
    };
    let summary = |text: &str| Event::SessionSummary {
        summary: text.into(),
    };
    let end = || Event::SessionEnded {
        summary: String::new(),
    };
    let last = || Some("Then this".to_owned());
    assert_eq!(add(Event::SessionStarted), (None, false));
    add(summary("First this"));
    assert_eq!(add(summary("Then this")), (last(), false));
    assert_eq!(add(end()), (last(), true));
    assert_eq!(add(Event::SessionStarted), (last(), false));
}

// scenario: recall/common words
// scenario: recall/only common words
#[test]
fn common_words_count_only_when_there_are_no_others() {
    let mut db = db();
    for title in ["What we do with a cache", "Use SQLite"] {
        db.store.append(&ctx("p"), &decision(title, None)).unwrap();
    }
    let titles = |query: &str| -> Vec<String> {
        let hits = db.store.recall(Some("p"), query, Scope::Decisions, 5);
        hits.unwrap().into_iter().map(|hit| hit.title).collect()
    };
    assert_eq!(titles("what do we do with sqlite?"), ["Use SQLite"]);
    assert_eq!(
        titles("what do we do with it?"),
        ["What we do with a cache"]
    );
}
