use super::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Barrier,
    },
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static ID: AtomicUsize = AtomicUsize::new(0);
        let root = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!(
                "tomo-startup-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn file(&self, name: &str) -> OsString {
        let path = self.0.join(name);
        fs::write(&path, b"intent only; not decoded here").unwrap();
        path.into_os_string()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn preserves_order_unicode_case_byte_lengths_and_deduplicates() {
    let dir = Fixture::new();
    let files = [
        "建筑 保存.ToMo3D.JsOn",
        "project.TOMO",
        "walls.DxF",
        "拱顶.skp",
        "room.3DM",
    ]
    .map(|name| dir.file(name));
    let inbox = PendingStartupFiles::capture(files.iter().cloned().chain([files[0].clone()]));
    let report = inbox.take().unwrap();
    assert!(report.rejected.is_empty());
    let formats: Vec<_> = report.files.iter().map(|file| file.format).collect();
    assert_eq!(formats, ["tomo", "tomo", "dxf", "skp", "3dm"]);
    for (file, original) in report.files.iter().zip(files) {
        assert_eq!(Path::new(&file.path), fs::canonicalize(original).unwrap());
        assert_eq!(file.bytes, b"intent only; not decoded here".len() as u64);
    }
    let next = inbox.take().unwrap();
    assert!(next.files.is_empty() && next.rejected.is_empty());
}

#[test]
fn rejects_missing_directory_empty_unsupported_and_oversized_without_loading() {
    let dir = Fixture::new();
    let empty = dir.0.join("empty.tomo");
    fs::File::create(&empty).unwrap();
    let oversized = dir.0.join("huge.skp");
    fs::File::create(&oversized)
        .unwrap()
        .set_len(MAX_SKP_BYTES + 1)
        .unwrap();
    let folder = dir.0.join("folder.tomo");
    fs::create_dir(&folder).unwrap();
    let inputs = [
        dir.0.join("missing.dxf"),
        folder,
        empty,
        dir.0.join("fake.tomo.exe"),
        oversized,
    ];
    let report = PendingStartupFiles::capture(inputs.map(PathBuf::into_os_string))
        .take()
        .unwrap();
    assert!(report.files.is_empty());
    assert_eq!(
        report
            .rejected
            .iter()
            .map(|d| (d.argument, d.code))
            .collect::<Vec<_>>(),
        [
            (1, "notFound"),
            (2, "notRegularFile"),
            (3, "emptyFile"),
            (4, "unsupportedExtension"),
            (5, "fileTooLarge")
        ]
    );
}

#[test]
fn unknown_option_never_queues_its_following_value() {
    let dir = Fixture::new();
    let keep = dir.file("keep.dxf");
    let skip = dir.file("skip.tomo");
    let report = PendingStartupFiles::capture([keep, "--unknown".into(), skip])
        .take()
        .unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].format, "dxf");
    assert_eq!(
        (report.rejected[0].argument, report.rejected[0].code),
        (2, "unsupportedOption")
    );
    let literal = PendingStartupFiles::capture(["--".into(), "-absent.dxf".into()])
        .take()
        .unwrap();
    assert_eq!(literal.rejected[0].code, "notFound");
}

#[test]
fn does_not_traverse_unbounded_arguments_and_rejects_uri() {
    let input = std::iter::repeat(OsString::from("file:///bad.tomo"));
    let report = PendingStartupFiles::capture(input).take().unwrap();
    assert!(report.files.is_empty());
    assert_eq!(report.rejected.len(), MAX_ARGUMENTS + 1);
    assert!(report.rejected[..MAX_ARGUMENTS]
        .iter()
        .all(|d| d.code == "invalidPath"));
    assert_eq!(report.rejected[MAX_ARGUMENTS].code, "argumentLimit");
}

#[test]
fn simultaneous_consumers_get_one_delivery() {
    let dir = Fixture::new();
    let inbox = Arc::new(PendingStartupFiles::capture([dir.file("file.skp")]));
    let barrier = Arc::new(Barrier::new(2));
    std::thread::scope(|s| {
        let other = s.spawn(|| {
            barrier.wait();
            inbox.take().unwrap().files.len()
        });
        barrier.wait();
        let mine = inbox.take().unwrap().files.len();
        assert_eq!(mine + other.join().unwrap(), 1);
    });
}

#[cfg(unix)]
#[test]
fn non_unicode_and_symbolic_links_are_diagnostic_not_lossy_open_requests() {
    use std::os::unix::{ffi::OsStringExt, fs::symlink};
    let dir = Fixture::new();
    let actual = dir.file("real.tomo");
    let link = dir.0.join("masquerade.dxf");
    symlink(&actual, &link).unwrap();
    let report = PendingStartupFiles::capture([
        OsString::from_vec(b"bad\xff.tomo".to_vec()),
        link.into_os_string(),
        actual,
    ])
    .take()
    .unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.rejected[0].code, "invalidPathEncoding");
    assert_eq!(report.rejected[1].code, "notRegularFile");
}

#[cfg(windows)]
#[test]
fn device_unc_drive_relative_and_alternate_stream_paths_fail_before_file_access() {
    for invalid in [
        r"\\.\pipe\something.dxf",
        r"\\server\share\building.skp",
        r"\\?\GLOBALROOT\Device\HarddiskVolume1\bad.3dm",
        r"C:relative.dxf",
        r"\drive-implicit.tomo",
        r"C:\plans\data:stream.dxf",
        r"C:\plans\NUL.dxf",
        r"C:\COM¹.tomo",
        r"C:\clock .\x.tomo",
    ] {
        assert_eq!(
            inspect(Path::new(invalid)).err(),
            Some("invalidPath"),
            "{invalid}"
        );
    }
    assert!(local_namespace(Path::new(r"\\?\C:\中国\长路径.dxf")));
}

#[test]
fn long_nested_path_reports_real_file_and_refuses_parent_hops() {
    let dir = Fixture::new();
    let mut nested = dir.0.clone();
    for i in 0..8 {
        nested.push(format!("long-directory-with-unicode-建筑-{i:02}"));
    }
    fs::create_dir_all(&nested).unwrap();
    let file = nested.join("左窗.dxf");
    fs::write(&file, b"DXF path only").unwrap();
    assert!(file.to_string_lossy().len() > 260);
    let mut parent_hop = nested.into_os_string();
    parent_hop.push(format!("{0}..{0}model.dxf", std::path::MAIN_SEPARATOR));
    let report = PendingStartupFiles::capture([file.into_os_string(), parent_hop])
        .take()
        .unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].bytes, 13);
    assert_eq!(report.rejected[0].code, "invalidPath");
}

#[cfg(unix)]
#[test]
fn symbolic_link_directory_is_refused_before_inspecting_child() {
    use std::os::unix::fs::symlink;
    let dir = Fixture::new();
    let real = dir.0.join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("private.dxf"), b"x").unwrap();
    let alias = dir.0.join("alias");
    symlink(real, &alias).unwrap();
    let report = PendingStartupFiles::capture([alias.join("private.dxf").into_os_string()])
        .take()
        .unwrap();
    assert!(report.files.is_empty());
    assert_eq!(report.rejected[0].code, "invalidPath");
}
