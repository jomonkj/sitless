//! `config.toml` on disk. The format, limits and the keep-last-good rule
//! live in `sitless_core::settings`; this module only moves text.

use std::io;
use std::path::{Path, PathBuf};

use sitless_core::settings::{self, ActiveSettings, ConfigError, Reload, Settings};

use crate::store::write_atomic;

/// The settings in use and the file they come from.
#[derive(Debug)]
pub struct ConfigFile {
    path: PathBuf,
    active: ActiveSettings,
    /// Text last read from or written to the file, so a reload caused by
    /// our own write (or a save with no change) does nothing.
    last_text: Option<String>,
}

impl ConfigFile {
    /// Load `path`. A missing file is created with the defaults. A bad file
    /// is left as it is for the user to fix; the defaults are used and the
    /// error is kept for the Settings window.
    pub fn open(path: PathBuf) -> Self {
        let mut file = Self {
            path,
            active: ActiveSettings::new(Settings::default()),
            last_text: None,
        };
        match std::fs::read_to_string(&file.path) {
            Ok(text) => {
                file.active.reload(&text);
                file.last_text = Some(text);
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if let Err(e) = file.write(&Settings::default()) {
                    eprintln!("sitless: could not create {}: {e}", file.path.display());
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
        self.last_text = Some(text);
        result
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
        self.write(&settings)
            .map_err(|e| format!("could not save {}: {e}", self.path.display()))?;
        self.active.replace(settings);
        Ok(())
    }

    /// Save `settings` into the file as it is on disk now, so the user's
    /// comments and layout stay (see [`settings::update`]). A missing or
    /// unreadable file gets the commented default layout.
    fn write(&mut self, settings: &Settings) -> io::Result<()> {
        let current = std::fs::read_to_string(&self.path).unwrap_or_default();
        let text = settings::update(&current, settings);
        if text == current {
            // Nothing changes on disk.
            self.last_text = Some(text);
            return Ok(());
        }
        write_atomic(&self.path, text.as_bytes())?;
        self.last_text = Some(text);
        Ok(())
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

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
