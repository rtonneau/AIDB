//! Connecting a project to Claude Code, and taking the connection out again.
//!
//! Only entries that belong to aidb are changed. All files are read and checked before the
//! first one is written, so a file that can't be understood stops everything.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Map, Value, json};

use crate::{gps, project, shared};

const START: &str = "<!-- aidb:start -->";
const END: &str = "<!-- aidb:end -->";
const GUIDE: &str = include_str!("guide.md");
/// What git must not track of a repo database: the local file, its journals and what is about to
/// replace an event file.
const IGNORED: &str = ".work/aidb/local.db*";
/// How git treats the event files: it leaves them as aidb wrote them, line endings included.
const ATTRIBUTES: &str = ".work/aidb/events/*.jsonl -text -filter";
/// What git must track: the file that marks a repo database, and event files. Their names are
/// random, so one stands for all.
const TRACKED: [&str; 2] = [".work/aidb/format", ".work/aidb/events/a0000000.jsonl"];
const NEW_SESSION: &str =
    "Start a new Claude Code session here, and approve the aidb server when it asks";

/// The hooks for each Claude Code event.
fn wanted_hooks() -> [(&'static str, Value); 4] {
    let hook = |name: &str, seconds: u64| json!({ "type": "command", "command": "aidb", "args": ["hook", name], "timeout": seconds });
    let after = |rule: &str| {
        let mut hook = hook("remind", 10);
        hook["if"] = rule.into();
        hook
    };
    [
        (
            "SessionStart",
            json!({ "hooks": [hook("session-start", 30)] }),
        ),
        ("UserPromptSubmit", json!({ "hooks": [hook("remind", 10)] })),
        (
            "PostToolUse",
            json!({
                "matcher": "Bash|PowerShell",
                "hooks": [after("Bash(git commit *)"), after("PowerShell(git commit *)")]
            }),
        ),
        ("SessionEnd", json!({ "hooks": [hook("session-end", 10)] })),
    ]
}

pub fn init(dir: &Path) -> Result<()> {
    ensure_on_path()?;
    apply(dir, true, false)?;
    println!("{NEW_SESSION}");
    Ok(())
}

/// Connects the project, and keeps its memory in the repository from now on. `per_user` is the
/// database that its history is copied from, which stays as it is.
pub fn repo(dir: &Path, per_user: &Path) -> Result<()> {
    ensure_on_path()?;
    // All that can refuse comes before the first write.
    ensure_tracked(dir)?;
    shared::check(dir)?;
    let history = shared::history(per_user, dir)?;
    apply(dir, true, true)?;
    shared::create(dir)?;
    let mut store = shared::open(per_user, dir)?;
    let copied = shared::add(&mut store, history)?;
    project::sync(&mut store, dir)?;
    println!(
        "Copied from the per-user database: decisions: {}, notes: {}, corrections: {}, session \
         summaries: {}",
        copied.decisions, copied.notes, copied.corrections, copied.summaries
    );
    if copied.steps > 0 {
        println!("gps steps: {}", copied.steps);
    }
    if copied.specs > 0 {
        println!(
            "Versions of requirements and capabilities: {}",
            copied.specs
        );
    }
    if copied.local_path > 0 {
        println!(
            "Entries that mention a local folder path, which will be published with the event \
             files: {}",
            copied.local_path
        );
    }
    println!(
        "Review them, and what is imported next, before you commit .work/aidb, because everyone \
         who gets the repository can read it. Each line of the files in .work/aidb/events is one \
         event"
    );
    // After the copy, so that what was recorded at the time comes first, and after the report of
    // it, which a failure here must not hide.
    let imported = gps::import(&mut store, dir).context(
        "the project is connected and its history copied, but the gps sessions were not \
         imported. Run aidb gps import to try again",
    );
    if let Ok(imported) = &imported {
        println!("{}", imported.text());
    }
    println!("{NEW_SESSION}");
    imported?;
    Ok(())
}

pub fn undo(dir: &Path) -> Result<()> {
    apply(dir, false, false)?;
    if shared::local_path(dir).is_some() {
        println!(".work/aidb/: left in place, so this project still keeps its memory there");
    }
    Ok(())
}

fn ensure_on_path() -> Result<()> {
    ensure!(
        on_path(),
        "aidb is not on your PATH, so Claude Code can't start it. Run cargo install --path . in \
         the aidb folder first"
    );
    Ok(())
}

/// Refuses when git would not track what is to be shared.
fn ensure_tracked(dir: &Path) -> Result<()> {
    let top = project::top(dir);
    for path in TRACKED {
        let out = Command::new("git")
            .arg("-C")
            .arg(&top)
            .args(["check-ignore", "-q", path])
            .output()
            .context("could not run git")?;
        match out.status.code() {
            Some(1) => {}
            Some(0) => bail!(
                "git ignores {path}, so it would not be shared. Change the ignore rule first: \
                 git check-ignore -v {path} shows it"
            ),
            _ => bail!(
                "a repo database needs a git repository: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        }
    }
    Ok(())
}

/// Adds what connects the project, or takes it out. `repo` adds what a repo database needs.
fn apply(dir: &Path, add: bool, repo: bool) -> Result<()> {
    let top = std::fs::canonicalize(project::top(dir))
        .with_context(|| format!("could not find the folder {}", dir.display()))?;
    let home = dirs::home_dir().and_then(|home| std::fs::canonicalize(home).ok());
    ensure!(
        home.as_ref() != Some(&top),
        "this is your home folder, where the settings are for all projects. Run this in a project"
    );
    let guide = ["CLAUDE.md", ".claude/CLAUDE.md"]
        .map(|name| top.join(name))
        .into_iter()
        .find(|path| path.exists())
        .unwrap_or_else(|| top.join("CLAUDE.md"));
    let mut edits = vec![
        Edit::json(top.join(".claude").join("settings.json"), |v| hooks(v, add))?,
        Edit::json(top.join(".mcp.json"), |v| server(v, add))?,
        Edit::text(guide, |old| guide_text(old, add))?,
    ];
    if repo {
        for (name, line) in [(".gitignore", IGNORED), (".gitattributes", ATTRIBUTES)] {
            edits.push(Edit::text(top.join(name), |old| Ok(add_line(old, line)))?);
        }
    }
    for edit in edits {
        edit.write(&top)?;
    }
    Ok(())
}

struct Edit {
    path: PathBuf,
    old: Option<String>,
    /// Empty when nothing is left, so that the file can go.
    new: String,
}

impl Edit {
    fn text(path: PathBuf, change: impl FnOnce(&str) -> Result<String>) -> Result<Self> {
        let old = match std::fs::read_to_string(&path) {
            Ok(old) => Some(old),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(e).with_context(|| format!("could not read {}", path.display()));
            }
        };
        let new = change(old.as_deref().unwrap_or_default())
            .with_context(|| format!("could not change {}. Nothing is changed", path.display()))?;
        Ok(Self { path, old, new })
    }

    fn json(
        path: PathBuf,
        change: impl FnOnce(&mut Map<String, Value>) -> Result<()>,
    ) -> Result<Self> {
        Self::text(path, |old| {
            let text = old.trim_start_matches('\u{feff}');
            let before: Map<String, Value> = if text.trim().is_empty() {
                Map::new()
            } else {
                serde_json::from_str(text).context("it is not plain JSON")?
            };
            let mut after = before.clone();
            change(&mut after)?;
            if after == before {
                // Keeps the layout of a file that is already right.
                return Ok(old.to_owned());
            }
            if after.is_empty() {
                return Ok(String::new());
            }
            Ok(serde_json::to_string_pretty(&after)? + "\n")
        })
    }

    fn write(self, top: &Path) -> Result<()> {
        let name = self.path.strip_prefix(top).unwrap_or(&self.path).display();
        if self.old.as_deref().unwrap_or_default() == self.new {
            println!("{name}: nothing to change");
            return Ok(());
        }
        if self.new.is_empty() {
            std::fs::remove_file(&self.path)?;
            println!("{name}: removed, it held nothing else");
            return Ok(());
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&self.path, self.new)
            .with_context(|| format!("could not write {}", self.path.display()))?;
        let what = if self.old.is_some() {
            "changed"
        } else {
            "created"
        };
        println!("{name}: {what}");
        Ok(())
    }
}

fn hooks(settings: &mut Map<String, Value>, add: bool) -> Result<()> {
    if !add && !settings.contains_key("hooks") {
        return Ok(());
    }
    let hooks = object(settings, "hooks")?;
    for (event, wanted) in wanted_hooks() {
        if !add && !hooks.contains_key(event) {
            continue;
        }
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .with_context(|| format!("hooks.{event} is not a list"))?;
        if add && groups.contains(&wanted) {
            continue;
        }
        groups.retain_mut(|group| {
            let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = list.len();
            list.retain(|hook| !(hook["command"] == "aidb" && hook["args"][0] == "hook"));
            before == list.len() || !list.is_empty()
        });
        if add {
            groups.push(wanted);
        } else if groups.is_empty() {
            hooks.shift_remove(event);
        }
    }
    if !add && hooks.is_empty() {
        settings.shift_remove("hooks");
    }
    Ok(())
}

fn server(config: &mut Map<String, Value>, add: bool) -> Result<()> {
    if add {
        let entry = json!({ "type": "stdio", "command": "aidb", "args": ["mcp"] });
        object(config, "mcpServers")?.insert("aidb".into(), entry);
    } else if config.contains_key("mcpServers") {
        let servers = object(config, "mcpServers")?;
        servers.shift_remove("aidb");
        if servers.is_empty() {
            config.shift_remove("mcpServers");
        }
    }
    Ok(())
}

fn object<'a>(map: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Map<String, Value>> {
    map.entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .with_context(|| format!("{key} is not an object"))
}

/// Puts the guide at the end of the file, or where it already is.
fn guide_text(old: &str, add: bool) -> Result<String> {
    let newline = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let block = format!("{START}\n{}\n{END}", GUIDE.trim()).replace('\n', newline);
    let Some(start) = old.find(START) else {
        ensure!(!old.contains(END), "it has {END} without {START}");
        return Ok(match (add, old.trim().is_empty()) {
            (false, _) => old.to_owned(),
            (true, true) => block + newline,
            (true, false) => format!("{}{newline}{newline}{block}{newline}", old.trim_end()),
        });
    };
    let len = old[start..]
        .find(END)
        .with_context(|| format!("it has {START} without {END}"))?;
    let (before, after) = (&old[..start], &old[start + len + END.len()..]);
    if add {
        return Ok(format!("{before}{block}{after}"));
    }
    let (before, after) = (before.trim_end(), after.trim_start());
    Ok(match (before.is_empty(), after.is_empty()) {
        (true, _) => after.to_owned(),
        (false, true) => format!("{before}{newline}"),
        (false, false) => format!("{before}{newline}{newline}{after}"),
    })
}

/// Adds a line that is not there yet.
fn add_line(old: &str, line: &str) -> String {
    if old.lines().any(|there| there.trim_end() == line) {
        return old.to_owned();
    }
    let newline = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let end = if old.is_empty() || old.ends_with('\n') {
        ""
    } else {
        newline
    };
    format!("{old}{end}{line}{newline}")
}

fn on_path() -> bool {
    let name = format!("aidb{}", std::env::consts::EXE_SUFFIX);
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(&name).is_file()))
}
