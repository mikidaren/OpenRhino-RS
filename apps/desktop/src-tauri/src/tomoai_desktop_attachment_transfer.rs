//! Bounded per-message transport for user-selected local files. Native readers
//! still own actual drawing recognition; neither paths nor source bytes leave host.
use super::*;

pub(super) const DWG_SOURCE_CAP: usize = 64 * MIB;
const TRANSFER_CHUNK: usize = MIB;

pub(super) fn attachment_cap(kind: AttachmentKind) -> usize {
    match kind {
        AttachmentKind::Image => 4 * MIB,
        AttachmentKind::Dwg => DWG_SOURCE_CAP,
        AttachmentKind::Pdf | AttachmentKind::Dxf => 32 * MIB,
    }
}

fn fingerprint(hash: Sha256) -> String {
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
pub(super) fn verify_pin(path: &Path, pin: &str, cap: usize) -> Result<(), String> {
    let file = File::open(path).map_err(|_| "local artifact unavailable")?;
    let meta = file.metadata().map_err(|_| "local artifact unavailable")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > cap as u64 || !pin_valid(pin) {
        return Err("local artifact size or pin refused".into());
    }
    let mut hash = Sha256::new();
    let mut reader = file.take(cap as u64 + 1);
    let mut buffer = [0; 64 * 1024];
    let mut count = 0u64;
    loop {
        let n = reader
            .read(&mut buffer)
            .map_err(|_| "local artifact read failed")?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        count += n as u64;
    }
    if count != meta.len() || fingerprint(hash) != pin {
        return Err("local artifact pin changed".into());
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum AttachmentTransferRequest {
    Begin {
        name: String,
        kind: AttachmentKind,
        bytes: usize,
    },
    Chunk {
        id: String,
        offset: usize,
        base64: String,
    },
    Finish {
        id: String,
    },
    Cancel {
        id: String,
    },
}

pub(super) struct PendingAttachment {
    path: PathBuf,
    file: Option<File>,
    name: String,
    kind: AttachmentKind,
    bytes: usize,
    written: usize,
    hash: Sha256,
}
impl Drop for PendingAttachment {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

impl TomoAiDesktopHost {
    pub(crate) fn attachment_transfer(
        &self,
        req: AttachmentTransferRequest,
    ) -> Result<Value, String> {
        match req {
            AttachmentTransferRequest::Begin { name, kind, bytes } => {
                if !valid_attachment_name(&name) || bytes == 0 || bytes > attachment_cap(kind) {
                    return Err(format!(
                        "Selected file exceeds local size limit of {} MiB or has an invalid name.",
                        attachment_cap(kind) / MIB
                    ));
                }
                let mut state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
                let key = id("transfer");
                let path = state.root.join("attachments").join(format!("{key}.part"));
                let mut opts = OpenOptions::new();
                opts.create_new(true).write(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    opts.mode(0o600);
                }
                let file = opts
                    .open(&path)
                    .map_err(|_| "local attachment publication failed")?;
                state.pending_attachments.insert(
                    key.clone(),
                    PendingAttachment {
                        path,
                        file: Some(file),
                        name,
                        kind,
                        bytes,
                        written: 0,
                        hash: Sha256::new(),
                    },
                );
                Ok(json!({"id":key}))
            }
            AttachmentTransferRequest::Chunk { id, offset, base64 } => {
                if base64.len() > TRANSFER_CHUNK.div_ceil(3) * 4 {
                    return Err("Attachment chunk exceeds the transfer limit.".into());
                }
                let b = STANDARD
                    .decode(base64)
                    .map_err(|_| "Invalid attachment chunk encoding.")?;
                let mut state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
                let pending = state
                    .pending_attachments
                    .get_mut(&id)
                    .ok_or("Unknown local transfer.")?;
                if b.is_empty()
                    || b.len() > TRANSFER_CHUNK
                    || offset != pending.written
                    || b.len() > pending.bytes - pending.written
                {
                    return Err(
                        "Attachment chunk does not match the declared byte sequence.".into(),
                    );
                }
                if pending
                    .file
                    .as_mut()
                    .ok_or("Local transfer closed.")?
                    .write_all(&b)
                    .is_err()
                {
                    state.pending_attachments.remove(&id);
                    return Err("Local attachment write failed.".into());
                }
                pending.hash.update(&b);
                pending.written += b.len();
                Ok(json!(null))
            }
            AttachmentTransferRequest::Finish { id: key } => {
                let (mut pending, root) = {
                    let mut state = self.0.lock().map_err(|_| "TOMOAI host unavailable")?;
                    let pending = state
                        .pending_attachments
                        .remove(&key)
                        .ok_or("Unknown local transfer.")?;
                    (pending, state.root.clone())
                };
                if pending.written != pending.bytes {
                    return Err("Incomplete local attachment.".into());
                }
                pending
                    .file
                    .take()
                    .ok_or("Local transfer closed.")?
                    .sync_all()
                    .map_err(|_| "Local attachment write failed.")?;
                let pin = fingerprint(pending.hash.clone());
                // Native input readers currently accept a single byte slice; keep
                // one native buffer, never the original full webview copy/base64.
                let raw = checked(&pending.path, &pin, attachment_cap(pending.kind))?;
                let ext = attachment_extension(pending.kind, &raw)?;
                let id = id("attachment");
                let path = root.join("attachments").join(format!("{id}.{ext}"));
                fs::rename(&pending.path, &path)
                    .map_err(|_| "Local attachment publication failed.")?;
                self.recognize_attachment(
                    id,
                    pending.name.clone(),
                    pending.kind,
                    path,
                    pin,
                    &raw,
                    &root,
                )
            }
            AttachmentTransferRequest::Cancel { id } => {
                self.0
                    .lock()
                    .map_err(|_| "TOMOAI host unavailable")?
                    .pending_attachments
                    .remove(&id);
                Ok(json!(null))
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "real selected generic DWG file; local source recognition, no provider"]
    fn actual_streamed_local_dwg_attachment() {
        let root = PathBuf::from(std::env::var_os("TOMOAI_ATTACHMENT_STREAM_PROOF").unwrap());
        let source = PathBuf::from(std::env::var_os("TOMOAI_ATTACHMENT_STREAM_SOURCE").unwrap());
        fs::create_dir(&root).unwrap();
        let native = TomoAiDesktopHost::new(&root).unwrap();
        let mut input = File::open(&source).unwrap();
        let bytes = input.metadata().unwrap().len() as usize;
        assert!(bytes > 8 * MIB && bytes <= DWG_SOURCE_CAP);
        let opened = native
            .attachment_transfer(AttachmentTransferRequest::Begin {
                name: "generic-large.dwg".into(),
                kind: AttachmentKind::Dwg,
                bytes,
            })
            .unwrap();
        let key = opened["id"].as_str().unwrap().to_owned();
        let mut offset = 0;
        let mut chunk = vec![0; TRANSFER_CHUNK];
        let mut hash = Sha256::new();
        let mut messages = 0;
        while offset < bytes {
            let n = (bytes - offset).min(chunk.len());
            input.read_exact(&mut chunk[..n]).unwrap();
            hash.update(&chunk[..n]);
            native
                .attachment_transfer(AttachmentTransferRequest::Chunk {
                    id: key.clone(),
                    offset,
                    base64: STANDARD.encode(&chunk[..n]),
                })
                .unwrap();
            offset += n;
            messages += 1;
        }
        let pin = fingerprint(hash);
        let attached = native
            .attachment_transfer(AttachmentTransferRequest::Finish { id: key })
            .unwrap();
        assert_eq!(attached["sha256"], pin);
        assert_eq!(attached["bytes"], bytes);
        assert_eq!(attached["state"], "recognized");
        assert!(attached["recognizedRows"].as_u64().unwrap() > 0);
        let state = native.0.lock().unwrap();
        assert!(state.pending_attachments.is_empty() && state.runs.is_empty());
        let stored = state
            .attachments
            .get(attached["id"].as_str().unwrap())
            .unwrap();
        verify_pin(&stored.path, &pin, DWG_SOURCE_CAP).unwrap();
        verify_pin(&source, &pin, DWG_SOURCE_CAP).unwrap();
        // Actual resume/source lookup must no longer refuse the >8 MiB file.
        assert_eq!(
            continuation::locate_source(&state.root, &pin).unwrap(),
            stored.path
        );
        let proof = json!({"native_recognition":attached,"chunk_messages":messages,"max_chunk_bytes":TRANSFER_CHUNK,"source_unchanged":true,"provider_calls":0,"project_writes":0});
        fs::write(
            root.join("streamed-local-dwg-proof.json"),
            serde_json::to_vec_pretty(&proof).unwrap(),
        )
        .unwrap();
        println!(
            "actual streamed local DWG bytes={bytes}, chunks={messages}, native rows={}",
            attached["recognizedRows"]
        );
    }

    #[test]
    fn transfer_incomplete_and_cancel_never_publish_local_attachment() {
        let root = std::env::temp_dir().join(id("tomoai-transfer-test"));
        let host = TomoAiDesktopHost::new(&root).unwrap();
        let opened = host
            .attachment_transfer(AttachmentTransferRequest::Begin {
                name: "drawing.dwg".into(),
                kind: AttachmentKind::Dwg,
                bytes: DWG_SOURCE_CAP,
            })
            .unwrap();
        let key = opened["id"].as_str().unwrap().to_owned();
        assert!(host
            .attachment_transfer(AttachmentTransferRequest::Chunk {
                id: key.clone(),
                offset: 1,
                base64: STANDARD.encode(b"AC10")
            })
            .is_err());
        assert!(host
            .attachment_transfer(AttachmentTransferRequest::Finish { id: key })
            .is_err());
        let open = host
            .attachment_transfer(AttachmentTransferRequest::Begin {
                name: "drawing.dwg".into(),
                kind: AttachmentKind::Dwg,
                bytes: 5,
            })
            .unwrap();
        host.attachment_transfer(AttachmentTransferRequest::Cancel {
            id: open["id"].as_str().unwrap().into(),
        })
        .unwrap();
        let state = host.0.lock().unwrap();
        assert!(state.attachments.is_empty() && state.pending_attachments.is_empty());
        assert_eq!(
            fs::read_dir(state.root.join("attachments"))
                .unwrap()
                .count(),
            0
        );
    }
}
