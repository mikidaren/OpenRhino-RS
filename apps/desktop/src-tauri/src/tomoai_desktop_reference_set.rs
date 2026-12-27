use super::*;

pub(super) struct ReferenceInspection {
    pub(super) attachment_id: String,
    path: PathBuf,
    receipt: Value,
}

fn local_leaf(root: &Path, raw: &Value) -> Result<PathBuf, String> {
    let leaf = raw.as_str().ok_or("Reference image leaf unavailable")?;
    if leaf.is_empty() || leaf.contains('/') || leaf.contains('\\') || leaf == "." || leaf == ".." {
        return Err("Reference image must be an owned output leaf".into());
    }
    let path = fs::canonicalize(root.join(leaf)).map_err(|_| "Reference image unavailable")?;
    if path.parent() != Some(root) {
        return Err("Reference image escaped owned output".into());
    }
    Ok(path)
}
fn browser_summary(receipt: &Value, set_id: &str, attachment_id: &str) -> Value {
    let mut result = receipt.clone();
    result["setId"] = json!(set_id);
    result["attachmentId"] = json!(attachment_id);
    let strip = |v: &mut Value| {
        if let Some(m) = v.as_object_mut() {
            m.remove("image_path");
            m.remove("native_receipt_path");
        }
    };
    strip(&mut result["overview"]);
    if let Some(sheets) = result["sheets"].as_array_mut() {
        for sheet in sheets {
            strip(sheet);
        }
    }
    if let Some(evidence) = result["evidence"].as_array_mut() {
        for row in evidence {
            if let Some(m) = row.as_object_mut() {
                m.remove("path");
            }
        }
    }
    result
}
impl TomoAiDesktopHost {
    /// A local source-only inspection. No provider configuration or project
    /// geometry operation; the attached file stays in the owner directory.
    pub(crate) fn inspect_dwg_reference(
        &self,
        attachment_id: &str,
        units: Option<&str>,
    ) -> Result<Value, String> {
        if units.is_some_and(|u| !matches!(u, "mm" | "cm" | "m" | "in" | "ft")) {
            return Err("Choose an explicit supported nominal unit or leave it unknown.".into());
        }
        let (source, pin, native, native_pin, out, set_id) = {
            let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let a = s
                .attachments
                .get(attachment_id)
                .ok_or("Unknown owned attachment")?;
            if a.description.kind != AttachmentKind::Dwg {
                return Err("Reference set currently supports DWG.".into());
            }
            if units.is_some() && a.description.drawing.source_units.as_deref() != Some("Unitless")
            {
                return Err(
                    "Explicit nominal units are only for an actually unitless drawing.".into(),
                );
            }
            let c = InstallConfig::read(&s.root)?;
            let refs = s.root.join("reference-sets");
            fs::create_dir_all(&refs).map_err(|_| "Reference inspection directory unavailable")?;
            let set_id = id("reference-set");
            (
                a.path.clone(),
                a.description.sha256.clone(),
                c.native,
                c.native_sha256,
                refs.join(&set_id),
                set_id,
            )
        };
        checked(&source, &pin, 32 * MIB)?;
        let receipt = tomoai_core::dwg_reference_set::build_dwg_reference_set(
            &source,
            &pin,
            &native,
            &native_pin,
            &out,
            units,
        )
        .map_err(|e| e.message)?;
        checked(&source, &pin, 32 * MIB)?;
        if receipt["schema"] != "tomoai.dwg-reference-set/1"
            || receipt["source_sha256"] != pin
            || receipt["native_sha256"] != native_pin
            || receipt["source_unchanged"] != true
            || receipt["provider_calls"] != 0
            || receipt["geometry_written"] != false
        {
            return Err("Reference inspection receipt could not be verified.".into());
        }
        let root = fs::canonicalize(out).map_err(|_| "Reference inspection unavailable")?;
        let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        let a = s
            .attachments
            .get(attachment_id)
            .ok_or("Original attachment removed")?;
        if a.description.sha256 != pin || a.path != source {
            return Err("Original attachment changed".into());
        }
        s.reference_sets
            .retain(|_, set| set.attachment_id != attachment_id);
        let result = browser_summary(&receipt, &set_id, attachment_id);
        s.reference_sets.insert(
            set_id,
            ReferenceInspection {
                attachment_id: attachment_id.into(),
                path: root,
                receipt,
            },
        );
        Ok(result)
    }
    pub(crate) fn inspect_dwg_reference_image(
        &self,
        set_id: &str,
        sheet_id: &str,
    ) -> Result<Value, String> {
        let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        let set = s
            .reference_sets
            .get(set_id)
            .ok_or("Unknown owned reference inspection")?;
        if !s.attachments.contains_key(&set.attachment_id) {
            return Err("Original attachment removed".into());
        }
        let row = if set.receipt["overview"]["sheet_id"] == sheet_id {
            Some(&set.receipt["overview"])
        } else {
            set.receipt["sheets"]
                .as_array()
                .and_then(|rows| rows.iter().find(|v| v["sheet_id"] == sheet_id))
        }
        .ok_or("Unknown reference crop")?;
        let path = local_leaf(&set.path, &row["image_path"])?;
        let pin = row["sha256"]
            .as_str()
            .ok_or("Reference image SHA missing")?;
        let raw = checked(&path, pin, 32 * MIB)?;
        if !raw.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Reference crop is not the verified native PNG".into());
        }
        Ok(json!({"setId":set_id,"sheetId":sheet_id,"sha256":pin,"pngBase64":STANDARD.encode(raw)}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "actual local generic DWG and pinned native reader, no provider or project"]
    fn actual_owner_reference_set_with_native_crops() {
        let path = |k| PathBuf::from(std::env::var_os(k).unwrap());
        let root = path("TOMOAI_REFERENCE_TEST_ROOT");
        fs::create_dir(&root).unwrap();
        let source = path("TOMOAI_REFERENCE_TEST_SOURCE");
        let raw = fs::read(&source).unwrap();
        let source_pin = digest(&raw);
        let native = path("TOMOAI_HOST_TEST_NATIVE");
        let curl = path("TOMOAI_HOST_TEST_CURL");
        let host = TomoAiDesktopHost::new(&root).unwrap();
        let runtime = json!({"schema":"tomoai.desktop-install/1","native":native,"nativeSha256":digest(&fs::read(&native).unwrap()),"curl":curl,"curlSha256":digest(&fs::read(&curl).unwrap()),"builderProvider":"local:9","builderModel":"unused","supervisorProvider":null,"supervisorModel":null,"supervisorVisionDocumentation":null});
        let config = root.join("tomoai/runtime.json");
        let config_bytes = serde_json::to_vec(&runtime).unwrap();
        fs::write(&config, &config_bytes).unwrap();
        let attachment = host
            .attach(AttachRequest {
                name: "generic-reference.dwg".into(),
                kind: AttachmentKind::Dwg,
                base64: STANDARD.encode(&raw),
            })
            .unwrap();
        assert_eq!(attachment["sha256"], source_pin);
        let aid = attachment["id"].as_str().unwrap();
        assert!(host.inspect_dwg_reference("unknown", None).is_err());
        let set = host.inspect_dwg_reference(aid, None).unwrap();
        assert_eq!(set["source_sha256"], source_pin);
        assert_eq!(set["provider_calls"], 0);
        assert_eq!(set["geometry_written"], false);
        let sid = set["setId"].as_str().unwrap();
        let rows =
            std::iter::once(&set["overview"]).chain(set["sheets"].as_array().unwrap().iter());
        let mut count = 0;
        for row in rows {
            let key = row["sheet_id"].as_str().unwrap();
            let image = host.inspect_dwg_reference_image(sid, key).unwrap();
            let bytes = STANDARD
                .decode(image["pngBase64"].as_str().unwrap())
                .unwrap();
            assert_eq!(digest(&bytes), row["sha256"].as_str().unwrap());
            assert!(row.get("image_path").is_none());
            count += 1;
        }
        assert!(count >= 1);
        assert!(host.inspect_dwg_reference_image(sid, "unknown").is_err());
        assert!(host.0.lock().unwrap().runs.is_empty());
        assert_eq!(fs::read(&source).unwrap(), raw);
        assert_eq!(fs::read(config).unwrap(), config_bytes);
        fs::write(
            root.join("actual-owner-reference-proof.json"),
            serde_json::to_vec_pretty(&set).unwrap(),
        )
        .unwrap();
        host.forget(aid).unwrap();
        assert!(host.inspect_dwg_reference_image(sid, "overview").is_err());
        println!("actual local reference owner native crops={count}; zero provider/model/project writes, original unchanged");
    }
    #[test]
    #[ignore = "actual pre-generated public native reference manifest, no regeneration"]
    fn actual_existing_public_reference_projection() {
        let root = fs::canonicalize(PathBuf::from(
            std::env::var_os("TOMOAI_REFERENCE_PUBLIC_ROOT").unwrap(),
        ))
        .unwrap();
        let p = root.join("reference-set.json");
        let raw = fs::read(&p).unwrap();
        if let Ok(expected) = std::env::var("TOMOAI_REFERENCE_PUBLIC_SHA") {
            assert_eq!(digest(&raw), expected);
        }
        let receipt: Value = serde_json::from_slice(&raw).unwrap();
        let projection =
            browser_summary(&receipt, "public-reference-test", "public-attachment-test");
        let mut count = 0;
        for row in std::iter::once(&receipt["overview"])
            .chain(receipt["sheets"].as_array().unwrap().iter())
        {
            let path = local_leaf(&root, &row["image_path"]).unwrap();
            let png = checked(&path, row["sha256"].as_str().unwrap(), 32 * MIB).unwrap();
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            count += 1;
        }
        assert!(count > 1);
        assert_eq!(projection["provider_calls"], 0);
        assert_eq!(projection["geometry_written"], false);
        assert!(projection["overview"].get("image_path").is_none());
        let out = PathBuf::from(std::env::var_os("TOMOAI_REFERENCE_PUBLIC_PROJECTION").unwrap());
        fs::write(out, serde_json::to_vec_pretty(&projection).unwrap()).unwrap();
        println!("actual retained public crop hashes verified={count}; output browser projection no local file paths");
    }
}
