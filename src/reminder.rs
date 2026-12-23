//! Deciding when to remind the agent to record a decision.

use anyhow::Result;
use jiff::{SignedDuration, Timestamp};
use rusqlite::params;

use crate::store::{Store, utc};

/// How long to stay quiet after a record or a reminder.
const QUIET: SignedDuration = SignedDuration::from_mins(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occasion {
    /// The user sent a message.
    Prompt,
    /// The agent made a git commit, so something was probably decided.
    Commit,
}

impl Store {
    /// Says whether to remind this session now, and remembers it if so.
    pub fn reminder_due(
        &mut self,
        project: &str,
        session: &str,
        occasion: Occasion,
        now: Timestamp,
    ) -> Result<bool> {
        // The start counts only for prompts: a commit is a reason even in a short session.
        let recent: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM reminder WHERE session = ?1 AND at > ?3)
                 OR EXISTS (SELECT 1 FROM event
                     WHERE project = ?2 AND recorded_at > ?3
                       AND (kind IN ('decision', 'note', 'correction', 'session_summary')
                                AND (session IS NULL OR session = ?1)
                            OR kind = 'session_started' AND session = ?1 AND ?4))",
            params![
                session,
                project,
                utc(now - QUIET),
                occasion == Occasion::Prompt
            ],
            |r| r.get(0),
        )?;
        if recent {
            return Ok(false);
        }
        self.db.execute(
            "INSERT OR REPLACE INTO reminder (session, at) VALUES (?1, ?2)",
            params![session, utc(now)],
        )?;
        Ok(true)
    }
}
