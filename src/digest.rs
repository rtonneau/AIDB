//! What a session did, worked out from what is recorded when it is asked for. It is never stored.

use anyhow::Result;
use jiff::Timestamp;
use rusqlite::params;

use crate::overview::clip;
use crate::store::{Store, utc};

/// The commits made while a session ran, and what was recorded in it. Lists are oldest first.
#[derive(Debug, Default)]
pub struct Digest {
    pub commits: usize,
    /// Titles of the decisions, then of the notes of each sort.
    pub decided: Vec<String>,
    pub problems: Vec<String>,
    pub questions: Vec<String>,
    pub findings: Vec<String>,
    /// Titles of what a correction of the session settled, replaced or withdrew.
    pub resolved: Vec<String>,
    pub replaced: Vec<String>,
    pub withdrawn: Vec<String>,
    /// Each gps session with a step in that time, and the phase of the latest such step.
    pub gps: Vec<(String, String)>,
}

impl Digest {
    /// True when the session made no commit and recorded nothing.
    pub fn is_empty(&self) -> bool {
        self.commits == 0
            && [
                &self.decided,
                &self.problems,
                &self.questions,
                &self.findings,
                &self.resolved,
                &self.replaced,
                &self.withdrawn,
            ]
            .iter()
            .all(|titles| titles.is_empty())
            && self.gps.is_empty()
    }

    /// All of it on one line.
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        match self.commits {
            0 => {}
            1 => parts.push("1 commit".to_owned()),
            n => parts.push(format!("{n} commits")),
        }
        for (what, titles) in [
            ("decided", &self.decided),
            ("opened problem", &self.problems),
            ("opened question", &self.questions),
            ("noted finding", &self.findings),
            ("resolved", &self.resolved),
            ("replaced", &self.replaced),
            ("withdrawn", &self.withdrawn),
        ] {
            if !titles.is_empty() {
                parts.push(format!("{what}: {}", titles.join(", ")));
            }
        }
        if !self.gps.is_empty() {
            let steps: Vec<_> = self
                .gps
                .iter()
                .map(|(session, phase)| {
                    // The date that gps starts a name with says nothing here.
                    let name = session
                        .split_once("__")
                        .map_or(&**session, |(_, name)| name);
                    format!("{name} → {phase}")
                })
                .collect();
            parts.push(format!("gps: {}", steps.join(", ")));
        }
        if parts.is_empty() {
            return "no recorded activity".to_owned();
        }
        // A title can have line breaks.
        clip(&parts.join("; "), usize::MAX)
    }
}

impl Store {
    /// The digest of one session. Commits and gps steps don't say which Claude Code session
    /// they belong to, so they count by their time, up to now while the session is open.
    pub fn digest(&self, session: &str) -> Result<Digest> {
        let now = utc(Timestamp::now());
        let commits: i64 = self.db.query_row(
            "SELECT count(*) FROM session s JOIN entry e ON e.project = s.project
                 AND e.kind = 'commit' AND e.at BETWEEN s.started_at AND coalesce(s.ended_at, ?2)
             WHERE s.id = ?1",
            params![session, now],
            |r| r.get(0),
        )?;
        let mut digest = Digest {
            commits: commits as usize,
            ..Digest::default()
        };

        let recorded = self.rows(
            "SELECT coalesce(e.note_type, e.kind), e.title FROM session s
             JOIN entry e ON e.project = s.project AND e.kind IN ('decision', 'note')
                 AND e.session = s.id
             WHERE s.id = ?1 ORDER BY e.at, e.id",
            [session],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (sort, title) in recorded {
            match sort.as_str() {
                "decision" => &mut digest.decided,
                "problem" => &mut digest.problems,
                "question" => &mut digest.questions,
                _ => &mut digest.findings,
            }
            .push(title);
        }

        let corrected = self.rows(
            "SELECT json_extract(v.payload, '$.change.action'), t.title FROM event v
             JOIN entry t ON t.id = json_extract(v.payload, '$.target')
             WHERE v.session = ?1 AND v.kind = 'correction' ORDER BY v.at, v.id",
            [session],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (action, title) in corrected {
            match action.as_str() {
                "resolve" => &mut digest.resolved,
                "replaced_by" => &mut digest.replaced,
                "withdraw" => &mut digest.withdrawn,
                // An amendment changes the text only.
                _ => continue,
            }
            .push(title);
        }

        let steps = self.rows(
            "SELECT e.session, json_extract(v.payload, '$.phase') FROM session s
             JOIN entry e ON e.project = s.project AND e.kind = 'activity'
                 AND e.at BETWEEN s.started_at AND coalesce(s.ended_at, ?2)
             JOIN event v ON v.id = e.id
             WHERE s.id = ?1 ORDER BY json_extract(v.payload, '$.at'), e.id",
            params![session, now],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )?;
        for (name, phase) in steps {
            digest.gps.retain(|(other, _)| *other != name);
            digest.gps.push((name, phase));
        }
        Ok(digest)
    }
}
