//! OS file associations and explicit CLI arguments use the same bounded, one-shot inbox.
//! A candidate is a path, not an open handle, a parsed document, or an access grant:
//! consumers must validate again at open time. Nothing is written or executed here.

use crate::project_storage::{checked_dir, is_link, path_shape, MAX_PROJECT_BYTES};
use serde::Serialize;
use std::{collections::HashSet, ffi::OsString, fs, io, path::Path, sync::Mutex};

const MAX_ARGUMENTS: usize = 32;
const MAX_PATH_BYTES: usize = 4 * 32_767;
const MAX_CAD_BYTES: u64 = 128 * 1024 * 1024;
const MAX_SKP_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Default, Serialize)]
pub(crate) struct StartupReport {
    pub(crate) files: Vec<StartupFile>,
    pub(crate) rejected: Vec<StartupDiagnostic>,
}

#[derive(Serialize)]
pub(crate) struct StartupFile {
    pub(crate) path: String,
    pub(crate) format: &'static str,
    pub(crate) bytes: u64,
}

#[derive(Serialize)]
pub(crate) struct StartupDiagnostic {
    // One-based argument position, excluding the program. Don't echo rejected path contents.
    pub(crate) argument: usize,
    pub(crate) code: &'static str,
}

pub(crate) struct PendingStartupFiles(Mutex<StartupReport>);

impl PendingStartupFiles {
    pub(crate) fn capture(args: impl IntoIterator<Item = OsString>) -> Self {
        let mut report = StartupReport::default();
        let mut seen = HashSet::new();
        let mut literal = false;
        for (index, raw) in args.into_iter().enumerate() {
            let argument = index + 1;
            if argument > MAX_ARGUMENTS {
                report.rejected.push(StartupDiagnostic {
                    argument,
                    code: "argumentLimit",
                });
                break;
            }
            if !literal && raw == "--" {
                literal = true;
                continue;
            }
            if !literal && raw.as_encoded_bytes().first() == Some(&b'-') {
                // No option grammar. Don't mistake an unknown option's value for an open request.
                report.rejected.push(StartupDiagnostic {
                    argument,
                    code: "unsupportedOption",
                });
                break;
            }
            match inspect(Path::new(&raw)) {
                Ok(file) if seen.insert(file.path.clone()) => report.files.push(file),
                Ok(_) => {}
                Err(code) => report.rejected.push(StartupDiagnostic { argument, code }),
            }
        }
        Self(Mutex::new(report))
    }

    pub(crate) fn take(&self) -> Result<StartupReport, &'static str> {
        self.0
            .lock()
            .map(|mut report| std::mem::take(&mut *report))
            .map_err(|_| "startupStateUnavailable")
    }
}

fn io_code(error: io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::NotFound => "notFound",
        io::ErrorKind::PermissionDenied => "permissionDenied",
        _ => "pathUnavailable",
    }
}

fn format_limit(path: &Path) -> Result<(&'static str, u64), &'static str> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalidPath")?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext.eq_ignore_ascii_case("tomo")
        || (name.len() > ".tomo3d.json".len()
            && name.to_ascii_lowercase().ends_with(".tomo3d.json"))
    {
        Ok(("tomo", MAX_PROJECT_BYTES as u64))
    } else if ext.eq_ignore_ascii_case("3dm") {
        Ok(("3dm", MAX_CAD_BYTES))
    } else if ext.eq_ignore_ascii_case("dxf") {
        Ok(("dxf", MAX_CAD_BYTES))
    } else if ext.eq_ignore_ascii_case("skp") {
        Ok(("skp", MAX_SKP_BYTES))
    } else {
        Err("unsupportedExtension")
    }
}

#[cfg(windows)]
fn local_namespace(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    // Reject UNC/device paths and forms whose meaning depends on another drive's cwd.
    match path.components().next() {
        Some(Component::Prefix(p)) => {
            matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) && path.is_absolute()
        }
        _ => !path.has_root(),
    }
}

#[cfg(not(windows))]
fn local_namespace(_: &Path) -> bool {
    true
}

fn inspect(path: &Path) -> Result<StartupFile, &'static str> {
    let input = path.to_str().ok_or("invalidPathEncoding")?;
    if input.is_empty()
        || input.len() > MAX_PATH_BYTES
        || input.chars().any(char::is_control)
        || input.contains("://")
        || !local_namespace(path)
    {
        return Err("invalidPath");
    }
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return Err("invalidPath");
    }
    let (format, limit) = format_limit(path)?;
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir().map_err(io_code)?.join(path)
    };
    if !local_namespace(&absolute) {
        return Err("invalidPath");
    }
    path_shape(&absolute).map_err(|_| "invalidPath")?;
    checked_dir(absolute.parent().ok_or("invalidPath")?, false).map_err(|e| {
        if e.code == "unsafePath" {
            "invalidPath"
        } else {
            e.code
        }
    })?;
    let metadata = fs::symlink_metadata(&absolute).map_err(io_code)?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err("notRegularFile");
    }
    if metadata.len() == 0 {
        return Err("emptyFile");
    }
    if metadata.len() > limit {
        return Err("fileTooLarge");
    }
    let canonical = fs::canonicalize(&absolute).map_err(io_code)?;
    if !local_namespace(&canonical) {
        return Err("invalidPath");
    }
    let path = canonical
        .into_os_string()
        .into_string()
        .map_err(|_| "invalidPathEncoding")?;
    Ok(StartupFile {
        path,
        format,
        bytes: metadata.len(),
    })
}

#[tauri::command]
pub(crate) fn project_startup_take_v1(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PendingStartupFiles>,
) -> Result<StartupReport, &'static str> {
    if !crate::trusted_main(&window) {
        return Err("untrustedWindow");
    }
    state.take()
}

#[cfg(test)]
mod tests;
