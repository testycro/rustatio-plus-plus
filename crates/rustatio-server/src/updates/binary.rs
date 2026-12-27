//! Replacing the running executable: the new binary is written next to it, checked by
//! running it, then moved over it when the server restarts.

use std::path::{Path, PathBuf};
use std::time::Duration;

const VERSION_TIMEOUT: Duration = Duration::from_secs(15);

/// Path of the running executable, read once at startup: once replaced, `/proc/self/exe` no
/// longer names it.
pub fn executable() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|path| path.canonicalize().ok())
}

/// Where the new binary waits for the restart: next to the executable, named after it, so two
/// servers in the same folder never share it.
pub fn staged_path(executable: &Path) -> PathBuf {
    let name = executable
        .file_name()
        .map_or_else(|| "rustatio-server".into(), |name| name.to_string_lossy().into_owned());
    executable.with_file_name(format!(".{name}.update"))
}

/// True when the folder of the executable accepts new files, so the binary can be replaced.
pub fn folder_is_writable(executable: &Path) -> bool {
    let probe = executable.with_file_name(format!(".rustatio-server.check-{}", std::process::id()));
    let writable = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    writable
}

/// Writes the new binary next to the executable, runnable by the same users.
pub fn stage(executable: &Path, binary: &[u8]) -> Result<PathBuf, String> {
    let staged = staged_path(executable);
    std::fs::write(&staged, binary)
        .map_err(|e| format!("Cannot write {}: {e}", staged.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(executable).map_or(0o755, |m| m.permissions().mode() & 0o777);
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(mode | 0o100))
            .map_err(|e| format!("Cannot make {} executable: {e}", staged.display()))?;
    }
    Ok(staged)
}

/// Runs `binary --version` and checks that it is the expected release for this processor.
pub async fn verify_version(binary: &Path, version: &str) -> Result<(), String> {
    let run = tokio::process::Command::new(binary)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(VERSION_TIMEOUT, run)
        .await
        .map_err(|_| "The new binary did not answer --version in time".to_string())?
        .map_err(|e| format!("The new binary does not run on this system: {e}"))?;
    let answer = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let expected = format!("rustatio-server {version}");
    if output.status.success() && answer == expected {
        Ok(())
    } else {
        Err(format!("The new binary answered '{answer}' instead of '{expected}'"))
    }
}

/// Moves the staged binary over the executable (same folder, so the move is atomic).
pub fn replace(executable: &Path) -> Result<(), String> {
    std::fs::rename(staged_path(executable), executable)
        .map_err(|e| format!("Cannot replace {}: {e}", executable.display()))
}

/// Replaces the executable with the staged binary and starts it in place of this process,
/// with the same arguments and environment. Returns only when that failed.
#[cfg(unix)]
pub fn restart_into_update(executable: &Path) -> String {
    use std::os::unix::process::CommandExt;

    let replaced = replace(executable);
    if let Err(e) = &replaced {
        tracing::error!("{e}: starting the current version again");
    }
    let error = std::process::Command::new(executable).args(std::env::args_os().skip(1)).exec();
    format!("Cannot start {}: {error}", executable.display())
}

#[cfg(not(unix))]
pub fn restart_into_update(_executable: &Path) -> String {
    "Restarting into an update is only supported on Linux".to_string()
}
