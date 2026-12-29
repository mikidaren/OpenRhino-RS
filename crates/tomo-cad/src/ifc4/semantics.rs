//! IFC4 ADD2 TC1 explicit occurrence and product-decomposition semantics.
//! Enumerations follow the EXPRESS schema, not inferred from shape or names.
//! https://standards.buildingsmart.org/IFC/RELEASE/IFC4/ADD2_TC1/HTML/annex/annex-a/general-usage/IFC4_ADD2.exp.htm
use super::{spf::string, Ifc4ElementClass as C, Ifc4Error, R};

pub(super) fn validate_predefined_type(
    class: C,
    kind: Option<&str>,
    object_type: Option<&str>,
) -> R<()> {
    if let Some(label) = object_type {
        string(label)?;
    }
    let Some(kind) = kind else {
        return Ok(());
    };
    if kind == "NOTDEFINED" {
        return Ok(());
    }
    if kind == "USERDEFINED" {
        return if object_type.is_some() {
            Ok(())
        } else {
            Err(Ifc4Error::Invalid("USERDEFINED IFC type requires ObjectType"))
        };
    }
    let allowed = match class {
        C::Wall => &["MOVABLE", "PARAPET", "PARTITIONING", "PLUMBINGWALL", "SHEAR", "SOLIDWALL", "STANDARD", "POLYGONAL", "ELEMENTEDWALL"][..],
        C::Slab => &["FLOOR", "ROOF", "LANDING", "BASESLAB"][..],
        C::Roof => &["FLAT_ROOF", "SHED_ROOF", "GABLE_ROOF", "HIP_ROOF", "HIPPED_GABLE_ROOF", "GAMBREL_ROOF", "MANSARD_ROOF", "BARREL_ROOF", "RAINBOW_ROOF", "BUTTERFLY_ROOF", "PAVILION_ROOF", "DOME_ROOF", "FREEFORM"][..],
        C::Footing => &["CAISSON_FOUNDATION", "FOOTING_BEAM", "PAD_FOOTING", "PILE_CAP", "STRIP_FOOTING"][..],
        C::Stair => &["STRAIGHT_RUN_STAIR", "TWO_STRAIGHT_RUN_STAIR", "QUARTER_WINDING_STAIR", "QUARTER_TURN_STAIR", "HALF_WINDING_STAIR", "HALF_TURN_STAIR", "TWO_QUARTER_WINDING_STAIR", "TWO_QUARTER_TURN_STAIR", "THREE_QUARTER_WINDING_STAIR", "THREE_QUARTER_TURN_STAIR", "SPIRAL_STAIR", "DOUBLE_RETURN_STAIR", "CURVED_RUN_STAIR", "TWO_CURVED_RUN_STAIR"][..],
        C::StairFlight => &["STRAIGHT", "WINDER", "SPIRAL", "CURVED", "FREEFORM"][..],
        C::Railing => &["HANDRAIL", "GUARDRAIL", "BALUSTRADE"][..],
        C::CurtainWall => &[][..],
        C::Member => &["BRACE", "CHORD", "COLLAR", "MEMBER", "MULLION", "PLATE", "POST", "PURLIN", "RAFTER", "STRINGER", "STRUT", "STUD"][..],
        C::Plate => &["CURTAIN_PANEL", "SHEET"][..],
        C::BuildingElementPart => &["INSULATION", "PRECASTPANEL"][..],
        C::Column => &["COLUMN", "PILASTER"][..],
        C::Beam => &["BEAM", "JOIST", "HOLLOWCORE", "LINTEL", "SPANDREL", "T_BEAM"][..],
        C::Door => &["DOOR", "GATE", "TRAPDOOR"][..],
        C::Window => &["WINDOW", "SKYLIGHT", "LIGHTDOME"][..],
        C::BuildingElementProxy => &["COMPLEX", "ELEMENT", "PARTIAL", "PROVISIONFORVOID", "PROVISIONFORSPACE"][..],
    };
    if allowed.contains(&kind) {
        Ok(())
    } else {
        Err(Ifc4Error::Invalid("PredefinedType is not in the IFC4 enumeration for this element class"))
    }
}

pub(super) fn assembly_class_allowed(class: C) -> bool {
    matches!(class, C::Stair | C::CurtainWall | C::Railing)
}

pub(super) fn assembly_member_allowed(parent: C, child: C, child_type: Option<&str>) -> bool {
    match parent {
        // IFC4 IfcStair explicitly includes flights, landings and railings;
        // omitted optional slab classifications remain unknown, not inferred.
        C::Stair => matches!(child, C::StairFlight | C::Railing)
            || (child == C::Slab && matches!(child_type, Some("LANDING" | "NOTDEFINED") | None)),
        C::CurtainWall | C::Railing => matches!(child, C::Member | C::Plate | C::BuildingElementPart),
        _ => false,
    }
}
