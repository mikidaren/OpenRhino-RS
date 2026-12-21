use std::{collections::BTreeSet, fs, path::Path};

use tauri::utils::{
    acl::capability::Capability,
    config::{parse, BundleTarget, BundleType, CapabilityEntry, Config, NSISInstallerMode},
    platform::Target,
};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn effective(target: Target) -> Config {
    let (value, _) = parse::read_from(target, root()).expect("Tauri platform config");
    serde_json::from_value(value).expect("pinned Tauri config types")
}

#[test]
fn windows_installer_resolves_real_associations_and_icons() {
    let cfg = effective(Target::Windows);
    let bundle = &cfg.bundle;
    assert!(bundle.active);
    assert!(!effective(Target::Linux).bundle.active);
    assert!(matches!(
        &bundle.targets,
        BundleTarget::List(v) if v.as_slice() == [BundleType::Msi, BundleType::Nsis]
    ));
    let mut exts = BTreeSet::new();
    let mut names = BTreeSet::new();
    for a in bundle
        .file_associations
        .as_ref()
        .expect("installer associations")
    {
        assert!(names.insert(a.name.as_deref().expect("association identifier")));
        assert!(!a
            .description
            .as_deref()
            .unwrap_or_default()
            .trim()
            .is_empty());
        for e in &a.ext {
            assert!(exts.insert(e.0.as_str()));
        }
    }
    assert_eq!(exts, BTreeSet::from(["3dm", "dxf", "skp", "tomo"]));
    let nsis = bundle.windows.nsis.as_ref().expect("NSIS config");
    assert!(matches!(nsis.install_mode, NSISInstallerMode::CurrentUser));
    let ico = nsis
        .installer_icon
        .as_ref()
        .expect("Windows installer icon");
    assert!(bundle.icon.iter().any(|i| Path::new(i) == ico));
    for i in &bundle.icon {
        let p = Path::new(i);
        assert!(!p.is_absolute());
        let bytes = fs::read(root().join(p)).expect("configured icon is checked in");
        if p == ico {
            assert!(bytes.starts_with(&[0, 0, 1, 0]));
        } else {
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
        }
    }
}

#[test]
fn shipped_app_grants_only_local_main_core_capability() {
    let cfg = effective(Target::Windows);
    assert!(matches!(
        cfg.app.security.capabilities.as_slice(),
        [CapabilityEntry::Reference(name)] if name == "default"
    ));
    let c: Capability =
        serde_json::from_slice(&fs::read(root().join("capabilities/default.json")).unwrap())
            .unwrap();
    assert_eq!(c.identifier, "default");
    assert!(c.local && c.remote.is_none());
    assert_eq!(c.windows, ["main"]);
    assert!(c.webviews.is_empty());
    assert_eq!(
        serde_json::to_value(c.permissions).unwrap(),
        serde_json::json!(["core:default"])
    );
}
