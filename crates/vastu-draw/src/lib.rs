//! Architectural sheets from the Vastu BIM contract. Model coordinates are metres, +Y
//! north in plans and up in vertical views. Sheet coordinates are millimetres, Y up.

mod font;
mod ir;
mod model;
mod plan;
mod schedule;
mod services;
mod sheet;
mod stairs;
mod structural;
mod svc_diag;
mod svc_plan;
mod vertical;
mod writers;

pub use ir::*;
pub use plan::{plan, site_plan};
pub use schedule::{ScheduleKind, schedule};
pub use services::{BoardData, ChamberData, CircuitData, ServicesData};
pub use sheet::{Orientation, Paper, Sheet, SheetInfo, Viewport};
pub use vertical::{elevation, section};
pub use writers::{dxf, pdf, svg};

/// A drawing input, geometry, or page-layout failure with location and recovery guidance.
#[derive(Debug, thiserror::Error)]
pub enum DrawError {
    /// Invalid model data or drawing primitives.
    #[error("E-DRAW-001 at {location}: {message}. Fix: {hint}")]
    Invalid {
        /// Model ID, view, or sheet field.
        location: String,
        /// Description of the invalid input.
        message: String,
        /// How to correct the input.
        hint: &'static str,
    },
    /// Valid BIM view type outside this drawing engine's scope.
    #[error(
        "E-DRAW-002 at sheet {sheet}: unsupported view {view}. Fix: select a plan, section, elevation or supported schedule"
    )]
    Unsupported {
        /// Sheet identifier.
        sheet: String,
        /// Requested view.
        view: String,
    },
    /// Content cannot be placed at the requested true scale.
    #[error(
        "E-DRAW-003 at sheet {sheet}: {content} does not fit the printable area. Fix: use larger paper, a larger scale denominator or shorter annotations"
    )]
    Layout {
        /// Sheet identifier.
        sheet: String,
        /// Content that does not fit.
        content: &'static str,
    },
}

fn invalid(
    location: impl Into<String>,
    message: impl Into<String>,
    hint: &'static str,
) -> DrawError {
    DrawError::Invalid {
        location: location.into(),
        message: message.into(),
        hint,
    }
}
