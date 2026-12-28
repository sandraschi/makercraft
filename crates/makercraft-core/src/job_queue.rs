//! SQLite Job Queue & Machine Session Journal (roadmap E6 slice 1).
//!
//! Stores fabrication jobs in SQLite (`journal/jobs.sqlite` inside a project dir or
//! `~/.makercraft/jobs.sqlite` by default), tracks state transitions
//! (`queued -> running -> done|failed|paused|cancelled`), and enforces `confirm = true`
//! on `paused` and `cancelled` actions.

use crate::builds::JOURNAL_DIR;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "queued" => Some(Self::Queued),
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            "cancelled" | "canceled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: i64,
    pub created_at: String,
    pub updated_at: String,
    pub machine: String,
    pub title: String,
    pub file_path: String,
    pub state: JobState,
    pub outcome_note: String,
}

fn resolve_db_path(dir: &str) -> Result<PathBuf, String> {
    let trimmed = dir.trim();
    if !trimmed.is_empty() {
        return Ok(Path::new(trimmed).join(JOURNAL_DIR).join("jobs.sqlite"));
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "cannot resolve home directory for jobs.sqlite".to_string())?;
    Ok(home.join(".makercraft").join("jobs.sqlite"))
}

fn open_db(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let conn = Connection::open(path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL,
            machine TEXT NOT NULL,
            title TEXT NOT NULL,
            file_path TEXT NOT NULL,
            state TEXT NOT NULL,
            outcome_note TEXT NOT NULL DEFAULT ''
        );",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

/// Add a new job to the SQLite queue in `queued` state.
pub fn enqueue_job(
    db_path: &Path,
    machine: &str,
    title: &str,
    file_path: &str,
) -> Result<JobRecord, String> {
    if title.trim().is_empty() {
        return Err("job title is required".to_string());
    }
    let conn = open_db(db_path)?;
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mach = if machine.trim().is_empty() {
        "default".to_string()
    } else {
        machine.trim().to_string()
    };
    conn.execute(
        "INSERT INTO jobs (created_at, updated_at, machine, title, file_path, state, outcome_note)
         VALUES (?1, ?2, ?3, ?4, ?5, 'queued', '')",
        params![now, now, mach, title.trim(), file_path.trim()],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(JobRecord {
        id,
        created_at: now.clone(),
        updated_at: now,
        machine: mach,
        title: title.trim().to_string(),
        file_path: file_path.trim().to_string(),
        state: JobState::Queued,
        outcome_note: String::new(),
    })
}

/// List jobs from the SQLite queue, optionally filtered by state.
pub fn list_jobs(db_path: &Path, state_filter: Option<JobState>) -> Result<Vec<JobRecord>, String> {
    // Listing only reads: a queue nobody has written to yet is empty and is not created.
    if !db_path.is_file() {
        return Ok(Vec::new());
    }
    let conn = open_db(db_path)?;
    let mut stmt = if state_filter.is_some() {
        conn.prepare(
            "SELECT id, created_at, updated_at, machine, title, file_path, state, outcome_note
             FROM jobs WHERE state = ?1 ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?
    } else {
        conn.prepare(
            "SELECT id, created_at, updated_at, machine, title, file_path, state, outcome_note
             FROM jobs ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?
    };

    let row_mapper = |row: &rusqlite::Row<'_>| -> rusqlite::Result<JobRecord> {
        let st_str: String = row.get(6)?;
        Ok(JobRecord {
            id: row.get(0)?,
            created_at: row.get(1)?,
            updated_at: row.get(2)?,
            machine: row.get(3)?,
            title: row.get(4)?,
            file_path: row.get(5)?,
            state: JobState::parse(&st_str).unwrap_or(JobState::Queued),
            outcome_note: row.get(7)?,
        })
    };

    let rows = if let Some(st) = state_filter {
        stmt.query_map(params![st.as_str()], row_mapper)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    } else {
        stmt.query_map([], row_mapper)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };
    Ok(rows)
}

/// Update a job's state and outcome note. Pausing or cancelling requires `confirm = true`.
pub fn update_job_state(
    db_path: &Path,
    job_id: i64,
    new_state: JobState,
    note: &str,
    confirm: bool,
) -> Result<JobRecord, String> {
    if matches!(new_state, JobState::Paused | JobState::Cancelled) && !confirm {
        return Err(format!(
            "transition to '{}' requires confirm=true",
            new_state.as_str()
        ));
    }
    let conn = open_db(db_path)?;
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let updated = conn
        .execute(
            "UPDATE jobs SET state = ?1, outcome_note = ?2, updated_at = ?3 WHERE id = ?4",
            params![new_state.as_str(), note.trim(), now, job_id],
        )
        .map_err(|e| e.to_string())?;
    if updated == 0 {
        return Err(format!("no job with id {job_id}"));
    }
    let jobs = list_jobs(db_path, None)?;
    jobs.into_iter()
        .find(|j| j.id == job_id)
        .ok_or_else(|| format!("no job with id {job_id}"))
}

/// JSON dispatch helper for `job_queue.add`.
#[must_use]
pub fn add_json(dir: &str, machine: &str, title: &str, file_path: &str) -> serde_json::Value {
    match resolve_db_path(dir).and_then(|p| enqueue_job(&p, machine, title, file_path)) {
        Ok(rec) => serde_json::to_value(&rec)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// JSON dispatch helper for `job_queue.list`.
#[must_use]
pub fn list_json(dir: &str, state: &str) -> serde_json::Value {
    let filter = if state.trim().is_empty() {
        None
    } else {
        match JobState::parse(state) {
            Some(s) => Some(s),
            None => return serde_json::json!({"error": format!("unknown job state: {state}")}),
        }
    };
    match resolve_db_path(dir).and_then(|p| list_jobs(&p, filter)) {
        Ok(jobs) => serde_json::json!({ "count": jobs.len(), "jobs": jobs }),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// JSON dispatch helper for `job_queue.update`.
#[must_use]
pub fn update_json(
    dir: &str,
    job_id: i64,
    state: &str,
    note: &str,
    confirm: bool,
) -> serde_json::Value {
    let Some(st) = JobState::parse(state) else {
        return serde_json::json!({"error": format!("unknown job state: {state}")});
    };
    match resolve_db_path(dir).and_then(|p| update_job_state(&p, job_id, st, note, confirm)) {
        Ok(rec) => serde_json::to_value(&rec)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
