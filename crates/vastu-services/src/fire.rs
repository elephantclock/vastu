//! Fire detection and alarm.
//!
//! Implemented here: detectors, call points and sounders are terminals of the fire alarm
//! system fed from the panel. The router builds a tree; a real system is a loop, so the
//! tree check does not apply to fire alarm networks.
//!
//! TODO (fire task): loop topology and isolators, detector coverage per room (VILLA-SPEC
//! 5.8 practice), PH 120 segregation from other cables (EL-098, EL-099), Hassantuk link.

use vastu_bim::DeviceKind;

/// Devices on the fire alarm system.
pub fn on_fire_alarm(kind: &DeviceKind) -> bool {
    matches!(
        kind,
        DeviceKind::SmokeDetector
            | DeviceKind::HeatDetector
            | DeviceKind::ManualCallPoint
            | DeviceKind::Sounder
    )
}
