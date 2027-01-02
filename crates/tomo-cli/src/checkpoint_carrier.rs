//! File CLI carriers used by version-pinned native workflow consumers.
//! Product archives and adaptive append select their own codec; other file
//! CLI carriers expose /7 only by explicit compact selection.
use crate::scene::CliResult;
use tomo_nurbs::brep::v2::session::KernelSessionV2;

#[derive(Clone, Copy, Default)]
pub(crate) enum CheckpointCarrier {
    #[default]
    Legacy,
    Compact,
    Derived,
}

impl CheckpointCarrier {
    pub(crate) fn parse(value: &str) -> CliResult<Self> {
        match value {
            "legacy" => Ok(Self::Legacy),
            "compact" => Ok(Self::Compact),
            _ => Err("--checkpoint-schema must be legacy or compact".into()),
        }
    }

    pub(crate) fn detect(archive:&str)->Self {
        if archive.starts_with(r#"{"schema":"tomo.session-history/8""#) { Self::Derived }
        else if archive.starts_with(r#"{"schema":"tomo.session-history/7""#) { Self::Compact }
        else { Self::Legacy }
    }

    pub(crate) fn is_compact(self) -> bool {
        matches!(self, Self::Compact | Self::Derived)
    }

    pub(crate) fn export(self, session: &KernelSessionV2) -> CliResult<String> {
        let checkpoint = match self {
            Self::Legacy => session.export_checkpoint_json_legacy(),
            Self::Compact => session.export_checkpoint_json_compact(),
            Self::Derived => session.export_checkpoint_json_derived_reservations(),
        };
        checkpoint.map_err(|error| error.to_string())
    }
}
