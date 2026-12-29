//! The living specs of a project, whose files gps sends. See docs/gps.md.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result, bail, ensure};
use jiff::Timestamp;
use rusqlite::{Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::event::{Change, Context, Event};
use crate::gps::{Rename, filled, nothing_else, read_fields, take};
use crate::project::{self, Project};
use crate::report::LOCAL_PATH_WARNING;
use crate::shared;
use crate::store::Store;

/// One text that a requirement had, or one title and purpose of a capability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    /// Only a purge takes it away.
    pub capability: Option<String>,
    /// The name of the requirement, or the title of the capability.
    pub title: String,
    /// The text of the requirement, or the purpose of the capability.
    pub text: String,
    /// The earlier version that this one replaces.
    pub replaces: Option<i64>,
    /// The earlier version that this one comes after when it replaces none, because that one was
    /// not in force any more. In a repo database only a link says for sure which one came first.
    pub follows: Option<i64>,
}

/// The living specs that were read and found to be as documented.
#[derive(Debug)]
pub struct Input {
    session: Option<String>,
    at: Option<Timestamp>,
    specs: Vec<Spec>,
    /// Some text was left out.
    hidden: bool,
}

#[derive(Debug)]
struct Spec {
    capability: String,
    /// The capability and then its requirements.
    versions: Vec<Event>,
    renamed: Vec<Rename>,
}

/// A version that is stored.
struct Known {
    row: i64,
    id: String,
    /// The id of the version that it replaced or came after.
    follows: Option<String>,
    /// Without its links, to compare it with what is sent.
    event: Event,
    in_force: bool,
}

/// What a version is of: a capability and the name of a requirement, which is empty for the
/// capability itself.
type Subject = (String, String);

/// What `record_specs` changed.
#[derive(Debug, Default)]
struct Stored {
    requirements: Counts,
    capabilities: Counts,
    hidden: bool,
    local_path: bool,
}

#[derive(Debug, Default, PartialEq)]
struct Counts {
    added: usize,
    changed: usize,
    removed: usize,
}

/// The capabilities in force of a project, by name.
#[derive(Debug, Serialize)]
pub struct Listed {
    pub project: String,
    pub capabilities: Vec<Capability>,
}

/// A capability in force.
#[derive(Debug, Serialize)]
pub struct Capability {
    pub capability: String,
    pub title: String,
    pub purpose: String,
    /// How many are in force.
    pub requirements: usize,
    /// The title and the purpose were purged, and are empty.
    #[serde(skip)]
    purged: bool,
}

/// One capability with its requirements in force.
#[derive(Debug, Serialize)]
pub struct Shown {
    pub project: String,
    pub capability: String,
    pub title: String,
    pub purpose: String,
    pub requirements: Vec<Requirement>,
    #[serde(skip)]
    purged: bool,
}

#[derive(Debug, Serialize)]
pub struct Requirement {
    pub id: String,
    pub name: String,
    pub text: String,
    pub at: String,
    pub session: Option<String>,
}

impl Listed {
    pub fn text(&self) -> String {
        if self.capabilities.is_empty() {
            return "No specs are stored for this project".into();
        }
        let lines: Vec<_> = self
            .capabilities
            .iter()
            .map(|c| {
                let (title, purpose) = if c.purged {
                    (PURGED, PURGED)
                } else {
                    (c.title.as_str(), c.purpose.as_str())
                };
                format!(
                    "{}: {} (requirements: {})\n  {}",
                    c.capability,
                    title,
                    c.requirements,
                    purpose.lines().next().unwrap_or_default()
                )
            })
            .collect();
        lines.join("\n")
    }
}

impl Shown {
    pub fn text(&self) -> String {
        let (title, purpose) = if self.purged {
            (PURGED, PURGED)
        } else {
            (self.title.as_str(), self.purpose.as_str())
        };
        let mut out = format!("# {}: {title}\n\n{purpose}", self.capability);
        for r in &self.requirements {
            let _ = write!(out, "\n\n## {}", r.name);
            if let Some(session) = &r.session {
                let _ = write!(out, "\nSession: {session}");
            }
            let _ = write!(out, "\n\n{}", r.text);
        }
        out
    }
}

/// Shown for the title and the purpose of a capability that were purged.
const PURGED: &str = "[purged]";

/// The spec file of a capability, from the top of the project.
pub(crate) fn spec_path(capability: &str) -> String {
    format!(".work/specs/{capability}/spec.md")
}

/// Whether a capability can be the folder of a spec file.
pub(crate) fn is_folder_name(capability: &str) -> bool {
    !["", ".", ".."].contains(&capability) && !capability.contains(['/', '\\'])
}

/// Makes the stored specs of the project in `dir` equal to those given as JSON. `db` is the
/// per-user database.
pub fn record(db: &Path, dir: &Path, input: &str) -> Result<String> {
    // Before anything is opened: input that is refused changes nothing.
    let input = parse(input)?;
    let mut store = shared::open(db, dir)?;
    let ctx = Context {
        at: input.at.map(|at| at.to_string()),
        project: Project::find(dir)?.register(&mut store)?,
        session: input.session.clone(),
        commit: project::head(dir),
        paths: Vec::new(),
    };
    Ok(store.record_specs(&ctx, &input)?.text())
}

/// Reads the living specs. An error names the field that is not as documented.
fn parse(text: &str) -> Result<Input> {
    let (mut fields, hidden) = read_fields(text)?;
    let session: Option<String> = take(&mut fields, "session")?;
    if let Some(session) = &session {
        filled("session", session)?;
    }
    let at: Option<String> = take(&mut fields, "at")?;
    let at = at
        .map(|at| {
            at.parse()
                .with_context(|| format!("field \"at\" is not an RFC 3339 time: \"{at}\""))
        })
        .transpose()?;
    let sent: Vec<Map<String, Value>> = take(&mut fields, "specs")?;
    nothing_else(&fields)?;
    let mut capabilities = HashSet::new();
    let mut specs = Vec::new();
    for (index, fields) in sent.into_iter().enumerate() {
        let spec = read_spec(fields).with_context(|| format!("specs[{index}]"))?;
        ensure!(
            capabilities.insert(spec.capability.clone()),
            "field \"capability\" has \"{}\" twice",
            spec.capability
        );
        specs.push(spec);
    }
    Ok(Input {
        session,
        at,
        specs,
        hidden,
    })
}

fn read_spec(mut fields: Map<String, Value>) -> Result<Spec> {
    let capability = one_line(&take::<String>(&mut fields, "capability")?);
    ensure!(
        is_folder_name(&capability),
        "field \"capability\" must be the name of one folder, not \"{capability}\""
    );
    let version = |title: &str, text: &str| Version {
        capability: Some(capability.clone()),
        title: one_line(title),
        // As it is stored, to see later whether it changed.
        text: text.replace("\r\n", "\n").trim().to_owned(),
        replaces: None,
        follows: None,
    };
    let title: String = take(&mut fields, "title")?;
    let purpose: String = take(&mut fields, "purpose")?;
    let mut versions = vec![Event::Capability(version(&title, &purpose))];
    let requirements: Vec<Map<String, Value>> = take(&mut fields, "requirements")?;
    let mut names = HashSet::new();
    for (index, mut fields) in requirements.into_iter().enumerate() {
        let mut read = || -> Result<Version> {
            let name: String = take(&mut fields, "name")?;
            filled("name", &name)?;
            let text: String = take(&mut fields, "text")?;
            nothing_else(&fields)?;
            let requirement = version(&name, &text);
            let name = &requirement.title;
            ensure!(
                names.insert(name.clone()),
                "field \"name\" has \"{name}\" twice"
            );
            Ok(requirement)
        };
        let requirement = read().with_context(|| format!("requirements[{index}]"))?;
        versions.push(Event::Requirement(requirement));
    }
    let mut renamed = take::<Option<Vec<Rename>>>(&mut fields, "renamed")?.unwrap_or_default();
    for rename in &mut renamed {
        for (field, name) in [
            ("renamed.from", &mut rename.from),
            ("renamed.to", &mut rename.to),
        ] {
            filled(field, name)?;
            *name = one_line(name);
        }
    }
    nothing_else(&fields)?;
    Ok(Spec {
        capability,
        versions,
        renamed,
    })
}

/// As the title of an entry holds it.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Nothing for a purged version, which doesn't say what it is of.
fn subject(event: &Event) -> Option<Subject> {
    match event {
        Event::Requirement(v) => Some((v.capability.clone()?, v.title.clone())),
        Event::Capability(v) => Some((v.capability.clone()?, String::new())),
        _ => None,
    }
}

fn linked(event: Event, replaces: Option<i64>, follows: Option<i64>) -> Event {
    let link = |v| Version {
        replaces,
        follows,
        ..v
    };
    match event {
        Event::Requirement(v) => Event::Requirement(link(v)),
        Event::Capability(v) => Event::Capability(link(v)),
        other => other,
    }
}

/// The id of a version that comes after the version `follows`. A text that comes back after
/// another one, or after it was removed, is a new version this way.
fn version_id(event: &Event, follows: Option<&str>) -> Result<String> {
    let says = match event {
        Event::Requirement(v) | Event::Capability(v) => Some((&v.capability, &v.title, &v.text)),
        _ => None,
    };
    shared::derived(&("gps-spec", event.kind(), says, follows))
}

/// Whether a version that says the same as `event` was purged, which has only its id to tell. What
/// was stored after it makes no difference: once two branches are merged, that only says which of
/// them recorded last.
fn is_purged(known: &[Known], event: &Event) -> Result<bool> {
    for version in known.iter().filter(|v| subject(&v.event).is_none()) {
        if version.id == version_id(event, version.follows.as_deref())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes the versions in force that get a new name out of `current`, and gives them by that name.
///
/// An input can name a rename that was made before, which changes nothing then. It is known by one
/// of these: its new name has a version in force, or one that was purged with the text that is
/// sent, or its old name is in use again and has the text that is sent.
fn take_renamed<'a>(
    spec: &Spec,
    known: &[Known],
    current: &mut HashMap<Subject, Vec<&'a Known>>,
) -> Result<HashMap<Subject, Vec<&'a Known>>> {
    let name = |name: &String| (spec.capability.clone(), name.clone());
    let mut renames = Vec::new();
    for rename in &spec.renamed {
        let (from, to) = (name(&rename.from), name(&rename.to));
        let sent = |name: &Subject| {
            let mut versions = spec.versions.iter();
            versions.find(|event| subject(event).as_ref() == Some(name))
        };
        let in_use = current
            .get(&from)
            .is_some_and(|old| old.iter().any(|v| sent(&from) == Some(&v.event)));
        if let Some(event) = sent(&to)
            && !in_use
            && !is_purged(known, event)?
        {
            renames.push((from, to));
        }
    }
    let mut renamed = HashMap::new();
    // One rename can free the name that another one needs, so this looks again after each.
    while let Some((from, to)) = renames.iter().find(|(from, to)| {
        !current.contains_key(to) && !renamed.contains_key(to) && current.contains_key(from)
    }) {
        renamed.insert(to.clone(), current.remove(from).unwrap_or_default());
    }
    Ok(renamed)
}

impl Store {
    /// Stores what differs between the specs and those that the project has, all or nothing.
    fn record_specs(&self, ctx: &Context, input: &Input) -> Result<Stored> {
        // What is looked up stays so until what follows from it is added.
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let known = self.spec_versions(&ctx.project)?;
        // There can be more than one of a requirement, when two projects became one or two branches
        // were merged. Their order is the same in every clone, and so is the one that stays.
        let mut current: HashMap<Subject, Vec<&Known>> = HashMap::new();
        for version in known.iter().filter(|v| v.in_force) {
            if let Some(subject) = subject(&version.event) {
                current.entry(subject).or_default().push(version);
            }
        }
        let mut stored = Stored {
            hidden: input.hidden,
            ..Stored::default()
        };
        let mut removed = Vec::new();
        let mut rows = Vec::new();
        let mut add = |ctx: &Context, event: &Event, id: &str| -> Result<i64> {
            let row = self.insert_derived(&tx, ctx, event, id)?;
            rows.push(row);
            Ok(row)
        };
        // How a version ends, for `add`.
        let end = |version: &Known, by: Option<(i64, &str)>| -> Result<(Event, String)> {
            let (change, reason) = match by {
                Some((by, _)) => (Change::ReplacedBy { by }, ""),
                None => (Change::Withdraw, "Removed from the spec"),
            };
            let event = Event::Correction {
                target: version.row,
                change,
                reason: reason.into(),
            };
            let id = shared::derived(&("gps-spec-end", &version.id, by.map(|(_, id)| id)))?;
            Ok((event, id))
        };
        for spec in &input.specs {
            let ctx = Context {
                paths: vec![spec_path(&spec.capability)],
                ..ctx.clone()
            };
            let mut renamed = take_renamed(spec, &known, &mut current)?;
            for event in &spec.versions {
                let about = subject(event);
                let mut old = about
                    .as_ref()
                    .and_then(|about| current.remove(about).or_else(|| renamed.remove(about)))
                    .unwrap_or_default();
                let is_new = old.is_empty();
                let (row, id) = if let Some(same) = old.iter().rposition(|v| v.event == *event) {
                    let same = old.remove(same);
                    if old.is_empty() {
                        continue;
                    }
                    (same.row, same.id.clone())
                } else if is_purged(&known, event)? {
                    // The text must not come back, and what is in force is not in the spec any more.
                    removed.extend(old);
                    continue;
                } else {
                    let replaced = old.pop();
                    let follows = match replaced {
                        Some(_) => None,
                        None => known.iter().rfind(|v| subject(&v.event) == about),
                    };
                    let id = version_id(event, replaced.or(follows).map(|v| v.id.as_str()))?;
                    let link = |version: Option<&Known>| version.map(|v| v.row);
                    let mut event = linked(event.clone(), link(replaced), link(follows));
                    stored.local_path |= self.mentions_folder(&mut event);
                    (add(&ctx, &event, &id)?, id)
                };
                for version in old {
                    let (event, end_id) = end(version, Some((row, &id)))?;
                    add(&ctx, &event, &end_id)?;
                }
                let counts = stored.counts(event);
                if is_new {
                    counts.added += 1;
                } else {
                    counts.changed += 1;
                }
            }
        }
        removed.extend(current.into_values().flatten());
        removed.sort_by_key(|version| version.row);
        for version in removed {
            let (event, id) = end(version, None)?;
            add(ctx, &event, &id)?;
            stored.counts(&version.event).removed += 1;
        }
        if let Some(repo) = &self.repo {
            repo.publish(&tx, &rows)?;
        }
        tx.commit()?;
        Ok(stored)
    }

    /// The capabilities in force of a project.
    pub fn capabilities(&self, project: &str) -> Result<Listed> {
        // A purged capability version doesn't say what it was of, so requirements in force are
        // what is left to know the capability by.
        let mut found = self.db.prepare(
            "SELECT capability, title, purpose, requirements, 0 FROM specs WHERE project = ?1
             UNION ALL
             SELECT capability, '', '', count(*), 1 FROM requirements
             WHERE project = ?1 AND in_force
               AND capability NOT IN (SELECT capability FROM specs WHERE project = ?1)
             GROUP BY capability
             ORDER BY capability, title, purpose",
        )?;
        let mut capabilities = found
            .query_map([project], |r| {
                Ok(Capability {
                    capability: r.get(0)?,
                    title: r.get(1)?,
                    purpose: r.get(2)?,
                    requirements: r.get::<_, i64>(3)? as usize,
                    purged: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // Two can be in force until the next send, after two branches were merged.
        capabilities.dedup_by(|a, b| a.capability == b.capability);
        Ok(Listed {
            project: project.to_owned(),
            capabilities,
        })
    }

    /// A capability in force and its requirements in force, by name.
    pub fn capability(&self, project: &str, capability: &str) -> Result<Shown> {
        let listed = self.capabilities(project)?.capabilities;
        let Some(found) = listed.into_iter().find(|c| c.capability == capability) else {
            bail!("there is no capability \"{capability}\" in force for this project");
        };
        let mut requirements = self.db.prepare(
            // The id is a number in the per-user database and text in a repo database.
            "SELECT CAST(id AS TEXT), name, text, at, session FROM requirements
             WHERE project = ?1 AND capability = ?2 AND in_force ORDER BY name, text",
        )?;
        let requirements = requirements
            .query_map([project, capability], |r| {
                Ok(Requirement {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    text: r.get(2)?,
                    at: r.get(3)?,
                    session: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Shown {
            project: project.to_owned(),
            capability: found.capability,
            title: found.title,
            purpose: found.purpose,
            requirements,
            purged: found.purged,
        })
    }

    /// Every version of the project's requirements and capabilities, oldest first.
    fn spec_versions(&self, project: &str) -> Result<Vec<Known>> {
        // A repo database has the ids and the order of events in a table of its own.
        let [id, follows, order] = if self.repo.is_some() {
            [
                "(SELECT id FROM stable_id WHERE event = v.id)",
                "(SELECT id FROM stable_id WHERE event = f.id)",
                "(SELECT turn FROM stable_id WHERE event = v.id)",
            ]
        } else {
            ["v.derived_id", "f.derived_id", "v.id"]
        };
        let mut versions = self.db.prepare(&format!(
            "SELECT v.id, {id}, {follows}, v.payload, e.status = 'in force'
             FROM entry e JOIN event v ON v.id = e.id
             LEFT JOIN event f ON f.id = coalesce(json_extract(v.payload, '$.replaces'),
                                                  json_extract(v.payload, '$.follows'))
             WHERE e.project = ?1 AND e.kind IN ('requirement', 'capability') ORDER BY {order}",
        ))?;
        let mut rows = versions.query([project])?;
        let mut known = Vec::new();
        while let Some(row) = rows.next()? {
            let event = serde_json::from_str(&row.get::<_, String>(3)?)?;
            known.push(Known {
                row: row.get(0)?,
                id: row.get(1)?,
                follows: row.get(2)?,
                event: linked(event, None, None),
                in_force: row.get(4)?,
            });
        }
        Ok(known)
    }
}

impl Stored {
    fn counts(&mut self, event: &Event) -> &mut Counts {
        match event {
            Event::Capability(_) => &mut self.capabilities,
            _ => &mut self.requirements,
        }
    }

    fn text(&self) -> String {
        let nothing = Counts::default();
        let mut out = if self.requirements == nothing && self.capabilities == nothing {
            "The specs were already stored".to_owned()
        } else {
            let list = |c: &Counts| {
                format!(
                    "{} added, {} changed, {} removed",
                    c.added, c.changed, c.removed
                )
            };
            format!(
                "Stored the specs. Requirements: {}. Capabilities: {}",
                list(&self.requirements),
                list(&self.capabilities)
            )
        };
        if self.hidden {
            out.push_str(". Text that was marked private or looks like a secret was left out");
        }
        if self.local_path {
            out.push_str(LOCAL_PATH_WARNING);
        }
        out
    }
}
