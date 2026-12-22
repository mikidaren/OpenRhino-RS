//! Native owner entry point: capture document and viewport scope before the
//! system picker runs, not after it returns. No path or IPC permissions here.
use super::*;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

/// An already-opened regular file supplied by a trusted native selector.
pub enum NativePickedCadFile {
    Dxf(File),
    Ifc(File),
}

impl NativePickedCadFile {
    fn read(self) -> Result<NativeCadReviewInput> {
        let (mut f, limit, wrap): (_, usize, fn(Vec<u8>) -> NativeCadReviewInput) = match self {
            Self::Dxf(f) => (f, MAX_NATIVE_DXF_REVIEW_BYTES, NativeCadReviewInput::Dxf),
            Self::Ifc(f) => (f, MAX_IFC4_SPF_BYTES, NativeCadReviewInput::Ifc),
        };
        let meta = f
            .metadata()
            .map_err(|_| NativeCadReviewError::SourceRejected)?;
        if !meta.is_file() {
            return Err(NativeCadReviewError::SourceRejected);
        }
        let n = meta.len();
        if n == 0 || n > limit as u64 {
            return Err(NativeCadReviewError::InputBudget);
        }
        f.seek(SeekFrom::Start(0))
            .map_err(|_| NativeCadReviewError::SourceRejected)?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(n as usize + 1)
            .map_err(|_| NativeCadReviewError::InputBudget)?;
        f.take(n + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| NativeCadReviewError::SourceRejected)?;
        if bytes.len() as u64 != n {
            return Err(NativeCadReviewError::SourceRejected);
        }
        Ok(wrap(bytes))
    }
}

impl NativeKernelSessionV2 {
    /// The native callback is invoked without registry locks. A cancelled,
    /// rejected or stale selection cannot install a stamp or change the model.
    pub fn pick_native_cad_review(
        &self,
        document_id: &str,
        expected_revision: u64,
        pick: impl FnOnce() -> Result<Option<NativePickedCadFile>>,
    ) -> Result<Option<(NativeCadReviewStamp, NativeCadReviewSummary)>> {
        let ticket = self.begin_review(document_id, expected_revision, Instant::now)?;
        let Some(file) = pick()? else {
            return Ok(None);
        };
        self.check_picker_scope(&ticket)?;
        let input = file.read()?;
        self.check_picker_scope(&ticket)?;
        let candidate = input.prepare()?;
        self.finish_review(ticket, candidate, Instant::now)
            .map(Some)
    }

    fn check_picker_scope(&self, ticket: &ParseTicket) -> Result<()> {
        // Acquire in the same order as begin_review, finish_review and accept.
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        if review.valid(&registry, &ticket.scope, ticket.expires, Instant::now()) {
            Ok(())
        } else {
            Err(NativeCadReviewError::Stale)
        }
    }
}

#[cfg(test)]
mod picker_tests {
    use super::*;
    use serde_json::{json, Value};
    fn open() -> NativeKernelSessionV2 {
        let host = NativeKernelSessionV2::default();
        let req = json!({"protocolVersion":2,"op":"open","documentId":"picked"});
        let reply: Value = serde_json::from_str(&host.dispatch(&req.to_string()).unwrap()).unwrap();
        assert_eq!(reply["ok"], true);
        host.set_native_cad_review_document("picked", 0).unwrap();
        host
    }
    fn fixture() -> File {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .map(|d| d.join("crates/tomo-cli/tests/fixtures/exact-legacy-wall-ifc2x3.ifc"))
            .find(|p| p.is_file())
            .expect("repository IFC2X3 fixture");
        File::open(fixture).unwrap()
    }
    #[test]
    fn changing_selection_while_picker_is_open_refuses_same_revision() {
        let host = open();
        let r = host.pick_native_cad_review("picked", 0, || {
            host.note_native_cad_review_selection_change("picked")
                .unwrap();
            Ok(Some(NativePickedCadFile::Ifc(fixture())))
        });
        assert!(matches!(r, Err(NativeCadReviewError::Stale)));
    }
    #[test]
    fn invalid_scope_never_opens_selector_and_cancellation_releases_reservation() {
        let host = open();
        let r = host.pick_native_cad_review("picked", 1, || panic!("opened in invalid scope"));
        assert!(matches!(r, Err(NativeCadReviewError::ContextUnavailable)));
        let r = host
            .pick_native_cad_review("picked", 0, || {
                let r =
                    host.pick_native_cad_review("picked", 0, || panic!("concurrent picker opened"));
                assert!(matches!(r, Err(NativeCadReviewError::Busy)));
                Ok(None)
            })
            .unwrap();
        assert!(r.is_none());
        assert!(host
            .pick_native_cad_review("picked", 0, || Ok(None))
            .unwrap()
            .is_none());
    }
    #[test]
    fn oversized_dxf_handle_is_refused_before_read_and_bad_pick_does_not_stall() {
        let host = open();
        let path =
            std::env::temp_dir().join(format!("tomo-picker-oversize-{}.dxf", std::process::id()));
        let f = File::create_new(&path).unwrap();
        f.set_len(MAX_NATIVE_DXF_REVIEW_BYTES as u64 + 1).unwrap();
        let r = host.pick_native_cad_review("picked", 0, || Ok(Some(NativePickedCadFile::Dxf(f))));
        std::fs::remove_file(path).unwrap();
        assert!(matches!(r, Err(NativeCadReviewError::InputBudget)));
        let r =
            host.pick_native_cad_review("picked", 0, || Err(NativeCadReviewError::SourceRejected));
        assert!(matches!(r, Err(NativeCadReviewError::SourceRejected)));
        assert!(host
            .pick_native_cad_review("picked", 0, || Ok(None))
            .unwrap()
            .is_none());
    }
    #[test]
    fn confirming_real_ifc_is_not_a_document_mutation() {
        let host = open();
        let (stamp, summary) = host
            .pick_native_cad_review("picked", 0, || {
                let mut f = fixture();
                f.seek(SeekFrom::End(0)).unwrap();
                Ok(Some(NativePickedCadFile::Ifc(f)))
            })
            .unwrap()
            .unwrap();
        assert_eq!(summary.format, NativeCadReviewFormat::Ifc2x3);
        assert_eq!(summary.exact_entities, 1);
        assert!(matches!(
            host.confirm_native_cad_review(&stamp),
            Ok(NativeCadReviewCandidate::Ifc(_))
        ));
        let req = json!({"protocolVersion":2,"op":"read","documentId":"picked","expectedRevision":0,"chordTolerance":0.001});
        let read: Value = serde_json::from_str(&host.dispatch(&req.to_string()).unwrap()).unwrap();
        assert_eq!(read["ok"], true);
        assert_eq!(read["revision"], 0);
    }
}
