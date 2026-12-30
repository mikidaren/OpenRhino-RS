use super::*;
use std::sync::atomic::AtomicUsize;
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let d = std::env::temp_dir().join(format!(
            "tomo-prof-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn uid(n: usize) -> String {
    format!("b4000000-0000-4000-8000-{n:012x}")
}
// Test-only injected adapter. Production adapters in CLI/Tauri are actual
// SHA-256; core framing tests exercise byte consumption and digest mismatch
// without introducing a cryptography dependency into tomo-cad.
fn digest(r: &mut dyn Read) -> io::Result<[u8; 32]> {
    let mut h = [0u8; 32];
    let mut k = 0usize;
    let mut buf = [0; 19];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for b in &buf[..n] {
            h[k % 32] = h[k % 32].wrapping_add(*b);
            k += 1;
        }
    }
    Ok(h)
}
fn setup(d: &Scratch) -> (PathBuf, ProfessionManifest, BTreeMap<Profession, PathBuf>) {
    let mut sections = Vec::new();
    let mut files = BTreeMap::new();
    for (i, p) in Profession::ALL.into_iter().enumerate() {
        let src = d.0.join(format!("native-{i}.tomo"));
        let bytes = vec![i as u8 + 15; 120 + i * 3];
        fs::write(&src, &bytes).unwrap();
        sections.push(ProfessionSection {
            profession: p,
            project_id: uid(i + 2),
            byte_length: bytes.len() as u64,
            sha256: hash_hex(digest(&mut &bytes[..]).unwrap()),
        });
        files.insert(p, src);
    }
    let m = ProfessionManifest {
        schema: MANIFEST_SCHEMA.into(),
        bundle_id: uid(1),
        generation: 1,
        sections,
        anchors: vec![ProfessionAnchor {
            id: "anchor-building-projection".into(),
            source_profession: Profession::Architecture,
            source_project_id: uid(3),
            source_native_id: Some(uid(52)),
            target_profession: Profession::Planning,
            target_project_id: uid(2),
            target_native_id: uid(51),
        }],
    };
    (d.0.join("project.tomo"), m, files)
}
#[test]
fn selective_read_hashes_one_section_and_repeated_replace_retains_other_bytes() {
    let d = Scratch::new();
    let (p, m, files) = setup(&d);
    create_bundle(&p, &m, &files, digest).unwrap();
    let n = AtomicUsize::new(0);
    let (h, b) = read_section(&p, Profession::Architecture, |r| {
        n.fetch_add(1, Ordering::SeqCst);
        digest(r)
    })
    .unwrap();
    assert_eq!(h, m);
    assert_eq!(n.load(Ordering::SeqCst), 1);
    assert_eq!(b, fs::read(&files[&Profession::Architecture]).unwrap());
    let mut generation = m.clone();
    for (i, payload) in [
        b"native edited archive 1".as_slice(),
        b"native edited archive 2".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let replacement = d.0.join(format!("edit-{i}.tomo"));
        fs::write(&replacement, payload).unwrap();
        let mut s = descriptor(&generation, Profession::Architecture)
            .unwrap()
            .clone();
        s.byte_length = payload.len() as u64;
        s.sha256 = hash_hex(digest(&mut &payload[..]).unwrap());
        let next = replace_section(
            &p,
            &generation,
            Profession::Architecture,
            &replacement,
            &s,
            digest,
        )
        .unwrap();
        assert_eq!(next.generation, generation.generation + 1);
        assert_eq!(next.anchors, m.anchors);
        for prof in Profession::ALL {
            let (actual, v) = read_section(&p, prof, digest).unwrap();
            assert_eq!(actual, next);
            if prof == Profession::Architecture {
                assert_eq!(v, payload)
            } else {
                assert_eq!(v, fs::read(&files[&prof]).unwrap());
                assert_eq!(
                    descriptor(&next, prof).unwrap(),
                    descriptor(&m, prof).unwrap()
                );
            }
        }
        assert_eq!(
            replace_section(
                &p,
                &generation,
                Profession::Architecture,
                &replacement,
                &s,
                digest
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::WouldBlock
        );
        generation = next;
    }
}
#[test]
fn malformed_payload_and_cas_fail_without_overwriting() {
    let d = Scratch::new();
    let (p, m, files) = setup(&d);
    create_bundle(&p, &m, &files, digest).unwrap();
    let original = fs::read(&p).unwrap();
    assert_eq!(
        create_bundle(&p, &m, &files, digest).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&p).unwrap(), original);
    let replacement = d.0.join("edit.tomo");
    fs::write(&replacement, b"modified").unwrap();
    let mut section = descriptor(&m, Profession::Architecture).unwrap().clone();
    section.byte_length = 8;
    assert!(replace_section(
        &p,
        &m,
        Profession::Architecture,
        &replacement,
        &section,
        digest
    )
    .is_err());
    assert_eq!(fs::read(&p).unwrap(), original);
    section.sha256 = hash_hex(digest(&mut b"modified".as_slice()).unwrap());
    let mut f = OpenOptions::new().read(true).write(true).open(&p).unwrap();
    let h = read_header(&mut f).unwrap();
    f.seek(SeekFrom::Start(h.offsets[&Profession::Planning]))
        .unwrap();
    f.write_all(b"X").unwrap();
    drop(f);
    let corrupted = fs::read(&p).unwrap();
    // An unopened damaged compartment is not loaded during a valid selected
    // open. But publishing an edit must verify and refuse to copy it.
    assert!(read_section(&p, Profession::Architecture, digest).is_ok());
    assert!(read_section(&p, Profession::Planning, digest).is_err());
    assert!(replace_section(
        &p,
        &m,
        Profession::Architecture,
        &replacement,
        &section,
        digest
    )
    .is_err());
    assert_eq!(fs::read(&p).unwrap(), corrupted);
    fs::write(&p, &original).unwrap();
    let mut selected = OpenOptions::new().read(true).write(true).open(&p).unwrap();
    let h = read_header(&mut selected).unwrap();
    selected
        .seek(SeekFrom::Start(h.offsets[&Profession::Architecture]))
        .unwrap();
    selected.write_all(b"X").unwrap();
    drop(selected);
    let bad_selected = fs::read(&p).unwrap();
    assert!(replace_section(
        &p,
        &m,
        Profession::Architecture,
        &replacement,
        &section,
        digest
    )
    .is_err());
    assert_eq!(fs::read(&p).unwrap(), bad_selected);
    fs::write(&p, &original).unwrap();
    let mut f = OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all(b"x").unwrap();
    drop(f);
    assert!(read_manifest(&p).is_err());
}

#[test]
fn companion_native_lock_serializes_ordinary_and_profession_publication() {
    let d = Scratch::new();
    let (p, m, files) = setup(&d);
    let lock_path = d.0.join("project.tomo.native-lock");
    let ordinary = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .unwrap();
    ordinary.try_lock().unwrap();
    assert_eq!(
        create_bundle(&p, &m, &files, digest).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(!p.exists());
    drop(ordinary);
    create_bundle(&p, &m, &files, digest).unwrap();
    assert!(lock_path.is_file());
    let original = fs::read(&p).unwrap();
    let ordinary = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .unwrap();
    ordinary.try_lock().unwrap();
    let section = descriptor(&m, Profession::Architecture).unwrap();
    assert_eq!(
        replace_section(
            &p,
            &m,
            Profession::Architecture,
            &files[&Profession::Architecture],
            section,
            digest
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(fs::read(&p).unwrap(), original);
    drop(ordinary);
    assert!(lock_path.is_file());
}

#[test]
fn immutable_version_writer_preserves_all_pinned_professional_sections() {
    let d = Scratch::new();
    let (original, mut manifest, files) = setup(&d);
    create_bundle(&original, &manifest, &files, digest).unwrap();
    let before = fs::read(&original).unwrap();
    manifest.generation = 2;
    let version = d.0.join("version-2.tomo");
    assert!(create_bundle(&version, &manifest, &files, digest).is_err());
    assert!(!version.exists());
    create_version_bundle(&version, &manifest, &files, digest).unwrap();
    let published = fs::read(&version).unwrap();
    for p in Profession::ALL {
        let (actual, data) = read_section(&version, p, digest).unwrap();
        assert_eq!(actual, manifest);
        assert_eq!(data, fs::read(&files[&p]).unwrap());
    }
    assert!(create_version_bundle(&version, &manifest, &files, digest).is_err());
    assert_eq!(fs::read(&version).unwrap(), published);
    let mismatched = d.0.join("invalid-version.tomo");
    let mut bad = manifest.clone();
    bad.sections[0].sha256 = "a".repeat(64);
    assert!(create_version_bundle(&mismatched, &bad, &files, digest).is_err());
    assert!(!mismatched.exists());
    assert_eq!(fs::read(&original).unwrap(), before);
    assert_eq!(read_manifest(&original).unwrap().generation, 1);
}
