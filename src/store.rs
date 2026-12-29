//! The event log and the state calculated from it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail, ensure};
use jiff::Timestamp;
use rmcp::schemars;
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize, Serializer};

use crate::event::{Change, Context, Event};
use crate::secret;

const SCHEMA_VERSION: i64 = 2;
const SCHEMA: &str = include_str!("schema.sql");
/// What version 2 added.
const REMINDER: &str = include_str!("reminder.sql");
const GUARD: &str = include_str!("guard.sql");

pub struct Store {
    pub(crate) db: Connection,
}

/// A decision in force that a new one might replace.
#[derive(Debug, PartialEq, Serialize)]
pub struct Related {
    #[serde(serialize_with = "as_text")]
    pub id: i64,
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

/// How JSON output writes an id.
pub(crate) fn as_text<S: Serializer>(id: &i64, out: S) -> Result<S::Ok, S::Error> {
    out.collect_str(id)
}

/// The per-user database file.
pub fn default_path() -> Result<PathBuf> {
    let dir = dirs::data_local_dir().context("could not find your local data folder")?;
    Ok(dir.join("aidb").join("aidb.db"))
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("could not create {}", dir.display()))?;
        }
        let db =
            Connection::open(path).with_context(|| format!("could not open {}", path.display()))?;
        db.busy_timeout(Duration::from_secs(10))?;
        use_wal(&db)?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "secure_delete", "ON")?;
        let mut store = Self { db };
        store.create_schema()?;
        Ok(store)
    }

    fn create_schema(&mut self) -> Result<()> {
        let tx = self.write()?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        match version {
            0 => {
                tx.execute_batch(SCHEMA)?;
                tx.execute_batch(REMINDER)?;
                tx.execute_batch(GUARD)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            1 => {
                tx.execute_batch(REMINDER)?;
                tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            newer => bail!("the database has version {newer}, which needs a newer aidb"),
        }
        tx.commit()?;
        Ok(())
    }

    /// Takes the write lock at once, so that waiting writers queue.
    fn write(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    /// The row number that an id stands for. Whether there is such a row is checked where it
    /// is used.
    pub fn resolve(&self, id: &Id) -> Result<i64> {
        match id {
            Id::Number(number) => Ok(*number),
            Id::Text(text) => {
                let number = text.strip_prefix('#').unwrap_or(text);
                number
                    .parse()
                    .map_err(|_| anyhow!("there is no decision or note #{number}"))
            }
        }
    }

    /// Adds one event and updates the state in the same transaction.
    pub fn append(&mut self, ctx: &Context, event: &Event) -> Result<i64> {
        let tx = self.write()?;
        let id = append(&tx, ctx, event)?;
        tx.commit()?;
        Ok(id)
    }

    /// Adds the commits that the project doesn't have yet. Returns how many.
    pub fn append_commits(&mut self, project: &str, commits: &[Commit]) -> Result<usize> {
        let tx = self.write()?;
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
                append(&tx, &ctx, &Event::Commit { title })?;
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
        let tx = self.write()?;
        let ctx = Context {
            project: new,
            ..Context::default()
        };
        append(&tx, &ctx, &Event::ProjectLinked { from: old.into() })?;
        tx.commit()?;
        Ok(true)
    }

    /// Recalculates the state from the event log. Returns the number of events.
    pub fn rebuild(&mut self) -> Result<usize> {
        let tx = self.write()?;
        let count = rebuild(&tx)?;
        tx.commit()?;
        Ok(count)
    }

    /// Removes the text of an event, and of its corrections, from the database.
    pub fn purge(&mut self, id: i64) -> Result<usize> {
        let tx = self.write()?;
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
        tx.execute_batch("DROP TRIGGER event_no_update; DROP TRIGGER event_no_delete;")?;
        for (target, payload) in &targets {
            let mut event: Event = serde_json::from_str(payload)?;
            event.redact();
            tx.execute(
                "UPDATE event SET payload = ?2, paths = '[]' WHERE id = ?1",
                params![target, serde_json::to_string(&event)?],
            )?;
        }
        tx.execute_batch(GUARD)?;
        rebuild(&tx)?;
        tx.commit()?;
        // Search segments and free pages can still hold the old text.
        self.db
            .execute_batch("INSERT INTO entry_text(entry_text) VALUES ('optimize'); VACUUM;")?;
        let busy: i64 = self
            .db
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
        ensure!(
            busy == 0,
            "the text is removed, but another program is reading the database, so a copy may \
             remain on disk. Close it and run the purge again"
        );
        Ok(targets.len())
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

fn append(tx: &Connection, ctx: &Context, event: &Event) -> Result<i64> {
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
    check_target(tx, &project, event)?;
    let mut event = event.clone();
    event.hide_secrets();
    let paths: Vec<String> = ctx.paths.iter().map(|path| secret::hide(path)).collect();
    tx.prepare_cached(
        "INSERT INTO event (at, recorded_at, project, session, commit_sha, paths, kind, payload)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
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
    ])?;
    let id = tx.last_insert_rowid();
    apply(tx, id)?;
    Ok(id)
}

/// SQLite doesn't wait for a lock while it switches a new database to WAL, so this does.
fn use_wal(db: &Connection) -> Result<()> {
    let started = Instant::now();
    loop {
        match db.pragma_update(None, "journal_mode", "WAL") {
            Err(e)
                if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && started.elapsed() < Duration::from_secs(10) =>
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

fn current_key(db: &Connection, project: &str) -> Result<String> {
    let key: Option<String> = db
        .prepare_cached("SELECT new_key FROM project_link WHERE old_key = ?1")?
        .query_row([project], |r| r.get(0))
        .optional()?;
    Ok(key.unwrap_or_else(|| project.to_owned()))
}

/// Refuses an event that refers to something it can't change.
fn check_target(db: &Connection, project: &str, event: &Event) -> Result<()> {
    let target = match event {
        Event::Decision {
            replaces: Some(id), ..
        } => *id,
        Event::Correction { target, .. } => *target,
        _ => return Ok(()),
    };
    let found: Option<(String, String, Option<String>, Option<i64>)> = db
        .query_row(
            "SELECT project, kind, note_type, replaced_by FROM entry WHERE id = ?1",
            [target],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((owner, kind, note_type, replaced_by)) = found else {
        bail!("there is no decision or note #{target}");
    };
    ensure!(owner == project, "#{target} belongs to {owner}");
    match event {
        Event::Decision { .. } => {
            ensure!(kind == "decision", "#{target} is a {kind}, not a decision");
            if let Some(newer) = replaced_by {
                bail!("#{target} was already replaced by #{newer}. Replace #{newer} instead");
            }
        }
        Event::Correction {
            change: Change::ReplacedBy { by },
            ..
        } => {
            ensure!(kind == "decision", "#{target} is a {kind}, not a decision");
            if let Some(newer) = replaced_by {
                bail!("#{target} was already replaced by #{newer}");
            }
            let valid = db
                .prepare(
                    "SELECT 1 FROM entry WHERE id = ?1 AND id <> ?2 AND project = ?3
                     AND kind = 'decision' AND status = 'in force'",
                )?
                .exists(params![by, target, project])?;
            ensure!(
                valid,
                "#{by} is not another decision in force in this project"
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
            kind == "decision" || kind == "note",
            "#{target} is a {kind}, which can't be corrected"
        ),
    }
    Ok(())
}

fn rebuild(tx: &Connection) -> Result<usize> {
    tx.execute_batch(
        "DELETE FROM entry; DELETE FROM session; DELETE FROM project_link; DELETE FROM entry_text;",
    )?;
    let ids: Vec<i64> = tx
        .prepare("SELECT id FROM event ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in &ids {
        apply(tx, *id).with_context(|| format!("could not apply event #{id}"))?;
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
        }
        Event::SessionSummary { summary } => {
            tx.execute(
                "INSERT INTO session (id, project, started_at, summary) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET summary = excluded.summary",
                params![row.session, row.project, row.at, summary],
            )?;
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

fn replace(tx: &Connection, old: i64, new: i64) -> Result<()> {
    tx.execute(
        "UPDATE entry SET status = 'replaced', replaced_by = ?2 WHERE id = ?1",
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
