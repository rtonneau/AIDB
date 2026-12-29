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

    fn status(&self, id: i64) -> String {
        self.outside()
            .query_row("SELECT status FROM history WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap()
    }
}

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
    db.store.append(&ctx("p"), &replace(old, new)).unwrap();
    assert_eq!(db.status(old), "replaced");
    assert!(
        db.store.append(&ctx("p"), &replace(new, old)).is_err(),
        "no circles"
    );
}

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

    db.store.append(&ctx("p"), &withdraw(id)).unwrap();
    assert_eq!(db.status(id), "withdrawn");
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

#[test]
fn a_purged_secret_is_nowhere_in_the_files() {
    const SECRET: &str = "hunter2correcthorse";
    let mut db = db();
    let old = db.store.append(&ctx("p"), &decision("Old", None)).unwrap();
    let id = db
        .store
        .append(&ctx("p"), &decision(&format!("Key is {SECRET}"), Some(old)))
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
    assert!(db.store.purge(9999).is_err());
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
            assert!(shown > 0);
        }
    }
}

#[test]
fn a_database_from_a_newer_version_is_left_alone() {
    let db = db();
    db.outside()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(Store::open(&db.dir.path().join("aidb.db")).is_err());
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
