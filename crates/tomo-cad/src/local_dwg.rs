//! Opt-in native adapter for a separately managed, trusted GNU dwg2dxf.
//! No discovery, installation, scene write or fallback. This is not a sandbox.
//! The host must isolate the process (no network, resource limits), pin the
//! binary and provide an existing, user-private local directory (ACL on Windows).
//! Do not deserialize either path from a drawing, project or webview.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const MAX_INPUT: usize = 16 << 20;
const MAX_OUTPUT: u64 = 16 << 20;
const OUTPUT: &str = "result.dxf";

#[derive(Debug, thiserror::Error)]
pub enum ConversionError {
    #[error("configure a trusted local dwg2dxf and private scratch directory")]
    Configuration,
    #[error("unsupported or truncated DWG header")]
    Header,
    #[error("DWG input or DXF output exceeds the size limit")]
    Size,
    #[error("DWG converter timed out")]
    Timeout,
    #[error("DWG converter failed or emitted diagnostics; output rejected")]
    Converter,
    #[error("missing, incomplete or unreadable DXF geometry")]
    InvalidDxf,
    #[error("local DWG conversion I/O failed: {0}")]
    Io(#[from] io::Error),
}

use ConversionError as Error;

struct Job(PathBuf);

impl Job {
    fn new(root: &Path) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        // Exclusive create; never reuse or remove an existing directory.
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("dwg-{}-{id}", std::process::id()));
            match builder.create(&dir) {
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

fn local(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        {
            return false;
        }
    }
    path.is_absolute() && fs::symlink_metadata(path).is_ok_and(|m| !m.is_symlink())
}

/// Blocking. Call only from a trusted native worker. The returned bytes are
/// candidates for the existing CAD reader, never an import authorization.
/// Unknown units still require explicit choice, then layer review. Even a
/// successful converter can omit unsupported objects or lose presentation.
pub fn convert_to_dxf(exe: &Path, private_root: &Path, input: &[u8]) -> Result<Vec<u8>, Error> {
    let executable = format!("dwg2dxf{}", std::env::consts::EXE_SUFFIX);
    if exe.file_name() != Some(executable.as_ref())
        || !local(exe)
        || !local(private_root)
        || !private_root.is_dir()
        || !exe.is_file()
    {
        return Err(Error::Configuration);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if private_root.metadata()?.permissions().mode() & 0o077 != 0 {
            return Err(Error::Configuration);
        }
    }
    if input.len() > MAX_INPUT {
        return Err(Error::Size);
    }
    if input.len() < 512 || !crate::is_binary_dwg(input) {
        return Err(Error::Header);
    }
    let mut converter = Command::new(exe);
    converter.args(["-o", OUTPUT, "input.dwg"]);
    run(converter, private_root, input, Duration::from_secs(15))
}

fn run(
    mut command: Command,
    root: &Path,
    input: &[u8],
    timeout: Duration,
) -> Result<Vec<u8>, Error> {
    let job = Job::new(root)?;
    fs::write(job.0.join("input.dwg"), input)?;
    let out = job.0.join(OUTPUT);
    let diagnostics = File::create_new(job.0.join("stderr"))?;
    command.current_dir(&job.0).env_clear().env("LC_ALL", "C");
    #[cfg(test)]
    command.env("TOMO_DWG_CHILD_FIXTURE", "1");
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(diagnostics.try_clone()?)
        .spawn()?;
    drop(command);
    let start = Instant::now();
    let result = (|| loop {
        let status = child.try_wait()?;
        if diagnostics.metadata()?.len() > 0 {
            return Err(Error::Converter);
        }
        if start.elapsed() >= timeout {
            return Err(Error::Timeout);
        }
        if let Ok(meta) = out.symlink_metadata() {
            if !meta.is_file() {
                return Err(Error::InvalidDxf);
            }
            if meta.len() > MAX_OUTPUT {
                return Err(Error::Size);
            }
        }
        if let Some(status) = status {
            return if status.success() {
                Ok(())
            } else {
                Err(Error::Converter)
            };
        }
        std::thread::sleep(Duration::from_millis(10));
    })();
    if let Err(error) = result {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    if !out.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(Error::InvalidDxf);
    }
    let mut bytes = Vec::new();
    File::open(out)?
        .take(MAX_OUTPUT + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err(Error::Size);
    }
    check_candidate(&bytes)?;
    Ok(bytes)
}

// parse_dxf_str tolerates missing ENDSEC/EOF; a truncated conversion must not.
fn check_candidate(bytes: &[u8]) -> Result<(), Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::InvalidDxf)?;
    if text.contains('\0') {
        return Err(Error::InvalidDxf);
    }
    let mut lines = text.lines().map(str::trim);
    let mut section = false;
    let mut entities = false;
    while let Some(code) = lines.next() {
        let code = code.parse::<u16>().map_err(|_| Error::InvalidDxf)?;
        let value = lines.next().ok_or(Error::InvalidDxf)?;
        match (code, value) {
            (0, "SECTION") if !section && lines.next() == Some("2") => {
                let name = lines.next().ok_or(Error::InvalidDxf)?;
                if name == "ENTITIES" {
                    if entities {
                        return Err(Error::InvalidDxf);
                    }
                    entities = true;
                }
                section = true;
            }
            (0, "ENDSEC") if section => section = false,
            (0, "EOF") if !section && entities && lines.all(str::is_empty) => {
                let doc = crate::parse_dxf_str(text).map_err(|_| Error::InvalidDxf)?;
                let bounds = doc.bounds;
                if doc.entities.is_empty()
                    || !bounds.valid
                    || !doc.warnings.is_empty()
                    || !bounds.min.iter().chain(&bounds.max).all(|x| x.is_finite())
                    || bounds.min == bounds.max
                {
                    return Err(Error::InvalidDxf);
                }
                return Ok(());
            }
            (0, "SECTION" | "ENDSEC" | "EOF") => return Err(Error::InvalidDxf),
            (999, _) => (),
            _ if !section => return Err(Error::InvalidDxf),
            _ => (),
        }
    }
    Err(Error::InvalidDxf)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &[u8] =
        b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n0\n20\n0\n11\n6\n21\n0\n0\nENDSEC\n0\nEOF\n";

    // Child process for exercise of the runner, no shell or installed converter.
    #[test]
    #[ignore]
    fn converter_fixture() {
        if std::env::var_os("TOMO_DWG_CHILD_FIXTURE").is_none() {
            return;
        }
        let Ok(mode) = fs::read_to_string("input.dwg") else {
            return;
        };
        match mode.as_str() {
            "missing" => return,
            "large" => {
                return File::create_new(OUTPUT)
                    .unwrap()
                    .set_len(MAX_OUTPUT + 1)
                    .unwrap()
            }
            "truncated" => return fs::write(OUTPUT, &VALID[..VALID.len() - 6]).unwrap(),
            "empty" => {
                return fs::write(OUTPUT, b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n").unwrap()
            }
            "malformed" => return fs::write(OUTPUT, b"not a DXF").unwrap(),
            "ok" | "warning" | "error" | "timeout" => (),
            _ => return,
        }
        fs::write(OUTPUT, VALID).unwrap();
        match mode.as_str() {
            "warning" => eprintln!("ignored entity"),
            "error" => std::process::exit(1),
            "timeout" => std::thread::sleep(Duration::from_secs(10)),
            _ => (),
        }
    }

    #[test]
    fn child_results_fail_closed_and_cleanup() {
        let root = Job::new(&std::env::temp_dir()).unwrap();
        let invoke = |case: &str| {
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args([
                "--ignored",
                "--nocapture",
                "--exact",
                "local_dwg::tests::converter_fixture",
            ]);
            let timeout = if case == "timeout" {
                Duration::from_millis(150)
            } else {
                Duration::from_secs(5)
            };
            let result = run(cmd, &root.0, case.as_bytes(), timeout);
            assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
            result
        };
        assert_eq!(invoke("ok").unwrap(), VALID);
        for case in ["missing", "truncated", "empty", "malformed"] {
            assert!(matches!(invoke(case), Err(Error::InvalidDxf)), "{case}");
        }
        for case in ["warning", "error"] {
            assert!(matches!(invoke(case), Err(Error::Converter)), "{case}");
        }
        assert!(matches!(invoke("large"), Err(Error::Size)));
        assert!(matches!(invoke("timeout"), Err(Error::Timeout)));
    }

    #[test]
    fn reject_partial_sections_bad_encoding_and_invalid_bounds() {
        for bytes in [
            b"0\nSECTION\n2\nENTITIES\n0\nLINE\n11\n6\n0\nEOF\n".as_slice(),
            b"0\nSECTION\n2\nENTITIES\n0\nLINE\n0\nENDSEC\n0\nEOF\n",
            b"0\nSECTION\n2\nENTITIES\n0\nLINE\n11\n6\n0\nENDSEC\n0\nEOF\n0\nDATA",
            b"\xff\xfe",
        ] {
            assert!(matches!(check_candidate(bytes), Err(Error::InvalidDxf)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn no_path_search_private_permissions_and_spawn_failure_cleanup() {
        use std::os::unix::fs::PermissionsExt;
        let root = Job::new(&std::env::temp_dir()).unwrap();
        assert_eq!(
            root.0.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        let exe = root.0.join("dwg2dxf");
        fs::write(&exe, b"not executable").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o600)).unwrap();
        let mut input = [0; 512];
        input[..6].copy_from_slice(b"AC1032");
        let call = |path: &Path, data: &[u8]| convert_to_dxf(path, &root.0, data);
        assert!(matches!(
            call(Path::new("dwg2dxf"), &input),
            Err(Error::Configuration)
        ));
        assert!(matches!(call(&exe, &input[..6]), Err(Error::Header)));
        assert!(matches!(
            call(&exe, &vec![0; MAX_INPUT + 1]),
            Err(Error::Size)
        ));
        assert!(matches!(call(&exe, &input), Err(Error::Io(_))));
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
        fs::set_permissions(&root.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(call(&exe, &input), Err(Error::Configuration)));
    }
}
