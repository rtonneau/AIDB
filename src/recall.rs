//! Finding past decisions and other entries.

use anyhow::Result;
use rusqlite::{Row, params};

use crate::store::{Related, Store};

/// Words that say nothing about the subject of a question.
const COMMON: &[&str] = &[
    "a", "about", "an", "and", "any", "are", "as", "at", "be", "but", "by", "can", "could", "did",
    "do", "does", "for", "from", "had", "has", "have", "how", "i", "if", "in", "is", "it", "its",
    "not", "of", "on", "one", "or", "our", "should", "still", "that", "the", "their", "them",
    "then", "there", "they", "this", "to", "us", "use", "using", "was", "we", "were", "what",
    "when", "where", "which", "who", "why", "will", "with", "without", "would", "you",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Decisions,
    /// The requirements and capabilities of the living specs.
    Requirements,
    Others,
}

impl Scope {
    fn filter(self) -> &'static str {
        match self {
            Self::Decisions => "e.kind = 'decision'",
            Self::Requirements => "e.kind IN ('requirement', 'capability')",
            Self::Others => "e.kind NOT IN ('decision', 'requirement', 'capability')",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub project: String,
    pub at: String,
    pub kind: String,
    /// For a note: finding, problem or question.
    pub note_type: Option<String>,
    pub title: String,
    pub body: String,
    pub topic: Option<String>,
    pub status: String,
    pub status_note: Option<String>,
    pub replaced_by: Option<(String, String)>,
    /// The session that recorded it.
    pub session: Option<String>,
    /// Files and folders that it is about, as they were called when it was recorded.
    pub paths: Vec<String>,
}

const COLUMNS: &str = "e.id, e.project, e.at, e.kind, e.title, e.body, e.topic, e.status,
    e.status_note, r.id, r.title, e.paths, e.note_type, e.session";

fn read_hit(store: &Store, r: &Row) -> rusqlite::Result<Hit> {
    let newer: Option<i64> = r.get(9)?;
    let paths: String = r.get(11)?;
    Ok(Hit {
        id: store.name(r.get(0)?)?,
        project: r.get(1)?,
        at: r.get(2)?,
        kind: r.get(3)?,
        note_type: r.get(12)?,
        title: r.get(4)?,
        body: r.get(5)?,
        topic: r.get(6)?,
        status: r.get(7)?,
        status_note: r.get(8)?,
        replaced_by: newer
            .map(|id| Ok::<_, rusqlite::Error>((store.name(id)?, r.get(10)?)))
            .transpose()?,
        session: r.get(13)?,
        paths: serde_json::from_str(&paths).unwrap_or_default(),
    })
}

impl Store {
    /// The best matches first. Searches all projects when `project` is absent.
    pub fn recall(
        &self,
        project: Option<&str>,
        query: &str,
        scope: Scope,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        let Some(words) = match_any(query) else {
            return Ok(Vec::new());
        };
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM entry_text t JOIN entry e ON e.id = t.rowid
             LEFT JOIN entry r ON r.id = e.replaced_by
             WHERE entry_text MATCH ?1 AND (?2 IS NULL OR e.project = ?2)
               AND {}
             ORDER BY bm25(entry_text, 3.0, 1.0, 2.0), e.at DESC LIMIT ?3",
            scope.filter()
        ))?;
        let hits = stmt
            .query_map(params![words, project, limit as i64], |r| read_hit(self, r))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(hits)
    }

    /// Everything in the project that says which files it is about. What still holds comes
    /// first, then the newest. Keeps only entries with a word of `query` when there is one.
    pub fn with_paths(&self, project: &str, query: &str, scope: Scope) -> Result<Vec<Hit>> {
        let words = match_any(query);
        let mut stmt = self.db.prepare(&format!(
            "SELECT {COLUMNS} FROM entry e LEFT JOIN entry r ON r.id = e.replaced_by
             WHERE e.project = ?1 AND {} AND e.paths <> '[]'
               AND (?2 IS NULL OR e.id IN (
                   SELECT rowid FROM entry_text WHERE entry_text MATCH ?2))
             ORDER BY e.status IN ('in force', 'open', 'noted') DESC, e.at DESC, e.id DESC",
            scope.filter()
        ))?;
        let hits = stmt
            .query_map(params![project, words], |r| read_hit(self, r))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(hits)
    }

    /// Other decisions in force on the same subject as decision `id`.
    pub fn related(&self, id: i64, limit: usize) -> Result<Vec<Related>> {
        let (project, title, topic): (String, String, Option<String>) = self.db.query_row(
            "SELECT project, title, topic FROM entry WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let words = match_any(&title).unwrap_or_else(|| "\"\"".into());
        let mut stmt = self.db.prepare(
            "SELECT id, title FROM entry
             WHERE project = ?1 AND kind = 'decision' AND status = 'in force' AND id <> ?2
               AND (topic = ?3 OR id IN (
                   SELECT rowid FROM entry_text WHERE entry_text MATCH ?4 ORDER BY rank LIMIT 20))
             ORDER BY coalesce(topic = ?3, 0) DESC, at DESC, id DESC LIMIT ?5",
        )?;
        let related = stmt
            .query_map(params![project, id, topic, words, limit as i64], |r| {
                Ok(Related {
                    id: self.name(r.get(0)?)?,
                    title: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(related)
    }
}

/// Turns free text into a search for any of its words. Quoting each word means
/// that nothing a person types is read as a search operator.
fn match_any(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let quote = |words: Vec<&String>| {
        let quoted: Vec<_> = words.iter().map(|w| format!("\"{w}\"")).collect();
        (!quoted.is_empty()).then(|| quoted.join(" OR "))
    };
    let telling = words
        .iter()
        .filter(|w| !COMMON.contains(&w.as_str()))
        .collect();
    quote(telling).or_else(|| quote(words.iter().collect()))
}
