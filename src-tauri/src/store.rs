//! `data.json` on disk. The format and migrations live in
//! `sitless_core::data`; this module only moves bytes, atomically.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sitless_core::Outcome;
use sitless_core::data::{self, Day, DayStats, DecodeError, History, PainAnswer, Progress};

/// Name of the data file inside the app data folder.
pub const FILE_NAME: &str = "data.json";

/// Write `bytes` to `path` so that a crash leaves either the old file or
/// the new one, never a mix: write a temp file in the same folder, fsync
/// it, rename it over `path`, then fsync the folder.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = parent(path);
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::Builder::new()
        .prefix(&temp_prefix(path))
        .suffix(".tmp")
        .tempfile_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    persist(tmp, path)?;
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

/// Rename into place. On Windows the rename can fail for a moment while
/// another process (an antivirus scan, an editor) has the target open.
fn persist(mut tmp: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(e) if tries < 3 && e.error.kind() == io::ErrorKind::PermissionDenied => {
                tries += 1;
                tmp = e.file;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e.error),
        }
    }
}

fn parent(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// The last part of `path`, such as `data.json`, for messages and
/// names of files kept next to it.
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Temp files are `.<name>.<random>.tmp`, so a crash leftover is easy to
/// find and remove.
fn temp_prefix(path: &Path) -> String {
    format!(".{}.", file_name(path))
}

fn remove_leftover_temp_files(path: &Path) {
    let prefix = temp_prefix(path);
    let Ok(entries) = std::fs::read_dir(parent(path)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Break history kept in memory. Breaks and pain answers are saved at
/// once; sitting time is saved by [`Store::save`].
#[derive(Debug)]
pub struct Store {
    path: PathBuf,
    history: History,
    /// False when the file on disk was written by a newer Sitless.
    writable: bool,
    problem: Option<String>,
}

impl Store {
    /// Load `path`. A missing file is an empty history. A file that cannot
    /// be read is renamed to `<name>.corrupt-<unix secs>` and a new one is
    /// started. A file from a newer version is left alone and never
    /// overwritten.
    pub fn open(path: PathBuf) -> Self {
        remove_leftover_temp_files(&path);
        let mut store = Self {
            path,
            history: History::default(),
            writable: true,
            problem: None,
        };
        let bytes = match std::fs::read(&store.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return store,
            Err(e) => {
                store.writable = false;
                store.problem = Some(format!("could not read {}: {e}", store.path.display()));
                return store;
            }
        };
        match data::decode(&bytes) {
            Ok(history) => store.history = history,
            Err(e @ DecodeError::TooNew { .. }) => {
                store.writable = false;
                store.problem = Some(e.to_string());
            }
            Err(e @ DecodeError::Invalid(_)) => {
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let aside = store
                    .path
                    .with_file_name(format!("{}.corrupt-{secs}", file_name(&store.path)));
                if std::fs::rename(&store.path, &aside).is_err() {
                    store.writable = false;
                }
                store.problem = Some(format!("{e}; kept as {}", aside.display()));
            }
        }
        store
    }

    /// Why the file could not be loaded, if it could not.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Counts for `day`.
    pub fn today(&self, day: Day) -> DayStats {
        self.history.day(day)
    }

    /// False until the first-run screen is finished.
    pub fn first_run_done(&self) -> bool {
        self.history.first_run_done()
    }

    /// The first-run screen is finished; save so it is not shown again.
    pub fn finish_first_run(&mut self) -> io::Result<()> {
        self.history.mark_first_run_done();
        self.save()
    }

    /// Count a finished break and save. The count is kept in memory even
    /// when the save fails.
    pub fn record(&mut self, day: Day, outcome: Outcome) -> io::Result<()> {
        self.count(day, outcome);
        self.save()
    }

    /// Count a finished break in memory; the engine's `Persist` saves it.
    pub fn count(&mut self, day: Day, outcome: Outcome) {
        self.history.record(day, outcome);
    }

    /// Where the break rotation stood at the last save.
    pub fn progress(&self) -> Progress {
        self.history.progress()
    }

    /// Keep `progress` and save everything held in memory.
    pub fn persist(&mut self, progress: Progress) -> io::Result<()> {
        self.history.set_progress(progress);
        self.save()
    }

    /// Add sitting time in memory only; it is written by the next save.
    pub fn add_sitting(&mut self, day: Day, time: Duration) {
        self.history.add_sitting(day, time);
    }

    /// Delete the break history and pain answers, and save at once.
    pub fn delete_all_data(&mut self) -> io::Result<()> {
        self.history.delete_all_data();
        self.save()
    }

    /// Whether to ask "How is your back today?" for `day`.
    pub fn should_ask_pain(&self, day: Day) -> bool {
        self.history.should_ask_pain(day)
    }

    /// Store the day's check-in answer and save.
    pub fn answer_pain(&mut self, day: Day, answer: PainAnswer) -> io::Result<()> {
        self.history.answer_pain(day, answer);
        self.save()
    }

    /// The `count` days up to and including `end`, oldest first.
    pub fn days_ending(&self, end: Day, count: usize) -> Vec<(Day, DayStats)> {
        self.history.days_ending(end, count)
    }

    /// Write everything held in memory.
    pub fn save(&self) -> io::Result<()> {
        if !self.writable {
            return Err(io::Error::other(format!(
                "not saving to {}: {}",
                self.path.display(),
                self.problem.as_deref().unwrap_or("file is read-only")
            )));
        }
        write_atomic(&self.path, &data::encode(&self.history))
    }
}
