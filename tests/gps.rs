//! `aidb gps record`: what gps does, kept with the project's memory.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::{Value, json};

const SESSION: &str = "2026-12-29__gps-spec-events";

struct Repo {
    /// Holds the checkout and the per-user database.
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
        repo.git(&[
            "remote",
            "add",
            "origin",
            "https://github.com/some-owner/some-app.git",
        ]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "First commit"]);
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
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn save(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "Save"]);
    }

    fn per_user(&self) -> PathBuf {
        self.dir.path().join("user/aidb.db")
    }

    fn shared(&self, name: &str) -> PathBuf {
        self.checkout.join(".work/aidb").join(name)
    }

    /// What all event files say.
    fn event_files(&self) -> String {
        let files = std::fs::read_dir(self.shared("events")).unwrap();
        files
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .collect()
    }

    /// The ids in the event files, sorted.
    fn ids(&self) -> Vec<String> {
        let files = self.event_files();
        let line = |line| serde_json::from_str::<Value>(line).unwrap();
        let mut ids: Vec<_> = files
            .lines()
            .map(|text| line(text)["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    }

    fn try_run(&self, args: &[&str], input: &str) -> (bool, String, String) {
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

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.run(&[args, &["--json"]].concat())).unwrap()
    }

    fn send(&self, step: &Value) -> String {
        let (ok, out, error) = self.try_run(&["gps", "record"], &step.to_string());
        assert!(ok, "{step}: {error}");
        out.trim().to_owned()
    }

    /// The titles of what recall finds, decisions first.
    fn found(&self, words: &str) -> Vec<String> {
        let found = self.json(&["recall", words, "--limit", "50"]);
        ["decisions", "others"]
            .iter()
            .flat_map(|list| found[list].as_array().unwrap())
            .map(|entry| entry["title"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The kind of every event that somebody wrote, in the database in use.
    fn kinds(&self, shared: bool) -> Vec<String> {
        // Reads what git brought.
        self.run(&["overview"]);
        let (path, order) = if shared {
            let turn = "(SELECT turn FROM stable_id WHERE event = event.id)";
            (self.shared("local.db"), turn)
        } else {
            (self.per_user(), "id")
        };
        column(
            &Connection::open(path).unwrap(),
            &format!(
                "SELECT kind FROM event WHERE kind IN ('activity', 'decision', 'correction')
                 ORDER BY {order}"
            ),
        )
    }

    fn forget_local(&self) {
        for name in ["local.db", "local.db-wal", "local.db-shm"] {
            let _ = std::fs::remove_file(self.shared(name));
        }
        assert!(!self.shared("local.db").exists());
    }

    fn decisions(&self) -> Vec<(String, String)> {
        self.json(&["overview"])["decisionsInForce"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                (
                    d["title"].as_str().unwrap().to_owned(),
                    d["topic"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }
}

fn path_with_aidb() -> std::ffi::OsString {
    let exe = Path::new(env!("CARGO_BIN_EXE_aidb"));
    let mut path = vec![exe.parent().unwrap().to_path_buf()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    std::env::join_paths(path).unwrap()
}

fn column(db: &Connection, sql: &str) -> Vec<String> {
    db.prepare(sql)
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn step(session: &str, event: &str, second: u32) -> Value {
    json!({
        "schemaVersion": 1,
        "session": session,
        "event": event,
        "at": format!("2099-01-01T09:00:{second:02}.125Z"),
        "phase": "ship",
    })
}

fn with(mut step: Value, field: &str, value: Value) -> Value {
    step[field] = value;
    step
}

fn designed(second: u32, size: &str, title: &str, reason: &str) -> Value {
    let step = with(
        step(SESSION, "plan_written", second),
        "size",
        size.to_owned().into(),
    );
    with(step, "design", json!({ "title": title, "reason": reason }))
}

fn ticket_done() -> Value {
    let step = with(
        step(SESSION, "ticket_done", 1),
        "detail",
        json!({ "ticket": "06-gps-record", "commit": "abc1234" }),
    );
    with(
        step,
        "spec",
        json!([{
            "capability": "telemetry",
            "added": ["Recording a heartbeat"],
            "modified": ["Retention window"],
            "removed": ["Polling"],
            "renamed": [{ "from": "Old beacon", "to": "Lighthouse" }],
        }]),
    )
}

// scenario: gps-activity/record a step
#[test]
fn a_step_is_found_by_session_ticket_capability_and_requirement() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let answer = repo.send(&ticket_done());
        assert!(answer.starts_with("Recorded the step as #"), "{answer}");
        let title = format!("gps ticket_done 06-gps-record, session {SESSION}");
        for words in [
            SESSION,
            "06-gps-record",
            "telemetry",
            "heartbeat",
            "retention",
            "polling",
            "lighthouse",
            "beacon",
        ] {
            assert!(repo.found(words).contains(&title), "{words}");
        }
        let found = repo.json(&["recall", "heartbeat"]);
        assert_eq!(found["others"][0]["kind"], "activity");
        let body = found["others"][0]["body"].as_str().unwrap();
        assert!(
            body.contains("spec telemetry; added Recording a heartbeat"),
            "{body}"
        );
        // Names of gps that aren't known are kept.
        repo.send(&step(SESSION, "something_new", 2));
        assert!(!repo.found("something_new").is_empty());
    }
}

// scenario: gps-activity/sent twice
#[test]
fn a_step_that_is_sent_again_is_stored_once() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&ticket_done());
        assert_eq!(repo.send(&ticket_done()), "The step was already recorded");
        // The same moment, written in another zone, with other details.
        let again = with(ticket_done(), "at", "2099-01-01T11:00:01.125+02:00".into());
        let again = with(again, "phase", "other".into());
        assert_eq!(repo.send(&again), "The step was already recorded");
        assert_eq!(repo.kinds(shared), ["activity"]);

        // Each part of the id makes another step, also within one second.
        for (field, value) in [
            ("session", json!("another")),
            ("event", json!("ticket_started")),
            ("at", json!("2099-01-01T09:00:01.126Z")),
            ("detail", json!({ "ticket": "07-gps-import" })),
        ] {
            let other = with(ticket_done(), field, value);
            assert!(repo.send(&other).starts_with("Recorded"), "{field}");
        }
        assert_eq!(repo.kinds(shared).len(), 5);
        repo.run(&["rebuild"]);
        assert_eq!(repo.send(&ticket_done()), "The step was already recorded");
    }
}

// scenario: gps-activity/stored on two branches
#[test]
fn a_step_stored_on_two_branches_is_kept_once_and_the_same_in_every_clone() {
    let repo = Repo::new(false);
    repo.run(&["init", "--repo"]);
    repo.save();
    repo.git(&["checkout", "-q", "-b", "left"]);
    repo.send(&with(ticket_done(), "phase", "left phase".into()));
    repo.send(&designed(2, "Standard", "Left design", "Why"));
    repo.save();
    repo.git(&["checkout", "-q", "-b", "right", "HEAD~"]);
    repo.send(&with(ticket_done(), "phase", "right phase".into()));
    repo.send(&designed(3, "Standard", "Right design", "Why"));
    repo.save();

    let mut merged = Vec::new();
    for (ours, theirs) in [("left", "right"), ("right", "left")] {
        repo.git(&["checkout", "-q", "-B", "merged", ours]);
        repo.git(&["merge", "-q", "--no-edit", theirs]);
        let mut kinds = repo.kinds(true);
        kinds.sort();
        assert_eq!(kinds, ["activity", "activity", "activity", "decision"]);
        assert_eq!(repo.decisions().len(), 1);
        assert_eq!(repo.send(&ticket_done()), "The step was already recorded");
        merged.push((repo.found("ticket"), repo.event_files()));
        // The version that counts comes from the files alone.
        repo.forget_local();
        assert_eq!(repo.found("ticket"), merged[merged.len() - 1].0);
    }
    assert!(merged[0] == merged[1], "the direction changes the result");

    // One decision was recorded first, so the design of the other branch doesn't count.
    assert_eq!(repo.decisions()[0].0, "Left design");
    repo.send(&designed(3, "Standard", "Right design", "Why"));
    assert_eq!(
        repo.decisions()[0].0,
        "Left design",
        "a repeat changes nothing"
    );
    let later = designed(4, "Standard", "Right design", "Why");
    assert!(repo.send(&later).contains("Amended decision #"));
    assert_eq!(repo.decisions()[0].0, "Right design");
    // A correction by hand survives the same design, also after the local file is made again.
    let found = repo.json(&["recall", "right design"]);
    let id = found["decisions"][0]["id"].as_str().unwrap().to_owned();
    repo.run(&["record", "amend", &id, "--title", "By hand"]);
    repo.forget_local();
    repo.send(&designed(5, "Standard", "Right design", "Why"));
    assert_eq!(repo.decisions()[0].0, "By hand");
    repo.send(&designed(6, "Standard", "Next design", "Why"));
    assert_eq!(repo.decisions()[0].0, "Next design");
}

/// A step with a design, at this second and fraction.
fn designed_at(time: &str, title: &str) -> Value {
    let step = designed(0, "Standard", title, "Why");
    with(step, "at", format!("2099-01-01T09:00:{time}Z").into())
}

// scenario: gps-activity/older step arrives late
#[test]
fn an_older_step_that_arrives_late_leaves_the_decision_as_it_is() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&designed_at("30.5", "Live"));
        // An import finds steps from before: in the same second too.
        for time in ["10", "30", "30.499999"] {
            let answer = repo.send(&designed_at(time, &format!("From {time}")));
            assert!(answer.starts_with("Recorded the step as #"), "{answer}");
            assert!(!answer.contains("decision"), "{answer}");
        }
        assert_eq!(repo.decisions()[0].0, "Live");
        repo.send(&designed_at("30.500001", "Newer"));
        assert_eq!(repo.decisions()[0].0, "Newer");

        // A step that brings its design late counts with its time too.
        let late = designed_at("40", "Brought late");
        let mut bare = late.clone();
        bare.as_object_mut().unwrap().remove("design");
        repo.send(&bare);
        repo.send(&late);
        assert_eq!(repo.decisions()[0].0, "Brought late");
        repo.send(&designed_at("35", "Older than that"));
        assert_eq!(repo.decisions()[0].0, "Brought late");
    }
}

#[test]
fn a_step_that_had_a_design_never_changes_the_decision() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&designed(1, "Standard", "First", "Why"));
        let newest = designed(5, "Standard", "First", "Why");
        repo.send(&newest);
        for step in [1, 5] {
            let other = designed(step, "Standard", "Another", "Why");
            assert_eq!(repo.send(&other), "The step was already recorded");
        }
        assert_eq!(repo.decisions()[0].0, "First");
        assert_eq!(repo.kinds(shared), ["decision", "activity", "activity"]);
    }
}

#[test]
fn a_size_is_one_of_three_words_with_an_optional_remark() {
    let repo = Repo::new(false);
    for (second, size) in [
        "Medium",
        "standard",
        "Standardized",
        "Standard-ish",
        "High",
        " Small",
        "",
    ]
    .into_iter()
    .enumerate()
    {
        let step = designed(u32::try_from(second).unwrap(), size, "A", "Why");
        let (ok, _, error) = repo.try_run(&["gps", "record"], &step.to_string());
        assert!(!ok && error.contains("field \"size\""), "{size}: {error}");
    }
    assert!(!repo.per_user().exists());
    repo.send(&designed(8, "Small (one file)", "Small", "Why"));
    assert!(repo.decisions().is_empty());
    repo.send(&designed(
        9,
        "Standard. Grill decisions: both halves",
        "A",
        "Why",
    ));
    assert_eq!(repo.decisions()[0].0, "A");
    repo.send(&designed(10, "High-risk: a migration", "B", "Why"));
    assert_eq!(repo.decisions()[0].0, "B");
}

#[test]
fn steps_of_one_second_keep_their_order() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let timed = |session: &str, time: &str, phase: &str| {
            let step = with(
                step(session, "note", 0),
                "at",
                format!("2099-01-01T09:00:{time}Z").into(),
            );
            with(step, "phase", phase.to_owned().into())
        };
        // Sent the newest first, so that the order of recording says the opposite.
        repo.send(&timed("a", "30.5", "later"));
        repo.send(&timed("a", "30", "earlier"));
        repo.send(&timed("b", "30.4", "other"));
        let sessions = repo.json(&["overview"])["gpsSessions"].clone();
        assert_eq!(sessions[0]["session"], "a");
        assert_eq!(sessions[0]["phase"], "later");
        assert_eq!(sessions[0]["at"], "2099-01-01T09:00:30Z");
        assert_eq!(sessions[1]["session"], "b");
    }
}

#[test]
fn the_names_of_detail_fields_are_checked_at_every_depth() {
    let repo = Repo::new(false);
    let checkout = repo.git(&["rev-parse", "--show-toplevel"]);
    let secret = format!("ghp_{}", "a1B2".repeat(10));
    // As if it was recorded before there was a rule for this secret.
    repo.send(&step(SESSION, "session_started", 1));
    let payload = json!({
        "kind": "activity", "event": "old", "phase": "ship", "size": null, "spec": [],
        "at": "2099-01-01T09:00:02.000000000Z", "design": null,
        "detail": { "list": [{ (secret.as_str()): 1, (checkout.as_str()): 2 }] },
    });
    Connection::open(repo.per_user())
        .unwrap()
        .execute(
            "INSERT INTO event (at, recorded_at, project, session, kind, payload, derived_id)
             SELECT at, recorded_at, project, session, kind, ?1, 'oldstep1' FROM event
             WHERE kind = 'activity'",
            [payload.to_string()],
        )
        .unwrap();
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("gps steps: 2\n"), "{shown}");
    assert!(shown.contains("event files: 1\n"), "{shown}");
    assert!(!repo.event_files().contains("ghp_"));

    let nested = with(
        step(SESSION, "branch_created", 3),
        "detail",
        json!({ "trees": [{ (checkout.as_str()): true }] }),
    );
    let answer = repo.send(&nested);
    assert!(answer.contains("local folder path"), "{answer}");
}

// scenario: gps-activity/invalid input
#[test]
fn input_that_is_not_as_documented_stores_nothing_and_names_the_field() {
    let repo = Repo::new(false);
    let good = designed(1, "Standard", "A design", "Why");
    let mut cases = vec![
        ("not JSON".to_owned(), "not JSON"),
        ("[1]".to_owned(), "not a JSON object"),
        (String::new(), "standard input is empty"),
    ];
    for field in ["schemaVersion", "session", "event", "at", "phase"] {
        let mut step = good.clone();
        step.as_object_mut().unwrap().remove(field);
        cases.push((step.to_string(), field));
    }
    for (field, value, named) in [
        ("schemaVersion", json!(2), "schemaVersion"),
        ("session", json!(" "), "session"),
        ("event", json!(3), "event"),
        ("at", json!("yesterday"), "\"at\""),
        ("detail", json!("text"), "detail"),
        ("detail", json!({ "ticket": 6 }), "detail.ticket"),
        ("size", json!(1), "size"),
        ("design", json!({ "title": "No reason" }), "design"),
        (
            "design",
            json!({ "title": "A", "reason": "" }),
            "design.reason",
        ),
        ("spec", json!([{ "added": [] }]), "spec"),
        (
            "spec",
            json!([{ "capability": "a", "added": [""] }]),
            "spec",
        ),
        ("spec", json!([{ "capability": "a", "adds": [] }]), "spec"),
        ("sessions", json!("a typo"), "sessions"),
    ] {
        cases.push((with(good.clone(), field, value).to_string(), named));
    }
    for (input, named) in cases {
        let (ok, out, error) = repo.try_run(&["gps", "record"], &input);
        assert!(!ok && out.is_empty(), "{input}: {out}");
        assert!(error.contains(named), "{input}: {error}");
    }
    assert!(!repo.per_user().exists(), "nothing was even opened");
    let (ok, _, error) = repo.try_run(&["gps", "record", "--json"], &good.to_string());
    assert!(!ok && error.contains("--json works with"), "{error}");
}

// scenario: gps-activity/design recorded
// scenario: gps-activity/new design
// scenario: gps-activity/corrected by hand
#[test]
fn an_approved_design_is_one_decision_that_a_new_design_amends() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let first = designed(1, "High-risk", "Use a  driver", "Branches merge");
        let answer = repo.send(&first);
        assert!(
            answer.contains("Recorded its design as decision #"),
            "{answer}"
        );
        let decision = ("Use a driver".to_owned(), "gps".to_owned());
        assert_eq!(repo.decisions(), std::slice::from_ref(&decision));
        repo.send(&first);
        // Another step with the same design.
        repo.send(&designed(2, "Standard", "Use a driver", "Branches merge"));
        assert_eq!(repo.decisions(), [decision]);
        assert_eq!(repo.kinds(shared), ["decision", "activity", "activity"]);

        let changed = designed(3, "Standard", "Use text files", "Git merges them");
        assert!(repo.send(&changed).contains("Amended decision #"));
        let found = repo.json(&["recall", "text files git merges"]);
        assert_eq!(found["decisions"][0]["title"], "Use text files");
        assert_eq!(found["decisions"][0]["body"], "Git merges them");
        assert_eq!(found["decisions"][0]["status"], "in force");
        // Neither a repeat of an older step nor of this one changes the decision again.
        repo.send(&first);
        repo.send(&changed);
        assert_eq!(repo.decisions()[0].0, "Use text files");
        assert_eq!(
            repo.kinds(shared),
            ["decision", "activity", "activity", "correction", "activity"]
        );

        // A step that first came without its design, as an import can find one.
        let mut later = designed(4, "Standard", "Use a server", "One copy");
        let bare = {
            let mut bare = later.clone();
            bare.as_object_mut().unwrap().remove("design");
            bare
        };
        repo.send(&bare);
        let answer = repo.send(&later);
        assert!(
            answer.starts_with("The step was already recorded. Amended"),
            "{answer}"
        );
        later["design"]["reason"] = "One copy".into();
        repo.send(&later);
        assert_eq!(repo.decisions()[0].0, "Use a server");
        assert_eq!(repo.decisions().len(), 1);

        // A correction by hand stays when a later step brings the same design.
        let found = repo.json(&["recall", "server"]);
        let id = found["decisions"][0]["id"].as_str().unwrap().to_owned();
        repo.run(&["record", "amend", &id, "--title", "Use one server"]);
        repo.send(&designed(5, "Standard", "Use a server", "One copy"));
        assert_eq!(repo.decisions()[0].0, "Use one server");
        // Going back to the first design is a change too.
        repo.send(&designed(6, "Standard", "Use a driver", "Branches merge"));
        assert_eq!(repo.decisions()[0].0, "Use a driver");
    }
}

// scenario: gps-activity/small work
#[test]
fn small_work_makes_no_decision() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&designed(1, "Small", "A tweak", "Why"));
        let mut unsized_step = designed(2, "Standard", "Of unknown size", "Why");
        unsized_step.as_object_mut().unwrap().remove("size");
        repo.send(&unsized_step);
        assert_eq!(repo.kinds(shared), ["activity", "activity"]);
        assert!(repo.decisions().is_empty());
    }
}

// scenario: overview/session in progress
#[test]
fn the_overview_names_unfinished_sessions_and_leaves_ticket_steps_out() {
    let repo = Repo::new(false);
    let long = "long words ".repeat(30);
    // As much as the other sections can hold.
    for n in 0..12 {
        let id = repo.json(&[
            "record", "decision", &long, "--reason", "Why", "--topic", &long,
        ])["id"]
            .as_str()
            .unwrap()
            .to_owned();
        if n % 2 == 0 {
            repo.run(&["record", "withdraw", &id, "--reason", "Test"]);
        }
        repo.run(&["record", "problem", &long]);
    }
    repo.run(&["record", "summary", &long.repeat(3), "--session", "s"]);
    for n in 0..7 {
        let session = format!("{n}-{}", "unfinished-session-".repeat(8));
        let step = with(
            step(&session, &long, n),
            "phase",
            format!("phase-{n}").into(),
        );
        repo.send(&step);
    }
    repo.send(&step("done", "session_started", 10));
    repo.send(&step("done", "session_finished", 11));
    // As gps does it: a step after the end has an earlier phase.
    repo.send(&step("done", "spec_merged", 12));
    let ticket = with(
        step("working", "ticket_started", 20),
        "detail",
        json!({ "ticket": "01-first" }),
    );
    repo.send(&ticket);
    repo.send(&with(
        step("working", "plan_started", 19),
        "phase",
        "plan".into(),
    ));

    let text = repo.run(&["overview"]);
    assert!(text.chars().count() <= 4_000, "{}", text.chars().count());
    let section = text
        .split_once("## gps sessions not finished (8)\n")
        .unwrap()
        .1;
    let lines: Vec<_> = section.split("\n\n").next().unwrap().lines().collect();
    assert_eq!(lines.len(), 6, "{text}");
    assert_eq!(
        lines[0], "- working: ship",
        "the phase of the latest step by time"
    );
    assert!(lines[1].starts_with("- 6-unfinished") && lines[1].ends_with(": phase-6"));
    assert_eq!(lines[5], "- 3 older not shown");

    let data = repo.json(&["overview"]);
    let sessions = data["gpsSessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 8);
    assert_eq!(
        sessions[0],
        json!({ "session": "working", "phase": "ship", "at": "2099-01-01T09:00:20Z" })
    );
    assert!(
        sessions[7]["session"]
            .as_str()
            .unwrap()
            .starts_with("0-unfinished")
    );
    let latest = data["latest"].to_string();
    assert!(latest.contains("gps spec_merged"), "{latest}");
    assert!(!latest.contains("ticket_started"), "{latest}");
    assert!(!text.contains("gps ticket_started"), "{text}");
}

// scenario: secret-filtering/field names of a step
#[test]
fn secrets_in_any_field_are_hidden() {
    let secret = |n: u32| format!("ghp_{}{n:02}", "a1B2".repeat(10));
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let step = json!({
            "schemaVersion": 1,
            "session": format!("s {}", secret(1)),
            "event": format!("e {}", secret(2)),
            "at": "2026-12-29T09:00:00Z",
            "phase": secret(3),
            "detail": { "ticket": secret(4), secret(5): [{ "deep": secret(6) }] },
            "size": format!("Standard {}", secret(7)),
            "design": { "title": secret(8), "reason": "<private>ghp_</private>" },
            "spec": [{
                "capability": secret(9),
                "added": [secret(10)],
                "modified": [secret(11)],
                "removed": [secret(12)],
                "renamed": [{ "from": secret(13), "to": secret(14) }],
            }],
        });
        let answer = repo.send(&step);
        assert!(answer.contains("was left out"), "{answer}");
        assert_eq!(repo.kinds(shared), ["decision", "activity"]);
        let file = if shared {
            assert!(!repo.event_files().contains("ghp_"));
            repo.shared("local.db")
        } else {
            repo.per_user()
        };
        for file in [file.clone(), file.with_extension("db-wal")] {
            let bytes = std::fs::read(&file).unwrap_or_default();
            assert!(!String::from_utf8_lossy(&bytes).contains("ghp_"));
        }
        // An error does not repeat it either.
        let bad = with(step, "schemaVersion", secret(15).into());
        let (ok, _, error) = repo.try_run(&["gps", "record"], &bad.to_string());
        assert!(!ok && !error.contains("ghp_"), "{error}");
    }
}

#[test]
fn a_local_folder_in_a_step_is_kept_and_reported() {
    let repo = Repo::new(true);
    let worktree = repo.git(&["rev-parse", "--show-toplevel"]);
    let step = with(
        step(SESSION, "branch_created", 1),
        "detail",
        json!({ "worktree": worktree }),
    );
    let answer = repo.send(&step);
    assert!(answer.contains("local folder path"), "{answer}");
}

#[test]
fn opting_in_copies_steps_and_designs_under_the_same_ids() {
    let repo = Repo::new(false);
    let designed = designed(1, "Standard", "A design", "Why");
    repo.send(&designed);
    repo.send(&ticket_done());
    // A step without any text, which a redaction would leave nearly as it is.
    repo.send(&step(SESSION, "session_finished", 3));
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("gps steps: 3\n"), "{shown}");
    assert!(!repo.event_files().contains("\"purged\":true"));
    let ids = repo.ids();
    for step in [&designed, &ticket_done()] {
        assert_eq!(repo.send(step), "The step was already recorded");
    }
    // A clone that records the same without the history has the same ids.
    let fresh = Repo::new(true);
    fresh.send(&designed);
    fresh.send(&ticket_done());
    fresh.send(&step(SESSION, "session_finished", 3));
    assert_eq!(fresh.ids(), ids);
}

// scenario: gps-activity/purged step or design
#[test]
fn a_purged_step_or_design_stays_purged_when_it_is_sent_again() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let designed = designed(1, "Standard", "Hunter design", "Why");
        let ticket = with(
            ticket_done(),
            "detail",
            json!({ "ticket": "hunter-ticket" }),
        );
        repo.send(&designed);
        repo.send(&ticket);
        for words in ["hunter design", "hunter ticket"] {
            let found = repo.json(&["recall", words]);
            let list = if words == "hunter design" {
                "decisions"
            } else {
                "others"
            };
            let id = found[list][0]["id"].as_str().unwrap().to_owned();
            repo.run(&["purge", &id, "--yes"]);
        }
        repo.send(&designed);
        repo.send(&ticket);
        // A later step that brings another design does not fill the purged decision again.
        repo.send(&self::designed(2, "Standard", "Another", "Why"));
        repo.run(&["rebuild"]);
        assert!(
            repo.found("hunter").is_empty(),
            "{:?}",
            repo.found("hunter")
        );
        assert!(repo.found("another").is_empty());
        assert!(
            !repo
                .run(&["overview"])
                .contains("gps ticket_done [purged],")
        );
    }
}

/// A step that changes a requirement of each of these capabilities.
fn changing(mut step: Value, capabilities: &[&str]) -> Value {
    let spec: Vec<_> = capabilities
        .iter()
        .map(|capability| json!({ "capability": capability, "added": ["A requirement"] }))
        .collect();
    step["spec"] = json!(spec);
    step
}

fn file_of(capability: &str) -> String {
    format!(".work/specs/{capability}/spec.md")
}

impl Repo {
    /// The list of this name in what recall finds about a file or folder: titles and paths.
    fn about(&self, path: &str, list: &str) -> Vec<(String, Vec<String>)> {
        let found = self.json(&["recall", "--path", path, "--limit", "50"]);
        found[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                let paths = entry["paths"].as_array().unwrap();
                (
                    entry["title"].as_str().unwrap().to_owned(),
                    paths
                        .iter()
                        .map(|p| p["path"].as_str().unwrap().to_owned())
                        .collect(),
                )
            })
            .collect()
    }

    /// The paths that the stored events of one kind have, which are not those of their entries.
    fn event_paths(&self, shared: bool, kind: &str) -> Vec<String> {
        let db = if shared {
            self.shared("local.db")
        } else {
            self.per_user()
        };
        column(
            &Connection::open(db).unwrap(),
            &format!("SELECT paths FROM event WHERE kind = '{kind}'"),
        )
    }
}

// scenario: gps-activity/lookup by spec file
#[test]
fn a_step_is_found_by_the_spec_files_of_its_capabilities() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&changing(ticket_done(), &["cart", "search"]));
        let title = format!("gps ticket_done 06-gps-record, session {SESSION}");
        let step = (title, vec![file_of("cart"), file_of("search")]);
        for path in [
            &file_of("cart"),
            &file_of("search"),
            ".work/specs/cart",
            ".work/specs",
        ] {
            assert_eq!(
                repo.about(path, "others"),
                std::slice::from_ref(&step),
                "{path}"
            );
        }
        assert_eq!(repo.about(&file_of("other"), "others"), []);
        assert_eq!(repo.event_paths(shared, "activity"), ["[]"]);

        // Only the name of one folder gives a link, and the step is stored all the same.
        let odd = changing(
            step_of("odd"),
            &["a/b", "a\\b", "..", ".", "good capability"],
        );
        repo.send(&odd);
        let found = repo.about(&file_of("good capability"), "others");
        assert_eq!(found[0].1, [file_of("good capability")]);
        assert!(!repo.found("odd").is_empty());
        repo.send(&changing(step_of("none"), &["a/b"]));
        repo.send(&step_of("bare"));
        let found = repo.json(&["recall", "none bare", "--limit", "50"]);
        let others = found["others"].as_array().unwrap();
        assert_eq!(others.len(), 2);
        assert!(others.iter().all(|entry| entry["paths"] == json!([])));

        // As an import finds them.
        repo.fixture();
        repo.run(&["gps", "import"]);
        let found = repo.about(&file_of("command-line"), "others");
        assert!(
            found
                .iter()
                .any(|(title, _)| title.starts_with("gps grill_written")),
            "{found:?}"
        );
    }
}

/// A step of a session of this name.
fn step_of(session: &str) -> Value {
    step(session, "note", 1)
}

// scenario: gps-activity/design decision
#[test]
fn the_decision_of_a_design_is_about_the_same_spec_files() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.send(&changing(
            designed(1, "Standard", "First", "Why"),
            &["cart", "a/b"],
        ));
        let file = file_of("cart");
        let decision = ("First".to_owned(), vec![file.clone()]);
        assert_eq!(repo.about(&file, "decisions"), [decision]);

        // An amendment of gps has no paths, so those of the decision stay.
        let amended = changing(designed(2, "Standard", "Second", "Why"), &["search"]);
        assert!(repo.send(&amended).contains("Amended decision #"));
        let decision = ("Second".to_owned(), vec![file.clone()]);
        assert_eq!(repo.about(&file, "decisions"), [decision]);
        assert_eq!(repo.about(&file_of("search"), "decisions"), []);
        assert_eq!(repo.event_paths(shared, "correction"), ["[]"]);

        // A decision that has none does not get them later.
        let other = |second, title| {
            let step = designed(second, "Standard", title, "Why");
            with(step, "session", "other".into())
        };
        repo.send(&other(3, "Without"));
        repo.send(&changing(other(4, "Changed"), &["later"]));
        assert_eq!(repo.about(&file_of("later"), "decisions"), []);
        repo.run(&["rebuild"]);
        assert_eq!(repo.about(&file, "decisions").len(), 1);
    }
}

// scenario: gps-activity/many requirements
#[test]
fn many_requirements_do_not_push_out_the_steps_about_a_spec_file() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        let requirements: Vec<_> = (0..7)
            .map(|n| json!({ "name": format!("Requirement {n}"), "text": "Text" }))
            .collect();
        let specs = json!({ "schemaVersion": 1, "specs": [{ "capability": "cart",
            "title": "Cart", "purpose": "Hold", "requirements": requirements }] });
        let (ok, _, error) = repo.try_run(&["gps", "record-specs"], &specs.to_string());
        assert!(ok, "{error}");
        repo.send(&changing(ticket_done(), &["cart"]));

        let shown = repo.run(&["recall", "--path", &file_of("cart")]);
        let (other, requirements) = shown.split_once("## Requirements").unwrap();
        assert!(other.starts_with("## Other"), "{shown}");
        assert!(other.contains("gps ticket_done 06-gps-record"), "{shown}");
        assert!(requirements.contains("cart: Requirement"), "{shown}");
        assert!(requirements.contains("more. Ask with a higher limit"));
    }
}

// scenario: gps-activity/steps stored before
#[test]
fn a_step_of_a_per_user_database_of_version_0_4_is_linked_by_the_upgrade() {
    let repo = Repo::new(false);
    repo.send(&changing(ticket_done(), &["cart"]));
    let file = file_of("cart");
    Connection::open(repo.per_user())
        .unwrap()
        .execute_batch(
            "UPDATE entry SET paths = '[]'; DROP VIEW requirements; DROP VIEW specs;
             PRAGMA user_version = 3;",
        )
        .unwrap();
    assert_eq!(repo.about(&file, "others").len(), 1);
    Connection::open(repo.per_user())
        .unwrap()
        .execute_batch("UPDATE entry SET paths = '[]'")
        .unwrap();
    assert_eq!(repo.about(&file, "others"), []);
    repo.run(&["rebuild"]);
    assert_eq!(repo.about(&file, "others").len(), 1);
}

/// The files of a finished session of this repository that `import` reads.
const FIXTURE: [(&str, &str); 3] = [
    (
        ".session-config.json",
        include_str!("fixtures/cli-json-output/.session-config.json"),
    ),
    (
        "01-grill/resume.md",
        include_str!("fixtures/cli-json-output/01-grill/resume.md"),
    ),
    (
        "01-grill/spec/command-line.md",
        include_str!("fixtures/cli-json-output/01-grill/spec/command-line.md"),
    ),
];
const FINISHED: &str = "2026-12-29__cli-json-output";

impl Repo {
    fn file(&self, path: &str, text: &str) {
        let path = self.checkout.join(".work/sessions").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn fixture(&self) {
        for (name, text) in FIXTURE {
            self.file(&format!("{FINISHED}/{name}"), text);
        }
        // gps keeps this next to the sessions.
        self.file(".current-session", FINISHED);
    }
}

/// The last ticket of the fixture as gps would send it.
fn finished_ticket() -> Value {
    json!({
        "schemaVersion": 1,
        "session": FINISHED,
        "event": "ticket_done",
        "at": "2026-12-29T08:30:59.030Z",
        "phase": "finish-pending",
        "detail": { "ticket": "03-json-overview", "commit": "c0212c3" },
    })
}

fn imported(steps: usize, decisions: usize) -> String {
    format!(
        "Imported from .work/sessions: gps steps: {steps}, decisions from designs: {decisions}, \
         amended decisions: 0\n"
    )
}

/// Makes a folder that is a link to another one.
fn link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    // A junction needs no rights, which a symbolic link does. mklink reads / as an option.
    #[cfg(windows)]
    assert!(
        Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, target].map(|path| path.to_str().unwrap().replace('/', "\\")))
            .output()
            .unwrap()
            .status
            .success()
    );
}

// scenario: gps-activity/backfill
#[test]
fn import_stores_what_the_sessions_hold_and_a_second_run_adds_nothing() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        assert_eq!(repo.run(&["gps", "import"]), imported(0, 0));
        repo.fixture();
        assert_eq!(repo.run(&["gps", "import"]), imported(16, 1));
        assert_eq!(repo.run(&["gps", "import"]), imported(0, 0));
        assert_eq!(repo.kinds(shared).len(), 17);
        assert_eq!(
            repo.decisions(),
            [("cli-json-output".to_owned(), "gps".to_owned())]
        );
        let found = repo.json(&["recall", "cli-json-output"]);
        let reason = found["decisions"][0]["body"].as_str().unwrap();
        assert!(reason.starts_with("A global `--json` flag."), "{reason}");
        assert!(!reason.contains("Trade-offs"), "{reason}");
        for words in ["unsupported command", "03-json-overview"] {
            assert!(!repo.found(words).is_empty(), "{words}");
        }
    }
}

#[test]
fn a_step_that_is_recorded_and_imported_is_stored_once() {
    for shared in [false, true] {
        let repo = Repo::new(shared);
        repo.fixture();
        repo.send(&finished_ticket());
        assert_eq!(repo.run(&["gps", "import"]), imported(15, 1));
        assert_eq!(
            repo.send(&finished_ticket()),
            "The step was already recorded"
        );
        assert_eq!(repo.kinds(shared).len(), 17);
    }

    // Recorded on one branch and imported on another.
    let repo = Repo::new(false);
    repo.run(&["init", "--repo"]);
    repo.fixture();
    repo.save();
    repo.git(&["checkout", "-q", "-b", "left"]);
    repo.send(&finished_ticket());
    repo.save();
    repo.git(&["checkout", "-q", "-b", "right", "HEAD~"]);
    repo.run(&["gps", "import"]);
    repo.save();
    repo.git(&["merge", "-q", "--no-edit", "left"]);
    assert_eq!(repo.kinds(true).len(), 17);
    assert_eq!(repo.run(&["gps", "import"]), imported(0, 0));
}

// scenario: gps-activity/unreadable session
#[test]
fn a_session_that_cannot_be_read_is_named_and_the_others_are_imported() {
    let repo = Repo::new(false);
    repo.fixture();
    repo.file("broken/.session-config.json", "{");
    repo.file("empty/01-grill/resume.md", "# Session: empty\n");
    // One step that is not as documented leaves out the whole session.
    let config = json!({ "session_id": "half", "history": [
        { "at": "2026-12-29T08:00:00Z", "event": "session_started", "phase": "grill" },
        { "at": "yesterday", "event": "grill_written", "phase": "plan" },
    ]});
    repo.file("half/.session-config.json", &config.to_string());
    let (ok, out, error) = repo.try_run(&["gps", "import"], "");
    assert!(ok, "{error}");
    assert_eq!(out, imported(16, 1));
    for name in ["broken", "empty", "half"] {
        assert!(
            error.contains(&format!("session {name} was not imported")),
            "{error}"
        );
    }
}

#[test]
fn init_repo_imports_the_sessions_and_says_how_much_it_added() {
    let repo = Repo::new(false);
    repo.fixture();
    repo.send(&finished_ticket());
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("gps steps: 1\n"), "{shown}");
    assert!(shown.contains(&imported(15, 1)), "{shown}");
    assert_eq!(repo.kinds(true).len(), 17);
}

fn config(session: &str) -> String {
    json!({ "session_id": session, "history": [
        { "at": "2026-12-29T08:00:00Z", "event": "grill_written", "phase": "plan" },
    ]})
    .to_string()
}

// scenario: gps-activity/private text across sections
#[test]
fn what_is_marked_private_in_a_session_file_is_hidden_before_it_is_read() {
    let repo = Repo::new(false);
    repo.run(&["init", "--repo"]);
    repo.file("p/.session-config.json", &config("p"));
    repo.file(
        "p/01-grill/resume.md",
        "# Session: p\n**Size:** Standard\n## Context\n<private>\nalpha\n\
         ## Architecture & Approach\nbravo\n</private>\n## Architecture & Approach\n\
         Kept <private>charlie\n## Notes\ndelta\n",
    );
    repo.file(
        "p/01-grill/spec/cart.md",
        "## ADDED Requirements\n<private>\n### Requirement: echo\n</private>\n\
         ### Requirement: Shown\n<private>\n## MODIFIED Requirements\n\
         ### Requirement: foxtrot\n</private>\n",
    );
    let shown = repo.run(&["gps", "import"]);
    assert!(
        shown.contains("gps steps: 1, decisions from designs: 1,"),
        "{shown}"
    );
    assert!(shown.contains("was left out"), "{shown}");
    let committed = repo.event_files();
    // Nothing closes the tag before charlie, so it hides the rest of the file.
    for word in ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"] {
        assert!(!committed.contains(word), "{word}");
    }
    assert!(committed.contains("Kept [private]"));
    assert!(!repo.found("Shown").is_empty());
}

// scenario: gps-activity/session without a history
#[test]
fn a_session_without_a_history_is_imported_from_the_times_it_kept() {
    let repo = Repo::new(false);
    let config = json!({
        "session_id": "old",
        "created_at": "2025-01-01T08:00:00.000Z",
        "usage": {
            "plan": { "startedAt": "2025-01-01T09:00:00.000Z" },
            "03-01-cart": { "startedAt": "2025-01-01T10:00:00.000Z" },
            "03-notes": { "startedAt": "2025-01-01T10:30:00.000Z" },
        },
        "finished_at": "2025-01-01T11:00:00.000Z",
    });
    repo.file("old/.session-config.json", &config.to_string());
    repo.file(
        "old/01-grill/resume.md",
        "# Session: old\n**Size:** Standard\n## Architecture & Approach\nA cart\n",
    );
    repo.file(
        "old/01-grill/spec/cart.md",
        "## ADDED Requirements\n### Requirement: Basket\n",
    );
    assert_eq!(repo.run(&["gps", "import"]), imported(4, 1));
    let found = repo.found("Basket");
    assert_eq!(found, ["gps plan_started, session old"]);
    assert!(!repo.found("01-cart").is_empty());
    assert!(!repo.run(&["overview"]).contains("not finished"));
    assert_eq!(repo.run(&["gps", "import"]), imported(0, 0));
}

#[test]
fn a_rebuilt_history_that_gps_went_on_with_keeps_the_design() {
    let repo = Repo::new(false);
    let step = |event: &str, at: &str, backfilled: bool| json!({ "event": event, "at": at, "phase": "plan", "backfilled": backfilled });
    let config = json!({ "session_id": "old", "history": [
        step("session_started", "2025-01-01T08:00:00.000Z", true),
        step("plan_started", "2025-01-01T09:00:00.000Z", true),
        step("session_finished", "2025-01-01T11:00:00.000Z", false),
    ] });
    repo.file("old/.session-config.json", &config.to_string());
    repo.file(
        "old/01-grill/resume.md",
        "# Session: old\n**Size:** Standard\n## Architecture & Approach\nA cart\n",
    );
    assert_eq!(repo.run(&["gps", "import"]), imported(3, 1));
}

#[test]
fn a_failed_import_does_not_hide_what_init_repo_copied() {
    let repo = Repo::new(false);
    repo.send(&finished_ticket());
    std::fs::create_dir(repo.checkout.join(".work")).unwrap();
    // A file where the folder of the sessions belongs can't be listed.
    std::fs::write(repo.checkout.join(".work/sessions"), "").unwrap();
    let (ok, out, error) = repo.try_run(&["init", "--repo"], "");
    assert!(!ok);
    assert!(out.contains("gps steps: 1\n"), "{out}");
    assert!(out.contains("before you commit"), "{out}");
    assert!(error.contains("aidb gps import"), "{error}");
}

// scenario: gps-activity/link out of the sessions
#[test]
fn a_sessions_folder_that_leads_out_of_the_checkout_is_not_read() {
    let repo = Repo::new(false);
    let outside = repo.dir.path().join("outside");
    std::fs::create_dir_all(outside.join("s")).unwrap();
    std::fs::write(outside.join("s/.session-config.json"), config("s")).unwrap();
    std::fs::create_dir(repo.checkout.join(".work")).unwrap();
    link(&outside, &repo.checkout.join(".work/sessions"));
    let (ok, _, error) = repo.try_run(&["gps", "import"], "");
    assert!(
        !ok && error.contains("leads out of the checkout"),
        "{error}"
    );

    // A link of one session leaves out only that one.
    let repo = Repo::new(false);
    repo.file("inside/.session-config.json", &config("inside"));
    link(
        &outside.join("s"),
        &repo.checkout.join(".work/sessions/linked"),
    );
    let (ok, out, error) = repo.try_run(&["gps", "import"], "");
    assert!(ok, "{error}");
    assert_eq!(out, imported(1, 0));
    assert!(
        error.contains("session linked was not imported") && error.contains("is not a file in"),
        "{error}"
    );
}

#[test]
fn a_session_id_with_a_local_folder_leaves_out_only_that_session() {
    let repo = Repo::new(true);
    let checkout = repo.git(&["rev-parse", "--show-toplevel"]);
    repo.file("a/.session-config.json", &config(&checkout));
    repo.file("b/.session-config.json", &config("b"));
    let (ok, out, error) = repo.try_run(&["gps", "import"], "");
    assert!(ok, "{error}");
    assert_eq!(out, imported(1, 0));
    assert!(error.contains("session a was not imported"), "{error}");
}

#[test]
fn the_reports_of_scouts_are_not_a_session() {
    let repo = Repo::new(false);
    repo.file("scout-reports/report.md", "Found nothing");
    let (ok, out, error) = repo.try_run(&["gps", "import"], "");
    assert!(ok, "{error}");
    assert_eq!((out, error), (imported(0, 0), String::new()));
}

/// A per-user database as aidb 0.3.0 made it, with a decision and a session.
fn from_version_0_3(path: &Path, project: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let db = Connection::open(path).unwrap();
    db.execute_batch(include_str!("../src/schema.sql")).unwrap();
    db.execute_batch(include_str!("../src/reminder.sql"))
        .unwrap();
    db.execute_batch(include_str!("../src/guard.sql")).unwrap();
    let payload = json!({ "kind": "decision", "title": "Kept from before", "reason": "Why",
        "topic": null, "replaces": null })
    .to_string();
    let at = "2026-01-02T03:04:05Z";
    db.execute(
        "INSERT INTO event (at, recorded_at, project, kind, payload)
         VALUES (?1, ?1, ?2, 'decision', ?3)",
        [at, project, &payload],
    )
    .unwrap();
    db.execute(
        "INSERT INTO entry (id, at, project, paths, kind, title, body, status)
         VALUES (1, ?1, ?2, '[]', 'decision', 'Kept from before', 'Why', 'in force')",
        [at, project],
    )
    .unwrap();
    db.execute_batch(
        "INSERT INTO entry_text (rowid, title, body) VALUES (1, 'Kept from before', 'Why');
         PRAGMA user_version = 2;",
    )
    .unwrap();
}

/// What the database says about its state.
fn state(db: &Path) -> Vec<String> {
    column(
        &Connection::open(db).unwrap(),
        "SELECT json_array(id, at, project, kind, title, body, topic, status, paths)
         FROM history ORDER BY id",
    )
}

// scenario: event-log/upgrade
// scenario: event-log/purge after an upgrade
#[test]
fn a_database_of_version_0_3_is_copied_before_it_is_upgraded_and_purge_deletes_the_copy() {
    let repo = Repo::new(false);
    let db = repo.per_user();
    from_version_0_3(&db, "github.com/some-owner/some-app");
    let before = state(&db);
    let backup = db.with_file_name("aidb.db.v2.bak");

    repo.run(&["rebuild"]);
    assert_eq!(state(&db), before);
    let version = |path: &Path| -> i64 {
        Connection::open(path)
            .unwrap()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    };
    assert_eq!((version(&db), version(&backup)), (5, 2));
    assert_eq!(state(&backup), before);
    repo.send(&ticket_done());

    let shown = repo.run(&["purge", "1", "--yes"]);
    assert!(shown.contains("aidb.db.v2.bak"), "{shown}");
    assert!(!backup.exists());
    assert!(!repo.run(&["purge", "1", "--yes"]).contains("Deleted"));
}

// scenario: event-log/copy fails
#[test]
fn a_database_that_can_not_be_copied_is_not_upgraded() {
    let repo = Repo::new(false);
    let db = repo.per_user();
    from_version_0_3(&db, "github.com/some-owner/some-app");
    let before = state(&db);
    // A folder where the copy belongs can't be replaced.
    let backup = db.with_file_name("aidb.db.v2.bak");
    std::fs::create_dir(&backup).unwrap();
    let (ok, _, error) = repo.try_run(&["overview"], "");
    assert!(!ok && error.contains("so it is not upgraded"), "{error}");
    let version: i64 = Connection::open(&db)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, 2);
    assert_eq!(state(&db), before);
    std::fs::remove_dir(&backup).unwrap();
    repo.run(&["overview"]);
    assert!(backup.is_file());
}

#[test]
fn opting_in_reads_a_database_of_version_0_3_without_changing_it() {
    let repo = Repo::new(false);
    from_version_0_3(&repo.per_user(), "github.com/some-owner/some-app");
    let before = std::fs::read(repo.per_user()).unwrap();
    let shown = repo.run(&["init", "--repo"]);
    assert!(shown.contains("decisions: 1,"), "{shown}");
    assert_eq!(std::fs::read(repo.per_user()).unwrap(), before);
}

// scenario: decisions-and-notes/gps step
#[test]
fn a_step_can_not_be_corrected_by_hand() {
    let repo = Repo::new(false);
    repo.send(&ticket_done());
    let found = repo.json(&["recall", "telemetry"]);
    let id = found["others"][0]["id"].as_str().unwrap();
    for args in [
        &["amend", id, "--title", "X"][..],
        &["withdraw", id, "--reason", "X"],
        &["resolve", id, "--reason", "X"],
    ] {
        let (ok, _, error) = repo.try_run(&[&["record"], args].concat(), "");
        assert!(!ok, "{args:?}");
        assert!(
            error.contains("neither a decision nor a note") || error.contains("only a problem"),
            "{error}"
        );
    }
    assert_eq!(repo.json(&["recall", "telemetry"]), found);
}
