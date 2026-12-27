use super::{InstallConfig, TomoAiDesktopHost};
use serde_json::Value;
use tomoai_core::agent_provider::compatible::{
    fetch_go_model_catalog, GoCatalogModel, GoModelCatalog, GO_MODEL_CATALOG_URL,
};

pub(super) fn installed_go(c: &InstallConfig) -> bool {
    c.builder_provider == "opencode-go" || c.supervisor_provider.as_deref() == Some("opencode-go")
}
pub(super) fn resolve_role(
    c: &InstallConfig,
    catalog: Option<&GoModelCatalog>,
    choice: &str,
    supervisor: bool,
) -> Result<(String, String, Option<GoCatalogModel>), String> {
    let default = if supervisor {
        c.supervisor()
    } else {
        Some(c.builder())
    };
    if let Some(model) = choice.strip_prefix("opencode-go:") {
        if installed_go(c) {
            if let Some(row) = catalog.and_then(|c| c.model(model)) {
                if !row.selectable() || supervisor && !row.vision() {
                    return Err("Selected catalogue model lacks compatible chat or supervisor vision capability.".into());
                }
                return Ok(("opencode-go".into(), model.into(), Some(row.clone())));
            }
        }
    }
    if default.as_deref() != Some(choice) {
        return Err("Select an installed role or refresh the official Go catalogue.".into());
    }
    if supervisor {
        Ok((
            c.supervisor_provider
                .clone()
                .ok_or("Supervisor not installed")?,
            c.supervisor_model
                .clone()
                .ok_or("Supervisor not installed")?,
            None,
        ))
    } else {
        Ok((c.builder_provider.clone(), c.builder_model.clone(), None))
    }
}
impl TomoAiDesktopHost {
    pub(crate) fn model_catalog(&self) -> Result<Value, String> {
        let (root, curl, pin) = {
            let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let c = InstallConfig::read(&s.root)?;
            if !installed_go(&c) {
                return Err("OpenCode Go is not installed for either role.".into());
            }
            (s.root.clone(), c.curl, c.curl_sha256)
        };
        let catalog = fetch_go_model_catalog(&curl, &pin)
            .map_err(|e| format!("Go model catalogue unavailable: {e:?}"))?;
        let projection = catalog.projection();
        let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        let c = InstallConfig::metadata(&root)?;
        if !installed_go(&c) || c.curl != curl || c.curl_sha256 != pin {
            return Err("The installed provider configuration changed.".into());
        }
        s.go_catalog = Some(catalog);
        Ok(projection)
    }
}
pub(super) fn catalog_vision_documentation(
    row: Option<&GoCatalogModel>,
    existing: Option<String>,
) -> Option<String> {
    if row.is_some_and(|m| m.vision()) {
        Some(GO_MODEL_CATALOG_URL.into())
    } else {
        existing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{fs, path::PathBuf};
    #[test]
    #[ignore = "explicit authenticated read-only official model catalogue; no inference"]
    fn actual_go_role_picker_read_only() {
        let path = |name| PathBuf::from(std::env::var_os(name).unwrap());
        let root = path("TOMOAI_CATALOG_HOST_ROOT");
        fs::create_dir(&root).unwrap();
        let host = TomoAiDesktopHost::new(&root).unwrap();
        let config = json!({"schema":"tomoai.desktop-install/1","native":path("TOMOAI_HOST_TEST_NATIVE"),"nativeSha256":std::env::var("TOMOAI_HOST_TEST_NATIVE_SHA").unwrap(),"curl":path("TOMOAI_HOST_TEST_CURL"),"curlSha256":std::env::var("TOMOAI_HOST_TEST_CURL_SHA").unwrap(),"builderProvider":"opencode-go","builderModel":"deepseek-v4.1-flash","supervisorProvider":"opencode-go","supervisorModel":"deepseek-v4.1-flash","supervisorVisionDocumentation":null});
        let runtime = root.join("tomoai/runtime.json");
        let before = serde_json::to_vec(&config).unwrap();
        fs::write(&runtime, &before).unwrap();
        assert_eq!(host.config()["goCatalogAvailable"], true);
        let rows = host.model_catalog().unwrap();
        let l = host.0.lock().unwrap();
        let c = InstallConfig::metadata(&l.root).unwrap();
        let catalogue = l.go_catalog.as_ref().unwrap();
        let a = resolve_role(
            &c,
            Some(catalogue),
            "opencode-go:deepseek-v4.1-flash",
            false,
        )
        .unwrap();
        let b = resolve_role(&c, Some(catalogue), "opencode-go:mimo-v2.6-pro", true).unwrap();
        assert_eq!(a.1, "deepseek-v4.1-flash");
        assert_eq!(b.1, "mimo-v2.6-pro");
        assert!(b.2.as_ref().unwrap().vision());
        assert_eq!(b.2.as_ref().unwrap().output_tokens(), Some(131072));
        assert!(resolve_role(&c, Some(catalogue), "opencode-go:glm-5.3-fast", true).is_err());
        assert!(resolve_role(&c, Some(catalogue), "unknown:fake", false).is_err());
        assert_eq!(fs::read(&runtime).unwrap(), before);
        assert!(l.runs.is_empty());
        assert!(fs::read_dir(root.join("tomoai/runs"))
            .unwrap()
            .next()
            .is_none());
        println!("owner read-only catalogue rows={} distinct selected builder/supervisor, no model/native run, runtime unchanged",rows["models"].as_array().unwrap().len());
    }
}
