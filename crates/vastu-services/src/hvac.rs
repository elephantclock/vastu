//! HVAC: refrigerant, condensate and ductwork.
//!
//! Implemented here: indoor units are terminals of the refrigerant system (sources: outdoor
//! units) and of the condensate system (sources: floor-drain traps; RAK-188 sends condensate
//! to drainage). Supply and return duct systems hold their indoor-unit sources only until
//! diffusers and grilles exist.
//!
//! TODO (HVAC task): room cooling loads (rule-pack method), unit selection and pairing of
//! indoor to outdoor units, refrigerant line sizes and lengths, duct layout to diffusers and
//! duct sizing by velocity, condensate sizes.

use vastu_bim::EquipmentKind;

/// Equipment that is a refrigerant or condensate terminal.
pub fn is_indoor_unit(kind: &EquipmentKind) -> bool {
    matches!(kind, EquipmentKind::AcIndoor { .. })
}
