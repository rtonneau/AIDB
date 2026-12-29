//! What gps does during spec-driven development, one step at a time. See docs/gps.md.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result, bail, ensure};
use jiff::Timestamp;
use rusqlite::{Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::event::{Change, Context, Event};
use crate::project::{self, Project};
use crate::report::LOCAL_PATH_WARNING;
use crate::secret;
use crate::shared;
use crate::specs::{is_folder_name, spec_path};
use crate::store::Store;

/// A step as it is stored. The names are gps's own, known here or not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub event: String,
    pub phase: String,
    /// When, in UTC with nanoseconds, so that steps of one second keep their order as text.
    pub at: String,
    pub detail: Map<String, Value>,
    pub size: Option<String>,
    pub spec: Vec<SpecChange>,
    /// Which design came with the step, when it was one that becomes a decision. Not its text, so
    /// that purging the decision leaves none here.
    pub design: Option<String>,
}

/// What a step changes in the requirements of one capability, by requirement name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecChange {
    pub capability: String,
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub modified: Vec<String>,
    #[serde(default)]
    pub removed: Vec<String>,
    #[serde(default)]
    pub renamed: Vec<Rename>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Design {
    title: String,
    reason: String,
}

/// A step that was read and found to be as documented.
#[derive(Debug)]
pub struct Input {
    session: String,
    at: Timestamp,
    step: Step,
    /// The design, when it becomes a decision.
    design: Option<Design>,
    /// Some text was left out.
    hidden: bool,
}

/// What `record_step` added. Nothing when all of it was there.
#[derive(Debug, Default)]
pub struct Stored {
    step: Option<String>,
    decision: Option<String>,
    amended: Option<String>,
    hidden: bool,
    local_path: bool,
}

/// What `import` added.
#[derive(Debug, Default)]
pub struct Imported {
    steps: usize,
    decisions: usize,
    amended: usize,
    /// Steps that came with a text that names the checkout or the home folder.
    local_path: usize,
    hidden: bool,
}

/// The parts of `.session-config.json` that are read.
#[derive(Deserialize)]
struct Session {
    session_id: String,
    /// Sessions of an older gps have none.
    #[serde(default)]
    history: Value,
    #[serde(default)]
    created_at: Value,
    #[serde(default)]
    usage: Value,
    #[serde(default)]
    finished_at: Value,
}

#[derive(Deserialize)]
struct Happened {
    at: String,
    event: String,
    phase: String,
    #[serde(default)]
    detail: Value,
    /// Set by a newer gps on an event that it worked out for an older session.
    #[serde(default)]
    backfilled: bool,
}

/// Stores the step given as JSON in the database of the project in `dir`. `db` is the per-user
/// one.
pub fn record(db: &Path, dir: &Path, input: &str) -> Result<String> {
    // Before anything is opened: input that is refused changes nothing.
    let input = parse(input)?;
    let mut store = shared::open(db, dir)?;
    let ctx = Context {
        at: Some(input.at.to_string()),
        project: Project::find(dir)?.register(&mut store)?,
        session: Some(input.session.clone()),
        commit: project::head(dir),
        paths: Vec::new(),
    };
    Ok(store.record_step(&ctx, &input)?.text())
}

/// Adds the steps of the sessions in `.work/sessions/` that the database of the project in
/// `dir` doesn't have. A session that can't be read is named on standard error.
pub fn import(store: &mut Store, dir: &Path) -> Result<Imported> {
    let mut imported = Imported::default();
    let folder = project::top(dir).join(".work").join("sessions");
    if !folder.exists() {
        return Ok(imported);
    }
    let read = || format!("could not read {}", folder.display());
    let root = std::fs::canonicalize(&folder).with_context(read)?;
    let top = std::fs::canonicalize(project::top(dir)).with_context(read)?;
    ensure!(
        root.starts_with(top),
        "{} leads out of the checkout, so it is not read",
        folder.display()
    );
    let mut sessions = Vec::new();
    for entry in std::fs::read_dir(&root).with_context(read)? {
        let entry = entry.with_context(read)?;
        // gps keeps files here too, and the reports of its scouts.
        if entry.path().is_dir() && entry.file_name() != "scout-reports" {
            sessions.push(entry.path());
        }
    }
    sessions.sort();
    let project = Project::find(dir)?.register(store)?;
    for session in sessions {
        // All of a session is read before any of it is stored.
        let inputs = read_session(&root, &session).and_then(|inputs| {
            // As the database would refuse it, after other sessions are stored.
            ensure!(
                !inputs.iter().any(|i| store.names_folder(&i.session)),
                "the session id holds a folder of this machine, which must not be committed"
            );
            Ok(inputs)
        });
        let inputs = match inputs {
            Ok(inputs) => inputs,
            Err(error) => {
                let name = session.file_name().unwrap_or_default().to_string_lossy();
                // An error can quote what the file says.
                let error = secret::hide(&format!("{error:#}"));
                eprintln!("aidb: session {name} was not imported: {error}");
                continue;
            }
        };
        for input in inputs {
            let ctx = Context {
                at: Some(input.at.to_string()),
                project: project.clone(),
                session: Some(input.session.clone()),
                // Which commit was checked out then is not known.
                commit: None,
                paths: Vec::new(),
            };
            let stored = store.record_step(&ctx, &input)?;
            let added =
                stored.step.is_some() || stored.decision.is_some() || stored.amended.is_some();
            imported.steps += usize::from(stored.step.is_some());
            imported.decisions += usize::from(stored.decision.is_some());
            imported.amended += usize::from(stored.amended.is_some());
            imported.local_path += usize::from(stored.local_path);
            imported.hidden |= added && stored.hidden;
        }
    }
    Ok(imported)
}

/// The steps in the files of one session, as `record` would get them.
fn read_session(root: &Path, dir: &Path) -> Result<Vec<Input>> {
    let config = read_file(root, &dir.join(".session-config.json"))?
        .context("it has no .session-config.json")?;
    let config: Session =
        serde_json::from_str(&config).context("could not read .session-config.json")?;
    let grill = dir.join("01-grill");
    let mut hidden = false;
    let resume = read_markdown(root, &grill.join("resume.md"), &mut hidden)?.unwrap_or_default();
    let (size, design) = read_resume(&resume);
    let spec = read_deltas(root, &grill.join("spec"), &mut hidden)?;
    // The design and the requirements are those of the last time the grill was written.
    let history = if config.history.is_array() {
        serde_json::from_value(config.history)
            .context("could not read the history in .session-config.json")?
    } else {
        let history = backfill(&config);
        ensure!(!history.is_empty(), "it has neither history nor created_at");
        history
    };
    let history: Vec<Happened> = history;
    let written = history
        .iter()
        .rposition(|h| h.event == "grill_written")
        .or_else(|| {
            // A rebuilt history doesn't say when the grill was written. The first of these
            // comes after it, and the start is all there is of a session that got no further.
            if !history.iter().any(|h| h.backfilled) {
                return None;
            }
            [
                "plan_started",
                "ticket_started",
                "session_finished",
                "session_started",
            ]
            .iter()
            .find_map(|name| history.iter().position(|h| h.event == *name))
        });
    history
        .iter()
        .enumerate()
        .map(|(index, happened)| {
            let mut step = json!({
                "schemaVersion": 1,
                "session": config.session_id,
                "event": happened.event,
                "at": happened.at,
                "phase": happened.phase,
                "detail": happened.detail,
            });
            if written == Some(index) {
                step["size"] = json!(size);
                step["design"] = json!(design);
                step["spec"] = json!(spec);
            } else if happened.event == "spec_amended" {
                let amended = happened.detail["capability"].as_str();
                let changed: Vec<_> = spec
                    .iter()
                    .filter(|change| Some(change.capability.as_str()) == amended)
                    .collect();
                step["spec"] = json!(changed);
            }
            let mut input = parse(&step.to_string())
                .with_context(|| format!("step \"{}\" at {}", happened.event, happened.at))?;
            input.hidden |= hidden;
            Ok(input)
        })
        .collect()
}

/// The events of a session without a history, from the times that it kept, as gps makes them
/// (backfillHistory in its history.js).
fn backfill(config: &Session) -> Vec<Happened> {
    let mut history = Vec::new();
    let mut add = |at: &Value, event: &str, phase: &str, detail: Value| {
        if let Some(at) = at.as_str().filter(|at| !at.is_empty()) {
            history.push(Happened {
                at: at.into(),
                event: event.into(),
                phase: phase.into(),
                detail,
                backfilled: true,
            });
        }
    };
    add(&config.created_at, "session_started", "grill", Value::Null);
    add(
        &config.usage["plan"]["startedAt"],
        "plan_started",
        "plan",
        Value::Null,
    );
    for (key, value) in config.usage.as_object().into_iter().flatten() {
        let ticket = key.strip_prefix("03-").filter(|ticket| {
            ticket.split_once('-').is_some_and(|(number, name)| {
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) && !name.is_empty()
            })
        });
        if let Some(ticket) = ticket {
            let detail = json!({ "ticket": ticket });
            add(&value["startedAt"], "ticket_started", "ship", detail);
        }
    }
    add(
        &config.finished_at,
        "session_finished",
        "finished",
        Value::Null,
    );
    history.sort_by(|a, b| a.at.cmp(&b.at));
    history
}

/// The text of a file of a session, if there is one. A link that leads out of the sessions is
/// refused: what is read can end up in an event file.
fn read_file(root: &Path, path: &Path) -> Result<Option<String>> {
    let name = path.strip_prefix(root).unwrap_or(path).display();
    let read = || format!("could not read {name}");
    let full = match std::fs::canonicalize(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        full => full.with_context(read)?,
    };
    ensure!(
        full.starts_with(root) && full.is_file(),
        "{name} is not a file in .work/sessions"
    );
    std::fs::read_to_string(full).map(Some).with_context(read)
}

/// A markdown file of a session with its secrets hidden, before anything takes it apart: what is
/// marked private can open in one section and close in another.
fn read_markdown(root: &Path, path: &Path, hidden: &mut bool) -> Result<Option<String>> {
    Ok(read_file(root, path)?.map(|text| {
        let clean = secret::hide(&text);
        *hidden |= clean != text;
        clean
    }))
}

/// The lines of a markdown text, and whether each is outside fenced code.
fn markdown(text: &str) -> impl Iterator<Item = (&str, bool)> {
    // The character of the open fence and how many opened it.
    let mut fence: Option<(char, usize)> = None;
    text.lines().map(move |line| {
        let start = line.trim_start();
        let mark = start.chars().next().filter(|c| matches!(c, '`' | '~'));
        let rest = mark.map_or(start, |mark| start.trim_start_matches(mark));
        let length = start.len() - rest.len();
        let mut outside = false;
        match (fence, mark) {
            (None, Some(mark)) if length >= 3 => fence = Some((mark, length)),
            (None, _) => outside = true,
            (Some((open, least)), Some(mark))
                if mark == open && length >= least && rest.trim().is_empty() =>
            {
                fence = None;
            }
            (Some(_), _) => {}
        }
        (line, outside)
    })
}

/// The size and the design that a resume says. What gps has not filled in is not there.
fn read_resume(text: &str) -> (Option<String>, Option<Value>) {
    let filled = |text: &str| {
        let text = text.trim();
        (!text.is_empty() && !text.contains("<!-- gps:fill")).then(|| text.to_owned())
    };
    let (mut title, mut size, mut reason) = (None, None, String::new());
    let mut approach = false;
    for (line, outside) in markdown(text) {
        if outside && line.starts_with("## ") {
            approach = line.trim_end() == "## Architecture & Approach";
            continue;
        }
        if approach {
            reason.push_str(line);
            reason.push('\n');
        } else if outside {
            if let Some(name) = line.strip_prefix("# Session:") {
                title = filled(name);
            } else if let Some(word) = line.strip_prefix("**Size:**") {
                size = filled(word);
            }
        }
    }
    let design = title
        .zip(filled(&reason))
        .map(|(title, reason)| json!({ "title": title, "reason": reason }));
    (size, design)
}

/// The requirement changes in the delta files of a session, one file for each capability.
fn read_deltas(root: &Path, dir: &Path, hidden: &mut bool) -> Result<Vec<SpecChange>> {
    let mut files = match std::fs::read_dir(dir) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files
            .and_then(|files| {
                files
                    .map(|file| file.map(|file| file.path()))
                    .collect::<std::io::Result<Vec<_>>>()
            })
            .context("could not read the spec delta files")?,
    };
    files.sort();
    let mut changes = Vec::new();
    for file in files {
        if file.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let capability = file.file_stem().unwrap_or_default().to_string_lossy();
        if let Some(text) = read_markdown(root, &file, hidden)? {
            changes.push(read_delta(&capability, &text)?);
        }
    }
    Ok(changes)
}

fn read_delta(capability: &str, text: &str) -> Result<SpecChange> {
    let mut change = SpecChange {
        capability: capability.to_owned(),
        added: Vec::new(),
        modified: Vec::new(),
        removed: Vec::new(),
        renamed: Vec::new(),
    };
    let mut section = "";
    let mut from = None;
    for (line, outside) in markdown(text) {
        if !outside {
            continue;
        }
        if let Some(heading) = line.strip_prefix("## ") {
            section = heading.trim_end();
            ensure!(
                [
                    "Purpose",
                    "ADDED Requirements",
                    "MODIFIED Requirements",
                    "REMOVED Requirements",
                    "RENAMED Requirements",
                ]
                .contains(&section),
                "spec/{capability}.md has an unknown section \"## {section}\""
            );
        } else if section == "RENAMED Requirements" {
            let name = |text: &str| {
                let text = text.trim().trim_matches('`');
                text.strip_prefix("### Requirement:")
                    .unwrap_or(text)
                    .trim()
                    .to_owned()
            };
            let line = line.trim().trim_start_matches(['-', '*']).trim_start();
            if let Some(old) = line.strip_prefix("FROM:") {
                from = Some(name(old));
            } else if let Some(new) = line.strip_prefix("TO:")
                && let Some(from) = from.take()
            {
                change.renamed.push(Rename {
                    from,
                    to: name(new),
                });
            }
        } else if let Some(name) = line.strip_prefix("### Requirement:") {
            let list = match section {
                "ADDED Requirements" => &mut change.added,
                "MODIFIED Requirements" => &mut change.modified,
                "REMOVED Requirements" => &mut change.removed,
                _ => continue,
            };
            list.push(name.trim().to_owned());
        }
    }
    Ok(change)
}

/// Reads one step. An error names the field that is not as documented.
pub fn parse(text: &str) -> Result<Input> {
    let (mut fields, hidden) = read_fields(text)?;
    let session: String = take(&mut fields, "session")?;
    filled("session", &session)?;
    let event: String = take(&mut fields, "event")?;
    filled("event", &event)?;
    let at: String = take(&mut fields, "at")?;
    let at = at
        .parse()
        .with_context(|| format!("field \"at\" is not an RFC 3339 time: \"{at}\""))?;
    let phase: String = take(&mut fields, "phase")?;
    filled("phase", &phase)?;
    let detail = take::<Option<Map<String, Value>>>(&mut fields, "detail")?.unwrap_or_default();
    if let Some(ticket) = detail.get("ticket") {
        filled("detail.ticket", ticket.as_str().unwrap_or_default())?;
    }
    let size: Option<String> = take(&mut fields, "size")?;
    let mut design: Option<Design> = take(&mut fields, "design")?;
    if let Some(design) = &mut design {
        filled("design.title", &design.title)?;
        filled("design.reason", &design.reason)?;
        // As the entry holds them, to see later whether the design changed.
        design.title = design
            .title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        design.reason = design.reason.trim().to_owned();
    }
    let spec = take::<Option<Vec<SpecChange>>>(&mut fields, "spec")?.unwrap_or_default();
    for change in &spec {
        filled("spec.capability", &change.capability)?;
        for name in change
            .added
            .iter()
            .chain(&change.modified)
            .chain(&change.removed)
        {
            filled("spec", name)?;
        }
        for rename in &change.renamed {
            filled("spec.renamed", &rename.from)?;
            filled("spec.renamed", &rename.to)?;
        }
    }
    nothing_else(&fields)?;

    // Small work makes no decision.
    let decides = size.as_deref().map(decides).transpose()?;
    let design = design.filter(|_| decides == Some(true));
    let fingerprint = design
        .as_ref()
        .map(|design| design_id(&session, design))
        .transpose()?;
    let step = Step {
        event,
        phase,
        at: format!("{at:.9}"),
        detail,
        size,
        spec,
        design: fingerprint,
    };
    Ok(Input {
        session,
        at,
        step,
        design,
        hidden,
    })
}

/// The fields of a JSON object of schema version 1 with its secrets hidden, and whether there were
/// any.
pub(crate) fn read_fields(text: &str) -> Result<(Map<String, Value>, bool)> {
    let raw: Value = serde_json::from_str(text).context("the input is not JSON")?;
    // Before anything reads it, so that no error message repeats a secret.
    let mut clean = raw.clone();
    hide(&mut clean);
    let hidden = clean != raw;
    let Value::Object(mut fields) = clean else {
        bail!("the input is not a JSON object");
    };
    let version: u64 = take(&mut fields, "schemaVersion")?;
    ensure!(version == 1, "field \"schemaVersion\" must be 1");
    Ok((fields, hidden))
}

pub(crate) fn take<T: DeserializeOwned>(fields: &mut Map<String, Value>, name: &str) -> Result<T> {
    serde_json::from_value(fields.remove(name).unwrap_or(Value::Null))
        .with_context(|| format!("field \"{name}\" is missing or has a wrong value"))
}

pub(crate) fn filled(name: &str, text: &str) -> Result<()> {
    ensure!(!text.trim().is_empty(), "field \"{name}\" must be a text");
    Ok(())
}

/// Refuses a field that nobody took.
pub(crate) fn nothing_else(fields: &Map<String, Value>) -> Result<()> {
    if let Some(unknown) = fields.keys().next() {
        bail!("field \"{unknown}\" is not known");
    }
    Ok(())
}

/// Whether work of this size has a design that becomes a decision. gps writes one of three words,
/// and can add a remark after it.
fn decides(size: &str) -> Result<bool> {
    for (word, decides) in [("Small", false), ("Standard", true), ("High-risk", true)] {
        if let Some(rest) = size.strip_prefix(word)
            && rest
                .chars()
                .next()
                .is_none_or(|c| c.is_whitespace() || ".,;:(\u{2013}\u{2014}".contains(c))
        {
            return Ok(decides);
        }
    }
    bail!("field \"size\" must be Small, Standard or High-risk")
}

/// Hides secrets in every name and text.
fn hide(value: &mut Value) {
    match value {
        Value::String(text) => *text = secret::hide(text),
        Value::Array(list) => list.iter_mut().for_each(hide),
        Value::Object(fields) => {
            *fields = std::mem::take(fields)
                .into_iter()
                .map(|(name, mut value)| {
                    hide(&mut value);
                    (secret::hide(&name), value)
                })
                .collect();
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The id of a design with this text in a session.
fn design_id(session: &str, design: &Design) -> Result<String> {
    shared::derived(&("gps-design", session, &design.title, &design.reason))
}

impl Input {
    /// The same for every copy of the step, so that it is stored once.
    fn id(&self) -> Result<String> {
        shared::derived(&(
            "gps-step",
            &self.session,
            &self.step.event,
            self.at.to_string(),
            self.step.ticket(),
        ))
    }
}

impl Store {
    /// Stores a step and the decision about its design, each only when it is not there yet.
    pub fn record_step(&mut self, ctx: &Context, input: &Input) -> Result<Stored> {
        // What is looked up stays so until what follows from it is added.
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let project = &ctx.project;
        let mut stored = Stored {
            hidden: input.hidden,
            ..Stored::default()
        };
        let id = input.id()?;
        let known = self.find_derived(project, &id)?;
        let had: Option<String> = match known {
            Some(row) => self.db.query_row(
                "SELECT json_extract(payload, '$.design') FROM event WHERE id = ?1",
                [row],
                |r| r.get(0),
            )?,
            None => None,
        };
        let mut added = Vec::new();

        // The design comes first: were the step saved and the decision not, sending it again
        // would find the step and leave the design out.
        //
        // A step that was recorded with a design never changes the decision. One that was first
        // recorded without can still bring its design.
        if let Some(design) = &input.design
            && had.is_none()
        {
            let decision = shared::derived(&("gps-design", &input.session))?;
            match self.find_derived(project, &decision)? {
                None => {
                    let event = Event::Decision {
                        title: design.title.clone(),
                        reason: design.reason.clone(),
                        topic: Some("gps".into()),
                        replaces: None,
                    };
                    // Unlike a step, a decision keeps its files in its own event. An amendment
                    // has none, which would replace them.
                    let ctx = Context {
                        paths: input.step.spec_files(),
                        ..ctx.clone()
                    };
                    let row = self.append_derived(&tx, &ctx, &event, &decision)?;
                    stored.decision = Some(self.name(row)?);
                    added.push(event);
                }
                Some(target) => {
                    // shortcut: a design that goes back to the text of an earlier amendment is
                    // not amended again, because that id is taken. An id that also holds the
                    // text before it would be needed.
                    let amendment = design_id(&input.session, design)?;
                    if self.amends(project, input, design, target)?
                        && self.find_derived(project, &amendment)?.is_none()
                    {
                        let event = Event::Correction {
                            target,
                            change: Change::Amend {
                                title: Some(design.title.clone()),
                                body: Some(design.reason.clone()),
                                topic: None,
                            },
                            reason: "The design changed".into(),
                        };
                        self.append_derived(&tx, ctx, &event, &amendment)?;
                        stored.amended = Some(self.name(target)?);
                        added.push(event);
                    }
                }
            }
        }
        if known.is_none() {
            let event = Event::Activity(input.step.clone());
            let row = self.append_derived(&tx, ctx, &event, &id)?;
            stored.step = Some(self.name(row)?);
            added.push(event);
        }
        for event in &mut added {
            stored.local_path |= self.mentions_folder(event);
        }
        tx.commit()?;
        Ok(stored)
    }

    /// Whether the design of a step is to amend the decision of its session, which is in row
    /// `target`. It is when gps gave the decision another one before, and the step is newer than
    /// every step that had a design.
    fn amends(&self, project: &str, input: &Input, design: &Design, target: i64) -> Result<bool> {
        // Only a purge takes the topic away, and purged text does not come back.
        let kept: bool = self.db.query_row(
            "SELECT topic IS NOT NULL FROM entry WHERE id = ?1",
            [target],
            |r| r.get(0),
        )?;
        if !kept {
            return Ok(false);
        }
        let newest_step: Option<String> = self.db.query_row(
            "SELECT max(json_extract(v.payload, '$.at')) FROM entry e JOIN event v ON v.id = e.id
             WHERE e.project = ?1 AND e.session = ?2 AND e.kind = 'activity'
               AND json_extract(v.payload, '$.design') IS NOT NULL",
            [project, &input.session],
            |r| r.get(0),
        )?;
        let mut newest: Option<Timestamp> = newest_step.map(|at| at.parse()).transpose()?;

        // The decision and then what corrects it, in the order in which they are replayed.
        let order = if self.repo.is_some() {
            "(SELECT turn FROM stable_id WHERE event = event.id)"
        } else {
            "id"
        };
        let events: Vec<(i64, String, String)> = self
            .db
            .prepare(&format!(
                "SELECT id, at, payload FROM event WHERE id = ?1
                 OR (kind = 'correction' AND json_extract(payload, '$.target') = ?1)
                 ORDER BY id <> ?1, {order}"
            ))?
            .query_map([target], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        // What gps gave the decision last: its first text, or that of its latest amendment by gps.
        let mut given = None;
        for (row, at, payload) in events {
            let (title, reason) = match serde_json::from_str(&payload)? {
                Event::Decision { title, reason, .. } => (title, reason),
                Event::Correction {
                    change:
                        Change::Amend {
                            title: Some(title),
                            body: Some(reason),
                            ..
                        },
                    ..
                } => {
                    let text = Design { title, reason };
                    // An amendment by hand has another id than one of gps.
                    let id = design_id(&input.session, &text)?;
                    if self.find_derived(project, &id)? != Some(row) {
                        continue;
                    }
                    (text.title, text.reason)
                }
                _ => continue,
            };
            // A step can bring its design after it was stored. Then only this has its time.
            newest = newest.max(Some(at.parse()?));
            given = Some((title, reason));
        }
        let changed = given.is_none_or(|(title, reason)| {
            (title, reason) != (design.title.clone(), design.reason.clone())
        });
        Ok(changed && Some(input.at) > newest)
    }
}

impl Stored {
    fn text(&self) -> String {
        let mut out = match &self.step {
            Some(id) => format!("Recorded the step as #{id}"),
            None => "The step was already recorded".into(),
        };
        if let Some(id) = &self.decision {
            let _ = write!(out, ". Recorded its design as decision #{id}");
        }
        if let Some(id) = &self.amended {
            let _ = write!(out, ". Amended decision #{id} with the new design");
        }
        if self.hidden {
            out.push_str(". Text that was marked private or looks like a secret was left out");
        }
        if self.local_path {
            out.push_str(LOCAL_PATH_WARNING);
        }
        out
    }
}

impl Imported {
    pub fn text(&self) -> String {
        let mut out = format!(
            "Imported from .work/sessions: gps steps: {}, decisions from designs: {}, amended \
             decisions: {}",
            self.steps, self.decisions, self.amended
        );
        if self.hidden {
            out.push_str("\nText that was marked private or looks like a secret was left out");
        }
        if self.local_path > 0 {
            let _ = write!(
                out,
                "\nSteps with text that mentions a local folder path, which will be published with \
                 the event files: {}",
                self.local_path
            );
        }
        out
    }
}

impl Step {
    fn ticket(&self) -> Option<&str> {
        self.detail.get("ticket").and_then(Value::as_str)
    }

    /// The spec files of the capabilities that it changes.
    pub(crate) fn spec_files(&self) -> Vec<String> {
        self.spec
            .iter()
            .filter(|change| is_folder_name(&change.capability))
            .map(|change| spec_path(&change.capability))
            .collect()
    }

    /// The title of its entry, which search reads.
    pub(crate) fn title(&self, session: &str) -> String {
        let ticket = self.ticket().map(|t| format!(" {t}")).unwrap_or_default();
        format!("gps {}{ticket}, session {session}", self.event)
    }

    /// The details of its entry, which search reads.
    pub(crate) fn body(&self) -> String {
        let mut out = format!("phase: {}", self.phase);
        if let Some(size) = &self.size {
            let _ = write!(out, "\nsize: {size}");
        }
        for (name, value) in &self.detail {
            let _ = match value {
                Value::String(text) => write!(out, "\n{name}: {text}"),
                other => write!(out, "\n{name}: {other}"),
            };
        }
        for change in &self.spec {
            let _ = write!(out, "\nspec {}", change.capability);
            let renamed: Vec<_> = change
                .renamed
                .iter()
                .map(|r| format!("{} to {}", r.from, r.to))
                .collect();
            for (what, names) in [
                ("added", &change.added),
                ("modified", &change.modified),
                ("removed", &change.removed),
                ("renamed", &renamed),
            ] {
                if !names.is_empty() {
                    let _ = write!(out, "; {what} {}", names.join(", "));
                }
            }
        }
        out
    }

    pub(crate) fn texts(&mut self) -> Vec<&mut String> {
        fn strings<'a>(value: &'a mut Value, texts: &mut Vec<&'a mut String>) {
            match value {
                Value::String(text) => texts.push(text),
                Value::Array(list) => list.iter_mut().for_each(|v| strings(v, texts)),
                Value::Object(fields) => fields.values_mut().for_each(|v| strings(v, texts)),
                Value::Null | Value::Bool(_) | Value::Number(_) => {}
            }
        }
        let mut texts = vec![&mut self.event, &mut self.phase];
        texts.extend(&mut self.size);
        for value in self.detail.values_mut() {
            strings(value, &mut texts);
        }
        for change in &mut self.spec {
            texts.push(&mut change.capability);
            texts.extend(&mut change.added);
            texts.extend(&mut change.modified);
            texts.extend(&mut change.removed);
            for rename in &mut change.renamed {
                texts.extend([&mut rename.from, &mut rename.to]);
            }
        }
        texts
    }

    /// Hides secrets in the names of the fields of `detail`, which `texts` doesn't give.
    pub(crate) fn hide_names(&mut self) {
        let mut detail = Value::Object(std::mem::take(&mut self.detail));
        hide(&mut detail);
        if let Value::Object(detail) = detail {
            self.detail = detail;
        }
    }

    /// Whether the name of a field of `detail`, at any depth, answers to `found`.
    pub(crate) fn any_name(&self, found: &impl Fn(&str) -> bool) -> bool {
        fn within(value: &Value, found: &impl Fn(&str) -> bool) -> bool {
            match value {
                Value::Array(list) => list.iter().any(|v| within(v, found)),
                Value::Object(fields) => fields
                    .iter()
                    .any(|(name, value)| found(name) || within(value, found)),
                Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
            }
        }
        self.detail
            .iter()
            .any(|(name, value)| found(name) || within(value, found))
    }

    /// Removes what was written about the step. Its name and phase are words of gps, which say
    /// how far the session is.
    pub(crate) fn redact(&mut self, gone: &str) {
        let ticket = self.ticket().is_some();
        self.size = None;
        self.spec.clear();
        self.detail = Map::new();
        // Says that it was purged, also when the step had no text.
        self.detail.insert("purged".into(), gone.into());
        // The overview leaves ticket steps out of its latest events.
        if ticket {
            self.detail.insert("ticket".into(), gone.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{read_delta, read_resume};

    #[test]
    fn a_delta_gives_the_names_of_the_requirements_outside_code() {
        let text = "## ADDED Requirements\n### Requirement: New\n```\n### Requirement: Code\n```\n\
                    ## MODIFIED Requirements\n### Requirement: Changed\n\
                    ## REMOVED Requirements\n### Requirement: Gone\n\
                    ## RENAMED Requirements\n- FROM: `### Requirement: Old`\n- TO: Better\n";
        let change = read_delta("cart", text).unwrap();
        assert_eq!(change.added, ["New"]);
        assert_eq!(change.modified, ["Changed"]);
        assert_eq!(change.removed, ["Gone"]);
        assert_eq!(change.renamed[0].from, "Old");
        assert_eq!(change.renamed[0].to, "Better");
        assert!(read_delta("cart", "## Other\n").is_err());
    }

    #[test]
    fn a_fence_closes_only_on_a_bare_fence_that_is_as_long() {
        let text = "## ADDED Requirements\n````md\n```\n### Requirement: A\n~~~~\n\
                    ### Requirement: B\n```` rust\n### Requirement: C\n`````  \n\
                    ### Requirement: D\n";
        assert_eq!(read_delta("cart", text).unwrap().added, ["D"]);
    }

    #[test]
    fn a_resume_that_is_not_filled_in_has_no_size_or_design() {
        let text = "# Session: a\n**Size:** <!-- gps:fill x -->\n## Architecture & Approach\n\n\
                    <!-- gps:fill y -->\n";
        assert_eq!(read_resume(text), (None, None));
    }
}
