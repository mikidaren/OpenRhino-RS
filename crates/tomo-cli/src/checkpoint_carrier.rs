//! File CLI carriers used by version-pinned native workflow consumers.
//! Product archives select their own codec; these protocol boundaries expose
//! /7 only when the caller explicitly opts into the compact representation.
use crate::scene::CliResult;
use tomo_nurbs::brep::v2::session::KernelSessionV2;

#[derive(Clone, Copy, Default)]
pub(crate) enum CheckpointCarrier {
    #[default]
    Legacy,
    Compact,
}

impl CheckpointCarrier {
    pub(crate) fn parse(value: &str) -> CliResult<Self> {
        match value {
            "legacy" => Ok(Self::Legacy),
            "compact" => Ok(Self::Compact),
            _ => Err("--checkpoint-schema must be legacy or compact".into()),
        }
    }

    pub(crate) fn is_compact(self) -> bool {
        matches!(self, Self::Compact)
    }

    pub(crate) fn export(self, session: &KernelSessionV2) -> CliResult<String> {
        let checkpoint = match self {
            Self::Legacy => session.export_checkpoint_json_legacy(),
            Self::Compact => session.export_checkpoint_json_compact(),
        };
        checkpoint.map_err(|error| error.to_string())
    }
}
