//! Updates of the app installed from its `.deb` or `.rpm` package.
//!
//! The package comes from the updater of the app (`latest.json`, entries `linux-*-deb` and
//! `linux-*-rpm`): it is checked against the signature of the release before it is kept. It is
//! then installed with the rights of an administrator, asked through a graphical prompt:
//! `pkexec` (polkit), or else the password asked by `zenity` or `kdialog` and given to `sudo`.
//! Unlike the updater's own install, the password is never asked in a terminal: an app started
//! from one would wait there for it, with nothing shown. Without any of these prompts, or when
//! the user cancels, the app says so and the package can still be downloaded by hand.

use serde::Serialize;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use tauri::ipc::Channel;
use tauri::Manager;
use tauri_plugin_updater::UpdaterExt;

/// The kind of bundle the running binary comes from, as the updater sees it (the bundler writes
/// it into each package): `deb`, `rpm`, `appimage`, `msi`, `nsis`, `app`... `None` for a build
/// made outside the bundler.
#[tauri::command]
pub fn app_bundle_type() -> Option<String> {
    tauri::utils::platform::bundle_type().map(|bundle| bundle.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    Deb,
    Rpm,
}

impl PackageKind {
    fn current() -> Option<Self> {
        Self::from_bundle(app_bundle_type().as_deref())
    }

    pub fn from_bundle(bundle: Option<&str>) -> Option<Self> {
        match bundle {
            Some("deb") => Some(Self::Deb),
            Some("rpm") => Some(Self::Rpm),
            _ => None,
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::Deb => "deb",
            Self::Rpm => "rpm",
        }
    }

    /// The command that installs the package over the installed version.
    const fn install_command(self) -> [&'static str; 2] {
        match self {
            Self::Deb => ["dpkg", "-i"],
            Self::Rpm => ["rpm", "-U"],
        }
    }

    /// The file is a package of this kind (an `ar` archive, or the lead of an rpm).
    pub fn matches(self, bytes: &[u8]) -> bool {
        match self {
            Self::Deb => bytes.starts_with(b"!<arch>\n"),
            Self::Rpm => bytes.starts_with(&[0xed, 0xab, 0xee, 0xdb]),
        }
    }
}

/// The package downloaded for the next install: the version and its file.
#[derive(Default)]
pub struct PendingPackage(Mutex<Option<(String, PathBuf)>>);

impl PendingPackage {
    fn set(&self, value: Option<(String, PathBuf)>) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = value;
        }
    }

    fn get(&self) -> Option<(String, PathBuf)> {
        self.0.lock().ok().and_then(|guard| guard.clone())
    }
}

/// Progress of a download, in the shape of the events of the updater's own download.
#[derive(Clone, Serialize)]
#[serde(tag = "event", content = "data")]
pub enum DownloadEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
}

/// Downloads the package of the new version (signature checked by the updater) and keeps it for
/// [`install_package_update`]. Returns the version.
#[tauri::command]
pub async fn download_package_update(
    app: tauri::AppHandle,
    pending: tauri::State<'_, PendingPackage>,
    on_event: Channel<DownloadEvent>,
) -> Result<String, String> {
    let kind = PackageKind::current()
        .ok_or_else(|| "This copy was not installed from a .deb or .rpm package".to_string())?;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No update available".to_string())?;

    let mut started = false;
    let bytes = update
        .download(
            |chunk_length, content_length| {
                if !started {
                    started = true;
                    let _ = on_event.send(DownloadEvent::Started { content_length });
                }
                let _ = on_event.send(DownloadEvent::Progress { chunk_length });
            },
            || {
                let _ = on_event.send(DownloadEvent::Finished);
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    if !kind.matches(&bytes) {
        return Err(format!("The update is not a .{} package", kind.extension()));
    }

    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("updates");
    let path = keep_package(&dir, &update.version, kind, &bytes)
        .map_err(|e| format!("Failed to keep the package: {e}"))?;
    pending.set(Some((update.version.clone(), path)));
    Ok(update.version)
}

/// Writes the package in `dir`, readable by the administrator account that installs it. The
/// packages of earlier downloads are removed.
fn keep_package(
    dir: &Path,
    version: &str,
    kind: PackageKind,
    bytes: &[u8],
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for entry in std::fs::read_dir(dir)?.flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
    let path = dir.join(format!("rustatio_{version}.{}", kind.extension()));
    std::fs::write(&path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
    }
    Ok(path)
}

/// Why an install did not happen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum InstallFailure {
    /// Nothing downloaded yet
    NotDownloaded,
    /// The user closed the prompt
    Cancelled,
    /// No graphical prompt to ask for the password (pkexec, zenity, kdialog)
    NoAdminPrompt,
    /// The password was refused
    NotAuthorized,
    /// `dpkg` or `rpm` refused the package (exit code and what it wrote)
    PackageManager(String),
}

/// What the install needs from the system: replaced by a fake in the tests.
pub trait System {
    fn has(&self, program: &str) -> bool;
    /// Runs a program without a terminal. `None` when it could not run or was killed.
    fn run(&self, program: &str, args: &[&str], input: Option<&str>) -> Option<Output>;
}

pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Exit code of `pkexec` when the user dismissed its prompt.
const PKEXEC_DISMISSED: i32 = 126;

/// Installs `package` with the rights of an administrator.
pub fn install_with_privileges(
    system: &impl System,
    kind: PackageKind,
    package: &Path,
) -> Result<(), InstallFailure> {
    let package = package.to_string_lossy();
    let [tool, action] = kind.install_command();
    // pkexec answered that the password was refused (not that it had no prompt to show)
    let mut refused = false;

    if system.has("pkexec") {
        match system.run("pkexec", &[tool, action, &package], None) {
            Some(output) if output.code == 0 => return Ok(()),
            Some(output) if output.code == PKEXEC_DISMISSED => {
                return Err(InstallFailure::Cancelled)
            }
            // 127: no polkit agent to show the prompt, or the password was refused: the other
            // prompts get their turn
            Some(output) if output.code == 127 => {
                log::warn!("pkexec could not authorize the update: {}", output.stderr.trim());
                refused = !output.stderr.to_lowercase().contains("authentication agent");
            }
            Some(output) => return Err(package_manager_failure(&output)),
            None => {}
        }
    }

    if system.has("sudo") {
        for dialog in ["zenity", "kdialog"] {
            if !system.has(dialog) {
                continue;
            }
            let asked = match dialog {
                "zenity" => system.run(
                    "zenity",
                    &[
                        "--password",
                        "--title=Rustatio++",
                        "--text=Password of an administrator, to install the update:",
                    ],
                    None,
                ),
                _ => system.run(
                    "kdialog",
                    &[
                        "--title",
                        "Rustatio++",
                        "--password",
                        "Password of an administrator, to install the update:",
                    ],
                    None,
                ),
            };
            let Some(asked) = asked else {
                continue;
            };
            if asked.code != 0 {
                return Err(InstallFailure::Cancelled);
            }
            let password = asked.stdout.trim_end_matches(['\r', '\n']);
            let args = ["-S", "-k", "-p", "", tool, action, &package];
            return match system.run("sudo", &args, Some(&format!("{password}\n"))) {
                Some(output) if output.code == 0 => Ok(()),
                Some(output) if refused_password(&output.stderr) => {
                    Err(InstallFailure::NotAuthorized)
                }
                Some(output) => Err(package_manager_failure(&output)),
                None => Err(InstallFailure::NotAuthorized),
            };
        }
    }

    if refused {
        return Err(InstallFailure::NotAuthorized);
    }
    Err(InstallFailure::NoAdminPrompt)
}

fn refused_password(stderr: &str) -> bool {
    let stderr = stderr.to_lowercase();
    stderr.contains("incorrect password") || stderr.contains("try again")
}

fn package_manager_failure(output: &Output) -> InstallFailure {
    let text = output.stderr.trim();
    let text = if text.is_empty() { output.stdout.trim() } else { text };
    let last = text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();
    InstallFailure::PackageManager(format!("exit code {}: {}", output.code, last.trim()))
}

/// The programs of this computer. Nothing runs in a terminal: a prompt that needs one fails at
/// once instead of waiting there.
struct HostSystem;

impl System for HostSystem {
    fn has(&self, program: &str) -> bool {
        let Some(paths) = std::env::var_os("PATH") else {
            return false;
        };
        std::env::split_paths(&paths).any(|dir| dir.join(program).is_file())
    }

    fn run(&self, program: &str, args: &[&str], input: Option<&str>) -> Option<Output> {
        let mut command = Command::new(program);
        if program == "sudo" || program == "pkexec" {
            // Their messages are read: not in the language of the user
            command.env("LC_ALL", "C");
        }
        let mut child = command
            .args(args)
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            let _ = stdin.write_all(input.as_bytes());
        }
        let output = child.wait_with_output().ok()?;
        Some(Output {
            code: output.status.code()?,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Installs the package kept by [`download_package_update`] (the prompt of the administrator
/// password shows up here, never by itself), then saves the state: the app is restarted next.
#[tauri::command]
pub async fn install_package_update(
    pending: tauri::State<'_, PendingPackage>,
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<(), InstallFailure> {
    let (version, path) = pending.get().ok_or(InstallFailure::NotDownloaded)?;
    let kind = PackageKind::current().ok_or(InstallFailure::NotDownloaded)?;
    let installed = path.clone();
    tokio::task::spawn_blocking(move || install_with_privileges(&HostSystem, kind, &installed))
        .await
        .map_err(|e| InstallFailure::PackageManager(e.to_string()))??;

    log::info!("Package of version {version} installed");
    pending.set(None);
    let _ = std::fs::remove_file(&path);
    if let Err(e) = state.save_state().await {
        log::error!("Failed to save the state before the restart: {e}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A program run: its name, its arguments and what was given on its input.
    type Call = (String, Vec<String>, Option<String>);

    /// Installed programs and the exit code each one gives, with the calls made.
    #[derive(Default)]
    struct Fake {
        codes: HashMap<&'static str, (i32, &'static str)>,
        calls: RefCell<Vec<Call>>,
    }

    impl Fake {
        fn with(programs: &[(&'static str, i32, &'static str)]) -> Self {
            let codes = programs.iter().map(|(name, code, out)| (*name, (*code, *out))).collect();
            Self { codes, calls: RefCell::default() }
        }

        fn called(&self) -> Vec<String> {
            self.calls.borrow().iter().map(|(program, _, _)| program.clone()).collect()
        }
    }

    impl System for Fake {
        fn has(&self, program: &str) -> bool {
            self.codes.contains_key(program)
        }

        fn run(&self, program: &str, args: &[&str], input: Option<&str>) -> Option<Output> {
            let args = args.iter().map(ToString::to_string).collect();
            self.calls.borrow_mut().push((program.to_string(), args, input.map(str::to_string)));
            let (code, out) = *self.codes.get(program)?;
            let stderr = if program == "zenity" || program == "kdialog" { "" } else { out };
            Some(Output { code, stdout: out.to_string(), stderr: stderr.to_string() })
        }
    }

    const PACKAGE: &str = "/cache/rustatio_2.29.0.deb";

    fn install(fake: &Fake, kind: PackageKind) -> Result<(), InstallFailure> {
        install_with_privileges(fake, kind, Path::new(PACKAGE))
    }

    #[test]
    fn pkexec_installs_the_package_with_its_package_manager() {
        let fake = Fake::with(&[("pkexec", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Deb), Ok(()));
        let calls = fake.calls.borrow();
        assert_eq!(calls[0].1, ["dpkg", "-i", PACKAGE]);
        assert_eq!(calls[0].2, None, "nothing is typed: polkit shows its own prompt");

        let fake = Fake::with(&[("pkexec", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Rpm), Ok(()));
        assert_eq!(fake.calls.borrow()[0].1, ["rpm", "-U", PACKAGE]);
    }

    #[test]
    fn a_dismissed_prompt_asks_nothing_more() {
        let fake = Fake::with(&[("pkexec", 126, ""), ("zenity", 0, "secret\n"), ("sudo", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::Cancelled));
        assert_eq!(fake.called(), ["pkexec"], "no second password window");
    }

    #[test]
    fn without_a_polkit_agent_the_password_is_asked_by_zenity() {
        let fake = Fake::with(&[("pkexec", 127, ""), ("zenity", 0, "secret\n"), ("sudo", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Deb), Ok(()));
        let calls = fake.calls.borrow();
        let sudo = calls.iter().find(|(program, _, _)| program == "sudo").unwrap();
        assert_eq!(sudo.1, ["-S", "-k", "-p", "", "dpkg", "-i", PACKAGE]);
        assert_eq!(sudo.2.as_deref(), Some("secret\n"), "given on its input, never in a terminal");
    }

    #[test]
    fn kdialog_asks_when_zenity_is_missing_and_a_cancel_stops() {
        let fake = Fake::with(&[("kdialog", 1, ""), ("sudo", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Rpm), Err(InstallFailure::Cancelled));
        assert_eq!(fake.called(), ["kdialog"]);
    }

    #[test]
    fn a_wrong_password_or_a_refused_package_is_told() {
        let fake = Fake::with(&[
            ("zenity", 0, "bad\n"),
            ("sudo", 1, "Sorry, try again.\nsudo: 1 incorrect password attempt"),
        ]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::NotAuthorized));

        let fake = Fake::with(&[("pkexec", 1, "dpkg: error: dpkg frontend lock is locked\n")]);
        let refused = install(&fake, PackageKind::Deb);
        assert!(
            matches!(&refused, Err(InstallFailure::PackageManager(text)) if text.contains("lock")),
            "{refused:?}"
        );
    }

    #[test]
    fn without_any_prompt_nothing_waits_in_a_terminal() {
        // sudo alone could only ask in a terminal: it is not used
        let fake = Fake::with(&[("sudo", 0, "")]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::NoAdminPrompt));
        assert_eq!(fake.called(), Vec::<String>::new());
        let fake = Fake::with(&[]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::NoAdminPrompt));
        // pkexec without an agent to show its prompt, and nothing else
        let no_agent = "Error executing command as another user: No authentication agent found.";
        let fake = Fake::with(&[("pkexec", 127, no_agent)]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::NoAdminPrompt));
        // Its password refused
        let fake = Fake::with(&[(
            "pkexec",
            127,
            "Error executing command as another user: Not authorized",
        )]);
        assert_eq!(install(&fake, PackageKind::Deb), Err(InstallFailure::NotAuthorized));
    }

    #[test]
    fn the_bundle_decides_the_kind_of_package() {
        assert_eq!(PackageKind::from_bundle(Some("deb")), Some(PackageKind::Deb));
        assert_eq!(PackageKind::from_bundle(Some("rpm")), Some(PackageKind::Rpm));
        for other in [Some("appimage"), Some("pacman"), Some("nsis"), None] {
            assert_eq!(PackageKind::from_bundle(other), None, "{other:?}");
        }
        assert!(PackageKind::Deb.matches(b"!<arch>\ndebian-binary   "));
        assert!(!PackageKind::Deb.matches(&[0xed, 0xab, 0xee, 0xdb, 3]));
        assert!(PackageKind::Rpm.matches(&[0xed, 0xab, 0xee, 0xdb, 3]));
        assert!(!PackageKind::Rpm.matches(b"\x7fELF"));
    }

    #[test]
    fn the_failures_reach_the_page_with_a_code() {
        let json = |failure: InstallFailure| serde_json::to_value(failure).unwrap();
        assert_eq!(json(InstallFailure::Cancelled), serde_json::json!({ "code": "cancelled" }));
        assert_eq!(
            json(InstallFailure::PackageManager("exit code 1: x".into())),
            serde_json::json!({ "code": "package_manager", "detail": "exit code 1: x" })
        );
    }

    #[test]
    fn a_kept_package_replaces_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let first = keep_package(dir.path(), "2.29.0", PackageKind::Deb, b"one").unwrap();
        let second = keep_package(dir.path(), "2.29.1", PackageKind::Deb, b"two").unwrap();
        assert!(!first.exists());
        assert_eq!(std::fs::read(&second).unwrap(), b"two");
        assert_eq!(second.file_name().unwrap(), "rustatio_2.29.1.deb");
    }

    /// With the real `dpkg` and stand-ins for the prompts, as root: `cargo test -p rustatio
    /// real_dpkg -- --ignored --test-threads=1`. It installs then removes a small test package.
    #[cfg(unix)]
    #[test]
    #[ignore = "installs a test package with the real dpkg"]
    fn real_dpkg_with_stand_in_prompts() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("pkg");
        std::fs::create_dir_all(root.join("DEBIAN")).unwrap();
        std::fs::write(
            root.join("DEBIAN/control"),
            "Package: rustatio-update-test\nVersion: 1.0\nArchitecture: all\n\
             Maintainer: test <test@example.com>\nDescription: test\n",
        )
        .unwrap();
        let deb = dir.path().join("test.deb");
        let built =
            Command::new("dpkg-deb").args(["--build"]).arg(&root).arg(&deb).output().unwrap();
        assert!(built.status.success(), "{built:?}");
        assert!(PackageKind::Deb.matches(&std::fs::read(&deb).unwrap()));

        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let script = |name: &str, body: &str| {
            let path = bin.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let path = std::env::var("PATH").unwrap_or_default();
        let installed = || {
            Command::new("dpkg")
                .args(["-s", "rustatio-update-test"])
                .output()
                .unwrap()
                .status
                .success()
        };
        let remove = || {
            let _ = Command::new("dpkg").args(["-r", "rustatio-update-test"]).output();
        };

        // The polkit prompt accepted
        script("pkexec", "exec \"$@\"");
        std::env::set_var("PATH", format!("{}:{path}", bin.display()));
        assert_eq!(install_with_privileges(&HostSystem, PackageKind::Deb, &deb), Ok(()));
        assert!(installed());
        remove();

        // Dismissed
        script("pkexec", "exit 126");
        assert_eq!(
            install_with_privileges(&HostSystem, PackageKind::Deb, &deb),
            Err(InstallFailure::Cancelled)
        );
        assert!(!installed());

        // No polkit agent, the password asked by zenity and given to sudo
        script("pkexec", "echo 'No authentication agent found.' >&2; exit 127");
        script("zenity", "echo secret");
        assert_eq!(install_with_privileges(&HostSystem, PackageKind::Deb, &deb), Ok(()));
        assert!(installed());
        remove();

        // Nothing to ask for the password: it ends at once
        std::fs::remove_file(bin.join("pkexec")).unwrap();
        std::fs::remove_file(bin.join("zenity")).unwrap();
        let started = std::time::Instant::now();
        assert_eq!(
            install_with_privileges(&HostSystem, PackageKind::Deb, &deb),
            Err(InstallFailure::NoAdminPrompt)
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::env::set_var("PATH", path);
    }
}
