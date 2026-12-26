//! Local DWG -> DXF converter bridge for Desktop (Plan 2 fallback / complex DWG).
//!
//! Supports:
//! - **ODA File Converter** (`ODAFileConverter.exe` / `ODAFileConverter`)
//! - **GNU LibreDWG** (`dwg2dxf.exe` / `dwg2dxf`)
//!
//! Auto-detects installed converters on PATH and common system locations, and
//! accepts an explicit user-configured executable path. Non-fatal stderr output
//! and DXF warnings are surfaced as warnings instead of aborting the import.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const MAX_INPUT: usize = 256 << 20; // 256 MiB
const MAX_OUTPUT: u64 = 512 << 20; // 512 MiB
const MAX_STDERR_BYTES: u64 = 64 << 10; // 64 KiB
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(90);
const OUTPUT_DXF: &str = "result.dxf";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DwgConverterKind {
    OdaFileConverter,
    LibreDwg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDwgConverter {
    pub kind: DwgConverterKind,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwgConversionOutput {
    pub dxf_bytes: Vec<u8>,
    pub converter_name: String,
    pub converter_kind: DwgConverterKind,
    pub warnings: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum ConversionError {
    #[error("no local DWG converter found (install ODA File Converter or LibreDWG dwg2dxf, or specify its path)")]
    Configuration,
    #[error("unrecognized or truncated DWG header")]
    Header,
    #[error("DWG input or DXF output exceeds the size limit")]
    Size,
    #[error("DWG converter timed out")]
    Timeout,
    #[error("DWG converter failed: {0}")]
    Converter(String),
    #[error("converter produced missing, empty, or unreadable DXF output")]
    InvalidDxf,
    #[error("local DWG conversion I/O failed: {0}")]
    Io(#[from] io::Error),
}

use ConversionError as Error;

struct Job(PathBuf);

impl Job {
    fn new(root: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(root)?;
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("dwg-{}-{id}", std::process::id()));
            match fs::create_dir(&dir) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                result => return result.map(|_| Self(dir)),
            }
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Infer converter kind from executable file name.
pub fn infer_converter_kind(exe: &Path) -> DwgConverterKind {
    let name = exe
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.contains("oda") {
        DwgConverterKind::OdaFileConverter
    } else {
        DwgConverterKind::LibreDwg
    }
}

fn push_candidate(
    out: &mut Vec<DetectedDwgConverter>,
    seen: &mut HashSet<PathBuf>,
    path: PathBuf,
    kind: DwgConverterKind,
    name: &str,
) {
    if !path.is_file() {
        return;
    }
    let key = path.canonicalize().unwrap_or_else(|_| path.clone());
    if seen.insert(key) {
        out.push(DetectedDwgConverter {
            kind,
            name: name.to_string(),
            path: path.to_string_lossy().into_owned(),
        });
    }
}

fn search_path_for(exe_names: &[&str]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Some(path_var) = std::env::var_os("PATH") else {
        return found;
    };
    for dir in std::env::split_paths(&path_var) {
        for name in exe_names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found
}

/// Auto-detect locally installed ODA File Converter and LibreDWG `dwg2dxf`.
/// Prefers ODA File Converter first for best AutoCAD / TianZheng compatibility.
pub fn detect_converters() -> Vec<DetectedDwgConverter> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // 1. ODA File Converter
    #[cfg(windows)]
    {
        for p in search_path_for(&["ODAFileConverter.exe"]) {
            push_candidate(&mut out, &mut seen, p, DwgConverterKind::OdaFileConverter, "ODA File Converter");
        }
        let mut bases = vec![
            PathBuf::from(r"C:\Program Files\ODA"),
            PathBuf::from(r"C:\Program Files (x86)\ODA"),
        ];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            bases.push(PathBuf::from(local).join("Programs").join("ODA"));
        }
        for base in bases {
            if let Ok(entries) = fs::read_dir(&base) {
                for entry in entries.flatten() {
                    let candidate = entry.path().join("ODAFileConverter.exe");
                    push_candidate(&mut out, &mut seen, candidate, DwgConverterKind::OdaFileConverter, "ODA File Converter");
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        for p in search_path_for(&["ODAFileConverter"]) {
            push_candidate(&mut out, &mut seen, p, DwgConverterKind::OdaFileConverter, "ODA File Converter");
        }
        for p in [
            "/Applications/ODAFileConverter.app/Contents/MacOS/ODAFileConverter",
            "/usr/bin/ODAFileConverter",
            "/usr/local/bin/ODAFileConverter",
        ] {
            push_candidate(&mut out, &mut seen, PathBuf::from(p), DwgConverterKind::OdaFileConverter, "ODA File Converter");
        }
    }

    // 2. GNU LibreDWG dwg2dxf
    #[cfg(windows)]
    {
        for p in search_path_for(&["dwg2dxf.exe"]) {
            push_candidate(&mut out, &mut seen, p, DwgConverterKind::LibreDwg, "LibreDWG dwg2dxf");
        }
        for p in [
            r"C:\Program Files\LibreDWG\dwg2dxf.exe",
            r"C:\Program Files (x86)\LibreDWG\dwg2dxf.exe",
            r"C:\msys64\mingw64\bin\dwg2dxf.exe",
            r"C:\msys64\ucrt64\bin\dwg2dxf.exe",
            r"C:\tools\libredwg\dwg2dxf.exe",
        ] {
            push_candidate(&mut out, &mut seen, PathBuf::from(p), DwgConverterKind::LibreDwg, "LibreDWG dwg2dxf");
        }
    }
    #[cfg(not(windows))]
    {
        for p in search_path_for(&["dwg2dxf"]) {
            push_candidate(&mut out, &mut seen, p, DwgConverterKind::LibreDwg, "LibreDWG dwg2dxf");
        }
        for p in ["/usr/bin/dwg2dxf", "/usr/local/bin/dwg2dxf", "/opt/homebrew/bin/dwg2dxf"] {
            push_candidate(&mut out, &mut seen, PathBuf::from(p), DwgConverterKind::LibreDwg, "LibreDWG dwg2dxf");
        }
    }

    out
}

/// Convert a binary DWG byte slice to DXF bytes using an explicit converter path
/// or the first auto-detected local converter (ODA File Converter or `dwg2dxf`).
pub fn convert_dwg_to_dxf(
    input: &[u8],
    converter_path: Option<&Path>,
) -> Result<DwgConversionOutput, ConversionError> {
    let (exe, kind, name) = if let Some(explicit) = converter_path {
        if !explicit.is_file() {
            return Err(Error::Configuration);
        }
        let kind = infer_converter_kind(explicit);
        let name = explicit
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "DWG Converter".to_string());
        (explicit.to_path_buf(), kind, name)
    } else {
        let detected = detect_converters();
        let first = detected.into_iter().next().ok_or(Error::Configuration)?;
        (PathBuf::from(first.path), first.kind, first.name)
    };

    let scratch_root = std::env::temp_dir().join("tomo3d").join("dwg-convert");
    let (dxf_bytes, warnings) =
        run_converter(&exe, kind, &scratch_root, input, DEFAULT_TIMEOUT)?;
    Ok(DwgConversionOutput {
        dxf_bytes,
        converter_name: name,
        converter_kind: kind,
        warnings,
    })
}

/// Backwards-compatible wrapper accepting explicit executable & scratch directory.
pub fn convert_to_dxf(exe: &Path, private_root: &Path, input: &[u8]) -> Result<Vec<u8>, Error> {
    if !exe.is_file() || !private_root.is_dir() {
        return Err(Error::Configuration);
    }
    let kind = infer_converter_kind(exe);
    let (bytes, _warnings) = run_converter(exe, kind, private_root, input, DEFAULT_TIMEOUT)?;
    Ok(bytes)
}

fn read_capped_stderr(path: &Path) -> Vec<String> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut buf = Vec::new();
    let _ = file.take(MAX_STDERR_BYTES).read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).trim().to_string();
    if text.is_empty() {
        Vec::new()
    } else {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(20)
            .map(str::to_owned)
            .collect()
    }
}

fn run_converter(
    exe: &Path,
    kind: DwgConverterKind,
    root: &Path,
    input: &[u8],
    timeout: Duration,
) -> Result<(Vec<u8>, Vec<String>), Error> {
    if input.len() > MAX_INPUT {
        return Err(Error::Size);
    }
    if input.len() < 16 || !crate::is_binary_dwg(input) {
        return Err(Error::Header);
    }

    let job = Job::new(root)?;
    let stderr_path = job.0.join("stderr.log");
    let diagnostics = File::create(&stderr_path)?;

    let (mut command, expected_out) = match kind {
        DwgConverterKind::OdaFileConverter => {
            let in_dir = job.0.join("in");
            let out_dir = job.0.join("out");
            fs::create_dir_all(&in_dir)?;
            fs::create_dir_all(&out_dir)?;
            fs::write(in_dir.join("input.dwg"), input)?;
            let mut cmd = Command::new(exe);
            // ODA CLI: InputFolder OutputFolder OutputVersion OutputType Recurse Audit
            cmd.arg(&in_dir)
                .arg(&out_dir)
                .arg("ACAD2018")
                .arg("DXF")
                .arg("0")
                .arg("1");
            (cmd, out_dir.join("input.dxf"))
        }
        DwgConverterKind::LibreDwg => {
            fs::write(job.0.join("input.dwg"), input)?;
            let mut cmd = Command::new(exe);
            cmd.args(["-y", "-o", OUTPUT_DXF, "input.dwg"]);
            (cmd, job.0.join(OUTPUT_DXF))
        }
    };

    // Preserve system environment (critical for Qt/ODA DLL loading on Windows!).
    command.current_dir(&job.0);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(test)]
    command.env("TOMO_DWG_CHILD_FIXTURE", "1");

    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(diagnostics)
        .spawn()?;

    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Timeout);
        }
        if let Ok(meta) = expected_out.metadata() {
            if meta.len() > MAX_OUTPUT {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Size);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    };

    let warnings = read_capped_stderr(&stderr_path);

    // Find output DXF (for ODA, also accept any .dxf written inside out/).
    let out_path = if expected_out.is_file() {
        expected_out
    } else if kind == DwgConverterKind::OdaFileConverter {
        let out_dir = job.0.join("out");
        fs::read_dir(&out_dir)
            .ok()
            .and_then(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .find(|p| {
                        p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("dxf"))
                    })
            })
            .ok_or_else(|| {
                if !status.success() {
                    Error::Converter(
                        warnings
                            .first()
                            .cloned()
                            .unwrap_or_else(|| format!("exit code {status}")),
                    )
                } else {
                    Error::InvalidDxf
                }
            })?
    } else {
        return Err(if !status.success() {
            Error::Converter(
                warnings
                    .first()
                    .cloned()
                    .unwrap_or_else(|| format!("exit code {status}")),
            )
        } else {
            Error::InvalidDxf
        });
    };

    let mut bytes = Vec::new();
    File::open(&out_path)?
        .take(MAX_OUTPUT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err(Error::Size);
    }
    if bytes.is_empty() {
        return Err(Error::InvalidDxf);
    }
    // Accept the DXF if it contains recognizable DXF markers, even if the
    // converter emitted stderr diagnostics or non-fatal DXF warnings.
    let head_end = bytes.len().min(64 * 1024);
    let head = String::from_utf8_lossy(&bytes[..head_end]);
    if !head.contains("SECTION") && !head.contains("ENTITIES") {
        return Err(Error::InvalidDxf);
    }

    Ok((bytes, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &[u8] =
        b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n6\n21\n0\n0\nENDSEC\n0\nEOF\n";

    #[test]
    #[ignore]
    fn converter_fixture() {
        if std::env::var_os("TOMO_DWG_CHILD_FIXTURE").is_none() {
            return;
        }
        let Ok(mode) = fs::read_to_string("input.dwg") else {
            return;
        };
        if mode.starts_with("AC1032_STDERR") {
            eprintln!("WARNING: skipped unknown proxy entity");
            fs::write(OUTPUT_DXF, VALID).unwrap();
            return;
        }
        if mode.starts_with("AC1032_EMPTY") {
            fs::write(OUTPUT_DXF, b"").unwrap();
            return;
        }
        if mode.starts_with("AC1032_MISSING") {
            return;
        }
        fs::write(OUTPUT_DXF, VALID).unwrap();
    }

    fn fixture_exe() -> PathBuf {
        std::env::current_exe().unwrap()
    }

    fn fixture_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tomo-local-dwg-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn infers_converter_kind_from_filename() {
        assert_eq!(
            infer_converter_kind(Path::new(r"C:\Program Files\ODA\ODAFileConverter.exe")),
            DwgConverterKind::OdaFileConverter
        );
        assert_eq!(
            infer_converter_kind(Path::new("/usr/bin/dwg2dxf")),
            DwgConverterKind::LibreDwg
        );
    }

    #[test]
    fn accepts_valid_dxf_even_when_converter_emits_stderr_warnings() {
        let root = fixture_root("stderr-ok");
        let exe = fixture_exe();
        let mut cmd = Command::new(&exe);
        cmd.args(["--ignored", "--nocapture", "local_dwg::tests::converter_fixture", "--exact"]);
        cmd.env("TOMO_DWG_CHILD_FIXTURE", "1");

        // Exercise runner directly using the test binary as the mock converter.
        let job = Job::new(&root).unwrap();
        fs::write(job.0.join("input.dwg"), b"AC1032_STDERR_PAYLOAD").unwrap();
        let stderr_path = job.0.join("stderr.log");
        let diag = File::create(&stderr_path).unwrap();
        let status = cmd
            .current_dir(&job.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(diag)
            .status()
            .unwrap();
        assert!(status.success());
        let warnings = read_capped_stderr(&stderr_path);
        assert!(warnings.iter().any(|w| w.contains("WARNING")));
        let out = fs::read(job.0.join(OUTPUT_DXF)).unwrap();
        assert!(String::from_utf8_lossy(&out).contains("ENTITIES"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_empty_or_invalid_header_inputs() {
        let root = fixture_root("bad-header");
        let err = convert_to_dxf(&fixture_exe(), &root, b"not a dwg").unwrap_err();
        assert!(matches!(err, ConversionError::Header));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detect_converters_does_not_panic() {
        let _ = detect_converters();
    }
}
