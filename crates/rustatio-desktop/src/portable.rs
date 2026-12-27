//! Portable edition for Windows: a `portable.flag` file beside the executable keeps every file of
//! the app in a `data` folder next to it (settings, instances, admin daemon, `WebView2` profile),
//! so that the whole folder can be moved or run from a USB key. Nothing is written to the
//! Windows profile, and the app does not update itself (the new ZIP is extracted over the old
//! files).

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// File that turns the portable mode on, beside the executable.
pub const FLAG_FILE: &str = "portable.flag";
/// Folder of the app files, beside the executable.
pub const DATA_DIR: &str = "data";

/// Folder of the executable when `portable.flag` (a file, not a folder) is beside it.
pub fn detect(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    dir.join(FLAG_FILE).is_file().then(|| dir.to_path_buf())
}

// Decided once: the storage and the updater must not change while the app runs
static ROOT: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    if cfg!(windows) {
        std::env::current_exe().ok().and_then(|exe| detect(&exe))
    } else {
        None
    }
});

/// Folder of the portable app (where the executable is), or `None` for an installed app.
pub fn root() -> Option<&'static Path> {
    ROOT.as_deref()
}

/// Folder of the files of the portable app, or `None` for an installed app.
pub fn data_dir() -> Option<PathBuf> {
    root().map(|root| root.join(DATA_DIR))
}

/// Refuses a read-only portable folder instead of silently losing the settings on exit.
pub fn prepare_data_dir(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".write-test");
    std::fs::create_dir_all(dir.join("WebView2"))
        .and_then(|()| std::fs::write(&probe, b""))
        .and_then(|()| std::fs::remove_file(&probe))
        .map_err(|error| {
            format!(
                "The portable folder {} is not writable: {error}. Move Rustatio++ to a folder \
                 where you can write.",
                dir.display()
            )
        })
}

/// Shows `message` in a Windows message box: the app stops before any window exists.
pub fn show_startup_error(message: &str) {
    // Given as data, not in the command: PowerShell treats some quotes of paths as delimiters
    let _ = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "Add-Type -AssemblyName PresentationFramework; \
             [System.Windows.MessageBox]::Show($env:RUSTATIO_ERROR, 'Rustatio++') | Out-Null",
        ])
        .env("RUSTATIO_ERROR", message)
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_flag_file_beside_the_executable_enables_the_portable_mode() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let dir = folder.path();
        let exe = dir.join("Rustatio.exe");
        let flag = dir.join(FLAG_FILE);
        assert_eq!(detect(&exe), None);

        // A folder of that name is not the flag
        std::fs::create_dir(&flag)?;
        assert_eq!(detect(&exe), None);
        std::fs::remove_dir(&flag)?;

        std::fs::write(&flag, "")?;
        assert_eq!(detect(&exe), Some(dir.to_path_buf()));
        assert_eq!(detect(&dir.join("other").join("Rustatio.exe")), None);
        Ok(())
    }

    #[test]
    fn an_installed_app_is_not_portable_off_windows() {
        if !cfg!(windows) {
            assert_eq!(root(), None);
            assert_eq!(data_dir(), None);
        }
    }

    #[test]
    fn prepares_a_writable_data_folder() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join(DATA_DIR);
        prepare_data_dir(&dir)?;
        assert!(dir.join("WebView2").is_dir());
        assert!(!dir.join(".write-test").exists());
        Ok(())
    }

    #[test]
    fn refuses_a_data_folder_it_cannot_write() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join(DATA_DIR);
        std::fs::write(&dir, "not a folder")?;
        let error = prepare_data_dir(&dir).err().ok_or("a blocked folder must be refused")?;
        assert!(error.contains("not writable"), "{error}");
        Ok(())
    }
}
