//! The repo database: a project's memory that is committed with its code.
//!
//! `aidb.db` is tracked by git and holds what people and agents wrote. `local.db` holds the rest
//! and a copy of those events, with the state worked out from both. It can be deleted: only the
//! start and end times of sessions are then lost.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::Value;

use crate::event::{Context, Event};
use crate::paths;
use crate::project::{self, Project};
use crate::store::{self, GUARD, Store, UNGUARD};

const FOLDER: &str = ".work/aidb";
const VERSION: i64 = 1;
const SCHEMA: &str = include_str!("shared.sql");
pub(crate) const LOCAL: &str = include_str!("local.sql");
/// SQLite's application_id of the two files, so that neither is taken for a per-user database,
/// which has none.
const COMMITTED_FILE: i64 = 0x6169_6463;
pub(crate) const LOCAL_FILE: i64 = 0x6169_646c;
/// How much of a commit's sha is its id. Longer than the random ids, so they never meet.
const COMMIT_ID: usize = 12;

/// The committed file that a store writes to.
pub(crate) struct Repo {
    file: PathBuf,
    /// The folders of the checkout and of the user, as `plain` writes them.
    folders: Vec<String>,
}

/// Opens the database of the project in `dir`: its own when the checkout has one, otherwise the
/// per-user one at `db`.
pub fn open(db: &Path, dir: &Path) -> Result<Store> {
    let Some(local) = local_path(dir) else {
        return Store::open(db);
    };
    let file = local.with_file_name("aidb.db");
    let committed = open_file(&file, false)?;
    let project = Project::find(dir)?;
    let top = project::top(dir);
    let full = std::fs::canonicalize(&top).unwrap_or_default();
    let mut folders = vec![top, full, PathBuf::from(&project.path)];
    folders.extend(dirs::home_dir());
    let folders = folders
        .iter()
        // Outside git, the top is the folder as it was given.
        .filter(|folder| folder.is_absolute())
        .map(|folder| plain(&project::plain_path(folder)))
        // The root is in every path.
        .filter(|folder| !folder.is_empty())
        .collect();
    let mut store = Store::open_with(&local, Some(Repo { file, folders }))?;
    refresh(&mut store, &committed, &project.key)?;
    let is_read: bool = store
        .db
        .query_row("SELECT is_read FROM git_history", [], |r| r.get(0))?;
    if !is_read {
        // The mark comes last. When this stops halfway, the next use adds what is missing.
        store.append_commits(&project.key, &project::commits(dir)?)?;
        store.db.execute("UPDATE git_history SET is_read = 1", [])?;
    }
    Ok(store)
}

pub(crate) fn mark(db: &Connection, file: i64) -> rusqlite::Result<()> {
    db.pragma_update(None, "application_id", file)
}

fn marked(db: &Connection) -> rusqlite::Result<i64> {
    db.pragma_query_value(None, "application_id", |r| r.get(0))
}

/// Whether this is one of the two files of a repo database.
pub(crate) fn is_marked(db: &Connection) -> rusqlite::Result<bool> {
    Ok([COMMITTED_FILE, LOCAL_FILE].contains(&marked(db)?))
}

/// The local file of the project in `dir`, when the checkout has a repo database.
pub fn local_path(dir: &Path) -> Option<PathBuf> {
    let folder = project::top(dir).join(FOLDER);
    // Going through the components gives one kind of slash on Windows.
    let folder: PathBuf = folder.components().collect();
    folder
        .join("aidb.db")
        .is_file()
        .then(|| folder.join("local.db"))
}

/// Makes an empty repo database in the checkout, or keeps the one that is there.
pub fn create(dir: &Path) -> Result<()> {
    let folder = project::top(dir).join(FOLDER);
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("could not create {}", folder.display()))?;
    open_file(&folder.join("aidb.db"), true)?;
    Ok(())
}

/// Opens the committed file. It stays out of WAL mode, which would put files next to it, and is
/// open only for a moment, because git can't replace an open file on Windows.
fn open_file(path: &Path, create: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    flags.set(OpenFlags::SQLITE_OPEN_CREATE, create);
    let mut db = Connection::open_with_flags(path, flags)
        .with_context(|| format!("could not open {}", path.display()))?;
    db.busy_timeout(Duration::from_secs(10))?;
    let version = |db: &Connection| -> Result<i64> {
        db.pragma_query_value(None, "user_version", |r| r.get(0))
            .with_context(|| format!("could not read {}", path.display()))
    };
    if create && version(&db)? == 0 {
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if version(&tx)? == 0 {
            tx.execute_batch(SCHEMA)?;
            tx.execute_batch(GUARD)?;
            tx.pragma_update(None, "user_version", VERSION)?;
            mark(&tx, COMMITTED_FILE)?;
        }
        tx.commit()?;
    }
    let version = version(&db)?;
    ensure!(
        marked(&db)? == COMMITTED_FILE,
        "{} is not a repo database",
        path.display()
    );
    match version {
        VERSION => Ok(db),
        newer => bail!(
            "{} has version {newer}, which needs a newer aidb",
            path.display()
        ),
    }
}

/// Brings the local file up to date with the committed one: after a clone, when the last use
/// stopped between writing the two, and when the project got another key.
fn refresh(store: &mut Store, committed: &Connection, project: &str) -> Result<()> {
    // Another session writes the committed file only while it holds this lock.
    let tx = store::write(&mut store.db)?;
    // shortcut: the number of events, not what they say. Compare the content once git can change
    // the file of a checkout that is in use.
    let known: i64 = tx.query_row("SELECT count(seq) FROM stable_id", [], |r| r.get(0))?;
    let there: i64 = committed.query_row("SELECT count(*) FROM event", [], |r| r.get(0))?;
    let moved = tx
        .prepare("SELECT 1 FROM event WHERE project <> ?1")?
        .exists([project])?;
    if known == there && !moved {
        return Ok(());
    }
    tx.execute_batch(UNGUARD)?;
    tx.execute_batch(
        "DELETE FROM event WHERE id IN (SELECT event FROM stable_id WHERE seq IS NOT NULL);
         DELETE FROM stable_id WHERE seq IS NOT NULL;",
    )?;
    tx.execute("UPDATE event SET project = ?1", [project])?;
    // They get rising row numbers after the local events, so a rebuild replays them in this order.
    let mut events = committed.prepare(
        "SELECT id, seq, at, recorded_at, session, commit_sha, paths, kind, payload
         FROM event ORDER BY seq, id",
    )?;
    let mut events = events.query([])?;
    while let Some(row) = events.next()? {
        let id: String = row.get(0)?;
        // An event that is not in the file becomes number 0, which changes nothing.
        let payload = relink(&row.get::<_, String>(8)?, |link| {
            let target = find(&tx, link.as_str().unwrap_or_default())?;
            Ok(target.unwrap_or(0).into())
        })
        .with_context(|| format!("could not read event #{id}"))?;
        tx.prepare_cached(
            "INSERT INTO event (project, at, recorded_at, session, commit_sha, paths, kind, payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?
        .execute(params![
            project,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, String>(7)?,
            payload,
        ])
        .with_context(|| format!("could not read event #{id}"))?;
        remember(&tx, tx.last_insert_rowid(), &id, Some(row.get(1)?))?;
    }
    tx.execute_batch(GUARD)?;
    store::rebuild(&tx, true)?;
    tx.commit()?;
    Ok(())
}

impl Repo {
    /// Adds an event to the local file, and to the committed one when somebody wrote it.
    pub(crate) fn append(&self, tx: &Transaction, ctx: &Context, event: &Event) -> Result<i64> {
        // Changing it would part the session's events from each other.
        ensure!(
            ctx.session
                .as_ref()
                .is_none_or(|id| self.folders_in(id).next().is_none()),
            "the session id holds a folder of this machine, which must not be committed"
        );
        match event {
            Event::SessionEnded { summary } if !summary.trim().is_empty() => {
                let (summary, none) = (summary.clone(), String::new());
                self.append(tx, ctx, &Event::SessionEnded { summary: none })?;
                self.append(tx, ctx, &Event::SessionSummary { summary })
            }
            Event::SessionStarted
            | Event::SessionEnded { .. }
            | Event::Commit { .. }
            | Event::ProjectLinked { .. } => {
                let row = store::insert_event(tx, ctx, event, true)?;
                let id = match (event, &ctx.commit) {
                    (Event::Commit { .. }, Some(sha)) => {
                        sha.get(..COMMIT_ID).unwrap_or(sha).to_owned()
                    }
                    _ => random_id(tx)?,
                };
                remember(tx, row, &id, None)?;
                Ok(row)
            }
            Event::Decision { .. }
            | Event::Note { .. }
            | Event::Correction { .. }
            | Event::SessionSummary { .. } => {
                // Files outside the project only mean something on this machine.
                let mut ctx = ctx.clone();
                // A prefix, as in @/home/me, can make a local folder look like a path inside.
                ctx.paths
                    .retain(|path| paths::is_inside(path) && !self.mentions_folder(path));
                let row = store::insert_event(tx, &ctx, event, true)?;
                self.publish(tx, row)?;
                Ok(row)
            }
        }
    }

    /// Copies an event of the local file to the committed one, which is saved first: what is only
    /// there is found by the next `refresh`.
    fn publish(&self, tx: &Transaction, row: i64) -> Result<()> {
        let id = random_id(tx)?;
        let payload: String =
            tx.query_row("SELECT payload FROM event WHERE id = ?1", [row], |r| {
                r.get(0)
            })?;
        let payload = relink(&payload, |link| {
            Ok(name(tx, link.as_i64().context("the link is not a number")?)?.into())
        })?;
        let (at, recorded_at, session, commit, paths, kind) = tx.query_row(
            "SELECT at, recorded_at, session, commit_sha, paths, kind FROM event WHERE id = ?1",
            [row],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )?;
        let mut file = open_file(&self.file, false)?;
        let committed = file.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let seq: i64 = committed.query_row(
            "INSERT INTO event (id, seq, at, recorded_at, session, commit_sha, paths, kind, payload)
             SELECT ?1, coalesce(max(seq), 0) + 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 FROM event
             RETURNING seq",
            params![id, at, recorded_at, session, commit, paths, kind, payload],
            |r| r.get(0),
        )?;
        committed
            .commit()
            .with_context(|| format!("could not write {}", self.file.display()))?;
        remember(tx, row, &id, Some(seq))
    }

    /// Whether text names the checkout or the home folder, which others will read then.
    pub(crate) fn mentions_folder(&self, text: &str) -> bool {
        // A folder of one name, such as /app, is also a part of other paths.
        self.folders_in(text)
            .any(|folder| folder.trim_start_matches('/').contains('/'))
    }

    fn folders_in(&self, text: &str) -> impl Iterator<Item = &String> {
        let text = plain(text);
        self.folders
            .iter()
            .filter(move |folder| text.contains(folder.as_str()))
    }
}

/// Lower case and forward slashes, to compare folders with text.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned()
}

/// Changes how the payload of an event names other events.
fn relink(payload: &str, link: impl Fn(&Value) -> Result<Value>) -> Result<String> {
    let mut payload: Value = serde_json::from_str(payload)?;
    for place in ["/replaces", "/target", "/change/by"] {
        if let Some(old) = payload.pointer_mut(place).filter(|old| !old.is_null()) {
            *old = link(old)?;
        }
    }
    Ok(payload.to_string())
}

/// Eight letters and digits. The first is a letter, so that an id never reads as a number.
fn random_id(db: &Connection) -> Result<String> {
    const SIGNS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut random = db.query_row("SELECT random()", [], |r| r.get::<_, i64>(0))? as u64;
    let mut id = String::new();
    for choices in [26, 36, 36, 36, 36, 36, 36, 36] {
        id.push(char::from(SIGNS[(random % choices) as usize]));
        random /= choices;
    }
    Ok(id)
}

fn remember(db: &Connection, row: i64, id: &str, seq: Option<i64>) -> Result<()> {
    db.prepare_cached("INSERT INTO stable_id (event, id, seq) VALUES (?1, ?2, ?3)")?
        .execute(params![row, id, seq])?;
    Ok(())
}

/// The stable id of a row in the local file.
pub(crate) fn name(db: &Connection, row: i64) -> rusqlite::Result<String> {
    db.prepare_cached("SELECT id FROM stable_id WHERE event = ?1")?
        .query_row([row], |r| r.get(0))
}

/// The row in the local file that has this stable id.
pub(crate) fn find(db: &Connection, id: &str) -> rusqlite::Result<Option<i64>> {
    db.prepare_cached("SELECT event FROM stable_id WHERE id = ?1")?
        .query_row([id], |r| r.get(0))
        .optional()
}
