//! The repo database: a project's memory that is committed with its code.
//!
//! The event files in `events/` are tracked by git and hold what people and agents wrote, one
//! event per line of JSON. aidb adds to a file until git has it in a commit and then starts
//! another, so branches only add files and git merges them by itself. `format` holds the version
//! of the event files, and marks a repo database.
//!
//! `local.db` holds the rest and a copy of those events, with the state worked out from both. It
//! can be deleted: only the start and end times of sessions are then lost.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher as _};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::event::{Change, Context, Event};
use crate::paths;
use crate::project::{self, Project};
use crate::secret;
use crate::store::{self, GUARD, Store, UNGUARD};

const FOLDER: &str = ".work/aidb";
/// The version of the event files in a new repo database.
const PLAIN: u32 = 1;
/// Their version once they hold a requirement or a capability, which aidb 0.4.0 can't read. It is
/// set with the first of these and not before, so that a repository without specs stays readable
/// there.
const WITH_SPECS: u32 = 2;
pub(crate) const LOCAL: &str = include_str!("local.sql");
/// What version 4 of the schema added to the local file, after specs.sql.
pub(crate) const LOCAL_SPECS: &str = include_str!("local_specs.sql");
/// SQLite's application_id of the local file, so that it is not taken for a per-user database,
/// which has none.
pub(crate) const LOCAL_FILE: i64 = 0x6169_646c;
/// How much of a commit's sha is its id. Longer than the random ids, so they never meet.
const COMMIT_ID: usize = 12;
/// How the name of a file starts that is about to replace a committed one. The number of the
/// process and `.new` follow. It is one of the files that git ignores with the local one.
const UNSAVED: &str = "local.db-";
/// Where a payload names another event.
const LINKS: [&str; 4] = ["/replaces", "/follows", "/target", "/change/by"];

/// The checkout whose event files a store writes.
pub(crate) struct Repo {
    /// The top folder of the checkout.
    top: PathBuf,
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
    let top = project::top(dir);
    // Before the local file is made.
    check_format(&top)?;
    let project = Project::find(dir)?;
    let full = std::fs::canonicalize(&top).unwrap_or_default();
    let mut folders = vec![top.clone(), full, PathBuf::from(&project.path)];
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
        top: top.clone(),
        project: project.key.clone(),
        folders,
    };
    let mut store = Store::open_with(&local, Some(repo))?;
    refresh(&mut store, &top, &project.key)?;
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

pub(crate) fn mark(db: &Connection) -> rusqlite::Result<()> {
    db.pragma_update(None, "application_id", LOCAL_FILE)
}

/// Whether this is the local file of a repo database.
pub(crate) fn is_marked(db: &Connection) -> rusqlite::Result<bool> {
    let mark: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
    Ok(mark == LOCAL_FILE)
}

/// Where the repo database of a checkout is.
fn folder(top: &Path) -> PathBuf {
    // Going through the components gives one kind of slash on Windows.
    top.join(FOLDER).components().collect()
}

/// The local file of the project in `dir`, when the checkout has a repo database.
pub fn local_path(dir: &Path) -> Option<PathBuf> {
    let folder = folder(&project::top(dir));
    folder
        .join("format")
        .is_file()
        .then(|| folder.join("local.db"))
}

/// Makes an empty repo database in the checkout, or keeps the one that is there.
pub fn create(dir: &Path) -> Result<()> {
    let top = project::top(dir);
    let format = folder(&top).join("format");
    if format.exists() {
        return check_format(&top).map(drop);
    }
    replace_file(&top, &format, None, format!("{PLAIN}\n").as_bytes())
}

/// Writes the events of all event files once, in replay order, to a new file and removes the
/// others. Stages that and commits nothing. Gives what to tell the user.
pub fn compact(db: &Path, dir: &Path) -> Result<String> {
    // Before anything is opened: `open` would use the per-user database.
    ensure!(
        local_path(dir).is_some(),
        "this project has no repo database, so it has no event files to compact"
    );
    let mut store = open(db, dir)?;
    let top = project::top(dir);
    // The event files are only written while this is held.
    let tx = store::write(&mut store.db)?;
    check_default_branch(&top)?;
    check_committed(&top)?;
    let mut log = Log::read(&top)?;
    // Purged events stay purged.
    log.redact(None)?;
    let order = log.replay();
    let new: Vec<u8> = order
        .iter()
        .flat_map(|line| line.text.bytes().chain(*b"\n"))
        .collect();
    if log.saved.is_empty() || log.saved.values().eq([&new]) {
        return Ok("Nothing to compact".to_owned());
    }
    let name = format!("{}.jsonl", random_id(&tx)?);
    // Events that name each other in a circle, which only an edit by hand can make, can replay in
    // another order from one file.
    let one = Log::parse(&top, BTreeMap::from([(name.clone(), new.clone())]))?;
    ensure!(
        one.replay()
            .iter()
            .map(|line| &line.id)
            .eq(order.iter().map(|line| &line.id)),
        "one file would show another history, because some events name each other in a circle, so \
         nothing was changed"
    );
    // An ignore rule that was added later would leave the new file out of the commit.
    ensure!(
        project::git(&top, &["check-ignore", &format!("{FOLDER}/events/{name}")]).is_none(),
        "git ignores new files in {FOLDER}/events, so nothing was changed. git check-ignore -v \
         {FOLDER}/events/{name} shows the rule"
    );
    let events = folder(&top).join("events");
    // The new file comes first: a stop after it only leaves events twice.
    replace_file(&top, &events.join(&name), None, &new)?;
    for (old_name, old) in &log.saved {
        let path = events.join(old_name);
        patiently(|| {
            // What another program changed since it was read stays.
            if std::fs::read(&path)? != *old {
                return Err(io::Error::other(
                    "another program changed it in the meantime, so it is left as it is",
                ));
            }
            std::fs::remove_file(&path)
        })
        .with_context(|| {
            format!(
                "could not remove {}. {FOLDER}/events/{name} is already written. To undo, delete \
                 it, copy aside what another program changed, and run git checkout -- \
                 {FOLDER}/events",
                path.display()
            )
        })?;
    }
    // Otherwise `git commit -a` would take the removals without the new file.
    let out = Command::new("git")
        .arg("-C")
        .arg(&top)
        .args(["add", "-A", "--", &format!("{FOLDER}/events")])
        .output()
        .context("could not run git")?;
    ensure!(
        out.status.success(),
        "the event files are compacted, but git add failed, so run git add -A {FOLDER}/events \
         before you commit: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(format!(
        "Wrote {} events to {FOLDER}/events/{name}, removed {} other files and staged this. Commit \
         it to share it",
        order.len(),
        log.saved.len()
    ))
}

/// Refuses unless the default branch is checked out: the one that `origin/HEAD` names, otherwise
/// `main`, otherwise `master`.
fn check_default_branch(top: &Path) -> Result<()> {
    const REMOTE: &str = "refs/remotes/origin/";
    let named = project::git(top, &["symbolic-ref", "--quiet", &format!("{REMOTE}HEAD")])
        .and_then(|head| head.strip_prefix(REMOTE).map(str::to_owned));
    let default = named.unwrap_or_else(|| {
        let main = ["rev-parse", "--verify", "--quiet", "refs/heads/main"];
        let name = if project::git(top, &main).is_some() {
            "main"
        } else {
            "master"
        };
        name.to_owned()
    });
    // Nothing when `HEAD` is detached.
    let current = project::git(top, &["symbolic-ref", "--quiet", "HEAD"]);
    ensure!(
        current == Some(format!("refs/heads/{default}")),
        "compact only works on the default branch, which here is {default}"
    );
    Ok(())
}

/// Refuses while git doesn't have every event file as it is, because compact removes them.
fn check_committed(top: &Path) -> Result<()> {
    let out = Command::new("git")
        .arg("-C")
        .arg(top)
        // An ignored file is in no commit either.
        .args([
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored",
        ])
        .args(["--", &format!("{FOLDER}/events")])
        .output()
        .context("could not run git")?;
    ensure!(
        out.status.success(),
        "git status failed: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    ensure!(
        out.stdout.is_empty(),
        "commit the event files first. These are not committed:\n{}",
        String::from_utf8_lossy(&out.stdout).trim_end()
    );
    Ok(())
}

/// The version of the event files. Refuses one that this aidb doesn't know.
fn check_format(top: &Path) -> Result<u32> {
    let path = folder(top).join("format");
    let bytes = patiently(|| std::fs::read(&path))
        .with_context(|| format!("could not read {}", path.display()))?;
    match String::from_utf8_lossy(&bytes).trim().parse() {
        Ok(known @ PLAIN..=WITH_SPECS) => Ok(known),
        Ok(newer) if newer > WITH_SPECS => bail!(
            "{} has version {newer}, which needs a newer aidb",
            path.display()
        ),
        _ => bail!("{} holds no version of a repo database", path.display()),
    }
}

/// Refuses a repo database in the checkout that can't be used.
pub(crate) fn check(dir: &Path) -> Result<()> {
    let top = project::top(dir);
    if folder(&top).join("format").exists() {
        check_format(&top)?;
    }
    Log::parse(&top, read_files(&top)?)?;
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
                        'activity', 'requirement', 'capability')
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

/// How many events of each sort were copied to an event file.
#[derive(Default)]
pub(crate) struct Copied {
    pub decisions: usize,
    pub notes: usize,
    pub corrections: usize,
    pub summaries: usize,
    pub steps: usize,
    /// Versions of requirements and capabilities.
    pub specs: usize,
    /// Those with a text that names the checkout or the home folder.
    pub local_path: usize,
}

/// Adds the events that no event file has yet, in their order.
pub(crate) fn add(store: &mut Store, originals: Vec<Original>) -> Result<Copied> {
    let repo = store
        .repo
        .as_ref()
        .context("this project has no repo database")?;
    // The event files are only written while this is held.
    let tx = store::write(&mut store.db)?;
    let mut log = Log::read(&repo.top)?;
    let mut there: HashSet<String> = log.versions().into_keys().map(str::to_owned).collect();
    let mut ids = HashMap::new();
    let mut copied = Copied::default();
    let mut lines = Vec::new();
    for original in originals {
        let id = derived_id(&original)?;
        ids.insert(original.row, id.clone());
        if !there.insert(id.clone()) {
            continue;
        }
        // Two projects that became one can each have stored this version of a requirement. It is
        // one event here, which must not replace itself.
        if let Event::Correction {
            target,
            change: Change::ReplacedBy { by },
            ..
        } = &original.event
            && ids.get(target).is_some_and(|id| ids.get(by) == Some(id))
        {
            continue;
        }
        let mut event = original.event;
        // The rules for secrets can be newer than the event.
        event.hide_secrets();
        // Purged in the per-user database: its copy must say so, or an older
        // copy on another branch that still has the text could win.
        let mut gone = event.clone();
        gone.redact();
        let row = original.row;
        let failed = || format!("could not copy event #{row}");
        let payload = relink(serde_json::to_value(&event)?, |link| {
            let target = link.as_i64().and_then(|row| ids.get(&row));
            Ok(target
                .context("it names an event that is not copied")?
                .as_str()
                .into())
        })
        .with_context(failed)?;
        let line = Line {
            id,
            at: original.at,
            recorded_at: original.recorded_at,
            // A session id that names a folder of this machine gets a stand-in.
            session: original.session.map(|session| {
                if repo.names_folder(&session) {
                    short_id(fingerprint(&session))
                } else {
                    session
                }
            }),
            commit: original.commit,
            paths: original
                .paths
                .iter()
                .filter(|path| repo.publishes(path))
                .map(|path| secret::hide(path))
                .collect(),
            event: payload,
            purged: gone == event,
            text: String::new(),
        };
        lines.push(line.written().with_context(failed)?);
        match event {
            Event::Decision { .. } => copied.decisions += 1,
            Event::Note { .. } => copied.notes += 1,
            Event::Correction { .. } => copied.corrections += 1,
            Event::Activity(_) => copied.steps += 1,
            Event::Requirement(_) | Event::Capability(_) => copied.specs += 1,
            _ => copied.summaries += 1,
        }
        if event.any_text(|text| repo.mentions_folder(text)) {
            copied.local_path += 1;
        }
    }
    if !lines.is_empty() {
        log.push(&tx, lines)?;
        // A new correction can be about an event that is purged here.
        log.redact(None)?;
        log.save(&tx, None)?;
        copy(&tx, &log, &repo.project)?;
        tx.commit()?;
    }
    Ok(copied)
}

/// One line of an event file. Everyone with the repository can read it, so it names no project
/// and no folder.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    id: String,
    at: String,
    recorded_at: String,
    session: Option<String>,
    commit: Option<String>,
    paths: Vec<String>,
    /// An `Event`, which names other events by their id here.
    event: Value,
    purged: bool,
    /// The line as it is in the file. One that doesn't change is written again as it was.
    #[serde(skip)]
    text: String,
}

impl Line {
    fn parse(text: &str) -> Result<Self> {
        // In two steps, because an error of the first would name a line, and that is always 1.
        let line: Value = serde_json::from_str(text).ok().context("it is not JSON")?;
        let mut line: Self = serde_json::from_value(line)?;
        ensure!(is_short_id(&line.id), "\"{}\" is not an id", line.id);
        for time in [&line.at, &line.recorded_at] {
            // Times are sorted as text.
            ensure!(
                time.parse().is_ok_and(|parsed| store::utc(parsed) == *time),
                "\"{time}\" is not a time in UTC with whole seconds"
            );
        }
        let event = relink(line.event.clone(), |link| {
            link.as_str()
                .context("it names another event by something other than an id")?;
            Ok(0.into())
        })?;
        match serde_json::from_value(event)? {
            Event::Decision { .. }
            | Event::Note { .. }
            | Event::Correction { .. }
            | Event::Requirement(_)
            | Event::Capability(_) => {}
            Event::SessionSummary { .. } | Event::Activity(_) => {
                ensure!(line.session.is_some(), "it has no session id");
            }
            other => bail!("\"{}\" events are not kept in event files", other.kind()),
        }
        line.text = text.to_owned();
        Ok(line)
    }

    /// The line with its text, after a check that it can be read again.
    fn written(self) -> Result<Self> {
        Self::parse(&serde_json::to_string(&self)?)
    }

    /// The line without what somebody wrote, and with its links.
    fn redacted(&self) -> Result<Self> {
        // The links are ids here, and row numbers in an `Event`.
        let event = relink(self.event.clone(), |_| Ok(0.into()))?;
        let mut event: Event = serde_json::from_value(event)?;
        event.redact();
        let mut event = serde_json::to_value(event)?;
        for place in LINKS {
            if let (Some(new), Some(old)) = (event.pointer_mut(place), self.event.pointer(place)) {
                *new = old.clone();
            }
        }
        let line = Self {
            id: self.id.clone(),
            at: self.at.clone(),
            recorded_at: self.recorded_at.clone(),
            session: self.session.clone(),
            commit: self.commit.clone(),
            paths: Vec::new(),
            event,
            purged: true,
            text: String::new(),
        };
        line.written()
    }

    /// The ids of the events that it names.
    fn links(&self) -> impl Iterator<Item = &str> {
        LINKS
            .iter()
            .filter_map(|place| self.event.pointer(place)?.as_str())
    }

    /// Of the versions of one event, the one with the smallest rank counts.
    fn rank(&self) -> (&str, &str) {
        (&self.recorded_at, &self.text)
    }

    /// Where the event belongs among those that don't depend on each other.
    fn place(&self) -> (&str, &str) {
        (&self.recorded_at, &self.id)
    }
}

/// What every event file holds, by the name of the file.
fn read_files(top: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let folder = folder(top).join("events");
    let read = || format!("could not read {}", folder.display());
    let entries = match std::fs::read_dir(&folder) {
        // Git keeps no empty folder.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        entries => entries.with_context(read)?,
    };
    let mut files = BTreeMap::new();
    for entry in entries {
        let path = entry.with_context(read)?.path();
        if path.extension().is_some_and(|kind| kind == "jsonl")
            && let Some(name) = path.file_name()
        {
            let bytes = patiently(|| std::fs::read(&path))
                .with_context(|| format!("could not read {}", path.display()))?;
            files.insert(name.to_string_lossy().into_owned(), bytes);
        }
    }
    Ok(files)
}

/// A hash of what is in one file, the same in every build of aidb.
fn hash(content: &[u8]) -> i64 {
    fnv(content.iter().copied()).cast_signed()
}

/// A hash of what is in all event files, the same in every build of aidb.
fn hash_files(files: &BTreeMap<String, Vec<u8>>) -> i64 {
    // No file name holds a 0, and the length says where the next file starts.
    let bytes = files.iter().flat_map(|(name, content)| {
        let length = (content.len() as u64).to_le_bytes();
        name.bytes()
            .chain([0])
            .chain(length)
            .chain(content.iter().copied())
    });
    fnv(bytes).cast_signed()
}

/// The hash that aidb 0.6.0 and older stored. Another Rust may give another one.
// shortcut: it only matches while the standard library hashes as in the build that stored it,
// otherwise the files are copied once more. Remove it, and `rehash`, when no local file of such
// a version is left.
fn old_hash<T: Hash + ?Sized>(content: &T) -> i64 {
    let mut hasher = DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish().cast_signed()
}

/// The events of all event files, in memory.
struct Log {
    top: PathBuf,
    files: BTreeMap<String, Vec<Line>>,
    /// The files with lines that are not saved yet.
    changed: BTreeSet<String>,
    /// What is on disk.
    saved: BTreeMap<String, Vec<u8>>,
}

impl Log {
    fn read(top: &Path) -> Result<Self> {
        check_format(top)?;
        Self::parse(top, read_files(top)?)
    }

    fn parse(top: &Path, saved: BTreeMap<String, Vec<u8>>) -> Result<Self> {
        let mut files = BTreeMap::new();
        for (name, bytes) in &saved {
            let mut lines = Vec::new();
            for (index, line) in bytes.split_inclusive(|byte| *byte == b'\n').enumerate() {
                let line = std::str::from_utf8(line)
                    .context("it is not text")
                    .and_then(|line| Line::parse(line.trim_end_matches(['\r', '\n'])))
                    .with_context(|| {
                        let file = folder(top).join("events").join(name);
                        format!("{}, line {}, is not an event", file.display(), index + 1)
                    })?;
                lines.push(line);
            }
            files.insert(name.clone(), lines);
        }
        Ok(Self {
            top: top.to_owned(),
            files,
            changed: BTreeSet::new(),
            saved,
        })
    }

    /// The version of each event that counts, by id, which is the same one in every clone. None
    /// has the text of a purged event any more: `redact` removes it from all of them first.
    fn versions(&self) -> HashMap<&str, &Line> {
        let mut versions: HashMap<&str, &Line> = HashMap::new();
        for line in self.files.values().flatten() {
            let known = versions.entry(&line.id).or_insert(line);
            if line.rank() < known.rank() {
                *known = line;
            }
        }
        versions
    }

    /// Every event once, in the order in which they are replayed. An event comes after those that
    /// it names and after the lines above it. Otherwise the time of recording decides, and then
    /// the id. Nothing else does, such as the names of the files, so the order is the same in
    /// every clone.
    ///
    /// Two files can have the same events in another order, and a file can name an event above its
    /// line. Such events wait for each other in a circle. Among them, only the links count, and not
    /// even those when events name each other in a circle. An event that belongs before or after
    /// one of them still comes before or after them all.
    fn replay(&self) -> Vec<&Line> {
        let mut events: Vec<&Line> = self.versions().into_values().collect();
        events.sort_unstable_by_key(|line| line.place());
        let count = events.len();
        // From here on, an event is its number in that order.
        let numbers: HashMap<&str, usize> = events
            .iter()
            .enumerate()
            .map(|(event, line)| (line.id.as_str(), event))
            .collect();
        let links: Vec<Vec<usize>> = events
            .iter()
            .map(|line| line.links().filter_map(|id| numbers.get(id).copied()))
            .map(Iterator::collect)
            .collect();
        let mut before = links.clone();
        for lines in self.files.values() {
            let mut seen = HashSet::new();
            let mut above = None;
            for line in lines {
                let event = numbers[line.id.as_str()];
                if seen.insert(event) {
                    before[event].extend(above);
                    above = Some(event);
                }
            }
        }
        let circles = find_circles(&before);
        let link_circles = find_circles(&links);

        // Most circles are one event. Each has a start and an end, and it starts when all that it
        // comes after have ended. The numbers of these are smaller than those of the events, and
        // the smallest one that waits for nothing is next, so an event never comes too late.
        let (ends, first_event) = (count, 2 * count);
        let mut after = vec![Vec::new(); 3 * count];
        let mut waits = vec![0; 3 * count];
        let mut put_before = |first: usize, then: usize| {
            after[first].push(then);
            waits[then] += 1;
        };
        for event in 0..count {
            let circle = circles[event];
            put_before(circle, first_event + event);
            put_before(first_event + event, ends + circle);
            for &first in &before[event] {
                if circles[first] != circle {
                    put_before(ends + circles[first], circle);
                }
            }
            for &first in &links[event] {
                if link_circles[first] != link_circles[event] {
                    put_before(first_event + first, first_event + event);
                }
            }
        }
        let mut ready: BTreeSet<usize> =
            (0..waits.len()).filter(|next| waits[*next] == 0).collect();
        let mut order = Vec::new();
        while let Some(next) = ready.pop_first() {
            order.extend(next.checked_sub(first_event).map(|event| events[event]));
            for &then in &after[next] {
                waits[then] -= 1;
                if waits[then] == 0 {
                    ready.insert(then);
                }
            }
        }
        order
    }

    /// Puts lines at the end of the event file that this checkout made last, or of a new one.
    /// Two branches never add to the same file this way.
    fn push(&mut self, tx: &Connection, lines: Vec<Line>) -> Result<()> {
        let (made, written): (Option<String>, Option<i64>) =
            tx.query_row("SELECT file, written FROM progress", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        let name = match made {
            Some(name)
                if self.saved.get(&name).map(|bytes| hash(bytes)) == written
                    && !self.is_committed(&name) =>
            {
                name
            }
            _ => {
                let name = format!("{}.jsonl", random_id(tx)?);
                tx.execute(
                    "UPDATE progress SET file = ?1, written = ?2",
                    params![name, hash(&[])],
                )?;
                name
            }
        };
        self.files.entry(name.clone()).or_default().extend(lines);
        self.changed.insert(name);
        Ok(())
    }

    /// Whether git has the file in a commit, or can't tell.
    fn is_committed(&self, name: &str) -> bool {
        let git = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(&self.top)
                .args(args)
                .output()
        };
        let path = format!("{FOLDER}/events/{name}");
        let in_head = git(&["rev-parse", "--verify", "--quiet", &format!("HEAD:{path}")]);
        if !in_head.is_ok_and(|out| out.status.code() == Some(1)) {
            return true;
        }
        // A squash merge that is not committed yet brings the file back from another branch. No
        // commit from before its first event can have it, so git doesn't look at older ones.
        let Some(first) = self.files.get(name).and_then(|lines| lines.first()) else {
            return true;
        };
        let since = format!("--since={}", first.recorded_at);
        let elsewhere = git(&["rev-list", "--all", "-1", &since, "--", &path]);
        !elsewhere.is_ok_and(|out| out.status.success() && out.stdout.is_empty())
    }

    /// Removes the text of `target`, that of every copy of a purged event and that of their
    /// corrections. Gives how many events lose their text, `target` included.
    fn redact(&mut self, target: Option<&str>) -> Result<usize> {
        let mut gone: HashSet<String> = target.map(str::to_owned).into_iter().collect();
        let mut events = gone.clone();
        let purged = self.files.values().flatten().filter(|line| line.purged);
        gone.extend(purged.map(|line| line.id.clone()));
        for (name, lines) in &mut self.files {
            for line in lines.iter_mut().filter(|line| !line.purged) {
                let about = line.event.pointer("/target").and_then(Value::as_str);
                if gone.contains(&line.id) || about.is_some_and(|id| gone.contains(id)) {
                    *line = line
                        .redacted()
                        .with_context(|| format!("could not purge event #{}", line.id))?;
                    events.insert(line.id.clone());
                    self.changed.insert(name.clone());
                }
            }
        }
        Ok(events.len())
    }

    /// Writes the files that changed, first those with the event `purged`: once one of them says
    /// that it is, the next use finishes what this one doesn't get to.
    fn save(&mut self, tx: &Connection, purged: Option<&str>) -> Result<()> {
        let mut names: Vec<_> = std::mem::take(&mut self.changed).into_iter().collect();
        names.sort_by_key(|name| {
            let mut lines = self.files[name].iter();
            !lines.any(|line| Some(line.id.as_str()) == purged)
        });
        let mut lines = names.iter().flat_map(|name| &self.files[name]);
        let holds_specs = lines.any(|line| {
            let kind = line.event["kind"].as_str();
            matches!(kind, Some("requirement" | "capability"))
        });
        // Before the lines, so that an aidb which can't read them never meets one.
        if holds_specs && check_format(&self.top)? < WITH_SPECS {
            let format = folder(&self.top).join("format");
            let old = patiently(|| std::fs::read(&format))?;
            let new = format!("{WITH_SPECS}\n");
            replace_file(&self.top, &format, Some(&old), new.as_bytes())?;
        }
        for name in names {
            let mut new = Vec::new();
            for line in &self.files[&name] {
                new.extend_from_slice(line.text.as_bytes());
                new.push(b'\n');
            }
            let path = folder(&self.top).join("events").join(&name);
            let old = self.saved.get(&name);
            replace_file(&self.top, &path, old.map(Vec::as_slice), &new)?;
            // The file that this checkout adds to stays so when nobody else changed it.
            tx.execute(
                "UPDATE progress SET written = ?3 WHERE file = ?1 AND written = ?2",
                params![name, hash(old.map_or(&[][..], Vec::as_slice)), hash(&new)],
            )?;
            self.saved.insert(name, new);
        }
        Ok(())
    }
}

/// Gives events the same number when each comes after the other, directly or through more events.
/// `before` has the events that each one comes after.
fn find_circles(before: &[Vec<usize>]) -> Vec<usize> {
    // Kosaraju's algorithm, without recursion because thousands of events can be in a row.
    let mut after = vec![Vec::new(); before.len()];
    let mut seen = vec![false; before.len()];
    let mut left = Vec::new();
    for start in 0..before.len() {
        for &first in &before[start] {
            after[first].push(start);
        }
        let mut path = vec![(start, false)];
        while let Some((event, leaving)) = path.pop() {
            if leaving {
                left.push(event);
            } else if !std::mem::replace(&mut seen[event], true) {
                path.push((event, true));
                path.extend(before[event].iter().map(|first| (*first, false)));
            }
        }
    }
    let mut circles = vec![None; before.len()];
    for start in left.into_iter().rev() {
        let mut path = vec![start];
        while let Some(event) = path.pop() {
            if circles[event].is_none() {
                circles[event] = Some(start);
                path.extend(&after[event]);
            }
        }
    }
    circles.into_iter().flatten().collect()
}

/// Puts `new` in the place of a file of the repo database, in one step. Nothing is left halfway
/// when this stops. Refuses when the file doesn't hold `old` any more. Only one session at a time
/// does this, because it holds the lock of the local file.
fn replace_file(top: &Path, path: &Path, old: Option<&[u8]>, new: &[u8]) -> Result<()> {
    // Close to it, because a file can't be renamed to another disk.
    let unsaved = folder(top).join(format!("{UNSAVED}{}.new", std::process::id()));
    let write = || -> Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = File::create(&unsaved)?;
        file.write_all(new)?;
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
                Some(old) => patiently(|| std::fs::read(path)).is_ok_and(|now| now == old),
                None => !path.exists(),
            };
            if !same {
                return Err(io::Error::other(
                    "another program changed it in the meantime, so it is left as it is. Try again",
                ));
            }
            std::fs::rename(&unsaved, path)
        })?;
        Ok(())
    };
    if let Err(error) = write() {
        let _ = std::fs::remove_file(&unsaved);
        return Err(error.context(format!("could not write {}", path.display())));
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
fn remove_unsaved(top: &Path) -> Result<()> {
    for other in std::fs::read_dir(folder(top))? {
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

/// Brings the local file up to date with the event files: after git changed them, when the last
/// use stopped between writing the two, and when the project got another key.
fn refresh(store: &mut Store, top: &Path, project: &str) -> Result<()> {
    // Another session writes the event files only while it holds this lock.
    let tx = store::write(&mut store.db)?;
    remove_unsaved(top)?;
    let files = read_files(top)?;
    let moved = tx
        .prepare("SELECT 1 FROM event WHERE project <> ?1")?
        .exists([project])?;
    rehash(&tx, &files)?;
    if known(&tx)? != Some(hash_files(&files)) || moved {
        let mut log = Log::parse(top, files)?;
        // Git can bring a correction of something that was purged here, or the other way round.
        log.redact(None)?;
        log.save(&tx, None)?;
        copy(&tx, &log, project)?;
    }
    tx.commit()?;
    Ok(())
}

/// Puts the hash of now where the local file has the old hash of what is in the files, so that a
/// new aidb alone doesn't copy them again or start another event file.
fn rehash(tx: &Transaction, files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    tx.execute(
        "UPDATE progress SET content = ?2 WHERE content = ?1",
        [old_hash(files), hash_files(files)],
    )?;
    let made: Option<String> = tx.query_row("SELECT file FROM progress", [], |r| r.get(0))?;
    if let Some(bytes) = made.and_then(|name| files.get(&name)) {
        tx.execute(
            "UPDATE progress SET written = ?2 WHERE written = ?1",
            [old_hash(bytes), hash(bytes)],
        )?;
    }
    Ok(())
}

/// The content of the event files that the local file was made from.
fn known(local: &Connection) -> rusqlite::Result<Option<i64>> {
    local.query_row("SELECT content FROM progress", [], |r| r.get(0))
}

/// Puts the events of the event files in the local file, in place of those that it has.
fn copy(tx: &Transaction, log: &Log, project: &str) -> Result<()> {
    // An event keeps its row number, because another session can be about to use it.
    let rows: HashMap<String, i64> = tx
        .prepare("SELECT id, event FROM stable_id WHERE authored = 1")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute_batch(UNGUARD)?;
    tx.execute_batch(
        "DELETE FROM event WHERE id IN (SELECT event FROM stable_id WHERE authored = 1);
         DELETE FROM stable_id WHERE authored = 1;",
    )?;
    tx.execute("UPDATE event SET project = ?1", [project])?;
    // Their turn comes after the local events, so a rebuild replays them in this order.
    let events = log.replay();
    for line in &events {
        let read = || format!("could not read event #{}", line.id);
        // An event that is in no file, or comes later, becomes number 0, which changes nothing.
        let payload = relink(line.event.clone(), |link| {
            let target = find(tx, link.as_str().unwrap_or_default())?;
            Ok(target.unwrap_or(0).into())
        })
        .with_context(read)?;
        tx.prepare_cached(
            "INSERT INTO event (id, project, at, recorded_at, session, commit_sha, paths, kind,
                                payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?
        .execute(params![
            rows.get(&line.id),
            project,
            line.at,
            line.recorded_at,
            line.session,
            line.commit,
            serde_json::to_string(&line.paths)?,
            line.event["kind"].as_str(),
            payload.to_string(),
        ])
        .with_context(read)?;
        remember(tx, tx.last_insert_rowid(), &line.id, true)?;
    }
    tx.execute_batch(GUARD)?;
    store::rebuild(tx, true)?;
    tx.execute(
        "UPDATE progress SET content = ?1, to_scrub = iif(?2, ?1, to_scrub)",
        params![
            hash_files(&log.saved),
            events.iter().any(|line| line.purged)
        ],
    )?;
    Ok(())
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
    /// Adds an event to the local file, and to an event file when somebody wrote it. There its id
    /// is `derived`, or a random one.
    pub(crate) fn append(
        &self,
        tx: &Transaction,
        ctx: &Context,
        event: &Event,
        derived: Option<&str>,
    ) -> Result<i64> {
        self.check_session(ctx)?;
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
                remember(tx, row, &id, false)?;
                Ok(row)
            }
            Event::Decision { .. }
            | Event::Note { .. }
            | Event::Correction { .. }
            | Event::SessionSummary { .. }
            | Event::Activity(_)
            | Event::Requirement(_)
            | Event::Capability(_) => {
                let row = self.insert(tx, ctx, event, derived)?;
                self.publish(tx, &[row])?;
                Ok(row)
            }
        }
    }

    fn check_session(&self, ctx: &Context) -> Result<()> {
        // Changing it would part the session's events from each other.
        ensure!(
            ctx.session.as_ref().is_none_or(|id| !self.names_folder(id)),
            "the session id holds a folder of this machine, which must not be committed"
        );
        Ok(())
    }

    /// Adds an event that somebody wrote to the local file, for `publish` to write in the same
    /// transaction.
    pub(crate) fn insert(
        &self,
        tx: &Transaction,
        ctx: &Context,
        event: &Event,
        derived: Option<&str>,
    ) -> Result<i64> {
        self.check_session(ctx)?;
        // Files outside the project only mean something on this machine.
        let mut ctx = ctx.clone();
        // A prefix, as in @/home/me, can make a local folder look like a path inside.
        ctx.paths.retain(|path| self.publishes(path));
        let row = store::insert_event(tx, &ctx, event, true, derived)?;
        let id = match derived {
            Some(id) => id.to_owned(),
            None => random_id(tx)?,
        };
        remember(tx, row, &id, true)?;
        Ok(row)
    }

    /// Copies events of the local file to an event file, all in one write. That file is saved
    /// first: what is only there is found by the next `refresh`.
    pub(crate) fn publish(&self, tx: &Transaction, rows: &[i64]) -> Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let mut log = Log::read(&self.top)?;
        // The local file would otherwise pass for a copy of what git put there, and the event
        // can name one that is gone.
        ensure!(
            known(tx)? == Some(hash_files(&log.saved)),
            "the event files were changed by another program in the meantime, so nothing was \
             recorded. Try again"
        );
        let versions = log.versions();
        let mut lines = Vec::new();
        for row in rows {
            lines.push(read_line(tx, &versions, *row)?);
        }
        let ids: Vec<String> = lines.iter().map(|line| line.id.clone()).collect();
        log.push(tx, lines)?;
        log.save(tx, None)?;
        // An event of another file can come after them: one of the same second, or of a clone whose
        // clock is ahead.
        let order = log.replay();
        let last = order.iter().rev().map(|line| &line.id).take(ids.len());
        if last.eq(ids.iter().rev()) {
            tx.execute("UPDATE progress SET content = ?1", [hash_files(&log.saved)])?;
            Ok(())
        } else {
            copy(tx, &log, &self.project)
        }
    }

    /// Removes the text of an event and of its corrections from every file that has it. The local
    /// one needs a `scrub` after this.
    pub(crate) fn purge(&self, tx: &Transaction, row: i64) -> Result<usize> {
        let (id, kind, authored): (String, String, bool) = tx
            .query_row(
                "SELECT s.id, e.kind, s.authored FROM stable_id s JOIN event e ON e.id = s.event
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
        ensure!(authored, "#{id} has no text to purge");
        let mut log = Log::read(&self.top)?;
        ensure!(
            log.versions().contains_key(id.as_str()),
            "there is no event #{id} in the event files any more"
        );
        let count = log.redact(Some(&id))?;
        log.save(tx, Some(&id))?;
        copy(tx, &log, &self.project)?;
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

/// The line for an event of the local file. `versions` are the events that have one already.
fn read_line(tx: &Transaction, versions: &HashMap<&str, &Line>, row: i64) -> Result<Line> {
    let (id, at, recorded_at, session, commit, paths, payload) = tx.query_row(
        "SELECT s.id, e.at, e.recorded_at, e.session, e.commit_sha, e.paths, e.payload
         FROM event e JOIN stable_id s ON s.event = e.id WHERE e.id = ?1",
        [row],
        |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        },
    )?;
    let mut purged = false;
    if let Event::Correction {
        target,
        change,
        reason,
    } = serde_json::from_str(&payload)?
    {
        let target = name(tx, target)?;
        purged = versions.get(target.as_str()).is_some_and(|t| t.purged);
        // Text about it would be removed again by the next refresh.
        ensure!(
            !purged || (!matches!(change, Change::Amend { .. }) && reason.trim().is_empty()),
            "the text of #{target} was purged, so it can't be amended, and a correction of it \
             must have an empty reason"
        );
    }
    let line = Line {
        id,
        at,
        recorded_at,
        session,
        commit,
        paths: serde_json::from_str(&paths)?,
        event: relink(serde_json::from_str(&payload)?, |link| {
            Ok(name(tx, link.as_i64().context("the link is not a number")?)?.into())
        })?,
        purged,
        text: String::new(),
    };
    line.written()
}

/// Lower case and forward slashes, to compare folders with text.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_owned()
}

/// Changes how a payload names other events.
fn relink(mut payload: Value, link: impl Fn(&Value) -> Result<Value>) -> Result<Value> {
    for place in LINKS {
        if let Some(old) = payload.pointer_mut(place).filter(|old| !old.is_null()) {
            *old = link(old)?;
        }
    }
    Ok(payload)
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

fn fingerprint(text: &str) -> u64 {
    fnv(text.bytes())
}

/// FNV-1a. Not the hasher of the standard library, because every version of aidb must give the
/// same answer.
fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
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

/// Whether `short_id` can have made this.
fn is_short_id(id: &str) -> bool {
    id.len() == 8
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// `authored` says whether an event file has the event.
fn remember(db: &Connection, row: i64, id: &str, authored: bool) -> Result<()> {
    db.prepare_cached(
        "INSERT INTO stable_id (event, id, authored, turn)
         SELECT ?1, ?2, ?3, coalesce(max(turn), 0) + 1 FROM stable_id",
    )?
    .execute(params![row, id, authored])?;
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
