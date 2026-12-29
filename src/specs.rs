//! The living specs of a project, whose files gps sends. See docs/gps.md.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use jiff::Timestamp;
use rusqlite::{Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::event::{Change, Context, Event};
use crate::gps::{Rename, filled, nothing_else, read_fields, take};
use crate::project::{self, Project};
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
    /// The id of the version that it replaced.
    replaced: Option<String>,
    /// Without its link, to compare it with what is sent.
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
}

#[derive(Debug, Default, PartialEq)]
struct Counts {
    added: usize,
    changed: usize,
    removed: usize,
}

/// The spec file of a capability, from the top of the project.
pub(crate) fn spec_path(capability: &str) -> String {
    format!(".work/specs/{capability}/spec.md")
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
        !["", ".", ".."].contains(&capability.as_str()) && !capability.contains(['/', '\\']),
        "field \"capability\" must be the name of one folder, not \"{capability}\""
    );
    let version = |title: &str, text: &str| Version {
        capability: Some(capability.clone()),
        title: one_line(title),
        // As it is stored, to see later whether it changed.
        text: text.replace("\r\n", "\n").trim().to_owned(),
        replaces: None,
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

fn replacing(event: Event, replaces: Option<i64>) -> Event {
    match event {
        Event::Requirement(v) => Event::Requirement(Version { replaces, ..v }),
        Event::Capability(v) => Event::Capability(Version { replaces, ..v }),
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

/// Whether the newest version of what `event` is about was purged and said the same. A purged
/// version has only its id to tell.
fn is_purged(known: &[Known], event: &Event) -> Result<bool> {
    let about = subject(event);
    let newest = known.iter().rposition(|v| subject(&v.event) == about);
    let later = &known[newest.map_or(0, |index| index + 1)..];
    let purged: Vec<_> = later
        .iter()
        .filter(|v| subject(&v.event).is_none())
        .collect();
    // It came after the newest version that is left, or after one that is purged too, or it
    // replaced one of another name.
    let mut follows = vec![newest.map(|index| known[index].id.as_str())];
    for version in &purged {
        follows.extend([Some(version.id.as_str()), version.replaced.as_deref()]);
    }
    for follows in follows {
        let id = version_id(event, follows)?;
        if purged.iter().any(|v| v.id == id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes the versions in force that get a new name out of `current`, and gives them by that name.
/// A rename that was sent before changes nothing: its new name has a version in force by then, or
/// one that was purged.
fn take_renamed<'a>(
    spec: &Spec,
    known: &[Known],
    current: &mut HashMap<Subject, Vec<&'a Known>>,
) -> Result<HashMap<Subject, Vec<&'a Known>>> {
    let name = |name: &String| (spec.capability.clone(), name.clone());
    let mut renames = Vec::new();
    for rename in &spec.renamed {
        let to = name(&rename.to);
        let sent = spec
            .versions
            .iter()
            .find(|event| subject(event).as_ref() == Some(&to));
        if let Some(event) = sent
            && !is_purged(known, event)?
        {
            renames.push((name(&rename.from), to));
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
        // There can be more than one of a requirement, when two projects became one.
        let mut current: HashMap<Subject, Vec<&Known>> = HashMap::new();
        for version in known.iter().filter(|v| v.in_force) {
            if let Some(subject) = subject(&version.event) {
                current.entry(subject).or_default().push(version);
            }
        }
        let end = |version: &Known, by: Option<(i64, &str)>| -> Result<()> {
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
            self.append_derived(&tx, ctx, &event, &id)?;
            Ok(())
        };
        let mut stored = Stored {
            hidden: input.hidden,
            ..Stored::default()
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
                } else {
                    if is_new && is_purged(&known, event)? {
                        continue;
                    }
                    let replaced = old.pop();
                    let follows =
                        replaced.or_else(|| known.iter().rfind(|v| subject(&v.event) == about));
                    let id = version_id(event, follows.map(|v| v.id.as_str()))?;
                    let event = replacing(event.clone(), replaced.map(|v| v.row));
                    (self.append_derived(&tx, &ctx, &event, &id)?, id)
                };
                for version in old {
                    end(version, Some((row, &id)))?;
                }
                let counts = stored.counts(event);
                if is_new {
                    counts.added += 1;
                } else {
                    counts.changed += 1;
                }
            }
        }
        let mut removed: Vec<_> = current.into_values().flatten().collect();
        removed.sort_by_key(|version| version.row);
        for version in removed {
            end(version, None)?;
            stored.counts(&version.event).removed += 1;
        }
        tx.commit()?;
        Ok(stored)
    }

    /// Every version of the project's requirements and capabilities, oldest first.
    fn spec_versions(&self, project: &str) -> Result<Vec<Known>> {
        let mut versions = self.db.prepare(
            "SELECT v.id, v.derived_id, r.derived_id, v.payload, e.status = 'in force'
             FROM entry e JOIN event v ON v.id = e.id
             LEFT JOIN event r ON r.id = json_extract(v.payload, '$.replaces')
             WHERE e.project = ?1 AND e.kind IN ('requirement', 'capability') ORDER BY v.id",
        )?;
        let mut rows = versions.query([project])?;
        let mut known = Vec::new();
        while let Some(row) = rows.next()? {
            let event = serde_json::from_str(&row.get::<_, String>(3)?)?;
            known.push(Known {
                row: row.get(0)?,
                id: row.get(1)?,
                replaced: row.get(2)?,
                event: replacing(event, None),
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
        out
    }
}
