//! Engine-independent scene measurements, regression checks and PNG comparison.
//!
//! Positions are in metres, with Z up. Reports contain the check body from DESIGN
//! §6.3. The caller supplies preview paths, resource usage and the CLI envelope.
#![warn(missing_docs)]

mod assertions;
mod checks;
mod geometry;
mod images;
mod scope;

pub use assertions::Assert;
pub use checks::{
    BoundsCheck, BudgetActuals, BudgetCheck, CheckReport, CheckResult, ChecksSpec, Summary,
    WatertightCoverage, check_watertight_parts, run_checks, run_checks_with_scope,
};
pub use geometry::{
    Measurement, MeasurementInstance, Stats, WatertightReport, distance, measure, measure_all,
    stats, watertight,
};
pub use images::{ImageCheck, ImageDiff, image_diff};
pub use scope::MeasurementScope;

#[cfg(test)]
mod tests;

/// Verification failures with actionable context.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No node matched the selector.
    #[error("E-ASSERT-002: unknown node {0}, check the id or glob")]
    Unknown(String),

    /// A mesh or placement could not be measured.
    #[error("E-GEOM-011 at {0}: {1}")]
    Geometry(String, String),

    /// Invalid assertion syntax.
    #[error("E-ASSERT-003 at column {column}: expected {expected}")]
    Parse {
        /// One-based character position.
        column: usize,
        /// The token or constraint that would make the expression valid.
        expected: &'static str,
    },

    /// No approved reference was found.
    #[error("E-IMAGE-001: missing {0}, run preview --propose-refs")]
    Missing(std::path::PathBuf),

    /// Different dimensions or empty images.
    #[error("E-IMAGE-002: {0:?} vs {1:?}, render at matching nonzero dimensions")]
    Dimensions((u32, u32), (u32, u32)),

    /// A preview or reference could not be read.
    #[error("E-IMAGE-004: {0}")]
    Image(String),
}

impl Error {
    /// Stable machine-readable diagnostic code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unknown(_) => "E-ASSERT-002",
            Self::Geometry(..) => "E-GEOM-011",
            Self::Parse { .. } => "E-ASSERT-003",
            Self::Missing(_) => "E-IMAGE-001",
            Self::Dimensions(..) => "E-IMAGE-002",
            Self::Image(_) => "E-IMAGE-004",
        }
    }
}

type Result<T> = std::result::Result<T, Error>;
