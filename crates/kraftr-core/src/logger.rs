use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
    Error,
    JvmStdout,
    JvmStderr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub tag: String,
    pub message: String,
}

#[derive(Clone)]
pub struct Logger {
    inner: Arc<Mutex<LoggerState>>,
}

struct LoggerState {
    entries: VecDeque<LogEntry>,
    max_entries: usize,
    log_file: Option<PathBuf>,
}

impl Logger {
    pub fn new(log_file: Option<PathBuf>, max_entries: usize) -> Self {
        if let Some(ref p) = log_file {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(p, "");
        }
        Self {
            inner: Arc::new(Mutex::new(LoggerState {
                entries: VecDeque::with_capacity(max_entries.min(2000)),
                max_entries,
                log_file,
            })),
        }
    }

    pub fn log(&self, level: LogLevel, tag: impl Into<String>, message: impl Into<String>) {
        let entry = LogEntry {
            timestamp: Utc::now(),
            level,
            tag: tag.into(),
            message: message.into(),
        };
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref path) = guard.log_file {
                if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                    let _ = writeln!(
                        f,
                        "[{}][{:?}][{}] {}",
                        entry.timestamp.format("%H:%M:%S"),
                        entry.level,
                        entry.tag,
                        entry.message
                    );
                }
            }
            if guard.entries.len() >= guard.max_entries {
                guard.entries.pop_front();
            }
            guard.entries.push_back(entry);
        }
    }

    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.inner
            .lock()
            .map(|g| g.entries.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.entries.clear();
        }
    }
}
