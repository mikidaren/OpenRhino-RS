use super::*;

pub(super) struct ReferenceInspection {
    pub(super) attachment_id: String,
    path: PathBuf,
    receipt: Value,
    manifest_sha: String,
    rois: BTreeMap<String, (PathBuf, Value)>,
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
fn progress(root: &Path, pin: &str) -> Option<Value> {
    tomoai_core::desktop_reference_progress::read_dwg_reference_progress(root, pin)
}
/// Roots are produced by the embedded core, never a provider/user path. Latest
/// real floor observation wins, otherwise schedule or quick CAD source progress.
pub(super) fn run_reference_progress(root: &Path, pin: &str) -> Option<Value> {
    let mut floors = fs::read_dir(root.join("professional"))
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("floor-"))
        .map(|e| e.path())
        .collect::<Vec<_>>();
    floors.sort();
    for floor in floors.into_iter().rev() {
        let mut rounds = fs::read_dir(floor)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with("round-"))
            .map(|e| e.path())
            .collect::<Vec<_>>();
        rounds.sort();
        for round in rounds.into_iter().rev() {
            if let Some(v) = progress(&round.join("cad-source"), pin) {
                return Some(v);
            }
        }
    }
    progress(&root.join("professional/schedule/cad-source"), pin)
        .or_else(|| progress(&root.join("cad-architecture"), pin))
        .or_else(|| progress(root, pin))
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
            let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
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
            let p = refs.join(&set_id);
            let source = a.path.clone();
            let pin = a.description.sha256.clone();
            if s.reference_pending.contains_key(attachment_id) {
                return Err("This local drawing is already being inspected.".into());
            }
            s.reference_pending
                .insert(attachment_id.into(), (p.clone(), pin.clone()));
            (source, pin, c.native, c.native_sha256, p, set_id)
        };
        let result = (|| {
            verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
            let receipt = tomoai_core::dwg_reference_set::build_dwg_reference_set(
                &source,
                &pin,
                &native,
                &native_pin,
                &out,
                units,
            )
            .map_err(|e| e.message)?;
            verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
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
            let bytes = bounded(&root.join("reference-set.json"), 32 * MIB)?;
            let retained: Value = serde_json::from_slice(&bytes)
                .map_err(|_| "Retained reference receipt unavailable")?;
            if retained != receipt {
                return Err("Retained reference receipt differs".into());
            }
            let manifest_sha = digest(&bytes);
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
                    manifest_sha,
                    rois: BTreeMap::new(),
                },
            );
            Ok(result)
        })();
        if let Ok(mut s) = self.0.lock() {
            if s.reference_pending
                .get(attachment_id)
                .is_some_and(|(_, p)| p == &pin)
            {
                s.reference_pending.remove(attachment_id);
            }
        }
        result
    }
    pub(crate) fn read_dwg_reference_progress(&self, attachment_id: &str) -> Result<Value, String> {
        let (path, pin) = {
            let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let a = s
                .attachments
                .get(attachment_id)
                .ok_or("Unknown owned attachment")?;
            if a.description.kind != AttachmentKind::Dwg {
                return Err("Select attached DWG".into());
            }
            let pin = a.description.sha256.clone();
            let path = s
                .reference_pending
                .get(attachment_id)
                .filter(|(_, p)| p == &pin)
                .map(|(p, _)| p.clone())
                .or_else(|| {
                    s.reference_sets
                        .values()
                        .find(|r| r.attachment_id == attachment_id)
                        .map(|r| r.path.clone())
                });
            (path, pin)
        };
        Ok(path
            .as_deref()
            .and_then(|p| progress(p, &pin))
            .unwrap_or(Value::Null))
    }
    pub(crate) fn inspect_dwg_reference_roi(
        &self,
        set_id: &str,
        parent_sheet_id: &str,
        region_xy: [f64; 4],
    ) -> Result<Value, String> {
        let (attachment_id, source, pin, native, native_pin, manifest, manifest_sha, out) = {
            let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let set = s
                .reference_sets
                .get(set_id)
                .ok_or("Unknown owned reference inspection")?;
            let a = s
                .attachments
                .get(&set.attachment_id)
                .ok_or("Original attachment removed")?;
            let c = InstallConfig::read(&s.root)?;
            if set.receipt["native_sha256"] != c.native_sha256
                || set.receipt["source_sha256"] != a.description.sha256
            {
                return Err("Reference source or native pin changed".into());
            }
            (
                set.attachment_id.clone(),
                a.path.clone(),
                a.description.sha256.clone(),
                c.native,
                c.native_sha256,
                set.path.join("reference-set.json"),
                set.manifest_sha.clone(),
                s.root.join("reference-sets").join(id("reference-roi")),
            )
        };
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        let result = tomoai_core::dwg_reference_set::project_dwg_reference_roi(
            &source,
            &pin,
            &native,
            &native_pin,
            &manifest,
            &manifest_sha,
            parent_sheet_id,
            region_xy,
            &out,
        )
        .map_err(|e| e.message)?;
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        if result["schema"] != "tomoai.dwg-reference-roi/1"
            || result["source_sha256"] != pin
            || result["native_sha256"] != native_pin
            || result["manifest_sha256"] != manifest_sha
            || result["parent_sheet_id"] != parent_sheet_id
            || result["provider_calls"] != 0
            || result["geometry_written"] != false
            || result["source_unchanged"] != true
        {
            return Err("Reference ROI receipt differs".into());
        }
        let root = fs::canonicalize(out).map_err(|_| "Reference ROI unavailable")?;
        let crop = result["crop"].clone();
        let key = crop["sheet_id"]
            .as_str()
            .ok_or("Reference ROI crop ID missing")?
            .to_owned();
        let mut s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        if s.attachments
            .get(&attachment_id)
            .is_none_or(|a| a.description.sha256 != pin)
        {
            return Err("Original attachment changed".into());
        }
        let set = s
            .reference_sets
            .get_mut(set_id)
            .ok_or("Reference inspection replaced")?;
        if set.manifest_sha != manifest_sha {
            return Err("Original reference manifest changed".into());
        }
        set.rois.insert(key, (root, crop.clone()));
        let mut reply = result;
        reply["setId"] = json!(set_id);
        if let Some(m) = reply["crop"].as_object_mut() {
            m.remove("image_path");
            m.remove("native_receipt_path");
        }
        Ok(reply)
    }
    pub(crate) fn compare_dwg_reference_sheets(
        &self,
        set_id: &str,
        first_sheet_id: &str,
        second_sheet_id: &str,
    ) -> Result<Value, String> {
        let (source, pin, native, native_pin, manifest, manifest_sha, out) = {
            let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
            let set = s
                .reference_sets
                .get(set_id)
                .ok_or("Unknown owned reference inspection")?;
            let a = s
                .attachments
                .get(&set.attachment_id)
                .ok_or("Original attachment removed")?;
            let c = InstallConfig::read(&s.root)?;
            if set.receipt["native_sha256"] != c.native_sha256
                || set.receipt["source_sha256"] != a.description.sha256
            {
                return Err("Reference source or native pin changed".into());
            }
            (
                a.path.clone(),
                a.description.sha256.clone(),
                c.native,
                c.native_sha256,
                set.path.join("reference-set.json"),
                set.manifest_sha.clone(),
                s.root
                    .join("reference-sets")
                    .join(id("reference-comparison")),
            )
        };
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        let result = tomoai_core::dwg_reference_set::compare_dwg_reference_sheets(
            &source,
            &pin,
            &native,
            &native_pin,
            &manifest,
            &manifest_sha,
            first_sheet_id,
            second_sheet_id,
            None,
            &out,
        )
        .map_err(|e| e.message)?;
        verify_pin(&source, &pin, DWG_SOURCE_CAP)?;
        if result["schema"] != "tomoai.dwg-reference-sheet-comparison/1"
            || result["source_sha256"] != pin
            || result["native_sha256"] != native_pin
            || result["manifest_sha256"] != manifest_sha
            || result["first_sheet_id"] != first_sheet_id
            || result["second_sheet_id"] != second_sheet_id
            || result["source_unchanged"] != true
            || result["provider_calls"] != 0
            || result["geometry_written"] != false
        {
            return Err("Reference comparison receipt differs".into());
        }
        let s = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
        let set = s
            .reference_sets
            .get(set_id)
            .ok_or("Reference inspection replaced")?;
        if set.manifest_sha != manifest_sha {
            return Err("Original reference manifest changed".into());
        }
        Ok(
            json!({"schema":result["schema"],"setId":set_id,"source_sha256":pin,"first_sheet_id":first_sheet_id,"second_sheet_id":second_sheet_id,"comparison":{"axis_grid_fingerprint":result["comparison"]["axis_grid_fingerprint"]},"physical_scale_verified":result["physical_scale_verified"],"physical_alignment_verified":result["physical_alignment_verified"],"registration_state":result["registration_state"],"source_unchanged":true,"provider_calls":0,"geometry_written":false}),
        )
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
        let base = if set.receipt["overview"]["sheet_id"] == sheet_id {
            Some(&set.receipt["overview"])
        } else {
            set.receipt["sheets"]
                .as_array()
                .and_then(|rows| rows.iter().find(|v| v["sheet_id"] == sheet_id))
        };
        let (root, row) = if let Some((path, row)) = set.rois.get(sheet_id) {
            (path, row)
        } else {
            (&set.path, base.ok_or("Unknown reference crop")?)
        };
        let path = local_leaf(root, &row["image_path"])?;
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
        let sheets = set["sheets"].as_array().unwrap();
        assert!(
            sheets.len() >= 2,
            "actual generic source needs two distinct candidate crops"
        );
        let first = sheets[0]["sheet_id"].as_str().unwrap();
        let second = sheets[1]["sheet_id"].as_str().unwrap();
        assert!(host
            .compare_dwg_reference_sheets(sid, first, first)
            .is_err());
        let compared = host
            .compare_dwg_reference_sheets(sid, first, second)
            .unwrap();
        assert_eq!(compared["source_sha256"], source_pin);
        assert_eq!(compared["source_unchanged"], true);
        assert_eq!(compared["provider_calls"], 0);
        assert_eq!(compared["geometry_written"], false);
        assert_eq!(compared["physical_alignment_verified"], false);
        assert_eq!(compared["physical_scale_verified"], false);
        assert!(compared["comparison"]["axis_grid_fingerprint"].is_object());
        fs::write(
            root.join("actual-owner-reference-comparison-proof.json"),
            serde_json::to_vec_pretty(&compared).unwrap(),
        )
        .unwrap();

        let overview = &set["overview"];
        let xy = overview["region_xy"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect::<Vec<_>>();
        let region = [
            xy[0] + (xy[2] - xy[0]) * 0.1,
            xy[1] + (xy[3] - xy[1]) * 0.1,
            xy[2] - (xy[2] - xy[0]) * 0.1,
            xy[3] - (xy[3] - xy[1]) * 0.1,
        ];
        assert!(host
            .inspect_dwg_reference_roi(sid, "unknown", region)
            .is_err());
        let roi = host
            .inspect_dwg_reference_roi(sid, overview["sheet_id"].as_str().unwrap(), region)
            .unwrap();
        assert_eq!(roi["schema"], "tomoai.dwg-reference-roi/1");
        assert_eq!(roi["source_sha256"], source_pin);
        assert_eq!(roi["source_unchanged"], true);
        assert_eq!(roi["provider_calls"], 0);
        assert_eq!(roi["geometry_written"], false);
        let child = &roi["crop"];
        assert_eq!(child["parent_sheet_id"], overview["sheet_id"]);
        assert!(child.get("image_path").is_none());
        let preview = host
            .inspect_dwg_reference_image(sid, child["sheet_id"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            digest(
                &STANDARD
                    .decode(preview["pngBase64"].as_str().unwrap())
                    .unwrap()
            ),
            child["sha256"].as_str().unwrap()
        );
        fs::write(
            root.join("actual-owner-reference-roi-proof.json"),
            serde_json::to_vec_pretty(&roi).unwrap(),
        )
        .unwrap();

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
