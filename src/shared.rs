//! The repo database: a project's memory that is committed with its code.
//!
//! `aidb.db` is tracked by git and holds what people and agents wrote. `local.db` holds the rest
//! and a copy of those events, with the state worked out from both. It can be deleted: only the
//! start and end times of sessions are then lost.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, ensure};
use rusqlite::{Connection, MAIN_DB, OpenFlags, OptionalExtension, Params, Transaction, params};
use serde::Serialize;
use serde_json::Value;

use crate::event::{Change, Context, Event};
use crate::paths;
use crate::project::{self, Project};
use crate::secret;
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
/// How the name of a file starts that is about to replace the committed one. The number of the
/// process and `.new` follow. It is one of the files that git ignores with the local one.
const UNSAVED: &str = "local.db-";
/// Where a payload names another event.
const LINKS: [&str; 3] = ["/replaces", "/target", "/change/by"];
/// The setting of git that names the program which merges the committed file. `.gitattributes`
/// refers to it, and every clone needs its own.
const DRIVER: &str = "merge.aidb.driver";
const DRIVER_COMMAND: &str = "aidb merge %O %A %B";

/// The committed file that a store writes to.
pub(crate) struct Repo {
    file: PathBuf,
    /// The key of the project.
    project: String,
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
    // Before the local file is made.
    Committed::read(&file)?;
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
    let repo = Repo {
        file: file.clone(),
        project: project.key.clone(),
        folders,
    };
    let mut store = Store::open_with(&local, Some(repo))?;
    if let Err(error) = set_driver(&mut store, dir) {
        eprintln!("aidb: git can't merge the repo database yet: {error:#}");
    }
    refresh(&mut store, &file, &project.key)?;
    // Nobody asked for this one, so it doesn't wait long. The next use tries again.
    if !scrub(&store, Duration::from_secs(1))? {
        eprintln!(
            "aidb: text that was purged can still be in {}, because another program is reading it",
            local.display()
        );
    }
    let commits_read: bool = store
        .db
        .query_row("SELECT commits_read FROM progress", [], |r| r.get(0))?;
    if !commits_read {
        // The mark comes last. When this stops halfway, the next use adds what is missing.
        store.append_commits(&project.key, &project::commits(dir)?)?;
        store
            .db
            .execute("UPDATE progress SET commits_read = 1", [])?;
    }
    Ok(store)
}

/// Tells git how to merge the committed file, unless it knows a way.
fn set_driver(store: &mut Store, dir: &Path) -> Result<()> {
    if project::git(dir, &["config", "--get", DRIVER]).is_some()
        || project::git(dir, &["rev-parse", "--git-dir"]).is_none()
    {
        return Ok(());
    }
    // One session at a time, because git refuses a second writer.
    let _lock = store::write(&mut store.db)?;
    git_config(dir, &[DRIVER, DRIVER_COMMAND])
}

/// Takes out what `set_driver` did. Gives whether there was something.
pub(crate) fn unset_driver(dir: &Path) -> Result<bool> {
    // A value that somebody else wrote stays.
    let there = project::git(dir, &["config", "--local", "--get", DRIVER])
        .is_some_and(|value| value.trim() == DRIVER_COMMAND);
    if there {
        git_config(dir, &["--unset-all", DRIVER])?;
    }
    Ok(there)
}

/// Changes the settings of the repository.
fn git_config(dir: &Path, args: &[&str]) -> Result<()> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["config", "--local"])
        .args(args)
        .output()
        .context("could not run git")?;
    ensure!(
        out.status.success(),
        "could not change {DRIVER} in the git configuration: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(())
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
    let path = folder.join("aidb.db");
    if path.exists() {
        Committed::read(&path)?;
        return Ok(());
    }
    let (bytes, db) = (None, empty()?);
    Committed { path, bytes, db }.save()
}

/// A committed file without events, in memory.
fn empty() -> Result<Connection> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(SCHEMA)?;
    db.execute_batch(GUARD)?;
    db.pragma_update(None, "user_version", VERSION)?;
    mark(&db, COMMITTED_FILE)?;
    Ok(db)
}

/// Writes the events of both versions of a committed file over `ours`. Nothing depends on which
/// one is `ours`, so that all clones end up with the same file.
pub fn merge(base: &Path, ours: &Path, theirs: &Path) -> Result<()> {
    // Events are never deleted, so the version that both come from adds nothing. It is empty when
    // each side made its own file.
    let base_size = std::fs::metadata(base)
        .with_context(|| format!("could not read {}", base.display()))?
        .len();
    if base_size > 0 {
        Committed::read(base)?.check_pages()?;
    }
    let mut ours = Committed::read(ours)?;
    let theirs = Committed::read(theirs)?;
    let mut events = BTreeMap::new();
    for side in [&ours, &theirs] {
        side.check_pages()?;
        let mut rows = side.db.prepare(
            "SELECT id, seq, purged, recorded_at, at, session, commit_sha, paths, kind, payload
             FROM event",
        )?;
        let mut rows = rows.query([])?;
        while let Some(row) = rows.next()? {
            let (id, seq): (String, i64) = (row.get(0)?, row.get(1)?);
            // The smallest of these is the version that stays.
            let version = (
                !row.get::<_, bool>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, String>(9)?,
            );
            match events.entry(id) {
                Entry::Vacant(new) => {
                    new.insert((seq, version));
                }
                Entry::Occupied(mut known) => {
                    let known = known.get_mut();
                    // With the lower number of the two, an event still comes after those that it
                    // names, also when only one side has it.
                    known.0 = known.0.min(seq);
                    if version < known.1 {
                        known.1 = version;
                    }
                }
            }
        }
    }
    // A new file, because the pages of the old ones can hold text that is purged.
    let merged = empty()?;
    for (id, (seq, version)) in events {
        let (kept, recorded_at, at, session, commit, paths, kind, payload) = version;
        merged.execute(
            "INSERT INTO event (id, seq, at, recorded_at, session, commit_sha, paths, kind,
                                payload, purged)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                seq,
                at,
                recorded_at,
                session,
                commit,
                paths,
                kind,
                payload,
                !kept
            ],
        )?;
    }
    // One side can have corrected what the other one purged.
    redact(&merged, None)?;
    ours.db = merged;
    ours.save()
}

/// Refuses a committed file in the checkout that can't be used.
pub(crate) fn check(dir: &Path) -> Result<()> {
    let file = project::top(dir).join(FOLDER).join("aidb.db");
    if file.exists() {
        Committed::read(&file)?;
    }
    Ok(())
}

/// An event that somebody wrote, as the per-user database has it.
pub(crate) struct Original {
    row: i64,
    at: String,
    recorded_at: String,
    session: Option<String>,
    commit: Option<String>,
    paths: Vec<String>,
    event: Event,
    /// The id that comes from what the event says, if it has one.
    derived: Option<String>,
}

/// The authored events that the project of `dir` has in the per-user database at `db`, oldest
/// first. Changes nothing there.
pub(crate) fn history(db: &Path, dir: &Path) -> Result<Vec<Original>> {
    if !db.exists() {
        return Ok(Vec::new());
    }
    let read = || format!("could not read {}", db.display());
    let source =
        Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).with_context(read)?;
    source.busy_timeout(store::PATIENCE)?;
    ensure!(
        !is_marked(&source).with_context(read)?,
        "{} belongs to a repo database, so it can't be the per-user one",
        db.display()
    );
    let version: i64 = source.pragma_query_value(None, "user_version", |r| r.get(0))?;
    ensure!(
        version <= store::SCHEMA_VERSION,
        "the database has version {version}, which needs a newer aidb"
    );
    if version == 0 {
        return Ok(Vec::new());
    }
    let project = Project::find(dir)?;
    // One view of the database, also when another session writes.
    let source = source.unchecked_transaction()?;
    let key = store::current_key(&source, &project.key)?;
    // The history under the path joins the project on its next use, so it belongs to it already.
    // Nothing is upgraded here, and before version 3 no event had an id of its own.
    let derived = if version < 3 { "NULL" } else { "derived_id" };
    let mut events = source.prepare(&format!(
        "SELECT id, at, recorded_at, session, commit_sha, paths, payload, {derived} FROM event e
         WHERE kind IN ('decision', 'note', 'correction', 'session_summary', 'session_ended',
                        'activity')
           AND coalesce((SELECT new_key FROM project_link WHERE old_key = e.project), e.project)
               IN (?1, ?2)
         ORDER BY id",
    ))?;
    let mut events = events.query([&key, &project.path])?;
    let mut originals = Vec::new();
    while let Some(row) = events.next()? {
        let id: i64 = row.get(0)?;
        let read = || format!("could not read event #{id} of {}", db.display());
        let paths = serde_json::from_str(&row.get::<_, String>(5)?).with_context(read)?;
        let event = match serde_json::from_str(&row.get::<_, String>(6)?).with_context(read)? {
            Event::SessionEnded { summary } if summary.trim().is_empty() => continue,
            // As `append` writes it: the times of a session stay local.
            Event::SessionEnded { summary } => Event::SessionSummary { summary },
            event => event,
        };
        originals.push(Original {
            row: id,
            at: row.get(1)?,
            recorded_at: row.get(2)?,
            session: row.get(3)?,
            commit: row.get(4)?,
            paths,
            event,
            derived: row.get(7)?,
        });
    }
    Ok(originals)
}

/// How many events of each sort were copied to a committed file.
#[derive(Default)]
pub(crate) struct Copied {
    pub decisions: usize,
    pub notes: usize,
    pub corrections: usize,
    pub summaries: usize,
    pub steps: usize,
    /// Those with a text that names the checkout or the home folder.
    pub local_path: usize,
}

/// Adds to the committed file the events that it doesn't have yet, in their order.
pub(crate) fn add(store: &mut Store, originals: Vec<Original>) -> Result<Copied> {
    let repo = store
        .repo
        .as_ref()
        .context("this project has no repo database")?;
    // The committed file is only written while this is held.
    let tx = store::write(&mut store.db)?;
    let mut file = Committed::read(&repo.file)?;
    let mut ids = HashMap::new();
    let mut copied = Copied::default();
    let mut added = false;
    for original in originals {
        let id = derived_id(&original)?;
        ids.insert(original.row, id.clone());
        if file
            .db
            .prepare("SELECT 1 FROM event WHERE id = ?1")?
            .exists([&id])?
        {
            continue;
        }
        let mut event = original.event;
        // The rules for secrets can be newer than the event.
        event.hide_secrets();
        // Purged in the per-user database: its copy must say so, or a merge
        // could prefer an older copy that still has the text.
        let mut gone = event.clone();
        gone.redact();
        let purged = gone == event;
        let payload = relink(&serde_json::to_string(&event)?, |link| {
            let target = link.as_i64().and_then(|row| ids.get(&row));
            Ok(target
                .context("it names an event that is not copied")?
                .as_str()
                .into())
        })
        .with_context(|| format!("could not copy event #{}", original.row))?;
        let paths: Vec<String> = original
            .paths
            .iter()
            .filter(|path| repo.publishes(path))
            .map(|path| secret::hide(path))
            .collect();
        // A session id that names a folder of this machine gets a stand-in.
        let session = original.session.map(|session| {
            if repo.folders_in(&session).next().is_some() {
                short_id(fingerprint(&session))
            } else {
                session
            }
        });
        insert(
            &file.db,
            params![
                id,
                original.at,
                original.recorded_at,
                session,
                original.commit,
                serde_json::to_string(&paths)?,
                event.kind(),
                payload,
                purged
            ],
        )?;
        added = true;
        match event {
            Event::Decision { .. } => copied.decisions += 1,
            Event::Note { .. } => copied.notes += 1,
            Event::Correction { .. } => copied.corrections += 1,
            Event::Activity(_) => copied.steps += 1,
            _ => copied.summaries += 1,
        }
        if event.any_text(|text| repo.mentions_folder(text)) {
            copied.local_path += 1;
        }
    }
    if added {
        // A new correction can be about an event that is purged here.
        redact(&file.db, None)?;
        file.save()?;
        copy(&tx, &file.db, &repo.project)?;
        tx.commit()?;
    }
    Ok(copied)
}

/// Puts an event at the end of the committed file. Gives its place. The values are the id, at,
/// recorded_at, session, commit_sha, paths, kind, payload and purged.
fn insert(committed: &Connection, values: impl Params) -> rusqlite::Result<i64> {
    committed.query_row(
        "INSERT INTO event (id, seq, at, recorded_at, session, commit_sha, paths, kind, payload,
                            purged)
         SELECT ?1, coalesce(max(seq), 0) + 1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9 FROM event
         RETURNING seq",
        values,
        |r| r.get(0),
    )
}

/// The committed file, in memory. SQLite never opens the file itself, because git can replace it
/// at any time: a journal of the old file would then be applied to the new one.
struct Committed {
    path: PathBuf,
    /// What the file held when it was read. Absent when there was none.
    bytes: Option<Vec<u8>>,
    db: Connection,
}

impl Committed {
    fn read(path: &Path) -> Result<Self> {
        let bytes = read_bytes(path)?;
        let mut data = bytes.clone();
        // Another program can have switched the file to WAL mode, which memory doesn't have.
        if let Some(mode @ [2, 2]) = data.get_mut(18..20) {
            mode.fill(1);
        }
        // SQLite answers "out of memory" to an empty image.
        ensure!(
            !data.is_empty(),
            "{} is not a repo database",
            path.display()
        );
        let mut db = Connection::open_in_memory()?;
        db.deserialize_read_exact(MAIN_DB, data.as_slice(), data.len(), false)
            .with_context(|| format!("could not read {}", path.display()))?;
        let version: i64 = db
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .with_context(|| format!("could not read {}", path.display()))?;
        ensure!(
            marked(&db)? == COMMITTED_FILE,
            "{} is not a repo database",
            path.display()
        );
        ensure!(
            version == VERSION,
            "{} has version {version}, which needs a newer aidb",
            path.display()
        );
        Ok(Self {
            path: path.to_owned(),
            bytes: Some(bytes),
            db,
        })
    }

    /// Refuses a damaged file, which could otherwise pass for one with fewer events.
    fn check_pages(&self) -> Result<()> {
        let found: String = self
            .db
            .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
            .with_context(|| format!("could not read {}", self.path.display()))?;
        ensure!(found == "ok", "{} is damaged: {found}", self.path.display());
        Ok(())
    }

    /// Puts what is in memory in the place of the file, in one step. Nothing is left halfway when
    /// this stops. Only one session at a time does this, because it holds the lock of the local
    /// file. A merge doesn't: git gives it a copy, and a change in between is refused below.
    fn save(&mut self) -> Result<()> {
        let (path, old) = (&self.path, &self.bytes);
        // Next to it, because a file can't be renamed to another disk.
        let new = path.with_file_name(format!("{UNSAVED}{}.new", std::process::id()));
        let mut write = || -> Result<Vec<u8>> {
            let data = self.db.serialize(MAIN_DB)?.to_vec();
            let mut file = File::create(&new)?;
            file.write_all(&data)?;
            if cfg!(unix)
                && let Ok(there) = path.metadata()
            {
                file.set_permissions(there.permissions())?;
            }
            file.sync_all()?;
            drop(file);
            patiently(|| {
                // shortcut: git can still change it between this look and the next line, and that
                // change is then overwritten. No system call compares and renames at once.
                let same = match old {
                    Some(old) => read_bytes(path).is_ok_and(|now| now == *old),
                    None => !path.exists(),
                };
                if !same {
                    return Err(io::Error::other(
                        "another program changed it in the meantime. Nothing was saved, so try \
                         again",
                    ));
                }
                std::fs::rename(&new, path)
            })?;
            Ok(data)
        };
        match write() {
            Ok(data) => self.bytes = Some(data),
            Err(error) => {
                let _ = std::fs::remove_file(&new);
                return Err(error.context(format!("could not write {}", path.display())));
            }
        }
        // On Unix, the new name is only safe from a power cut once the folder is saved, which not
        // every disk can do.
        if cfg!(unix)
            && let Some(folder) = path.parent()
        {
            let _ = File::open(folder).and_then(|folder| folder.sync_all());
        }
        Ok(())
    }
}

/// The bytes of the committed file. Refuses when a program stopped while it changed the file, or
/// is changing it now.
fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    let bytes = patiently(|| std::fs::read(path))
        .with_context(|| format!("could not read {}", path.display()))?;
    for kind in ["journal", "wal"] {
        // Git merges copies with other names.
        let mut journal = path.as_os_str().to_owned();
        journal.push(format!("-{kind}"));
        let journal = PathBuf::from(journal);
        // SQLite empties a journal, or writes zeros at its start, when it is done with it.
        let in_use = match std::fs::read(&journal) {
            Ok(old) => old.first().is_some_and(|b| *b != 0),
            Err(e) => e.kind() != io::ErrorKind::NotFound,
        };
        ensure!(
            !in_use,
            "{journal} belongs to a program that is changing {file}, or that stopped halfway. If \
             none is running and git has changed the file since, delete the journal. If git has \
             not, open the file once with that program, such as sqlite3, which repairs it. If you \
             don't know, delete the journal and take the file from git, which loses the events \
             that are not in a commit",
            journal = journal.display(),
            file = path.display()
        );
    }
    Ok(bytes)
}

/// Windows refuses to read or replace a file while some programs have it open, such as git or a
/// virus scanner, so this tries again for a while.
fn patiently<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    /// Access denied, and a sharing or lock violation.
    const IN_USE: [i32; 3] = [5, 32, 33];
    let started = Instant::now();
    loop {
        match action() {
            Err(e)
                if cfg!(windows)
                    && e.raw_os_error().is_some_and(|code| IN_USE.contains(&code))
                    && started.elapsed() < store::PATIENCE =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            done => return done,
        }
    }
}

/// Removes files that a session wrote and didn't get to rename. They can hold text that is purged
/// by now.
fn remove_unsaved(file: &Path) -> Result<()> {
    let folder = file.parent().context("the file is in no folder")?;
    for other in std::fs::read_dir(folder)? {
        let other = other?;
        let name = other.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(UNSAVED) && name.ends_with(".new") {
            patiently(|| std::fs::remove_file(other.path()))
                .with_context(|| format!("could not remove {}", other.path().display()))?;
        }
    }
    Ok(())
}

/// Brings the local file up to date with the committed one: after git changed it, when the last
/// use stopped between writing the two, and when the project got another key.
fn refresh(store: &mut Store, file: &Path, project: &str) -> Result<()> {
    // Another session writes the committed file only while it holds this lock.
    let tx = store::write(&mut store.db)?;
    remove_unsaved(file)?;
    let mut committed = Committed::read(file)?;
    let moved = tx
        .prepare("SELECT 1 FROM event WHERE project <> ?1")?
        .exists([project])?;
    if known(&tx)? != Some(content(&committed.db)?) || moved {
        // Git can bring a correction of something that was purged here, or the other way round.
        if redact(&committed.db, None)? > 0 {
            committed.save()?;
        }
        copy(&tx, &committed.db, project)?;
        tx.commit()?;
    }
    Ok(())
}

/// A hash of all that the committed file says. A newer Rust may give another one, which only
/// costs a refresh.
fn content(committed: &Connection) -> Result<i64> {
    let mut hasher = DefaultHasher::new();
    let mut events = committed.prepare(
        "SELECT json_array(id, seq, at, recorded_at, session, commit_sha, paths, kind, payload,
                           purged)
         FROM event ORDER BY seq, id",
    )?;
    let mut events = events.query([])?;
    while let Some(row) = events.next()? {
        row.get_ref(0)?.as_str()?.hash(&mut hasher);
    }
    Ok(hasher.finish().cast_signed())
}

/// The content of the committed file that the local one was made from.
fn known(local: &Connection) -> rusqlite::Result<Option<i64>> {
    local.query_row("SELECT content FROM progress", [], |r| r.get(0))
}

/// Puts the committed events in the local file, in place of those that it has.
fn copy(tx: &Transaction, committed: &Connection, project: &str) -> Result<()> {
    // An event keeps its row number, because another session can be about to use it.
    let rows: HashMap<String, i64> = tx
        .prepare("SELECT id, event FROM stable_id WHERE seq IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute_batch(UNGUARD)?;
    tx.execute_batch(
        "DELETE FROM event WHERE id IN (SELECT event FROM stable_id WHERE seq IS NOT NULL);
         DELETE FROM stable_id WHERE seq IS NOT NULL;",
    )?;
    tx.execute("UPDATE event SET project = ?1", [project])?;
    // Their turn comes after the local events, so a rebuild replays them in this order.
    let mut events = committed.prepare(
        "SELECT id, seq, at, recorded_at, session, commit_sha, paths, kind, payload
         FROM event ORDER BY seq, id",
    )?;
    let mut events = events.query([])?;
    while let Some(row) = events.next()? {
        let id: String = row.get(0)?;
        // An event that is not in the file becomes number 0, which changes nothing.
        let payload = relink(&row.get::<_, String>(8)?, |link| {
            let target = find(tx, link.as_str().unwrap_or_default())?;
            Ok(target.unwrap_or(0).into())
        })
        .with_context(|| format!("could not read event #{id}"))?;
        tx.prepare_cached(
            "INSERT INTO event (id, project, at, recorded_at, session, commit_sha, paths, kind,
                                payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute(params![
            rows.get(&id),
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
        remember(tx, tx.last_insert_rowid(), &id, Some(row.get(1)?))?;
    }
    tx.execute_batch(GUARD)?;
    store::rebuild(tx, true)?;
    let purged = committed
        .prepare("SELECT 1 FROM event WHERE purged = 1")?
        .exists([])?;
    tx.execute(
        "UPDATE progress SET content = ?1, to_scrub = iif(?2, ?1, to_scrub)",
        params![content(committed)?, purged],
    )?;
    Ok(())
}

/// Removes the text of `target` from the committed events, and that of every correction of a
/// purged event. Returns how many events changed.
fn redact(committed: &Connection, target: Option<&str>) -> Result<usize> {
    let events: Vec<(String, String)> = committed
        .prepare(
            "SELECT id, payload FROM event WHERE id = ?1
             OR (kind = 'correction' AND purged = 0 AND json_extract(payload, '$.target') IN
                 (SELECT id FROM event WHERE purged = 1 OR id = ?1))",
        )?
        .query_map([target], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if events.is_empty() {
        return Ok(0);
    }
    committed.execute_batch(UNGUARD)?;
    for (id, payload) in &events {
        let payload =
            without_text(payload).with_context(|| format!("could not read event #{id}"))?;
        committed.execute(
            "UPDATE event SET payload = ?2, paths = '[]', purged = 1 WHERE id = ?1",
            [id, &payload],
        )?;
    }
    committed.execute_batch(GUARD)?;
    // Parts of pages that are not in use can still hold the old text.
    committed.execute_batch("VACUUM")?;
    Ok(events.len())
}

/// The payload of a committed event with its text removed and its links kept.
fn without_text(payload: &str) -> Result<String> {
    // The links are ids there, and row numbers in an `Event`.
    let mut event: Event = serde_json::from_str(&relink(payload, |_| Ok(0.into()))?)?;
    event.redact();
    let old: Value = serde_json::from_str(payload)?;
    let mut new = serde_json::to_value(event)?;
    for place in LINKS {
        if let (Some(new), Some(old)) = (new.pointer_mut(place), old.pointer(place)) {
            *new = old.clone();
        }
    }
    Ok(new.to_string())
}

/// Removes what is left on disk of purged text in the local file. Gives false when another
/// program is still in the way after `patience`.
pub(crate) fn scrub(store: &Store, patience: Duration) -> Result<bool> {
    let purge: Option<i64> = store
        .db
        .query_row("SELECT to_scrub FROM progress", [], |r| r.get(0))?;
    if purge.is_none() {
        return Ok(true);
    }
    store.db.busy_timeout(patience)?;
    let done = store.scrub()?;
    store.db.busy_timeout(store::PATIENCE)?;
    if done {
        // Another session can have read a newer purge since.
        store.db.execute(
            "UPDATE progress SET to_scrub = NULL WHERE to_scrub = ?1",
            [purge],
        )?;
    }
    Ok(done)
}

impl Repo {
    /// Adds an event to the local file, and to the committed one when somebody wrote it. There its
    /// id is `derived`, or a random one.
    pub(crate) fn append(
        &self,
        tx: &Transaction,
        ctx: &Context,
        event: &Event,
        derived: Option<&str>,
    ) -> Result<i64> {
        // Changing it would part the session's events from each other.
        ensure!(
            ctx.session.as_ref().is_none_or(|id| !self.names_folder(id)),
            "the session id holds a folder of this machine, which must not be committed"
        );
        match event {
            Event::SessionEnded { summary } if !summary.trim().is_empty() => {
                let (summary, none) = (summary.clone(), String::new());
                self.append(tx, ctx, &Event::SessionEnded { summary: none }, None)?;
                self.append(tx, ctx, &Event::SessionSummary { summary }, None)
            }
            Event::SessionStarted
            | Event::SessionEnded { .. }
            | Event::Commit { .. }
            | Event::ProjectLinked { .. } => {
                let row = store::insert_event(tx, ctx, event, true, None)?;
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
            | Event::SessionSummary { .. }
            | Event::Activity(_) => {
                // Files outside the project only mean something on this machine.
                let mut ctx = ctx.clone();
                // A prefix, as in @/home/me, can make a local folder look like a path inside.
                ctx.paths.retain(|path| self.publishes(path));
                let row = store::insert_event(tx, &ctx, event, true, None)?;
                self.publish(tx, row, event, derived)?;
                Ok(row)
            }
        }
    }

    /// Copies an event of the local file to the committed one, which is saved first: what is only
    /// there is found by the next `refresh`.
    fn publish(
        &self,
        tx: &Transaction,
        row: i64,
        event: &Event,
        derived: Option<&str>,
    ) -> Result<()> {
        let id = match derived {
            Some(id) => id.to_owned(),
            None => random_id(tx)?,
        };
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
        let mut file = Committed::read(&self.file)?;
        let committed = &file.db;
        // The local file would otherwise pass for a copy of what git put there, and the event
        // can name one that is gone.
        ensure!(
            known(tx)? == Some(content(committed)?),
            "{} was changed by another program in the meantime, so nothing was recorded. Try again",
            self.file.display()
        );
        let mut purged = false;
        if let Event::Correction {
            target,
            change,
            reason,
        } = event
        {
            let target = name(tx, *target)?;
            purged =
                committed.query_row("SELECT purged FROM event WHERE id = ?1", [&target], |r| {
                    r.get(0)
                })?;
            // Text about it would be removed again by the next refresh.
            ensure!(
                !purged || (!matches!(change, Change::Amend { .. }) && reason.trim().is_empty()),
                "the text of #{target} was purged, so it can't be amended, and a correction of it \
                 must have an empty reason"
            );
        }
        let seq = insert(
            committed,
            params![
                id,
                at,
                recorded_at,
                session,
                commit,
                paths,
                kind,
                payload,
                purged
            ],
        )?;
        let now = content(committed)?;
        file.save()?;
        tx.execute("UPDATE progress SET content = ?1", [now])?;
        remember(tx, row, &id, Some(seq))
    }

    /// Removes the text of an event and of its corrections from both files. The local one needs
    /// a `scrub` after this.
    pub(crate) fn purge(&self, tx: &Transaction, row: i64) -> Result<usize> {
        let (id, kind, seq): (String, String, Option<i64>) = tx
            .query_row(
                "SELECT s.id, e.kind, s.seq FROM stable_id s JOIN event e ON e.id = s.event
                 WHERE s.event = ?1",
                [row],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .with_context(|| format!("there is no event #{row}"))?;
        ensure!(
            kind != "commit",
            "#{id} is a commit. Its text is in git, where aidb would read it again, so only \
             rewriting the git history removes it"
        );
        ensure!(seq.is_some(), "#{id} has no text to purge");
        let mut committed = Committed::read(&self.file)?;
        let there = committed
            .db
            .prepare("SELECT 1 FROM event WHERE id = ?1")?
            .exists([&id])?;
        ensure!(
            there,
            "there is no event #{id} in {} any more",
            self.file.display()
        );
        let count = redact(&committed.db, Some(&id))?;
        committed.save()?;
        copy(tx, &committed.db, &self.project)?;
        Ok(count)
    }

    /// Whether a file path of an event can be committed.
    fn publishes(&self, path: &str) -> bool {
        paths::is_inside(path) && !self.mentions_folder(path)
    }

    /// Whether text names the checkout or the home folder, which others will read then.
    pub(crate) fn mentions_folder(&self, text: &str) -> bool {
        // A folder of one name, such as /app, is also a part of other paths.
        self.folders_in(text)
            .any(|folder| folder.trim_start_matches('/').contains('/'))
    }

    /// Whether a session id can't be committed.
    pub(crate) fn names_folder(&self, text: &str) -> bool {
        self.folders_in(text).next().is_some()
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
    for place in LINKS {
        if let Some(old) = payload.pointer_mut(place).filter(|old| !old.is_null()) {
            *old = link(old)?;
        }
    }
    Ok(payload.to_string())
}

fn random_id(db: &Connection) -> Result<String> {
    let random: i64 = db.query_row("SELECT random()", [], |r| r.get(0))?;
    Ok(short_id(random.cast_unsigned()))
}

/// The id of a copied event. It comes from what a purge doesn't change, so that every copy of
/// one event has the same id.
fn derived_id(original: &Original) -> Result<String> {
    if let Some(id) = &original.derived {
        return Ok(id.clone());
    }
    let parts = (
        original.row,
        &original.at,
        &original.recorded_at,
        &original.session,
        &original.commit,
    );
    derived(&parts)
}

/// An id that comes from what it is given, the same in every version of aidb.
pub(crate) fn derived(parts: &impl Serialize) -> Result<String> {
    Ok(short_id(fingerprint(&serde_json::to_string(parts)?)))
}

/// FNV-1a. Not the hasher of the standard library, because every version of aidb must give the
/// same answer.
fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Eight letters and digits. The first is a letter, so that an id never reads as a number.
fn short_id(mut number: u64) -> String {
    const SIGNS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut id = String::new();
    for choices in [26, 36, 36, 36, 36, 36, 36, 36] {
        id.push(char::from(SIGNS[(number % choices) as usize]));
        number /= choices;
    }
    id
}

fn remember(db: &Connection, row: i64, id: &str, seq: Option<i64>) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO stable_id (event, id, seq, turn)
         SELECT ?1, ?2, ?3, coalesce(max(turn), 0) + 1 FROM stable_id",
    )?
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
