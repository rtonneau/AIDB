//! `aidb gps record-specs`: the living specs, kept with the project's memory.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::{Value, json};

const PROJECT: &str = "github.com/some-owner/some-app";
const SESSION: &str = "2026-12-29__specs-in-the-database";
const SAME: &str = "The specs were already stored";

struct Repo {
    /// Holds the checkout and the per-user database.
    dir: tempfile::TempDir,
    checkout: PathBuf,
}

impl Repo {
    /// A repository with one commit.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir(&checkout).unwrap();
        let repo = Self { dir, checkout };
        repo.git(&["init", "-q"]);
        let remote = format!("https://{PROJECT}.git");
        repo.git(&["remote", "add", "origin", &remote]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "First commit"]);
        repo
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.checkout)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {error}");
    }

    fn per_user(&self) -> PathBuf {
        self.dir.path().join("user/aidb.db")
    }

    fn local(&self) -> PathBuf {
        self.checkout.join(".work/aidb/local.db")
    }

    fn db(&self) -> Connection {
        Connection::open(self.per_user()).unwrap()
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

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.run(&[args, &["--json"]].concat())).unwrap()
    }

    fn send(&self, specs: &Value) -> String {
        let (ok, out, error) = self.try_run(&["gps", "record-specs"], &specs.to_string());
        assert!(ok, "{specs}: {error}");
        out.trim().to_owned()
    }

    fn fails(&self, input: &str) -> String {
        let (ok, out, error) = self.try_run(&["gps", "record-specs"], input);
        assert!(!ok && out.is_empty(), "{input}: {out}");
        error
    }

    /// Every version of a requirement in the view: capability, name, text, status and the version
    /// that replaced it, oldest first.
    fn versions(&self) -> Vec<Value> {
        rows(
            &self.db(),
            "SELECT json_array(capability, name, text, status, replaced_by) FROM requirements
             ORDER BY id",
        )
    }

    fn capabilities(&self) -> Vec<Value> {
        rows(
            &self.db(),
            "SELECT json_array(capability, title, purpose, requirements) FROM specs
             ORDER BY capability",
        )
    }

    fn id_of(&self, text: &str) -> String {
        self.db()
            .query_row("SELECT id FROM history WHERE body = ?1", [text], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
            .to_string()
    }

    fn events(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM event", [], |r| r.get(0))
            .unwrap()
    }
}

/// One JSON value for each row.
fn rows(db: &Connection, sql: &str) -> Vec<Value> {
    db.prepare(sql)
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|text| serde_json::from_str(&text.unwrap()).unwrap())
        .collect()
}

fn input(specs: &[Value]) -> Value {
    json!({ "schemaVersion": 1, "specs": specs })
}

fn spec(capability: &str, requirements: &[(&str, &str)]) -> Value {
    let requirements: Vec<_> = requirements
        .iter()
        .map(|(name, text)| json!({ "name": name, "text": text }))
        .collect();
    json!({ "capability": capability, "title": "A title", "purpose": "A purpose",
        "requirements": requirements })
}

/// One capability, `cart`, with these requirements.
fn cart(requirements: &[(&str, &str)]) -> Value {
    input(&[spec("cart", requirements)])
}

fn with(mut value: Value, pointer: &str, field: &str, new: Value) -> Value {
    value.pointer_mut(pointer).unwrap()[field] = new;
    value
}

fn renamed(specs: Value, renames: &[(&str, &str)]) -> Value {
    let renames: Vec<_> = renames
        .iter()
        .map(|(from, to)| json!({ "from": from, "to": to }))
        .collect();
    with(specs, "/specs/0", "renamed", renames.into())
}

// scenario: gps-activity/first time
// scenario: command-line/specs from standard input
// scenario: event-log/requirements in force
#[test]
fn the_first_specs_are_stored_in_force_and_shown_in_the_views() {
    let repo = Repo::new();
    let specs = input(&[
        json!({ "capability": "cart", "title": "The cart", "purpose": "Hold what is bought",
            "requirements": [
                { "name": "Add an item", "text": "SHALL add\n\n#### Scenario: one" },
                { "name": "Empty", "text": "SHALL empty" },
            ] }),
        spec("login", &[("Empty", "MUST refuse")]),
    ]);
    let specs = with(specs, "", "at", "2026-01-02T05:04:05+02:00".into());
    let answer = repo.send(&specs);
    assert_eq!(
        answer,
        "Stored the specs. Requirements: 3 added, 0 changed, 0 removed. Capabilities: 2 added, \
         0 changed, 0 removed"
    );

    let cart = "[\".work/specs/cart/spec.md\"]";
    let login = "[\".work/specs/login/spec.md\"]";
    let entry = |kind, title, body, topic, paths| {
        json!([
            "2026-01-02T03:04:05Z",
            PROJECT,
            kind,
            title,
            body,
            topic,
            "in force",
            paths
        ])
    };
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(at, project, kind, title, body, topic, status, paths) FROM history
             WHERE kind <> 'commit' ORDER BY id"
        ),
        [
            entry(
                "capability",
                "cart: The cart",
                "Hold what is bought",
                "cart",
                cart
            ),
            entry(
                "requirement",
                "cart: Add an item",
                "SHALL add\n\n#### Scenario: one",
                "cart",
                cart
            ),
            entry("requirement", "cart: Empty", "SHALL empty", "cart", cart),
            entry("capability", "login: A title", "A purpose", "login", login),
            entry("requirement", "login: Empty", "MUST refuse", "login", login),
        ]
    );
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(id, at, project, capability, name, text, in_force, status,
                               status_note, replaced_by, session, paths)
             FROM requirements WHERE capability = 'login'"
        ),
        [json!([
            repo.id_of("MUST refuse").parse::<i64>().unwrap(),
            "2026-01-02T03:04:05Z",
            PROJECT,
            "login",
            "Empty",
            "MUST refuse",
            1,
            "in force",
            null,
            null,
            null,
            login
        ])]
    );
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(project, capability, title, purpose, requirements) FROM specs
             WHERE capability = 'cart'"
        ),
        [json!([
            PROJECT,
            "cart",
            "The cart",
            "Hold what is bought",
            2
        ])]
    );
    let (ok, _, error) = repo.try_run(&["gps", "record-specs", "--json"], &specs.to_string());
    assert!(!ok && error.contains("--json works with"), "{error}");
}

// scenario: gps-activity/nothing changed
#[test]
fn the_same_specs_store_nothing_again() {
    const SECRET: &str = "ghp_a1B2a1B2a1B2a1B2a1B2a1B2a1B2a1B2";
    let repo = Repo::new();
    let text = format!("SHALL use {SECRET}\nand more");
    let answer = repo.send(&cart(&[("Add", "One\nTwo"), ("Key", &text)]));
    assert!(answer.contains("2 added") && answer.contains("was left out"));
    let events = repo.events();

    let windows = format!("SHALL use {SECRET}\r\nand more\r\n");
    for again in [
        cart(&[("Add", "One\nTwo"), ("Key", &text)]),
        // Another order too.
        cart(&[("Key", &windows), (" Add ", "\r\n One\r\nTwo \r\n")]),
    ] {
        let answer = repo.send(&again);
        assert!(answer.starts_with(SAME), "{answer}");
        assert!(answer.contains("was left out"), "{answer}");
    }
    assert_eq!(repo.events(), events);
    assert_eq!(repo.versions()[1][2], "SHALL use [private]\nand more");
    repo.run(&["rebuild"]);
    assert!(
        repo.send(&cart(&[("Add", "One\nTwo"), ("Key", &text)]))
            .starts_with(SAME)
    );
}

// scenario: gps-activity/changed requirement
#[test]
fn a_changed_text_is_a_new_version_that_replaces_the_earlier_one() {
    let repo = Repo::new();
    repo.send(&cart(&[("Add", "One"), ("Drop", "Stays")]));
    let answer = repo.send(&cart(&[("Add", "Two"), ("Drop", "Stays")]));
    assert_eq!(
        answer,
        "Stored the specs. Requirements: 0 added, 1 changed, 0 removed. Capabilities: 0 added, \
         0 changed, 0 removed"
    );
    let two: i64 = repo.id_of("Two").parse().unwrap();
    assert_eq!(
        repo.versions(),
        [
            json!(["cart", "Add", "One", "replaced", two]),
            json!(["cart", "Drop", "Stays", "in force", null]),
            json!(["cart", "Add", "Two", "in force", null]),
        ]
    );
    // A text that comes back is a new version.
    repo.send(&cart(&[("Add", "One"), ("Drop", "Stays")]));
    assert_eq!(
        repo.versions()[3],
        json!(["cart", "Add", "One", "in force", null])
    );
    assert_eq!(repo.versions()[2][3], "replaced");

    // The capability itself has versions in the same way.
    let specs = cart(&[("Add", "One"), ("Drop", "Stays")]);
    for (field, value) in [("title", "New title"), ("purpose", "New purpose")] {
        let answer = repo.send(&with(specs.clone(), "/specs/0", field, value.into()));
        assert!(answer.contains("Capabilities: 0 added, 1 changed"));
    }
    assert_eq!(
        repo.capabilities(),
        [json!(["cart", "A title", "New purpose", 2])]
    );
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(title, status, replaced_by IS NULL) FROM entry
             WHERE kind = 'capability' ORDER BY id"
        ),
        [
            json!(["cart: A title", "replaced", 0]),
            json!(["cart: New title", "replaced", 0]),
            json!(["cart: A title", "in force", 1]),
        ]
    );
}

// scenario: gps-activity/removed requirement
#[test]
fn what_is_not_sent_is_withdrawn_and_can_come_back() {
    let repo = Repo::new();
    let both = input(&[
        spec("cart", &[("Add", "One"), ("Drop", "Two")]),
        spec("login", &[("Refuse", "Three")]),
    ]);
    repo.send(&both);
    let answer = repo.send(&cart(&[("Add", "One")]));
    assert_eq!(
        answer,
        "Stored the specs. Requirements: 0 added, 0 changed, 2 removed. Capabilities: 0 added, \
         0 changed, 1 removed"
    );
    let gone = |kind: &str| {
        rows(
            &repo.db(),
            &format!(
                "SELECT json_array(title, status, status_note) FROM entry
                 WHERE kind = '{kind}' AND status <> 'in force' ORDER BY id"
            ),
        )
    };
    let note = "Removed from the spec";
    assert_eq!(
        gone("requirement"),
        [
            json!(["cart: Drop", "withdrawn", note]),
            json!(["login: Refuse", "withdrawn", note]),
        ]
    );
    assert_eq!(
        gone("capability"),
        [json!(["login: A title", "withdrawn", note])]
    );
    assert_eq!(repo.capabilities().len(), 1);
    assert_eq!(repo.send(&cart(&[("Add", "One")])), SAME);

    // It comes back with the same text, more than once, and the withdrawn versions stay.
    for times in 1..=2 {
        assert!(repo.send(&both).contains("Requirements: 2 added"));
        assert_eq!(gone("requirement").len(), 2 * times);
        assert_eq!(repo.capabilities().len(), 2);
        assert_eq!(repo.send(&both), SAME);
        repo.send(&cart(&[("Add", "One")]));
    }
    // No specs at all is a full set too.
    repo.send(&input(&[]));
    assert!(repo.capabilities().is_empty());
}

// scenario: gps-activity/renamed requirement
#[test]
fn a_renamed_requirement_replaces_the_one_with_the_old_name() {
    let repo = Repo::new();
    repo.send(&cart(&[("Old", "One"), ("Other", "Two")]));
    let specs = renamed(cart(&[("New", "One"), ("Other", "Two")]), &[("Old", "New")]);
    assert!(repo.send(&specs).contains("0 added, 1 changed, 0 removed"));
    let versions = repo.versions();
    assert_eq!(versions[2], json!(["cart", "New", "One", "in force", null]));
    assert_eq!(versions[0][3], "replaced");
    assert_eq!(repo.send(&specs), SAME, "the rename is still in the input");

    // Without being named it is a removal and an addition.
    let specs = cart(&[("Newer", "One"), ("Other", "Two")]);
    assert!(repo.send(&specs).contains("1 added, 0 changed, 1 removed"));
    let versions = repo.versions();
    assert_eq!(versions[2][3], "withdrawn");
    assert_eq!(
        versions[3],
        json!(["cart", "Newer", "One", "in force", null])
    );
}

#[test]
fn a_rename_can_need_a_name_that_another_one_frees() {
    let repo = Repo::new();
    repo.send(&cart(&[("A", "One"), ("B", "Two")]));
    // B becomes C, A becomes B, and there is a new A.
    let specs = renamed(
        cart(&[("A", "New"), ("B", "One"), ("C", "Two")]),
        &[("A", "B"), ("B", "C")],
    );
    assert!(repo.send(&specs).contains("1 added, 2 changed, 0 removed"));
    let db = repo.db();
    assert_eq!(
        rows(
            &db,
            "SELECT json_array(o.name, n.name) FROM requirements o
             JOIN requirements n ON n.id = o.replaced_by ORDER BY o.name"
        ),
        [json!(["A", "B"]), json!(["B", "C"])]
    );
    assert_eq!(repo.send(&specs), SAME);
}

// scenario: gps-activity/session known
#[test]
fn what_is_stored_belongs_to_the_session_that_is_named() {
    let repo = Repo::new();
    repo.send(&cart(&[("Add", "One")]));
    let specs = with(
        cart(&[("Add", "Two"), ("Drop", "Three")]),
        "",
        "session",
        SESSION.into(),
    );
    repo.send(&with(specs, "/specs/0", "title", "Another".into()));
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(body, session) FROM history WHERE kind <> 'commit' ORDER BY id"
        ),
        [
            json!(["A purpose", null]),
            json!(["One", null]),
            json!(["A purpose", SESSION]),
            json!(["Two", SESSION]),
            json!(["Three", SESSION]),
        ]
    );
}

// scenario: gps-activity/invalid specs
#[test]
fn specs_that_are_not_as_documented_store_nothing_and_name_the_field() {
    let repo = Repo::new();
    let good = renamed(cart(&[("Add", "One"), ("Drop", "Two")]), &[("Old", "Add")]);
    let mut cases = vec![
        ("not JSON".to_owned(), "not JSON"),
        ("[1]".to_owned(), "not a JSON object"),
        (String::new(), "standard input is empty"),
    ];
    for (pointer, field) in [
        ("", "schemaVersion"),
        ("", "specs"),
        ("/specs/0", "capability"),
        ("/specs/0", "title"),
        ("/specs/0", "purpose"),
        ("/specs/0", "requirements"),
        ("/specs/0/requirements/1", "name"),
        ("/specs/0/requirements/1", "text"),
        ("/specs/0/renamed/0", "to"),
    ] {
        let mut specs = good.clone();
        let object = specs.pointer_mut(pointer).unwrap();
        object.as_object_mut().unwrap().remove(field);
        cases.push((specs.to_string(), field));
        cases.push((
            with(good.clone(), pointer, field, json!({})).to_string(),
            if field == "to" { "renamed" } else { field },
        ));
    }
    for (pointer, field, value, named) in [
        ("", "schemaVersion", json!(2), "schemaVersion"),
        ("", "session", json!(" "), "\"session\""),
        ("", "at", json!("yesterday"), "\"at\""),
        ("", "sessions", json!("a typo"), "sessions"),
        ("/specs/0", "capability", json!(""), "\"capability\""),
        ("/specs/0", "capability", json!("."), "\"capability\""),
        ("/specs/0", "capability", json!(".."), "\"capability\""),
        ("/specs/0", "capability", json!("a/b"), "\"capability\""),
        ("/specs/0", "capability", json!("a\\b"), "\"capability\""),
        ("/specs/0", "adds", json!([]), "adds"),
        ("/specs/0/requirements/1", "name", json!(" "), "\"name\""),
        ("/specs/0/requirements/1", "name", json!("Add"), "\"name\""),
        ("/specs/0/requirements/1", "body", json!(""), "body"),
        ("/specs/0/renamed/0", "from", json!(""), "renamed.from"),
        ("/specs/0/renamed/0", "by", json!(""), "renamed"),
    ] {
        cases.push((with(good.clone(), pointer, field, value).to_string(), named));
    }
    let twice = input(&[spec("cart", &[]), spec("cart", &[])]);
    cases.push((twice.to_string(), "\"capability\""));
    for (input, named) in cases {
        let error = repo.fails(&input);
        assert!(error.contains(named), "{input}: {error}");
    }
    assert!(!repo.per_user().exists(), "nothing was even opened");
}

#[test]
fn a_send_that_fails_halfway_stores_nothing() {
    let repo = Repo::new();
    let first = cart(&[("Add", "One"), ("Drop", "Two")]);
    repo.send(&first);
    let (events, versions) = (repo.events(), repo.versions());
    repo.db()
        .execute_batch(
            "CREATE TRIGGER stop BEFORE INSERT ON event WHEN NEW.kind = 'correction'
             BEGIN SELECT RAISE(ABORT, 'stopped by the test'); END;",
        )
        .unwrap();
    // The change and the addition are stored before the removal.
    let second = cart(&[("Add", "Changed"), ("New", "Three")]);
    let error = repo.fails(&second.to_string());
    assert!(error.contains("stopped by the test"), "{error}");
    assert_eq!((repo.events(), repo.versions()), (events, versions));

    repo.db().execute_batch("DROP TRIGGER stop").unwrap();
    assert!(repo.send(&second).contains("1 added, 1 changed, 1 removed"));
}

// scenario: gps-activity/purged version
#[test]
fn a_purged_version_does_not_come_back_with_the_same_text() {
    let repo = Repo::new();
    let same = |specs: &Value| assert_eq!(repo.send(specs), SAME);
    let purge = |text: &str| repo.run(&["purge", &repo.id_of(text), "--yes"]);
    let first = cart(&[("Hunter", "Hunter one"), ("Stays", "Two")]);
    repo.send(&first);
    purge("Hunter one");
    let purged = json!([null, null, "[purged]", "withdrawn", null]);
    assert_eq!(repo.versions()[0], purged);
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(title, topic, paths) FROM history WHERE body = '[purged]'"
        ),
        [json!(["[purged]", null, "[]"])]
    );
    same(&first);
    repo.run(&["rebuild"]);
    same(&first);

    // A changed text is in force, and so is the next one.
    repo.send(&cart(&[("Hunter", "Hunter two"), ("Stays", "Two")]));
    let third = cart(&[("Hunter", "Hunter three"), ("Stays", "Two")]);
    repo.send(&third);
    assert_eq!(repo.versions()[2][3], "replaced");
    assert_eq!(repo.versions()[3][3], "in force");
    // The one that replaced another is known by the one before it, also when that is purged too.
    purge("Hunter three");
    same(&third);
    assert_eq!(repo.versions()[2][3], "replaced");
    purge("Hunter two");
    same(&third);
    assert!(
        repo.db()
            .query_row("SELECT group_concat(payload) FROM event", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
            .find("Hunter")
            .is_none()
    );

    // Under a new name, and after a removal.
    let named = renamed(
        cart(&[("Hunter new", "Two"), ("Again", "Four")]),
        &[("Stays", "Hunter new")],
    );
    repo.send(&named);
    repo.send(&cart(&[("Hunter new", "Two")]));
    repo.send(&named);
    let in_force = "SELECT json_array(id) FROM requirements WHERE in_force";
    for id in rows(&repo.db(), in_force) {
        repo.run(&["purge", &id[0].to_string(), "--yes"]);
    }
    same(&named);

    // The capability itself.
    purge("A purpose");
    same(&named);
    assert!(repo.capabilities().is_empty());
    repo.send(&with(named, "/specs/0", "purpose", "Another".into()));
    assert_eq!(
        repo.capabilities(),
        [json!(["cart", "A title", "Another", 0])]
    );
}

#[test]
fn a_purged_version_does_not_come_back_through_a_rename_whose_old_name_is_used_again() {
    let repo = Repo::new();
    repo.send(&cart(&[("A", "One")]));
    let specs = renamed(cart(&[("A", "New"), ("B", "One")]), &[("A", "B")]);
    assert!(repo.send(&specs).contains("1 added, 1 changed, 0 removed"));
    let id = rows(
        &repo.db(),
        "SELECT json_array(id) FROM requirements WHERE name = 'B'",
    );
    repo.run(&["purge", &id[0][0].to_string(), "--yes"]);
    let events = repo.events();
    assert_eq!(repo.send(&specs), SAME);
    assert_eq!(repo.events(), events);
}

/// Stores A, and then its text under the name B with another text for A.
fn renamed_with_the_old_name_in_use() -> (Repo, Value) {
    let repo = Repo::new();
    repo.send(&cart(&[("A", "One")]));
    let specs = renamed(cart(&[("A", "New"), ("B", "One")]), &[("A", "B")]);
    repo.send(&specs);
    (repo, specs)
}

/// Sends specs that name a rename again, which only adds B with this text.
fn adds_only_b(repo: &Repo, specs: &Value, text: &str) {
    let before = repo.versions();
    let answer = repo.send(specs);
    let want = "Requirements: 1 added, 0 changed, 0 removed";
    assert!(answer.contains(want), "{answer}");
    let after = repo.versions();
    let b = json!(["cart", "B", text, "in force", null]);
    assert_eq!(after, [&before[..], &[b]].concat());
    assert!(after.contains(&json!(["cart", "A", "New", "in force", null])));
    assert_eq!(repo.send(specs), SAME);
}

#[test]
fn a_rename_is_not_made_twice_when_the_new_name_was_removed_since() {
    let (repo, specs) = renamed_with_the_old_name_in_use();
    repo.send(&cart(&[("A", "New")]));
    adds_only_b(&repo, &specs, "One");
}

#[test]
fn a_rename_is_not_made_twice_when_the_new_name_was_purged_and_has_another_text() {
    let (repo, _) = renamed_with_the_old_name_in_use();
    let id = rows(
        &repo.db(),
        "SELECT json_array(id) FROM requirements WHERE name = 'B'",
    );
    repo.run(&["purge", &id[0][0].to_string(), "--yes"]);
    let specs = renamed(cart(&[("A", "New"), ("B", "Changed")]), &[("A", "B")]);
    adds_only_b(&repo, &specs, "Changed");
}

/// The first project stored "One" for Add. The second one stored "Two" for it, and Drop.
fn two_projects_that_became_one() -> Repo {
    let repo = Repo::new();
    // Without a remote, the history is stored under the path of the checkout.
    repo.git(&["remote", "remove", "origin"]);
    repo.send(&cart(&[("Add", "One")]));
    let remote = format!("https://{PROJECT}.git");
    let other = Repo::new();
    let mut elsewhere = Command::new(env!("CARGO_BIN_EXE_aidb"));
    elsewhere
        .args(["gps", "record-specs"])
        .current_dir(&other.checkout)
        .env("AIDB_PATH", repo.per_user())
        .stdin(Stdio::piped())
        .stdout(Stdio::null());
    let mut child = elsewhere.spawn().unwrap();
    let text = cart(&[("Add", "Two"), ("Drop", "Three")]).to_string();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(text.as_bytes()).unwrap();
    drop(stdin);
    assert!(child.wait().unwrap().success());

    repo.git(&["remote", "add", "origin", &remote]);
    repo
}

#[test]
fn two_projects_that_became_one_are_left_with_one_version() {
    let repo = two_projects_that_became_one();
    // Both capabilities are in force until the next send, and it is listed once.
    let listed = repo.json(&["gps", "specs"]);
    assert_eq!(listed["capabilities"].as_array().unwrap().len(), 1);
    let specs = cart(&[("Add", "One")]);
    assert!(repo.send(&specs).contains("0 added, 1 changed, 1 removed"));
    let one: i64 = repo.id_of("One").parse().unwrap();
    assert_eq!(
        repo.versions(),
        [
            json!(["cart", "Add", "One", "in force", null]),
            json!(["cart", "Add", "Two", "replaced", one]),
            json!(["cart", "Drop", "Three", "withdrawn", null]),
        ]
    );
    assert_eq!(repo.capabilities().len(), 1);
    assert_eq!(repo.send(&specs), SAME);
}

// scenario: gps-activity/purged version
#[test]
fn a_purged_version_does_not_come_back_while_another_one_is_in_force() {
    // The purged version is the older one, and then the newer one.
    for (purged, other) in [("One", "Two"), ("Two", "One")] {
        let repo = two_projects_that_became_one();
        repo.run(&["purge", &repo.id_of(purged), "--yes"]);
        let specs = cart(&[("Add", purged), ("Drop", "Three")]);
        let answer = repo.send(&specs);
        let want = "Requirements: 0 added, 0 changed, 1 removed";
        assert!(answer.contains(want), "{answer}");
        let versions = repo.versions();
        assert_eq!(versions.len(), 3);
        assert!(versions.contains(&json!(["cart", "Add", other, "withdrawn", null])));
        assert_eq!(repo.send(&specs), SAME);
        assert_eq!(repo.versions(), versions);
    }
}

// scenario: decisions-and-notes/text from a spec
#[test]
fn what_comes_from_a_spec_can_not_be_corrected_by_hand() {
    let repo = Repo::new();
    repo.send(&cart(&[("Add", "One"), ("Drop", "Two")]));
    repo.run(&["record", "decision", "By hand", "--reason", "Why"]);
    let decision = repo.id_of("Why");
    let before = repo.events();
    for text in ["A purpose", "One"] {
        let id = &repo.id_of(text);
        let other = &repo.id_of("Two");
        for args in [
            &["amend", id, "--title", "X"][..],
            &["withdraw", id, "--reason", "X"],
            &["resolve", id, "--reason", "X"],
            &["replace", id, "--by", other],
            &["replace", id, "--by", &decision],
            &["replace", &decision, "--by", id],
            &["decision", "X", "--reason", "X", "--replaces", id],
        ] {
            let (ok, _, error) = repo.try_run(&[&["record"], args].concat(), "");
            assert!(!ok, "{args:?}");
            assert!(
                error.contains("neither a decision nor a note")
                    || error.contains("not a decision")
                    || error.contains("not another decision")
                    || error.contains("only a problem"),
                "{args:?}: {error}"
            );
        }
        for action in ["amend", "withdraw", "replace"] {
            let arguments = json!({ "id": id, "action": action, "reason": "X", "title": "X",
                "by": other });
            let messages = [
                json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                    "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
                    "name": "correct", "arguments": arguments } }),
            ];
            let (_, out, _) = repo.try_run(&["mcp"], &messages.map(|m| format!("{m}\n")).concat());
            let answer: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
            assert_eq!(answer["result"]["isError"], true, "{action}: {answer}");
        }
    }
    assert_eq!(repo.events(), before);
}

// scenario: recall/three lists
// scenario: recall/limit of each list
#[test]
fn recall_lists_requirements_apart_and_the_ones_in_force_first() {
    let repo = Repo::new();
    for number in 1..=2 {
        let title = format!("Decision {number} about zebras");
        repo.run(&["record", "decision", &title, "--reason", "Why"]);
        repo.run(&["record", "finding", &format!("Zebras {number}")]);
    }
    repo.send(&cart(&[("Add", "Zebras old"), ("Drop", "Zebras gone")]));
    repo.send(&cart(&[("Add", "Zebras new")]));

    let titles = |found: &Value, list: &str| -> Vec<String> {
        let list = found[list].as_array().unwrap();
        list.iter()
            .map(|entry| format!("{} {}", entry["title"], entry["status"]).replace('"', ""))
            .collect()
    };
    let found = repo.json(&["recall", "zebras"]);
    assert_eq!(titles(&found, "decisions").len(), 2);
    assert_eq!(titles(&found, "others").len(), 2);
    assert_eq!(titles(&found, "requirements").len(), 3);
    assert_eq!(found["truncated"], false);

    // The limit is for each group.
    let shown = repo.run(&["recall", "zebras", "--limit", "1"]);
    let headings: Vec<_> = shown.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(headings, ["## Decisions", "## Other", "## Requirements"]);
    assert_eq!(shown.lines().filter(|l| l.starts_with('#')).count(), 6);
    let found = repo.json(&["recall", "zebras", "--limit", "2"]);
    assert_eq!(found["truncated"], true);
    assert_eq!(titles(&found, "requirements").len(), 2);

    let file = ".work/specs/cart/spec.md";
    let found = repo.json(&["recall", "--path", file]);
    let requirements = titles(&found, "requirements");
    let (holds, gone) = requirements.split_at(2);
    assert!(holds.iter().all(|title| title.ends_with("in force")));
    assert!(holds.contains(&"cart: Add in force".to_owned()));
    assert!(holds.contains(&"cart: A title in force".to_owned()));
    let mut gone = gone.to_vec();
    gone.sort();
    assert_eq!(gone, ["cart: Add replaced", "cart: Drop withdrawn"]);
    assert_eq!(found["requirements"][0]["paths"][0]["path"], file);
    assert_eq!(found["others"], json!([]));
}

/// Makes a database as aidb 0.4.0 left it.
fn to_version_3(db: &Path) {
    Connection::open(db)
        .unwrap()
        .execute_batch("DROP VIEW requirements; DROP VIEW specs; PRAGMA user_version = 3;")
        .unwrap();
}

fn version(db: &Path) -> i64 {
    Connection::open(db)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

#[test]
fn a_database_of_version_0_4_is_upgraded_and_shows_the_same_entries() {
    for shared in [false, true] {
        let repo = Repo::new();
        if shared {
            aidb::shared::create(&repo.checkout).unwrap();
        }
        repo.run(&["record", "decision", "First", "--reason", "Why"]);
        let found = repo.json(&["recall", "first"]);
        let first = found["decisions"][0]["id"].as_str().unwrap().to_owned();
        repo.run(&[
            "record",
            "decision",
            "Second",
            "--reason",
            "B",
            "--replaces",
            &first,
        ]);
        repo.run(&[
            "record", "amend", &first, "--title", "Amended", "--path", "a.rs",
        ]);
        repo.run(&["record", "problem", "Open", "--session", "s1"]);
        let step = json!({ "schemaVersion": 1, "session": SESSION, "event": "ticket_done",
            "at": "2026-01-02T03:04:05Z", "phase": "ship" });
        let (ok, _, error) = repo.try_run(&["gps", "record"], &step.to_string());
        assert!(ok, "{error}");

        let db = if shared {
            repo.local()
        } else {
            repo.per_user()
        };
        let entries = |db: &Path| {
            rows(
                &Connection::open(db).unwrap(),
                "SELECT json_array(id, at, project, kind, title, body, topic, status, session,
                                   commit_sha, paths) FROM history ORDER BY id",
            )
        };
        let before = entries(&db);
        assert_eq!(before.len(), if shared { 5 } else { 4 });
        to_version_3(&db);
        repo.run(&["overview"]);
        assert_eq!(version(&db), 5);
        assert_eq!(entries(&db), before);

        let backup = db.with_file_name(if shared {
            "local.db.v3.bak"
        } else {
            "aidb.db.v3.bak"
        });
        if shared {
            assert!(!backup.exists());
        } else {
            assert_eq!(version(&backup), 3);
            assert_eq!(entries(&backup), before);
        }
        // The views are there, with the ids that people see.
        repo.send(&cart(&[("Add", "One")]));
        repo.send(&cart(&[("Add", "Two")]));
        let db = Connection::open(&db).unwrap();
        let ids = rows(&db, "SELECT json_array(id) FROM history WHERE body = 'Two'");
        assert_eq!(ids[0][0].is_string(), shared);
        assert_eq!(
            rows(
                &db,
                "SELECT json_array(text, replaced_by) FROM requirements ORDER BY text"
            ),
            [json!(["One", ids[0][0]]), json!(["Two", null])]
        );
        assert_eq!(
            rows(
                &db,
                "SELECT json_array(capability, title, purpose, requirements) FROM specs"
            ),
            [json!(["cart", "A title", "A purpose", 1])]
        );
    }
}

#[test]
fn an_upgrade_works_out_the_state_again() {
    let repo = Repo::new();
    repo.run(&["record", "decision", "First", "--reason", "Why"]);
    to_version_3(&repo.per_user());
    repo.db()
        .execute_batch("UPDATE entry SET title = 'Worked out by an older version'")
        .unwrap();
    assert!(repo.run(&["overview"]).contains("First"));
}

// scenario: event-log/decisions in force
#[test]
fn the_decisions_view_shows_what_is_in_force_and_what_replaced_the_rest() {
    let repo = Repo::new();
    repo.run(&["record", "decision", "Old", "--reason", "A", "--topic", "t"]);
    let old = repo.id_of("A");
    repo.run(&[
        "record",
        "decision",
        "New",
        "--reason",
        "B",
        "--replaces",
        &old,
    ]);
    repo.send(&cart(&[("Add", "One")]));
    let new: i64 = repo.id_of("B").parse().unwrap();
    assert_eq!(
        rows(
            &repo.db(),
            "SELECT json_array(title, reason, topic, in_force, status, status_note, replaced_by,
                               replaced_by_title) FROM decisions ORDER BY id"
        ),
        [
            json!(["Old", "A", "t", 0, "replaced", null, new, "New"]),
            json!(["New", "B", null, 1, "in force", null, null, null]),
        ]
    );
}

/// What a command that only reads must leave as it is: the events, or the event files.
fn stored(repo: &Repo, shared: bool) -> Vec<String> {
    if !shared {
        return vec![repo.events().to_string()];
    }
    let events = repo.checkout.join(".work/aidb/events");
    let mut files: Vec<_> = std::fs::read_dir(events)
        .unwrap()
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    files.sort();
    files
}

// scenario: gps-activity/list of capabilities
// scenario: gps-activity/one capability
// scenario: gps-activity/unknown capability
// scenario: gps-activity/specs as JSON
#[test]
fn the_specs_are_listed_and_shown_in_words_and_as_json() {
    for shared in [false, true] {
        let repo = Repo::new();
        if shared {
            aidb::shared::create(&repo.checkout).unwrap();
        }
        assert_eq!(
            repo.run(&["gps", "specs"]),
            "No specs are stored for this project\n"
        );
        assert_eq!(
            repo.json(&["gps", "specs"]),
            json!({ "schemaVersion": 2, "project": PROJECT, "capabilities": [] })
        );

        let specs = input(&[
            spec("login", &[]),
            json!({ "capability": "cart", "title": "The cart",
                "purpose": "Hold what is bought\nuntil it is paid",
                "requirements": [
                    { "name": "Empty", "text": "SHALL empty" },
                    { "name": "Add", "text": "SHALL add\n\n#### Scenario: one" },
                    { "name": "Gone", "text": "SHALL go" },
                ] }),
        ]);
        repo.send(&with(specs.clone(), "", "session", SESSION.into()));
        // What was removed is not in force.
        let mut later = specs;
        later["specs"][1]["requirements"]
            .as_array_mut()
            .unwrap()
            .pop();
        repo.send(&later);
        let before = stored(&repo, shared);

        assert_eq!(
            repo.run(&["gps", "specs"]),
            "cart: The cart (requirements: 2)\n  Hold what is bought\n\
             login: A title (requirements: 0)\n  A purpose\n"
        );
        assert_eq!(
            repo.run(&["gps", "specs", "cart"]),
            format!(
                "# cart: The cart\n\nHold what is bought\nuntil it is paid\n\n\
                 ## Add\nSession: {SESSION}\n\nSHALL add\n\n#### Scenario: one\n\n\
                 ## Empty\nSession: {SESSION}\n\nSHALL empty\n"
            )
        );
        assert_eq!(
            repo.json(&["gps", "specs"]),
            json!({ "schemaVersion": 2, "project": PROJECT, "capabilities": [
                { "capability": "cart", "title": "The cart",
                    "purpose": "Hold what is bought\nuntil it is paid", "requirements": 2 },
                { "capability": "login", "title": "A title", "purpose": "A purpose",
                    "requirements": 0 },
            ] })
        );
        let shown = repo.json(&["gps", "specs", "cart"]);
        let add = &shown["requirements"][0];
        assert!(add["id"].is_string(), "{shown}");
        assert_eq!(add["at"].as_str().unwrap().len(), 20);
        assert_eq!(
            shown,
            json!({ "schemaVersion": 2, "project": PROJECT, "capability": "cart",
                "title": "The cart", "purpose": "Hold what is bought\nuntil it is paid",
                "requirements": [
                    { "id": add["id"], "name": "Add", "at": add["at"], "session": SESSION,
                        "text": "SHALL add\n\n#### Scenario: one" },
                    { "id": shown["requirements"][1]["id"], "name": "Empty",
                        "at": shown["requirements"][1]["at"], "session": SESSION,
                        "text": "SHALL empty" },
                ] })
        );
        assert_eq!(
            repo.json(&["gps", "specs", "login"])["requirements"],
            json!([])
        );

        for args in [
            &["gps", "specs", "search"][..],
            &["gps", "specs", "search", "--json"],
        ] {
            let (ok, out, error) = repo.try_run(args, "");
            assert!(!ok && out.is_empty(), "{args:?}: {out}");
            assert!(error.contains("no capability \"search\""), "{error}");
        }
        assert_eq!(stored(&repo, shared), before);
    }
}

// scenario: gps-activity/list of capabilities
// scenario: gps-activity/one capability
// scenario: overview/project with specs
#[test]
fn a_capability_whose_title_and_purpose_were_purged_keeps_its_requirements() {
    for shared in [false, true] {
        let repo = Repo::new();
        if shared {
            aidb::shared::create(&repo.checkout).unwrap();
        }
        repo.send(&cart(&[("Add", "One"), ("Drop", "Two")]));
        let line = "Specs in force: capabilities 1, requirements 2. Read them with \
                    `aidb gps specs`\n";
        assert!(repo.run(&["overview"]).contains(line));
        let db = Connection::open(if shared {
            repo.local()
        } else {
            repo.per_user()
        })
        .unwrap();
        let id: String = db
            .query_row(
                "SELECT CAST(id AS TEXT) FROM history WHERE kind = 'capability'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        repo.run(&["purge", &id, "--yes"]);

        assert_eq!(
            repo.run(&["gps", "specs"]),
            "cart: [purged] (requirements: 2)\n  [purged]\n"
        );
        assert_eq!(
            repo.json(&["gps", "specs"])["capabilities"],
            json!([{ "capability": "cart", "title": "", "purpose": "", "requirements": 2 }])
        );
        assert_eq!(
            repo.run(&["gps", "specs", "cart"]),
            "# cart: [purged]\n\n[purged]\n\n## Add\n\nOne\n\n## Drop\n\nTwo\n"
        );
        let shown = repo.json(&["gps", "specs", "cart"]);
        assert_eq!(shown["title"], "");
        assert_eq!(shown["purpose"], "");
        assert_eq!(shown["requirements"].as_array().unwrap().len(), 2);
        assert!(repo.run(&["overview"]).contains(line));
        assert_eq!(
            repo.json(&["overview"])["specs"],
            json!({ "capabilities": 1, "requirements": 2 })
        );
    }
}

#[test]
fn a_requirement_without_a_session_has_none() {
    let repo = Repo::new();
    repo.send(&cart(&[("Add", "One")]));
    let shown = repo.json(&["gps", "specs", "cart"]);
    assert_eq!(shown["requirements"][0]["session"], Value::Null);
    assert!(!repo.run(&["gps", "specs", "cart"]).contains("Session"));
    // Nothing else is recorded for this project.
    assert_eq!(
        repo.run(&["overview"]),
        format!(
            "# {PROJECT}\nSpecs in force: capabilities 1, requirements 1. Read them with \
             `aidb gps specs`\n"
        )
    );
}

// scenario: overview/project with specs
// scenario: overview/project without specs
#[test]
fn the_overview_counts_the_specs_and_lists_none_of_them() {
    for shared in [false, true] {
        let repo = Repo::new();
        if shared {
            aidb::shared::create(&repo.checkout).unwrap();
        }
        repo.run(&["record", "decision", "By hand", "--reason", "Why"]);
        let before = repo.json(&["overview"]);
        let text = repo.run(&["overview"]);
        assert_eq!(before["specs"], Value::Null);
        assert!(!text.contains("gps specs"), "{text}");

        repo.send(&cart(&[("Add", "One"), ("Drop", "Two")]));
        let files = stored(&repo, shared);
        let data = repo.json(&["overview"]);
        assert_eq!(
            data["specs"],
            json!({ "capabilities": 1, "requirements": 2 })
        );
        for field in ["events", "periods", "latest", "decisionsInForce", "open"] {
            assert_eq!(data[field], before[field], "{field}");
        }
        let line = "Specs in force: capabilities 1, requirements 2. Read them with \
                    `aidb gps specs`\n";
        let now = repo.run(&["overview"]);
        assert_eq!(now.replace(line, ""), text);
        assert!(now.contains(line), "{now}");
        assert_eq!(stored(&repo, shared), files);

        // Withdrawn requirements are not in force.
        repo.send(&input(&[]));
        assert_eq!(repo.json(&["overview"])["specs"], Value::Null);
        assert_eq!(repo.run(&["overview"]), text);
    }
}

#[test]
fn the_overview_stays_within_its_page_with_the_specs_line() {
    let repo = Repo::new();
    let long = "long words ".repeat(30);
    for _ in 0..40 {
        repo.run(&[
            "record", "decision", &long, "--reason", "Why", "--topic", &long,
        ]);
    }
    repo.send(&cart(&[("Add", "One")]));
    let text = repo.run(&["overview"]);
    assert!(text.chars().count() <= 4_000, "{}", text.chars().count());
    assert!(text.contains("`aidb gps specs`"), "{text}");
}
