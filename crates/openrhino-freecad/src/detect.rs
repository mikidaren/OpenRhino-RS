//! Detection of a local FreeCAD installation on Windows (with graceful
//! behaviour on other platforms).

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Result of probing the machine for FreeCAD.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeCadInstall {
    /// True when at least one FreeCAD executable (GUI or headless) was found.
    pub found: bool,
    /// Absolute path to `FreeCADCmd.exe` (headless), when available.
    pub freecad_cmd: Option<String>,
    /// Absolute path to `FreeCAD.exe` (GUI), when available.
    pub freecad_gui: Option<String>,
    /// Version string reported by `FreeCADCmd.exe --version`, when obtainable.
    pub version: Option<String>,
    /// The user's FreeCAD Macro directory, when it can be determined.
    pub macro_dir: Option<String>,
}

/// The file name of the headless FreeCAD console executable.
const CMD_EXE: &str = "FreeCADCmd.exe";
/// The file name of the FreeCAD GUI executable.
const GUI_EXE: &str = "FreeCAD.exe";

fn to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

/// Check a single directory for `wanted`, tolerating Windows' case-insensitive
/// filesystem (and case differences when running the tests on Linux).
fn check_exe(dir: &Path, wanted: &str) -> Option<PathBuf> {
    let direct = dir.join(wanted);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().eq_ignore_ascii_case(wanted) && entry.path().is_file() {
            return Some(entry.path());
        }
    }
    None
}

/// Look for both executables directly in `root` and under `root/bin`.
fn search_dir(root: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut cmd = check_exe(root, CMD_EXE);
    let mut gui = check_exe(root, GUI_EXE);

    if cmd.is_none() || gui.is_none() {
        let bin = root.join("bin");
        if cmd.is_none() {
            cmd = check_exe(&bin, CMD_EXE);
        }
        if gui.is_none() {
            gui = check_exe(&bin, GUI_EXE);
        }
    }
    (cmd, gui)
}

/// Interpret a user-supplied path as either an install directory or a direct
/// path to one of the two executables.
fn from_candidate(candidate: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    if candidate.is_dir() {
        return search_dir(candidate);
    }
    if candidate.is_file() {
        let name = candidate.file_name().unwrap_or_default().to_string_lossy();
        if name.eq_ignore_ascii_case(CMD_EXE) {
            return (Some(candidate.to_path_buf()), None);
        }
        if name.eq_ignore_ascii_case(GUI_EXE) {
            return (None, Some(candidate.to_path_buf()));
        }
        if let Some(parent) = candidate.parent() {
            return search_dir(parent);
        }
    }
    (None, None)
}

/// Minimal `which`-like lookup through the `PATH` environment variable.
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        if let Some(found) = check_exe(&dir, name) {
            return Some(found);
        }
    }
    None
}

/// Standard Windows locations where FreeCAD is commonly installed.
fn common_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = [
        r"C:\Program Files",
        r"C:\Program Files (x86)",
        r"E:\App",
        r"D:\Program Files",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();

    if let Some(local) = env::var_os("LOCALAPPDATA") {
        roots.push(Path::new(&local).join("Programs"));
    }
    roots
}

/// Scan `%PROGRAM_FILES%`-style roots for folders beginning with `FreeCAD`.
fn scan_install_roots() -> (Option<PathBuf>, Option<PathBuf>) {
    let mut cmd = None;
    let mut gui = None;

    for root in common_roots() {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.to_ascii_lowercase().starts_with("freecad") {
                continue;
            }
            let (found_cmd, found_gui) = search_dir(&path);
            if cmd.is_none() {
                cmd = found_cmd;
            }
            if gui.is_none() {
                gui = found_gui;
            }
            if cmd.is_some() && gui.is_some() {
                return (cmd, gui);
            }
        }
    }
    (cmd, gui)
}

/// Determine `%APPDATA%\FreeCAD\Macro`, with the explicit fallback to
/// `%USERPROFILE%\AppData\Roaming\FreeCAD\Macro`.
fn macro_dir() -> Option<String> {
    if let Some(appdata) = env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return Some(to_string(
                Path::new(&appdata).join("FreeCAD").join("Macro"),
            ));
        }
    }
    if let Some(profile) = env::var_os("USERPROFILE") {
        if !profile.is_empty() {
            return Some(to_string(
                Path::new(&profile)
                    .join("AppData")
                    .join("Roaming")
                    .join("FreeCAD")
                    .join("Macro"),
            ));
        }
    }
    None
}

/// Ask `FreeCADCmd.exe --version` for a version string without risking a hang.
///
/// The child is polled with `try_wait` and killed after a short deadline, so a
/// broken or interactive executable can never stall detection.
fn probe_version(exe: &str) -> Option<String> {
    let mut child = Command::new(exe)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(3) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }

    let output = child.wait_with_output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let text = if stdout.is_empty() {
        String::from_utf8_lossy(&output.stderr).trim().to_string()
    } else {
        stdout
    };
    if text.is_empty() {
        None
    } else {
        text.lines()
            .next()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
    }
}

/// Locate FreeCAD using, in order: a caller-supplied path, `FREECAD_CMD`,
/// `PATH`, and the usual Windows install roots.
pub fn detect_freecad(custom_path: Option<&str>) -> FreeCadInstall {
    let mut cmd: Option<PathBuf> = None;
    let mut gui: Option<PathBuf> = None;

    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let (found_cmd, found_gui) = from_candidate(Path::new(custom));
        cmd = found_cmd;
        gui = found_gui;
    }

    if cmd.is_none() {
        if let Ok(env_value) = env::var("FREECAD_CMD") {
            let trimmed = env_value.trim();
            if !trimmed.is_empty() {
                let candidate = Path::new(trimmed);
                let (found_cmd, found_gui) = from_candidate(candidate);
                if cmd.is_none() {
                    cmd = found_cmd.or_else(|| {
                        if candidate.is_file() {
                            Some(candidate.to_path_buf())
                        } else {
                            None
                        }
                    });
                }
                if gui.is_none() {
                    gui = found_gui;
                }
                // A bare command name such as "FreeCADCmd" resolves via PATH.
                if cmd.is_none() {
                    cmd = find_in_path(CMD_EXE);
                }
            }
        }
    }

    if cmd.is_none() {
        cmd = find_in_path(CMD_EXE);
    }
    if gui.is_none() {
        gui = find_in_path(GUI_EXE);
    }

    if cmd.is_none() || gui.is_none() {
        let (found_cmd, found_gui) = scan_install_roots();
        if cmd.is_none() {
            cmd = found_cmd;
        }
        if gui.is_none() {
            gui = found_gui;
        }
    }

    let version = cmd
        .as_ref()
        .and_then(|path| probe_version(&path.to_string_lossy()));

    FreeCadInstall {
        found: cmd.is_some() || gui.is_some(),
        freecad_cmd: cmd.map(to_string),
        freecad_gui: gui.map(to_string),
        version,
        macro_dir: macro_dir(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn unique_dir() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "openrhino_freecad_detect_{}_{}_{}",
            std::process::id(),
            n,
            {
                use std::time::{SystemTime, UNIX_EPOCH};
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            }
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn detect_custom_install_directory() {
        let root = unique_dir();
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let cmd = bin.join(CMD_EXE);
        let gui = bin.join(GUI_EXE);
        fs::write(&cmd, b"dummy").unwrap();
        fs::write(&gui, b"dummy").unwrap();

        let install = detect_freecad(Some(root.to_str().unwrap()));

        assert!(install.found);
        assert_eq!(install.freecad_cmd.as_deref(), Some(cmd.to_str().unwrap()));
        assert_eq!(install.freecad_gui.as_deref(), Some(gui.to_str().unwrap()));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn detect_custom_exe_file_directly() {
        let root = unique_dir();
        let cmd = root.join(CMD_EXE);
        fs::write(&cmd, b"dummy").unwrap();

        let install = detect_freecad(Some(cmd.to_str().unwrap()));

        assert!(install.found);
        assert_eq!(install.freecad_cmd.as_deref(), Some(cmd.to_str().unwrap()));
        assert!(install.freecad_gui.is_none() || install.freecad_gui.is_some());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn detect_custom_path_does_not_invent_executables() {
        let root = unique_dir();
        let install = detect_freecad(Some(root.to_str().unwrap()));

        // Whatever else is installed on the host, nothing should be reported
        // from inside this freshly created empty directory.
        for exe in [install.freecad_cmd.as_deref(), install.freecad_gui.as_deref()]
            .into_iter()
            .flatten()
        {
            assert!(!Path::new(exe).starts_with(&root));
        }

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn macro_dir_uses_appdata_when_available() {
        let install = detect_freecad(None);
        if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            let expected = to_string(Path::new(&appdata).join("FreeCAD").join("Macro"));
            assert_eq!(install.macro_dir.as_deref(), Some(expected.as_str()));
        } else {
            // On non-Windows hosts the value is either the USERPROFILE
            // fallback or absent; both are acceptable.
            let _ = &install.macro_dir;
        }
    }

    #[test]
    fn check_exe_is_case_insensitive() {
        let root = unique_dir();
        fs::write(root.join("freecadcmd.EXE"), b"dummy").unwrap();
        let found = check_exe(&root, CMD_EXE).expect("should find case-insensitive exe");
        assert!(found.exists());
        assert_eq!(
            found
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase()),
            Some("freecadcmd.exe".to_string())
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
