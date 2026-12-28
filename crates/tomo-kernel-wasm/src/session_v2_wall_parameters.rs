//! Read the exact owner-bound wall parameter state. A query does not edit it.
use serde::Deserialize;
use tomo_nurbs::brep::v2::{
    edit::WallThicknessAxisV1,
    session::KernelSessionV2,
    session_document::{
        DefinitionWallThicknessBindingV1, DefinitionWallThicknessStateV1, DocumentIdV2,
    },
};
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Query {
    Bind {
        definition: DocumentIdV2,
        object: DocumentIdV2,
        axis: WallThicknessAxisV1,
    },
    Read {
        binding: DefinitionWallThicknessBindingV1,
    },
}
pub(super) fn inspect(
    session: &KernelSessionV2,
    query: Query,
) -> Result<DefinitionWallThicknessStateV1, String> {
    match query {
        Query::Bind {
            definition,
            object,
            axis,
        } => session.inspect_definition_wall_thickness(&definition, &object, axis),
        Query::Read { binding } => session.read_definition_wall_thickness(&binding),
    }
    .map_err(|e| e.to_string())
}
