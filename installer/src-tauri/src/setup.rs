//! Installs the launcher by running its NSIS setup, embedded at build time, in
//! silent mode. NSIS keeps owning the files, the uninstaller, the shortcuts and
//! the registry entry, which the launcher's updater relies on.

use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

/// The launcher's NSIS setup, or nothing in builds made without one.
pub(crate) static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin"));

/// The launcher's product name: NSIS names the install folder and the
/// uninstall registry key after it.
const PRODUCT_NAME: &str = "Licht Launcher";

#[cfg(windows)]
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Licht Launcher";

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
    #[error("This build does not contain Licht Launcher.")]
    NoPayload,
    #[error("Choose a full folder path, such as C:\\Games\\Licht Launcher.")]
    InvalidDirectory,
    #[error("Could not prepare the setup: {0}")]
    Extract(#[source] io::Error),
    #[error("Could not start the setup: {0}")]
    Start(#[source] io::Error),
    #[error("The setup failed with code {0}.")]
    Failed(i32),
    #[error("The setup was stopped before it finished.")]
    Interrupted,
    #[error("Close Licht Launcher, then try again.")]
    LauncherRunning,
    #[error("Licht Launcher is not installed.")]
    NotInstalled,
    #[error("Could not open Licht Launcher: {0}")]
    Launch(#[source] io::Error),
}

/// What the installer window shows before anything is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstallerState {
    /// The launcher version this installer carries.
    pub version: String,
    /// False when the build has no launcher to install.
    pub bundled: bool,
    pub default_directory: String,
    pub installed: Option<Installation>,
}

/// A launcher already installed for this user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Installation {
    pub version: String,
    pub directory: String,
    #[serde(skip)]
    #[ts(skip)]
    executable: PathBuf,
}

pub fn state(local_data_dir: &Path, installed: Option<Installation>) -> InstallerState {
    InstallerState {
        version: env!("CARGO_PKG_VERSION").to_string(),
        bundled: !PAYLOAD.is_empty(),
        default_directory: local_data_dir.join(PRODUCT_NAME).display().to_string(),
        installed,
    }
}

/// The launcher NSIS recorded for this user, if any.
#[cfg(windows)]
pub fn find_installation() -> Option<Installation> {
    let key = windows_registry::CURRENT_USER.open(UNINSTALL_KEY).ok()?;
    installation_from(|name| key.get_string(name).ok())
}

/// Only Windows has the uninstall key NSIS writes, so nothing is ever found here.
#[cfg(not(windows))]
pub fn find_installation() -> Option<Installation> {
    installation_from(|_| None)
}

/// Reads the values NSIS writes under the uninstall key. Paths there are quoted.
fn installation_from(read: impl Fn(&str) -> Option<String>) -> Option<Installation> {
    let directory = PathBuf::from(unquote(&read("InstallLocation")?));
    let binary = read("MainBinaryName")?;
    let version = read("DisplayVersion")?;
    let plain_file_name = Path::new(&binary).file_name() == Some(binary.as_ref());
    if !directory.is_absolute() || !plain_file_name {
        return None;
    }
    Some(Installation {
        version,
        directory: directory.display().to_string(),
        executable: directory.join(binary),
    })
}

fn unquote(value: &str) -> String {
    value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value)
        .to_string()
}

/// The setup's command line for a silent install into `directory`. `/NS` skips
/// the Start menu and desktop shortcuts. NSIS reads everything after `/D=` as the
/// folder, so it must come last and stay unquoted.
fn silent_command_line(directory: &Path, shortcuts: bool) -> Result<String, SetupError> {
    let directory = directory.to_str().ok_or(SetupError::InvalidDirectory)?;
    if !Path::new(directory).is_absolute() || directory.contains('"') {
        return Err(SetupError::InvalidDirectory);
    }
    let no_shortcuts = if shortcuts { "" } else { " /NS" };
    Ok(format!("/S{no_shortcuts} /D={directory}"))
}

/// Installs into `directory` without showing the NSIS wizard.
pub fn install(payload: &[u8], directory: &Path, shortcuts: bool) -> Result<(), SetupError> {
    let command_line = silent_command_line(directory, shortcuts)?;
    run_payload(payload, Some(&command_line), run_setup)
}

/// Refuses to go on while the installed launcher runs: NSIS's silent mode would
/// close it without asking, cutting off its downloads.
pub fn ensure_not_running(installation: Option<&Installation>) -> Result<(), SetupError> {
    match installation {
        Some(installation) if in_use(&installation.executable) => Err(SetupError::LauncherRunning),
        _ => Ok(()),
    }
}

/// Windows refuses write access to an executable while it runs.
#[cfg(windows)]
fn in_use(executable: &Path) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    std::fs::OpenOptions::new()
        .write(true)
        .open(executable)
        .err()
        .and_then(|error| error.raw_os_error())
        == Some(ERROR_SHARING_VIOLATION)
}

/// Only Windows has an installed launcher to find, see `find_installation`.
#[cfg(not(windows))]
fn in_use(_executable: &Path) -> bool {
    false
}

/// Shows the NSIS wizard instead, for systems where this window cannot open:
/// NSIS installs WebView2 when it is missing.
pub fn install_with_wizard(payload: &[u8]) -> Result<(), SetupError> {
    run_payload(payload, None, run_setup)
}

/// Writes the setup to a new private folder, runs it and removes the folder.
/// `run` gets the setup's path and command line and returns its exit code.
fn run_payload(
    payload: &[u8],
    command_line: Option<&str>,
    run: impl FnOnce(&Path, Option<&str>) -> io::Result<Option<i32>>,
) -> Result<(), SetupError> {
    if payload.is_empty() {
        return Err(SetupError::NoPayload);
    }
    let folder = tempfile::Builder::new()
        .prefix("licht-setup-")
        .tempdir()
        .map_err(SetupError::Extract)?;
    let setup = folder.path().join("licht-launcher-setup.exe");
    std::fs::write(&setup, payload).map_err(SetupError::Extract)?;
    let code = run(&setup, command_line).map_err(SetupError::Start)?;
    folder.close().map_err(SetupError::Extract)?;
    match code {
        Some(0) => Ok(()),
        Some(code) => Err(SetupError::Failed(code)),
        None => Err(SetupError::Interrupted),
    }
}

fn run_setup(setup: &Path, command_line: Option<&str>) -> io::Result<Option<i32>> {
    let mut command = std::process::Command::new(setup);
    if let Some(command_line) = command_line {
        // `arg` would quote a folder with spaces, which NSIS's `/D=` does not accept.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::raw_arg(&mut command, command_line);
        #[cfg(not(windows))]
        command.args(command_line.split(' '));
    }
    Ok(command.status()?.code())
}

/// Opens the installed launcher and leaves it running.
pub fn launch(installation: Option<Installation>) -> Result<(), SetupError> {
    let installation = installation.ok_or(SetupError::NotInstalled)?;
    std::process::Command::new(&installation.executable)
        .current_dir(&installation.directory)
        .spawn()
        .map_err(SetupError::Launch)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn registry(values: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let values: HashMap<String, String> = values
            .iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect();
        move |name| values.get(name).cloned()
    }

    fn absolute(path: &str) -> PathBuf {
        std::env::temp_dir().join(path)
    }

    #[test]
    fn reads_the_quoted_folder_nsis_records() {
        let directory = absolute("Licht Launcher");
        let quoted = format!("\"{}\"", directory.display());
        let installation = installation_from(registry(&[
            ("InstallLocation", &quoted),
            ("MainBinaryName", "licht.exe"),
            ("DisplayVersion", "0.3.1"),
        ]))
        .expect("an installation");

        assert_eq!(installation.version, "0.3.1");
        assert_eq!(installation.directory, directory.display().to_string());
        assert_eq!(installation.executable, directory.join("licht.exe"));
    }

    #[test]
    fn ignores_an_entry_that_is_missing_values_or_points_elsewhere() {
        let directory = absolute("Licht Launcher").display().to_string();
        let complete = [
            ("InstallLocation", directory.as_str()),
            ("MainBinaryName", "licht.exe"),
            ("DisplayVersion", "0.3.1"),
        ];
        for missing in ["InstallLocation", "MainBinaryName", "DisplayVersion"] {
            let values: Vec<_> = complete
                .iter()
                .copied()
                .filter(|(name, _)| *name != missing)
                .collect();
            assert_eq!(installation_from(registry(&values)), None, "{missing}");
        }
        let relative = [
            ("InstallLocation", "Licht Launcher"),
            ("MainBinaryName", "licht.exe"),
            ("DisplayVersion", "0.3.1"),
        ];
        assert_eq!(installation_from(registry(&relative)), None);
        let nested = [
            ("InstallLocation", directory.as_str()),
            ("MainBinaryName", "../licht.exe"),
            ("DisplayVersion", "0.3.1"),
        ];
        assert_eq!(installation_from(registry(&nested)), None);
    }

    #[test]
    fn puts_an_unquoted_folder_last_on_the_silent_command_line() {
        let directory = absolute("My Games/Licht Launcher");

        assert_eq!(
            silent_command_line(&directory, true).expect("a command line"),
            format!("/S /D={}", directory.display())
        );
    }

    #[test]
    fn skips_the_shortcuts_when_asked() {
        let directory = absolute("Licht Launcher");

        assert_eq!(
            silent_command_line(&directory, false).expect("a command line"),
            format!("/S /NS /D={}", directory.display())
        );
    }

    #[test]
    fn refuses_a_relative_or_quoted_folder() {
        assert!(matches!(
            silent_command_line(Path::new("Licht Launcher"), true),
            Err(SetupError::InvalidDirectory)
        ));
        assert!(matches!(
            silent_command_line(&absolute("Licht \"Launcher\""), true),
            Err(SetupError::InvalidDirectory)
        ));
    }

    #[test]
    fn runs_the_extracted_setup_and_removes_it() {
        let mut ran = None;

        run_payload(b"setup", Some("/S"), |setup, command_line| {
            assert_eq!(std::fs::read(setup).expect("the setup"), b"setup");
            ran = Some((setup.to_path_buf(), command_line.map(str::to_string)));
            Ok(Some(0))
        })
        .expect("a finished install");

        let (setup, command_line) = ran.expect("the setup ran");
        assert_eq!(command_line.as_deref(), Some("/S"));
        assert!(!setup.exists());
        assert!(!setup.parent().expect("its folder").exists());
    }

    #[test]
    fn reports_how_the_setup_ended() {
        assert!(matches!(
            run_payload(b"setup", None, |_, _| Ok(Some(2))),
            Err(SetupError::Failed(2))
        ));
        assert!(matches!(
            run_payload(b"setup", None, |_, _| Ok(None)),
            Err(SetupError::Interrupted)
        ));
        assert!(matches!(
            run_payload(b"setup", None, |_, _| Err(io::Error::other("blocked"))),
            Err(SetupError::Start(_))
        ));
    }

    #[test]
    fn refuses_to_run_without_a_launcher() {
        let mut ran = false;

        let result = run_payload(&[], None, |_, _| {
            ran = true;
            Ok(Some(0))
        });

        assert!(matches!(result, Err(SetupError::NoPayload)));
        assert!(!ran);
    }

    #[test]
    fn offers_the_folder_nsis_would_pick() {
        let local = absolute("Local");

        let state = state(&local, None);

        assert_eq!(
            state.default_directory,
            local.join("Licht Launcher").display().to_string()
        );
        assert_eq!(state.version, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn cannot_open_a_launcher_that_is_not_installed() {
        assert!(matches!(launch(None), Err(SetupError::NotInstalled)));
    }

    fn installed_at(executable: &Path) -> Installation {
        Installation {
            version: "0.3.1".to_string(),
            directory: executable.parent().expect("a folder").display().to_string(),
            executable: executable.to_path_buf(),
        }
    }

    #[test]
    fn installs_while_the_launcher_is_closed() {
        let closed = tempfile::NamedTempFile::new().expect("a closed executable");

        assert!(ensure_not_running(None).is_ok());
        assert!(ensure_not_running(Some(&installed_at(closed.path()))).is_ok());
        assert!(ensure_not_running(Some(&installed_at(&absolute("missing/licht.exe")))).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_a_running_launcher_to_close() {
        let running = std::env::current_exe().expect("the test executable");

        assert!(matches!(
            ensure_not_running(Some(&installed_at(&running))),
            Err(SetupError::LauncherRunning)
        ));
    }
}
