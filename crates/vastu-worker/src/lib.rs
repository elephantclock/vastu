//! Site-worker documents from the preliminary structure: a bar bending schedule, pour cards
//! with pre-pour checklists, and a setting-out sheet.
//!
//! All outputs are deterministic (stable ordering, no clock). Every document carries
//! [`vastu_bim::NOT_FOR_CONSTRUCTION`] and the preliminary-design note. Cut lengths follow
//! the BS 8666 shape-code style used by the designer; check them against the standard before
//! release.

mod bbs;
mod export;
mod pours;
mod services;
mod setout;

pub use bbs::{BarRow, Bbs, cut_length, cut_length_exact, unit_weight};
pub use export::{
    Cell, Page, TableDoc, bbs_pages, bbs_tables, csv, csv_with_header, pdf, pdf_notes, pour_pages,
    pour_tables, setout_pages, setout_tables, xlsx, xlsx_with_header,
};
pub use pours::{Check, Pour, PourVolume, pours};
pub use services::{
    ChamberRow, FirstFix, MEP_NOTE, ServicesDocs, SleeveRow, services_docs, services_pages,
};
pub use setout::{SettingOut, setting_out};

use vastu_bim::Building;

/// Printed on every worker document.
pub const PRELIMINARY_NOTE: &str = "Preliminary: requires structural engineer design and stamp";
/// Printed on every worker document.
pub const DISCLAIMER: &str = vastu_bim::NOT_FOR_CONSTRUCTION;

/// Why worker documents cannot be produced.
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    /// The building has no structure.
    #[error(
        "E-WORKER-001: the building has no structure. Fix: add [site] soil data and a [structural] table, or author members explicitly"
    )]
    NoStructure,
    /// A page could not be laid out.
    #[error(
        "E-DRAW-003 at worker page {page}: {message}. Fix: shorten the content or split the table"
    )]
    Layout {
        /// Page identifier.
        page: String,
        /// What failed.
        message: String,
    },
    /// A shape code the schedule has no formula for.
    #[error(
        "E-WORKER-002 at bar {mark}: shape code {shape} has no cut-length formula. Fix: use 00, 11 or 51"
    )]
    Shape {
        /// Bar mark.
        mark: String,
        /// Shape code.
        shape: String,
    },
}

/// The three documents.
#[derive(Clone, Debug, PartialEq)]
pub struct Documents {
    /// Bar bending schedule.
    pub bbs: Bbs,
    /// Pour cards in pour order.
    pub pours: Vec<Pour>,
    /// Setting-out data.
    pub setting_out: SettingOut,
    /// Sleeve schedule, first-fix checklists and chamber setting-out; `None` without services.
    pub services: Option<ServicesDocs>,
}

/// Build all worker documents.
pub fn documents(b: &Building) -> Result<Documents, WorkerError> {
    let bbs = bbs::bbs(b)?;
    let mut pours = pours(b, &bbs)?;
    let setting_out = setting_out(b)?;
    // Services documents (w23-svc-clash): sleeves are tied to the pour that holds their host.
    let pack = vastu_rules::generic_pack();
    let clash = vastu_services::clash::analyse(b, &pack);
    services::attach_sleeves(&mut pours, &clash.sleeves);
    let drainage = vastu_services::report(b, &pack)["drainage"].clone();
    let services = services_docs(b, &pours, &clash.sleeves, &clash.clashes, &drainage)?;
    Ok(Documents {
        bbs,
        pours,
        setting_out,
        services,
    })
}
