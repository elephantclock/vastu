//! Electrical: sub-mains and structured cabling.
//!
//! Implemented here: the main board to final board sub-mains as a power [`System`] (source
//! the main board, terminals every other distribution board), and data outlets on the data
//! system. Final circuits stay in [`vastu_bim::Circuit`].
//!
//! TODO (electrical task): cable sizing (current capacity, derating, voltage drop from the
//! rule pack), diversity at each board, RCD zoning, circuit cable routes and lengths, the
//! single-line diagram and board schedules.
//!
//! [`System`]: vastu_bim::System

use vastu_bim::{DeviceKind, EquipmentKind};

/// Equipment fed by the power system: distribution boards (the source board excluded).
pub fn is_board(kind: &EquipmentKind) -> bool {
    matches!(kind, EquipmentKind::DistributionBoard { .. })
}

/// Devices on the data system.
pub fn is_data(kind: &DeviceKind) -> bool {
    matches!(kind, DeviceKind::DataPoint)
}
