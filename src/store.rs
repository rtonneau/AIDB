//! The event log and the state calculated from it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use jiff::Timestamp;
use rmcp::schemars;
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};

use crate::event::{Change, Context, Event};
use crate::overview::{MAX_TITLE, clip};
use crate::secret;
use crate::shared::{self, Repo};
use crate::specs::Version;

pub(crate) const SCHEMA_VERSION: i64 = 5;
const SCHEMA: &str = include_str!("schema.sql");
/// What version 2 added.
const REMINDER: &str = include_str!("reminder.sql");
/// What version 3 added.
const DERIVED: &str = include_str!("derived.sql");
/// What version 4 added.
const SPECS: &str = include_str!("specs.sql");
pub(crate) const GUARD: &str = include_str!("guard.sql");
pub(crate) const UNGUARD: &str = "DROP TRIGGER event_no_update; DROP TRIGGER event_no_delete;";

/// How long to wait for another program that uses the database.
pub(crate) const PATIENCE: Duration = Duration::from_secs(10);

pub struct Store {
    pub(crate) db: Connection,
    /// The event files, when `db` is the local file of a repo database.
    pub(crate) repo: Option<Repo>,
    /// The file of `db`.
    path: PathBuf,
}

/// A decision in force that a new one might replace.
#[derive(Debug, PartialEq, Serialize)]
pub struct Related {
    pub id: String,
    pub title: String,
}

/// An id as a person or a tool gives it: text, with or without a leading `#`, or a number.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(crate = "rmcp::schemars")]
pub enum Id {
    Number(i64),
    Text(String),
}

impl std::str::FromStr for Id {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(Self::Text(text.to_owned()))
    }
}

/// The per-user database file.
pub fn default_path() -> Result<PathBuf> {
    let dir = dirs::data_local_dir().context("could not find your local data folder")?;
    Ok(dir.join("aidb").join("aidb.db"))
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, None)
    }

    pub(crate) fn open_with(path: &Path, repo: Option<Repo>) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("could not create {}", dir.display()))?;
        }
        let db =
            Connection::open(path).with_context(|| format!("could not open {}", path.display()))?;
        db.busy_timeout(PATIENCE)?;
        // Before anything is changed: WAL mode would already convert the file.
        ensure!(
            repo.is_some() || !shared::is_marked(&db)?,
            "{} belongs to a repo database, so it can't be the per-user one",
            path.display()
        );
        use_wal(&db)?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "secure_delete", "ON")?;
        let path = path.to_owned();
        let mut store = Self { db, repo, path };
        store.create_schema()?;
        Ok(store)
    }

    fn create_schema(&mut self) -> Result<()> {
        let tx = write(&mut self.db)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // The local file of a repo database can be made again, so it needs no copy.
        if self.repo.is_none() && (1..SCHEMA_VERSION).contains(&version) {
            back_up(&self.path, version)?;
        }
        match version {
            0 => {
                tx.execute_batch(SCHEMA)?;
                tx.execute_batch(REMINDER)?;
                tx.execute_batch(DERIVED)?;
                tx.execute_batch(SPECS)?;
                if self.repo.is_some() {
                    tx.execute_batch(shared::LOCAL)?;
                    tx.execute_batch(shared::LOCAL_SPECS)?;
                    shared::mark(&tx)?;
                }
                tx.execute_batch(GUARD)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            1..SCHEMA_VERSION => migrate(&tx, self.repo.is_some(), version, &MIGRATIONS)?,
            SCHEMA_VERSION => {}
            newer => bail!("the database has version {newer}, which needs a newer aidb"),
        }
        tx.commit()?;
        Ok(())
    }

    /// The row number that an id stands for. Whether there is such a row is checked where it
    /// is used.
    pub fn resolve(&self, id: &Id) -> Result<i64> {
        let id = match id {
            Id::Number(number) => number.to_string(),
            Id::Text(text) => text.strip_prefix('#').unwrap_or(text).to_owned(),
        };
        let row = match self.repo {
            Some(_) => shared::find(&self.db, &id)?,
            None => id.parse().ok(),
        };
        row.with_context(|| format!("there is no decision or note #{id}"))
    }

    /// Whether the event is published with a text that names a folder of this machine.
    pub(crate) fn mentions_folder(&self, event: &mut Event) -> bool {
        self.repo
            .as_ref()
            .is_some_and(|repo| event.any_text(|text| repo.mentions_folder(text)))
    }

    /// Whether a session id holds a folder of this machine, so that `append` refuses it.
    pub(crate) fn names_folder(&self, session: &str) -> bool {
        self.repo
            .as_ref()
            .is_some_and(|repo| repo.names_folder(session))
    }

    /// The id that people see for a row number.
    pub fn name(&self, row: i64) -> rusqlite::Result<String> {
        name(&self.db, self.repo.is_some(), row)
    }

    /// Adds one event and updates the state in the same transaction.
    pub fn append(&mut self, ctx: &Context, event: &Event) -> Result<i64> {
        self.append_then(ctx, event, |_, row| Ok(row))
    }

    /// Adds one event, and reads what `then` asks for before another session can change anything.
    pub(crate) fn append_then<T>(
        &mut self,
        ctx: &Context,
        event: &Event,
        then: impl FnOnce(&Self, i64) -> Result<T>,
    ) -> Result<T> {
        // `then` reads through the same connection, so it is in this transaction.
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let row = append(&tx, self.repo.as_ref(), ctx, event, None)?;
        let answer = then(self, row)?;
        tx.commit()?;
        Ok(answer)
    }

    /// The row of the event that the project has under this derived id.
    pub(crate) fn find_derived(&self, project: &str, id: &str) -> Result<Option<i64>> {
        if self.repo.is_some() {
            return Ok(shared::find(&self.db, id)?);
        }
        Ok(self
            .db
            .prepare_cached(
                "SELECT id FROM event e WHERE derived_id = ?1
                 AND coalesce((SELECT new_key FROM project_link WHERE old_key = e.project),
                              e.project) = ?2",
            )?
            .query_row([id, project], |r| r.get(0))
            .optional()?)
    }

    /// Adds an event under an id that comes from what it says. The caller holds the transaction
    /// in which it saw that the id is free.
    pub(crate) fn append_derived(
        &self,
        tx: &Transaction,
        ctx: &Context,
        event: &Event,
        id: &str,
    ) -> Result<i64> {
        append(tx, self.repo.as_ref(), ctx, event, Some(id))
    }

    /// Adds one of several events in the same way. The event files of a repo database get all of
    /// them at once, from `Repo::publish`.
    pub(crate) fn insert_derived(
        &self,
        tx: &Transaction,
        ctx: &Context,
        event: &Event,
        id: &str,
    ) -> Result<i64> {
        match &self.repo {
            Some(repo) => repo.insert(tx, ctx, event, Some(id)),
            None => insert_event(tx, ctx, event, false, Some(id)),
        }
    }

    /// Adds the commits that the project doesn't have yet. Returns how many.
    pub fn append_commits(&mut self, project: &str, commits: &[Commit]) -> Result<usize> {
        let tx = write(&mut self.db)?;
        let project = current_key(&tx, project)?;
        let mut added = 0;
        for commit in commits {
            let known = tx
                .prepare_cached(
                    "SELECT 1 FROM entry WHERE kind = 'commit' AND commit_sha = ?1 AND project = ?2",
                )?
                .exists(params![commit.sha, project])?;
            if !known {
                let ctx = Context {
                    at: Some(commit.at.clone()),
                    project: project.clone(),
                    commit: Some(commit.sha.clone()),
                    ..Context::default()
                };
                let title = commit.title.clone();
                append(
                    &tx,
                    self.repo.as_ref(),
                    &ctx,
                    &Event::Commit { title },
                    None,
                )?;
                added += 1;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// Moves the history recorded under `old` to `new`, once.
    pub fn link_project(&mut self, old: &str, new: &str) -> Result<bool> {
        let new = self.current_key(new)?;
        let used = self
            .db
            .prepare(
                "SELECT 1 FROM entry WHERE project = ?1
                 UNION ALL SELECT 1 FROM session WHERE project = ?1",
            )?
            .exists([old])?;
        if old == new || !used {
            return Ok(false);
        }
        let tx = write(&mut self.db)?;
        let ctx = Context {
            project: new,
            ..Context::default()
        };
        let event = Event::ProjectLinked { from: old.into() };
        append(&tx, self.repo.as_ref(), &ctx, &event, None)?;
        tx.commit()?;
        Ok(true)
    }

    /// Recalculates the state from the event log. Returns the number of events.
    pub fn rebuild(&mut self) -> Result<usize> {
        let tx = write(&mut self.db)?;
        let count = rebuild(&tx, self.repo.is_some())?;
        tx.commit()?;
        Ok(count)
    }

    /// Removes the text of an event, and of its corrections, from the database.
    pub fn purge(&mut self, id: i64) -> Result<usize> {
        let tx = write(&mut self.db)?;
        let count = match &self.repo {
            Some(repo) => repo.purge(&tx, id)?,
            None => purge(&tx, id)?,
        };
        tx.commit()?;
        let done = match &self.repo {
            Some(_) => shared::scrub(self, PATIENCE)?,
            None => self.scrub()?,
        };
        ensure!(
            done,
            "the text is removed, but another program is reading the database, so a copy may \
             remain on disk. Close it and run the purge again"
        );
        Ok(count)
    }

    /// Removes the copies that were made before schema upgrades, which can hold text that is
    /// purged since. Gives those that there were.
    pub fn remove_backups(&self) -> Result<Vec<PathBuf>> {
        let mut removed = Vec::new();
        for version in 1..SCHEMA_VERSION {
            let backup = backup_path(&self.path, version);
            match std::fs::remove_file(&backup) {
                Ok(()) => removed.push(backup),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(e)
                        .with_context(|| format!("could not remove {}", backup.display()));
                }
            }
        }
        Ok(removed)
    }

    /// Removes what is left on disk of deleted text. Gives false when another program is in the
    /// way.
    pub(crate) fn scrub(&self) -> Result<bool> {
        // Search segments and free pages can still hold it, and so can the WAL.
        let done = self
            .db
            .execute_batch("INSERT INTO entry_text(entry_text) VALUES ('optimize'); VACUUM;")
            .and_then(|()| {
                self.db
                    .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                        r.get::<_, i64>(0)
                    })
            });
        match done {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) => Ok(false),
            busy => Ok(busy? == 0),
        }
    }

    /// The key that the project's history is stored under now.
    pub fn current_key(&self, project: &str) -> Result<String> {
        current_key(&self.db, project)
    }
}

pub struct Commit {
    pub sha: String,
    pub at: String,
    pub title: String,
}

/// Takes the write lock at once, so that waiting writers queue.
pub(crate) fn write(db: &mut Connection) -> Result<Transaction<'_>> {
    Ok(db.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

fn append(
    tx: &Transaction,
    repo: Option<&Repo>,
    ctx: &Context,
    event: &Event,
    derived: Option<&str>,
) -> Result<i64> {
    match repo {
        Some(repo) => repo.append(tx, ctx, event, derived),
        None => insert_event(tx, ctx, event, false, derived),
    }
}

fn backup_path(path: &Path, version: i64) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".v{version}.bak"));
    name.into()
}

/// Copies the database before its schema is upgraded, because an older aidb refuses the new one.
/// The caller holds the write lock, so the copy is of the old version.
fn back_up(path: &Path, version: i64) -> Result<()> {
    let backup = backup_path(path, version);
    let failed = || {
        format!(
            "could not copy {} to {}, so it is not upgraded",
            path.display(),
            backup.display()
        )
    };
    // One that is left from an upgrade that did not finish.
    match std::fs::remove_file(&backup) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).with_context(failed),
        _ => {}
    }
    // VACUUM can't run in the transaction of the caller, so a second connection reads.
    let db = Connection::open(path).with_context(failed)?;
    db.busy_timeout(PATIENCE)?;
    let target = backup.to_str().with_context(failed)?;
    db.execute("VACUUM INTO ?1", [target])
        .with_context(failed)?;
    Ok(())
}

/// Adds an event to the log and the state of one file.
pub(crate) fn insert_event(
    tx: &Connection,
    ctx: &Context,
    event: &Event,
    in_repo: bool,
    derived: Option<&str>,
) -> Result<i64> {
    event.validate(ctx)?;
    let now = Timestamp::now();
    let at = match &ctx.at {
        Some(at) => at
            .parse::<Timestamp>()
            .with_context(|| format!("\"{at}\" is not a valid time"))?,
        None => now,
    };
    let project = match event {
        Event::ProjectLinked { .. } => ctx.project.clone(),
        _ => current_key(tx, &ctx.project)?,
    };
    check_target(tx, &project, event, in_repo, derived.is_some())?;
    let mut event = event.clone();
    event.hide_secrets();
    let paths: Vec<String> = ctx.paths.iter().map(|path| secret::hide(path)).collect();
    tx.prepare_cached(
        "INSERT INTO event (at, recorded_at, project, session, commit_sha, paths, kind, payload,
                            derived_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        utc(at),
        utc(now),
        project,
        ctx.session,
        ctx.commit,
        serde_json::to_string(&paths)?,
        event.kind(),
        serde_json::to_string(&event)?,
        // A repo database has it as the stable id.
        derived.filter(|_| !in_repo),
    ])?;
    let id = tx.last_insert_rowid();
    apply(tx, id)?;
    Ok(id)
}

/// Removes the text of an event and of its corrections from the per-user database.
fn purge(tx: &Transaction, id: i64) -> Result<usize> {
    let targets: Vec<(i64, String)> = tx
        .prepare(
            "SELECT id, payload FROM event WHERE id = ?1
             OR (kind = 'correction' AND json_extract(payload, '$.target') = ?1)",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    ensure!(
        targets.iter().any(|(target, _)| *target == id),
        "there is no event #{id}"
    );
    tx.execute_batch(UNGUARD)?;
    for (target, payload) in &targets {
        let mut event: Event = serde_json::from_str(payload)?;
        event.redact();
        tx.execute(
            "UPDATE event SET payload = ?2, paths = '[]' WHERE id = ?1",
            params![target, serde_json::to_string(&event)?],
        )?;
    }
    tx.execute_batch(GUARD)?;
    rebuild(tx, false)?;
    Ok(targets.len())
}

/// How people see a row number: as it is, or as the stable id in a repo database.
fn name(db: &Connection, in_repo: bool, row: i64) -> rusqlite::Result<String> {
    if in_repo {
        shared::name(db, row)
    } else {
        Ok(row.to_string())
    }
}

/// SQLite doesn't wait for a lock while it switches a new database to WAL, so this does.
fn use_wal(db: &Connection) -> Result<()> {
    let started = Instant::now();
    loop {
        match db.pragma_update(None, "journal_mode", "WAL") {
            Err(e)
                if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && started.elapsed() < PATIENCE =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return Ok(done?),
        }
    }
}

/// Whole seconds in UTC, so that times sort as text.
pub(crate) fn utc(at: Timestamp) -> String {
    at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub(crate) fn current_key(db: &Connection, project: &str) -> Result<String> {
    let key: Option<String> = db
        .prepare_cached("SELECT new_key FROM project_link WHERE old_key = ?1")?
        .query_row([project], |r| r.get(0))
        .optional()?;
    Ok(key.unwrap_or_else(|| project.to_owned()))
}

/// Refuses an event that refers to something it can't change. Only aidb itself, which gives such
/// an event a `derived` id, changes what comes from a spec: the original is the spec file.
fn check_target(
    db: &Connection,
    project: &str,
    event: &Event,
    in_repo: bool,
    derived: bool,
) -> Result<()> {
    let row = match event {
        Event::Decision {
            replaces: Some(id), ..
        }
        | Event::Requirement(Version {
            replaces: Some(id), ..
        })
        | Event::Capability(Version {
            replaces: Some(id), ..
        }) => *id,
        Event::Correction { target, .. } => *target,
        _ => return Ok(()),
    };
    let found: Option<(String, String, Option<String>, Option<i64>)> = db
        .query_row(
            "SELECT project, kind, note_type, replaced_by FROM entry WHERE id = ?1",
            [row],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let name = |row| {
        name(db, in_repo, row)
            .context("the decision or note is gone, because git changed the event files")
    };
    let target = name(row)?;
    let Some((owner, kind, note_type, replaced_by)) = found else {
        bail!("there is no decision or note #{target}");
    };
    let replaced_by = replaced_by.map(name).transpose()?;
    ensure!(owner == project, "#{target} belongs to {owner}");
    let from_spec = derived && matches!(kind.as_str(), "requirement" | "capability");
    match event {
        Event::Decision { .. } | Event::Requirement(_) | Event::Capability(_) => {
            let same = event.kind();
            ensure!(kind == same, "#{target} is a {kind}, not a {same}");
            if let Some(newer) = replaced_by {
                bail!("#{target} was already replaced by #{newer}. Replace #{newer} instead");
            }
        }
        Event::Correction {
            change: Change::ReplacedBy { by },
            ..
        } => {
            ensure!(
                kind == "decision" || from_spec,
                "#{target} is a {kind}, not a decision"
            );
            if let Some(newer) = replaced_by {
                bail!("#{target} was already replaced by #{newer}");
            }
            let valid = db
                .prepare(
                    "SELECT 1 FROM entry WHERE id = ?1 AND id <> ?2 AND project = ?3
                     AND kind = ?4 AND status = 'in force'",
                )?
                .exists(params![by, row, project, kind])?;
            ensure!(
                valid,
                "#{} is not another decision in force in this project",
                name(*by)?
            );
        }
        Event::Correction {
            change: Change::Resolve,
            ..
        } => ensure!(
            matches!(note_type.as_deref(), Some("problem" | "question")),
            "only a problem or a question can be resolved"
        ),
        _ => ensure!(
            kind == "decision" || kind == "note" || from_spec,
            "#{target} can't be corrected, because it is neither a decision nor a note"
        ),
    }
    Ok(())
}

/// One step of the migration chain: it takes a database of version `version - 1` to `version`.
/// See docs/migrations.md.
struct Migration {
    version: i64,
    name: &'static str,
    /// Changes the schema or the state, in the transaction of the upgrade. The flag says whether
    /// the database is the local file of a repo database. Gives true when the whole state has to
    /// be rebuilt after the chain.
    run: fn(&Connection, bool) -> Result<bool>,
}

/// The migrations, oldest first. The last one is at `SCHEMA_VERSION`.
const MIGRATIONS: [Migration; 4] = [
    Migration {
        version: 2,
        name: "reminders",
        run: |tx, _| {
            tx.execute_batch(REMINDER)?;
            Ok(true)
        },
    },
    Migration {
        version: 3,
        name: "derived ids",
        run: |tx, _| {
            tx.execute_batch(DERIVED)?;
            Ok(true)
        },
    },
    Migration {
        version: 4,
        name: "specs",
        run: |tx, in_repo| {
            tx.execute_batch(SPECS)?;
            if in_repo {
                tx.execute_batch(shared::LOCAL_SPECS)?;
            }
            Ok(true)
        },
    },
    Migration {
        version: 5,
        name: "session summaries as entries",
        run: |_, _| Ok(true),
    },
];

/// Runs the migrations above version `from` in order, then one full rebuild when one of them asked
/// for it, and sets `user_version`. The caller holds the transaction, so that a failure changes
/// nothing.
fn migrate(tx: &Connection, in_repo: bool, from: i64, migrations: &[Migration]) -> Result<()> {
    let failed = |what: String| {
        format!(
            "{what} failed, so the database is left at version {from}. This is a bug in aidb: \
             please report it"
        )
    };
    let mut full = false;
    let mut last = None;
    for step in migrations.iter().filter(|step| step.version > from) {
        let what = || failed(format!("migration {} ({})", step.version, step.name));
        full |= (step.run)(tx, in_repo).with_context(what)?;
        tx.pragma_update(None, "user_version", step.version)
            .with_context(what)?;
        last = Some(step);
    }
    if full && let Some(step) = last {
        rebuild(tx, in_repo).with_context(|| {
            failed(format!(
                "the rebuild after migration {} ({})",
                step.version, step.name
            ))
        })?;
    }
    Ok(())
}

pub(crate) fn rebuild(tx: &Connection, in_repo: bool) -> Result<usize> {
    tx.execute_batch(
        "DELETE FROM entry; DELETE FROM session; DELETE FROM project_link; DELETE FROM entry_text;",
    )?;
    replay(tx, in_repo, None)
}

/// Applies again the events of these kinds, or all of them, in replay order. The caller first
/// clears the rows that they make.
fn replay(tx: &Connection, in_repo: bool, kinds: Option<&[&str]>) -> Result<usize> {
    let kinds = kinds.map(serde_json::to_string).transpose()?;
    let ids: Vec<i64> = tx
        .prepare(if in_repo {
            "SELECT s.event FROM stable_id s LEFT JOIN event e ON e.id = s.event
             WHERE ?1 IS NULL OR e.kind IN (SELECT value FROM json_each(?1)) ORDER BY s.turn"
        } else {
            "SELECT id FROM event
             WHERE ?1 IS NULL OR kind IN (SELECT value FROM json_each(?1)) ORDER BY id"
        })?
        .query_map([kinds], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &ids {
        apply(tx, *id).with_context(|| {
            let id = name(tx, in_repo, *id).unwrap_or_else(|_| id.to_string());
            format!("could not apply event #{id}")
        })?;
    }
    Ok(ids.len())
}

struct Row {
    at: String,
    project: String,
    session: Option<String>,
    commit: Option<String>,
    paths: String,
    payload: String,
}

/// Updates the state for one event that is already in the log.
///
/// Both `append` and `rebuild` go through here, which is what keeps them equal.
fn apply(tx: &Connection, id: i64) -> Result<()> {
    let row = tx
        .prepare_cached(
            "SELECT at, project, session, commit_sha, paths, payload FROM event WHERE id = ?1",
        )?
        .query_row([id], |r| {
            Ok(Row {
                at: r.get(0)?,
                project: r.get(1)?,
                session: r.get(2)?,
                commit: r.get(3)?,
                paths: r.get(4)?,
                payload: r.get(5)?,
            })
        })?;
    let event: Event = serde_json::from_str(&row.payload)?;
    match &event {
        Event::SessionStarted => {
            tx.execute(
                "INSERT INTO session (id, project, started_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (id) DO UPDATE SET ended_at = NULL",
                params![row.session, row.project, row.at],
            )?;
        }
        Event::SessionEnded { summary } => {
            tx.execute(
                "INSERT INTO session (id, project, started_at, ended_at, summary)
                 VALUES (?1, ?2, ?3, ?3, nullif(?4, ''))
                 ON CONFLICT (id) DO UPDATE SET ended_at = excluded.ended_at,
                     summary = coalesce(excluded.summary, summary)",
                params![row.session, row.project, row.at, summary],
            )?;
            if !summary.trim().is_empty() {
                insert_summary(tx, id, &row, summary)?;
            }
        }
        Event::SessionSummary { summary } => {
            tx.execute(
                "INSERT INTO session (id, project, started_at, summary) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET summary = excluded.summary",
                params![row.session, row.project, row.at, summary],
            )?;
            insert_summary(tx, id, &row, summary)?;
        }
        Event::Commit { title } => insert(tx, id, &row, "commit", None, title, "", None, "done")?,
        Event::Decision {
            title,
            reason,
            topic,
            replaces,
        } => {
            let topic = topic.as_deref();
            insert(
                tx, id, &row, "decision", None, title, reason, topic, "in force",
            )?;
            if let Some(old) = replaces {
                replace(tx, *old, id)?;
            }
        }
        Event::Note {
            note_type,
            title,
            body,
            topic,
        } => {
            let status = match note_type {
                crate::event::NoteType::Finding => "noted",
                _ => "open",
            };
            let note_type = Some(note_type.as_str());
            insert(
                tx,
                id,
                &row,
                "note",
                note_type,
                title,
                body,
                topic.as_deref(),
                status,
            )?;
        }
        Event::Correction {
            target,
            change,
            reason,
        } => {
            correct(tx, *target, change, reason)?;
            if matches!(change, Change::Amend { .. }) && row.paths != "[]" {
                tx.execute(
                    "UPDATE entry SET paths = ?2 WHERE id = ?1",
                    params![target, row.paths],
                )?;
            }
        }
        Event::Activity(step) => {
            let title = step.title(row.session.as_deref().unwrap_or_default());
            // Worked out here and not stored with the step, so that older steps have it too.
            let row = Row {
                paths: serde_json::to_string(&step.spec_files())?,
                ..row
            };
            insert(
                tx,
                id,
                &row,
                "activity",
                None,
                &title,
                &step.body(),
                None,
                "done",
            )?;
        }
        Event::Requirement(version) | Event::Capability(version) => {
            // A purged version is not in force, and nothing else has no capability.
            let (title, status) = match &version.capability {
                Some(capability) => (format!("{capability}: {}", version.title), "in force"),
                None => (version.title.clone(), "withdrawn"),
            };
            insert(
                tx,
                id,
                &row,
                event.kind(),
                None,
                &title,
                &version.text,
                version.capability.as_deref(),
                status,
            )?;
            if let Some(old) = version.replaces {
                replace(tx, old, id)?;
            }
        }
        Event::ProjectLinked { from } => {
            tx.execute(
                "UPDATE project_link SET new_key = ?2 WHERE new_key = ?1",
                params![from, row.project],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO project_link (old_key, new_key) VALUES (?1, ?2)",
                params![from, row.project],
            )?;
            for table in ["entry", "session"] {
                tx.execute(
                    &format!("UPDATE {table} SET project = ?2 WHERE project = ?1"),
                    params![from, row.project],
                )?;
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn insert(
    tx: &Connection,
    id: i64,
    row: &Row,
    kind: &str,
    note_type: Option<&str>,
    title: &str,
    body: &str,
    topic: Option<&str>,
    status: &str,
) -> Result<()> {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    tx.prepare_cached(
        "INSERT INTO entry (id, at, project, session, commit_sha, paths, kind, note_type,
                            title, body, topic, status)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )?
    .execute(params![
        id,
        row.at,
        row.project,
        row.session,
        row.commit,
        row.paths,
        kind,
        note_type,
        title,
        body,
        topic,
        status
    ])?;
    tx.prepare_cached(
        "INSERT INTO entry_text (rowid, title, body, topic) VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute(params![id, title, body, topic])?;
    Ok(())
}

/// Puts a session's summary among the entries, in place of its earlier one.
fn insert_summary(tx: &Connection, id: i64, row: &Row, summary: &str) -> Result<()> {
    const EARLIER: &str = "FROM entry WHERE kind = 'session_summary' AND session = ?1";
    tx.prepare_cached(&format!(
        "DELETE FROM entry_text WHERE rowid IN (SELECT id {EARLIER})"
    ))?
    .execute([&row.session])?;
    tx.prepare_cached(&format!("DELETE {EARLIER}"))?
        .execute([&row.session])?;
    let first = summary.trim().lines().next().unwrap_or_default();
    let title = clip(first, MAX_TITLE);
    insert(
        tx,
        id,
        row,
        "session_summary",
        None,
        &title,
        summary,
        None,
        "done",
    )
}

/// `new` is 0 when a repo database doesn't have the newer decision.
fn replace(tx: &Connection, old: i64, new: i64) -> Result<()> {
    tx.execute(
        "UPDATE entry SET status = 'replaced', replaced_by = nullif(?2, 0) WHERE id = ?1",
        params![old, new],
    )?;
    Ok(())
}

fn correct(tx: &Connection, target: i64, change: &Change, reason: &str) -> Result<()> {
    match change {
        Change::Amend { title, body, topic } => {
            tx.execute(
                "UPDATE entry SET title = coalesce(?2, title), body = coalesce(?3, body),
                                  topic = coalesce(?4, topic) WHERE id = ?1",
                params![target, title, body, topic],
            )?;
            tx.execute("DELETE FROM entry_text WHERE rowid = ?1", [target])?;
            tx.execute(
                "INSERT INTO entry_text (rowid, title, body, topic)
                 SELECT id, title, body, topic FROM entry WHERE id = ?1",
                [target],
            )?;
        }
        Change::ReplacedBy { by } => replace(tx, target, *by)?,
        Change::Withdraw | Change::Resolve => {
            let status = match change {
                Change::Withdraw => "withdrawn",
                _ => "resolved",
            };
            tx.execute(
                "UPDATE entry SET status = ?2, status_note = ?3 WHERE id = ?1",
                params![target, status, reason],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use anyhow::bail;
    use rusqlite::Connection;

    use super::{Migration, Store, migrate, replay, write};
    use crate::event::{Context, Event};

    const SESSION_KINDS: [&str; 3] = ["session_started", "session_ended", "session_summary"];

    fn in_session(id: &str) -> Context {
        Context {
            project: "p".into(),
            session: Some(id.into()),
            ..Context::default()
        }
    }

    /// The rows of the state, as a rebuild makes them.
    fn state(db: &Connection) -> Vec<String> {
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

    fn version(db: &Connection) -> i64 {
        db.pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap()
    }

    fn ran(db: &Connection) -> Vec<i64> {
        db.prepare("SELECT version FROM ran ORDER BY rowid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn step(version: i64, run: fn(&Connection, bool) -> anyhow::Result<bool>) -> Migration {
        Migration {
            version,
            name: "test",
            run,
        }
    }

    #[test]
    fn the_chain_runs_the_steps_above_the_stored_version_in_order_and_rebuilds_only_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("aidb.db")).unwrap();
        store
            .append(&in_session("s1"), &Event::SessionStarted)
            .unwrap();
        // A row that no event makes, so that a rebuild removes it.
        store
            .db
            .execute_batch(
                "CREATE TABLE ran (version INTEGER);
                 INSERT INTO session (id, project, started_at) VALUES ('stray', 'p', 'then');",
            )
            .unwrap();
        let stray = |db: &Connection| {
            db.query_row("SELECT count(*) FROM session WHERE id = 'stray'", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        let steps = [
            step(2, |tx, _| {
                tx.execute("INSERT INTO ran VALUES (2)", [])?;
                Ok(false)
            }),
            step(3, |tx, _| {
                tx.execute("INSERT INTO ran VALUES (3)", [])?;
                Ok(false)
            }),
            step(4, |tx, _| {
                tx.execute("INSERT INTO ran VALUES (4)", [])?;
                Ok(false)
            }),
            step(5, |tx, _| {
                tx.execute("INSERT INTO ran VALUES (5)", [])?;
                Ok(false)
            }),
        ];
        let tx = write(&mut store.db).unwrap();
        migrate(&tx, false, 3, &steps).unwrap();
        assert_eq!(ran(&tx), [4, 5]);
        assert_eq!(version(&tx), 5);
        assert_eq!(stray(&tx), 1, "no step asked for a rebuild");

        let asks = [
            step(6, |_, _| Ok(true)),
            step(7, |tx, _| {
                tx.execute("INSERT INTO ran VALUES (7)", [])?;
                Ok(false)
            }),
        ];
        migrate(&tx, false, 5, &asks).unwrap();
        assert_eq!(ran(&tx), [4, 5, 7]);
        assert_eq!(version(&tx), 7);
        assert_eq!(stray(&tx), 0, "a step asked for a rebuild");
        assert_eq!(
            tx.query_row("SELECT count(*) FROM session", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    // scenario: event-log/migration fails
    #[test]
    fn a_failing_step_changes_nothing_and_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("aidb.db")).unwrap();
        store
            .append(&in_session("s1"), &Event::SessionStarted)
            .unwrap();
        store.db.pragma_update(None, "user_version", 1).unwrap();
        let before = state(&store.db);
        let steps = [
            step(2, |tx, _| {
                tx.execute_batch("CREATE TABLE made (x); DELETE FROM session;")?;
                Ok(true)
            }),
            Migration {
                version: 3,
                name: "broken",
                run: |_, _| bail!("boom"),
            },
        ];
        let tx = write(&mut store.db).unwrap();
        let error = migrate(&tx, false, 1, &steps).unwrap_err();
        drop(tx);
        let message = error.to_string();
        assert!(message.contains("migration 3 (broken)"), "{message}");
        assert!(message.contains("left at version 1"), "{message}");
        assert!(message.contains("report it"), "{message}");
        assert_eq!(version(&store.db), 1);
        assert_eq!(state(&store.db), before);
        let made: i64 = store
            .db
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name = 'made'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(made, 0);
    }

    /// Adds sessions with summaries and other events.
    fn record_sessions(store: &mut Store) {
        let s1 = in_session("s1");
        store.append(&s1, &Event::SessionStarted).unwrap();
        let first = Event::SessionSummary {
            summary: "First try".into(),
        };
        store.append(&s1, &first).unwrap();
        let decision = Event::Decision {
            title: "Use SQLite".into(),
            reason: "Simple".into(),
            topic: None,
            replaces: None,
        };
        store.append(&s1, &decision).unwrap();
        let ended = Event::SessionEnded {
            summary: "Chose SQLite\nand more".into(),
        };
        store.append(&s1, &ended).unwrap();
        let s2 = in_session("s2");
        let other = Event::SessionSummary {
            summary: "Other work".into(),
        };
        store.append(&s2, &other).unwrap();
        let summary = String::new();
        store.append(&s2, &Event::SessionEnded { summary }).unwrap();
    }

    /// Clears what the session events make and replays only them, as a migration step would.
    fn replay_sessions(store: &mut Store) {
        let in_repo = store.repo.is_some();
        let steps = [step(6, |tx, in_repo| {
            tx.execute_batch(
                "DELETE FROM entry_text WHERE rowid IN
                     (SELECT id FROM entry WHERE kind = 'session_summary');
                 DELETE FROM entry WHERE kind = 'session_summary';
                 DELETE FROM session;",
            )?;
            replay(tx, in_repo, Some(&SESSION_KINDS))?;
            Ok(false)
        })];
        let tx = write(&mut store.db).unwrap();
        migrate(&tx, in_repo, 5, &steps).unwrap();
        tx.commit().unwrap();
    }

    fn check_replay_equals_rebuild(store: &mut Store) {
        store.rebuild().unwrap();
        let rebuilt = state(&store.db);
        assert!(
            rebuilt
                .iter()
                .any(|row| row.contains("\"session_summary\""))
        );
        // As version 4 left it: no summaries among the entries.
        store
            .db
            .execute_batch(
                "DELETE FROM entry_text WHERE rowid IN
                     (SELECT id FROM entry WHERE kind = 'session_summary');
                 DELETE FROM entry WHERE kind = 'session_summary';
                 UPDATE session SET summary = NULL;",
            )
            .unwrap();
        assert_ne!(state(&store.db), rebuilt);
        replay_sessions(store);
        assert_eq!(state(&store.db), rebuilt);
    }

    #[test]
    fn a_targeted_replay_gives_what_a_rebuild_gives() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("aidb.db")).unwrap();
        record_sessions(&mut store);
        check_replay_equals_rebuild(&mut store);
    }

    #[test]
    fn a_targeted_replay_gives_what_a_rebuild_gives_in_a_repo_database() {
        let dir = tempfile::tempdir().unwrap();
        let checkout = dir.path().join("checkout");
        std::fs::create_dir(&checkout).unwrap();
        crate::shared::create(&checkout).unwrap();
        let mut store = crate::shared::open(&dir.path().join("aidb.db"), &checkout).unwrap();
        assert!(store.repo.is_some());
        record_sessions(&mut store);
        // As when git brings older events: the summary of the lower row is replayed last.
        let find = |summary: &str| -> (i64, i64) {
            store
                .db
                .query_row(
                    "SELECT e.id, s.turn FROM event e JOIN stable_id s ON s.event = e.id
                     WHERE json_extract(e.payload, '$.summary') = ?1",
                    [summary],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap()
        };
        let chose = "Chose SQLite\nand more";
        let mut found = [("First try", find("First try")), (chose, find(chose))];
        found.sort_by_key(|(_, (row, _))| *row);
        let [(last, (lower, a)), (_, (higher, b))] = found;
        let (early, late) = (a.min(b), a.max(b));
        store
            .db
            .execute_batch(&format!(
                "UPDATE stable_id SET turn = -1 WHERE event = {lower};
                 UPDATE stable_id SET turn = {early} WHERE event = {higher};
                 UPDATE stable_id SET turn = {late} WHERE event = {lower};"
            ))
            .unwrap();
        check_replay_equals_rebuild(&mut store);
        let summary: String = store
            .db
            .query_row("SELECT summary FROM session WHERE id = 's1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(summary, last, "the summary that is replayed last wins");
    }

    #[test]
    fn the_migrations_are_consecutive_and_end_at_the_schema_version() {
        let versions: Vec<i64> = super::MIGRATIONS.iter().map(|m| m.version).collect();
        assert_eq!(versions, (2..=super::SCHEMA_VERSION).collect::<Vec<_>>());
    }
}
