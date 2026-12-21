    use super::*;
    use crate::types::{PinDirection, PinType};
    use std::collections::HashSet;

    fn find<'a>(catalog: &'a [NodeSpec], kind: &str) -> &'a NodeSpec {
        catalog
            .iter()
            .find(|s| s.kind == kind)
            .unwrap_or_else(|| panic!("missing node kind {kind}"))
    }


mod core;
mod architecture;
mod analysis;
