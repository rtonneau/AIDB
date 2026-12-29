//! The test that existing tools were measured with, on a real project history.
//!
//! cargo run --release --example trial -- <folder with 50.jsonl, 500.jsonl, 5000.jsonl, q.json>

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use aidb::event::{Change, Context, Event};
use aidb::recall::Scope;
use aidb::store::{Commit, Store};
use anyhow::{Context as _, Result, ensure};
use serde_json::Value;

fn main() -> Result<()> {
    let dir = std::env::args().nth(1).context("which folder?")?;
    let dir = Path::new(&dir);
    for size in [50, 500, 5000] {
        let path = std::env::temp_dir().join(format!("aidb-trial-{size}.db"));
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{end}", path.display()));
        }
        let mut store = Store::open(&path)?;
        let start = Instant::now();
        let ids = load(
            &mut store,
            &std::fs::read_to_string(dir.join(format!("{size}.jsonl")))?,
        )?;
        println!(
            "\n{size} events: loaded in {:?} into {}",
            start.elapsed(),
            path.display()
        );
        let start = Instant::now();
        let overview = store.overview("cosmos")?;
        let time = start.elapsed();
        let chars = overview.chars().count();
        println!("overview: {chars} characters in {time:?}");
        ensure!(chars <= 4_000);
        std::fs::write(path.with_extension("txt"), &overview)?;
        let start = Instant::now();
        println!(
            "rebuild: {} events in {:?}",
            store.rebuild()?,
            start.elapsed()
        );
        ensure!(
            store.overview("cosmos")? == overview,
            "rebuild changed the overview"
        );
        if size == 5000 {
            questions(&store, &ids, &std::fs::read_to_string(dir.join("q.json"))?)?;
        }
    }
    Ok(())
}

fn load(store: &mut Store, lines: &str) -> Result<HashMap<String, String>> {
    let (mut by_ref, mut refs) = (HashMap::new(), HashMap::new());
    let mut dead = Vec::new();
    for line in lines.lines() {
        let row: Value = serde_json::from_str(line)?;
        let text = |key: &str| row[key].as_str().unwrap_or_default().to_owned();
        if row["kind"] == "commit" {
            let commit = Commit {
                sha: text("key"),
                at: text("date"),
                title: text("title"),
            };
            store.append_commits("cosmos", &[commit])?;
            continue;
        }
        let ctx = Context {
            at: Some(text("date")),
            project: "cosmos".into(),
            ..Context::default()
        };
        let id = store.append(
            &ctx,
            &Event::Decision {
                title: text("title"),
                reason: Some(text("body"))
                    .filter(|b| !b.is_empty())
                    .unwrap_or("-".into()),
                topic: None,
                replaces: None,
            },
        )?;
        let status = text("status");
        let lower = status.to_lowercase();
        if ["supersed", "abandon", "reject"]
            .iter()
            .any(|w| lower.contains(w))
        {
            dead.push((id, status));
        }
        by_ref.insert(text("key"), id);
        refs.insert(id.to_string(), text("key"));
    }
    for (target, status) in dead {
        let by = status
            .strip_prefix("SUPERSEDED by ")
            .and_then(|r| by_ref.get(r));
        let change = by.map_or(Change::Withdraw, |by| Change::ReplacedBy { by: *by });
        let ctx = Context {
            project: "cosmos".into(),
            ..Context::default()
        };
        let reason = status.clone();
        store.append(
            &ctx,
            &Event::Correction {
                target,
                change,
                reason,
            },
        )?;
    }
    Ok(refs)
}

fn questions(store: &Store, refs: &HashMap<String, String>, json: &str) -> Result<()> {
    let questions: Vec<(String, String, String)> = serde_json::from_str(json)?;
    let mut found = [0, 0];
    for (question, right, keywords) in &questions {
        for (n, query) in [question, keywords].into_iter().enumerate() {
            let hits = store.recall(Some("cosmos"), query, Scope::Decisions, 5)?;
            let place = hits.iter().position(|h| refs[&h.id] == *right);
            found[n] += usize::from(place.is_some());
            if n == 0 {
                let place = place.map_or("not found".into(), |p| format!("place {}", p + 1));
                println!("{right}: {place} - {question}");
            }
        }
    }
    println!(
        "found by question: {}, by keyword: {}, of {}",
        found[0],
        found[1],
        questions.len()
    );
    Ok(())
}
