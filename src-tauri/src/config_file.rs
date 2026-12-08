//! `config.toml` on disk. The format, limits and the keep-last-good rule
//! live in `sitless_core::settings`; this module only moves text.

use std::io;
use std::path::{Path, PathBuf};

use sitless_core::settings::{self, ActiveSettings, ConfigError, Reload, Settings};

use crate::store::{file_name, write_atomic};

/// The settings in use and the file they come from.
#[derive(Debug)]
pub struct ConfigFile {
    path: PathBuf,
    active: ActiveSettings,
    /// Text last read from or written to the file, so a reload caused by
    /// our own write (or a save with no change) does nothing.
    last_text: Option<String>,
    /// Text of the last good copy next to the file, so it is only
    /// rewritten when the good settings change.
    last_good_text: Option<String>,
}

impl ConfigFile {
    /// Load `path`. A missing file is created with the defaults. A bad file
    /// is left as it is for the user to fix; the last good settings (kept
    /// in `<name>.last-good` next to it, so they outlive a restart) or else
    /// the defaults are used, and the error is kept for the Settings window.
    pub fn open(path: PathBuf) -> Self {
        let last_good_text = std::fs::read_to_string(last_good_path(&path)).ok();
        let last_good = last_good_text
            .as_deref()
            .and_then(|t| settings::parse(t).ok())
            .unwrap_or_default();
        let mut file = Self {
            path,
            active: ActiveSettings::new(last_good),
            last_text: None,
            last_good_text,
        };
        match std::fs::read_to_string(&file.path) {
            Ok(text) => {
                file.active.reload(&text);
                file.keep_if_good(&text);
                file.last_text = Some(text);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let settings = file.settings().clone();
                match file.write("", &settings) {
                    Ok(text) => file.keep_if_good(&text),
                    Err(e) => eprintln!("sitless: could not create {}: {e}", file.path.display()),
                }
            }
            Err(e) => eprintln!("sitless: could not read {}: {e}", file.path.display()),
        }
        file
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn settings(&self) -> &Settings {
        self.active.settings()
    }

    /// Why the file on disk is not in use, if it is not.
    pub fn error(&self) -> Option<&ConfigError> {
        self.active.error()
    }

    /// Read the file again after it changed on disk. A missing or
    /// unreadable file keeps the current settings.
    pub fn reload(&mut self) -> Reload {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Reload::Unchanged;
        };
        if self.last_text.as_deref() == Some(text.as_str()) {
            return Reload::Unchanged;
        }
        let result = self.active.reload(&text);
        self.keep_if_good(&text);
        self.last_text = Some(text);
        result
    }

    /// Copy `text` to the last-good file if the settings came from it.
    fn keep_if_good(&mut self, text: &str) {
        if self.active.error().is_some() || self.last_good_text.as_deref() == Some(text) {
            return;
        }
        match write_atomic(&last_good_path(&self.path), text.as_bytes()) {
            Ok(()) => self.last_good_text = Some(text.to_string()),
            Err(e) => eprintln!("sitless: could not keep a copy of good settings: {e}"),
        }
    }

    /// The file as it is on disk now: `Ok(None)` when missing. A file that
    /// cannot be read or has an error is refused, so a save never
    /// overwrites what the user is still fixing.
    fn current_text(&self) -> Result<Option<String>, String> {
        let name = file_name(&self.path);
        let text = match std::fs::read_to_string(&self.path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("could not read {}: {e}", self.path.display())),
        };
        if text.trim().is_empty() {
            return Ok(Some(text));
        }
        match settings::parse(&text) {
            Ok(_) => Ok(Some(text)),
            Err(e) => Err(format!(
                "{name} has an error, so it was not changed. Fix {e}, then save again."
            )),
        }
    }

    /// Use `settings` and write them to the file. Values out of range are
    /// refused and nothing changes. App names and exercise texts are
    /// trimmed, as the file parser does.
    pub fn save(&mut self, mut settings: Settings) -> Result<(), String> {
        for app in &mut settings.meetings.apps {
            *app = app.trim().to_string();
        }
        settings.exercises = settings.exercises.trimmed();
        settings.validate().map_err(|e| e.to_string())?;
        let current = self.current_text()?;
        let text = self
            .write(current.as_deref().unwrap_or_default(), &settings)
            .map_err(|e| format!("could not save {}: {e}", self.path.display()))?;
        self.active.replace(settings);
        self.keep_if_good(&text);
        Ok(())
    }

    /// Save `settings` into `current`, the file as it is on disk now, so
    /// the user's comments and layout stay (see [`settings::update`]). An
    /// empty file gets the commented default layout. Returns the new text.
    fn write(&mut self, current: &str, settings: &Settings) -> io::Result<String> {
        let text = settings::update(current, settings);
        if text != current {
            write_atomic(&self.path, text.as_bytes())?;
        }
        self.last_text = Some(text.clone());
        Ok(text)
    }

    /// Write the settings in use to `to`, with the comments of the user's
    /// own file.
    pub fn export(&self, to: &Path) -> io::Result<()> {
        let current = std::fs::read_to_string(&self.path).unwrap_or_default();
        write_atomic(to, settings::update(&current, self.settings()).as_bytes())
    }

    /// Replace the settings with the ones in `from`, and save them. A bad
    /// file changes nothing; the error names its line.
    pub fn import(&mut self, from: &Path) -> Result<Settings, String> {
        let text = std::fs::read_to_string(from)
            .map_err(|e| format!("could not read {}: {e}", from.display()))?;
        let settings = settings::parse(&text)
            .map_err(|e| format!("{} was not imported. {e}", file_name(from)))?;
        self.save(settings)?;
        Ok(self.settings().clone())
    }
}

/// `config.toml.last-good`, next to `config.toml`.
fn last_good_path(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}.last-good", file_name(path)))
}
