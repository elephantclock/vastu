use vastu_bim::{Building, ScheduleOf, SheetView};

use crate::font;
use crate::ir::*;
use crate::model::require;
use crate::services::ServicesData;
use crate::writers::{self, Map};
use crate::{DrawError, ScheduleKind, elevation, invalid, plan, schedule, section, site_plan};

const MARGIN: f64 = 8.0;
/// Most recent revisions listed in a title block.
const REVISION_ROWS: usize = 4;
/// Longest revision note printed, in characters.
const NOTE_CHARS: usize = 60;
/// Horizontal offsets in millimetres of the id, date and note columns.
const REVISION_COLUMNS: [f64; 3] = [0.0, 12.0, 34.0];

/// ISO 216 paper sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    /// 841 × 1189 mm.
    A0,
    /// 594 × 841 mm.
    A1,
    /// 420 × 594 mm.
    A2,
    /// 297 × 420 mm.
    A3,
    /// 210 × 297 mm.
    A4,
}

/// Sheet orientation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    /// Long edge is horizontal.
    Landscape,
    /// Long edge is vertical.
    Portrait,
}

impl Paper {
    /// Physical page width and height in millimetres in the selected orientation.
    pub fn size_mm(self, orientation: Orientation) -> Point {
        let [w, h] = match self {
            Self::A0 => [841.0, 1189.0],
            Self::A1 => [594.0, 841.0],
            Self::A2 => [420.0, 594.0],
            Self::A3 => [297.0, 420.0],
            Self::A4 => [210.0, 297.0],
        };
        match orientation {
            Orientation::Landscape => [h, w],
            Orientation::Portrait => [w, h],
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "A0" => Some(Self::A0),
            "A1" => Some(Self::A1),
            "A2" => Some(Self::A2),
            "A3" => Some(Self::A3),
            "A4" => Some(Self::A4),
            _ => None,
        }
    }
}

/// Project and sheet metadata. The date and rule notes come from the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetInfo {
    /// Project name.
    pub project: String,
    /// Sheet title.
    pub title: String,
    /// Sheet number or identifier.
    pub id: String,
    /// Main drawing scale denominator. Also defines model-space units in DXF.
    pub scale: u32,
    /// ISO paper size.
    pub paper: Paper,
    /// Page orientation.
    pub orientation: Orientation,
    /// Explicit date printed on the sheet.
    pub date: String,
    /// Revision printed on the sheet.
    pub revision: String,
    /// Design status printed on the sheet, e.g. `Preliminary`. Empty prints nothing.
    pub status: String,
    /// Issue history `(id, date, note)`, oldest first, printed as a small table in the title
    /// block (the latest few rows when there are many).
    pub revisions: Vec<(String, String, String)>,
    /// Rule notes, printed in caller-supplied order.
    pub unverified_rules: Vec<String>,
    /// Extra notes printed under the mandatory engineering note, e.g. a design status.
    pub notes: Vec<String>,
}

/// A model view placed on a sheet at a specified scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewport {
    /// View geometry in model metres.
    pub view: View,
    /// Scale denominator.
    pub scale: u32,
    /// Reference point in model metres.
    pub model_origin: Point,
    /// Location of that reference point in paper millimetres.
    pub paper_origin_mm: Point,
}

impl Viewport {
    pub(crate) fn map(&self) -> Result<Map, DrawError> {
        require(
            finite(self.model_origin) && finite(self.paper_origin_mm),
            "viewport",
            "invalid origin",
            "provide finite model and paper origin coordinates",
        )?;
        let factor = 1.0 / paper_unit(self.scale)?;
        Ok(Map {
            origin: self.model_origin,
            at: self.paper_origin_mm,
            factor,
            rotation: 0.0,
        })
    }
}

/// One titled print sheet. Viewports are drawn in vector order.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Paper and title-block metadata.
    pub info: SheetInfo,
    /// Placed viewports. Use the constructors for automatic placement of a single view.
    pub viewports: Vec<Viewport>,
}

impl Sheet {
    /// Centre a view above its title block at the requested true scale.
    /// Returns a layout error if its geometry and annotations do not fit.
    pub fn new(info: SheetInfo, view: View) -> Result<Self, DrawError> {
        let scale = info.scale;
        let mut sheet = Self {
            info,
            viewports: vec![Viewport {
                view,
                scale,
                model_origin: [0.0; 2],
                paper_origin_mm: [0.0; 2],
            }],
        };
        let (_, top) = sheet.title_block()?;
        let viewport = &mut sheet.viewports[0];
        let [a, b] = writers::viewport_bounds(viewport)?;
        let [w, h] = sheet.info.paper.size_mm(sheet.info.orientation);
        let [aw, ah] = [w - 2.0 * MARGIN - 2.0, h - MARGIN - top - 2.0];
        if b[0] - a[0] > aw + EPS || b[1] - a[1] > ah + EPS {
            return Err(sheet.layout_error("drawing at the requested scale"));
        }
        viewport.paper_origin_mm = sub([w / 2.0, (top + h - MARGIN) / 2.0], mul(add(a, b), 0.5));
        Ok(sheet)
    }

    /// Create a sheet containing a schedule table sized by its Hershey text advances.
    pub fn with_table(info: SheetInfo, table: Table) -> Result<Self, DrawError> {
        Self::with_tables(info, vec![table])
    }

    /// Create a sheet with several tables stacked top to bottom, each sized by its text.
    pub fn with_tables(info: SheetInfo, tables: Vec<Table>) -> Result<Self, DrawError> {
        let mm = paper_unit(info.scale)?;
        let height = 2.4 * mm;
        let row_height = 6.0 * mm;
        let mut view = View::default();
        let mut y = 0.0;
        for table in tables {
            let widths = table
                .columns
                .iter()
                .enumerate()
                .map(|(i, heading)| {
                    table
                        .rows
                        .iter()
                        .filter_map(|r| r.get(i))
                        .map(String::as_str)
                        .chain(std::iter::once(heading.as_str()))
                        .map(|s| font::width(s, height))
                        .fold(0.0, f64::max)
                        + 5.0 * mm
                })
                .collect();
            let rows = table.rows.len();
            view.push(
                "A-ANNO-TABL",
                Shape::Table {
                    at: [0.0, y],
                    table,
                    widths,
                    row_height,
                    text_height: height,
                },
            );
            y -= (rows + 2) as f64 * row_height + 6.0 * mm;
        }
        Self::new(info, view)
    }

    /// Generate and lay out a supported BIM sheet. BIM sheets default to landscape. A plan at
    /// 1:100 or smaller is drawn as a site plan, showing site walls and no room detail.
    /// Labels and rules are supplied by the caller so writers have no ambient inputs.
    pub fn from_building(
        building: &Building,
        definition: &vastu_bim::Sheet,
        date: &str,
        revision: &str,
        unverified_rules: &[String],
    ) -> Result<Self, DrawError> {
        Self::from_building_with(
            building,
            definition,
            date,
            revision,
            unverified_rules,
            &ServicesData::default(),
        )
    }

    /// [`Sheet::from_building`] with the services design results (RCD zones, sub-main
    /// cables) that single-line diagrams and board schedules print.
    pub fn from_building_with(
        building: &Building,
        definition: &vastu_bim::Sheet,
        date: &str,
        revision: &str,
        unverified_rules: &[String],
        data: &ServicesData,
    ) -> Result<Self, DrawError> {
        let info = SheetInfo {
            project: building.name.clone(),
            title: definition.title.clone(),
            id: definition.id.clone(),
            scale: definition.scale,
            paper: Paper::parse(&definition.paper).ok_or_else(|| {
                invalid(
                    &definition.id,
                    format!("invalid ISO paper {:?}", definition.paper),
                    "use A0, A1, A2, A3 or A4",
                )
            })?,
            orientation: Orientation::Landscape,
            date: date.into(),
            revision: revision.into(),
            status: building.project.status.label().into(),
            revisions: building
                .project
                .revisions
                .iter()
                .map(|r| (r.id.clone(), r.date.clone(), r.note.clone()))
                .collect(),
            unverified_rules: unverified_rules.to_vec(),
            notes: Vec::new(),
        };
        if crate::structural::is_structural(&definition.id) {
            let mut info = info;
            info.notes.push(crate::structural::PRELIM_NOTE.into());
            return crate::structural::sheet(building, definition, info);
        }
        let scale = definition.scale;
        let unsupported = || DrawError::Unsupported {
            sheet: definition.id.clone(),
            view: format!("{:?}", definition.view),
        };
        let view = match definition.view {
            SheetView::Plan { ref level, .. } if scale >= 100 => site_plan(building, level, scale)?,
            SheetView::Plan {
                ref level,
                cut_height,
            } => plan(building, level, cut_height, scale, None)?,
            SheetView::Section { from, to } => section(building, from, to, scale)?,
            SheetView::Elevation { facing } => elevation(building, facing, scale)?,
            SheetView::Schedule { of } => {
                let kind = match of {
                    ScheduleOf::Rooms => ScheduleKind::Rooms,
                    ScheduleOf::Doors => ScheduleKind::Doors,
                    ScheduleOf::Windows => ScheduleKind::Windows,
                    ScheduleOf::Fixtures => ScheduleKind::Fixtures,
                    _ => return Err(unsupported()),
                };
                return Self::with_table(info, schedule(building, kind)?);
            }
            SheetView::ServicesPlan {
                ref level,
                ref systems,
            } => {
                let mut info = info;
                info.notes.push(SERVICES_NOTE.into());
                let view = crate::svc_plan::services_plan(building, level, systems, scale, data)?;
                return Self::new(info, view);
            }
            SheetView::SingleLine { ref board } => {
                let mut info = info;
                info.notes.push(SERVICES_NOTE.into());
                let view = crate::svc_diag::single_line(building, board.as_deref(), scale, data)?;
                return Self::new(info, view);
            }
            SheetView::Riser { ref system } => {
                let found: Vec<_> = building
                    .systems
                    .iter()
                    .filter(|s| s.id == *system)
                    .collect();
                if found.is_empty() {
                    return Err(invalid(
                        &definition.id,
                        format!("unknown system {system:?}"),
                        "name a system id from the building",
                    ));
                }
                let mut info = info;
                info.notes.push(SERVICES_NOTE.into());
                return Self::new(info, crate::svc_diag::riser_view(building, &found, scale)?);
            }
            SheetView::RiserDiagram { ref systems } => {
                let found: Vec<_> = building
                    .systems
                    .iter()
                    .filter(|s| systems.contains(&s.kind))
                    .collect();
                let mut info = info;
                info.notes.push(SERVICES_NOTE.into());
                return Self::new(info, crate::svc_diag::riser_view(building, &found, scale)?);
            }
        };
        Self::new(info, view)
    }

    pub(crate) fn layout_error(&self, content: &'static str) -> DrawError {
        DrawError::Layout {
            sheet: self.info.id.clone(),
            content,
        }
    }

    pub(crate) fn title_block(&self) -> Result<(View, f64), DrawError> {
        let info = &self.info;
        paper_unit(info.scale)?;
        require(
            !info.id.trim().is_empty() && !info.title.trim().is_empty(),
            &info.id,
            "missing title or sheet identifier",
            "enter a sheet title and unique identifier",
        )?;
        let [w, h] = info.paper.size_mm(info.orientation);
        let mut view = View::default();
        let label = "A-ANNO-TTLB";
        view.push(
            label,
            path(rect([MARGIN, MARGIN], [w - MARGIN, h - MARGIN]), true),
        );
        let max = w - 2.0 * MARGIN - 8.0;
        let mut lines = Vec::new();
        let mut row = |value: &str, text_height, pitch| -> Result<(), DrawError> {
            // A tab-separated table row is placed by column, not wrapped.
            if value.contains('\t') {
                lines.push((value.into(), text_height, pitch));
                return Ok(());
            }
            for line in
                wrap(value, max, text_height).ok_or_else(|| self.layout_error("title block"))?
            {
                lines.push((line, text_height, pitch));
            }
            Ok(())
        };
        row(&info.project, 2.6, 4.6)?;
        row(&info.title, 3.3, 5.7)?;
        let mut scales: Vec<_> = self.viewports.iter().map(|v| v.scale).collect();
        scales.sort_unstable();
        scales.dedup();
        let scales = scales
            .iter()
            .map(|s| {
                if *s == 1 {
                    "NTS".to_string()
                } else {
                    format!("1:{s}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let status = if info.status.is_empty() {
            String::new()
        } else {
            format!("   |   {}", info.status)
        };
        row(
            &format!(
                "{}   |   Scale {}   |   {:?}   |   {}   |   Rev {}{status}",
                info.id, scales, info.paper, info.date, info.revision
            ),
            2.2,
            4.4,
        )?;
        if !info.revisions.is_empty() {
            // Columns are separated by tabs and placed at fixed offsets below.
            let skipped = info.revisions.len().saturating_sub(REVISION_ROWS);
            row("Revisions", 2.0, 3.7)?;
            if skipped > 0 {
                row(&format!("({skipped} earlier not shown)"), 1.85, 3.4)?;
            }
            for (id, date, note) in info.revisions.iter().skip(skipped) {
                let note: String = note.chars().take(NOTE_CHARS).collect();
                row(&format!("{id}\t{date}\t{note}"), 1.85, 3.4)?;
            }
        }
        row(
            "Not for construction: requires review and stamp by a licensed engineer",
            2.0,
            4.0,
        )?;
        for note in &info.notes {
            row(note, 2.0, 4.0)?;
        }
        if !info.unverified_rules.is_empty() {
            row("Unverified rules", 2.0, 3.7)?;
            for note in &info.unverified_rules {
                row(&format!("- {note}"), 1.85, 3.4)?;
            }
        }
        let top = MARGIN + 3.0 + lines.iter().map(|(_, _, pitch)| *pitch).sum::<f64>();
        if top >= h - MARGIN - 2.0 {
            return Err(self.layout_error("title block"));
        }
        view.line(label, [MARGIN, top], [w - MARGIN, top]);
        let mut y = top - 1.0;
        for (line, height, pitch) in lines {
            y -= pitch;
            if line.contains('\t') {
                for (cell, dx) in line.split('\t').zip(REVISION_COLUMNS) {
                    view.push(
                        label,
                        text([MARGIN + 4.0 + dx, y], height, Align::Left, cell),
                    );
                }
            } else {
                view.push(label, text([MARGIN + 4.0, y], height, Align::Left, line));
            }
        }
        Ok((view, top))
    }

    pub(crate) fn check_content(
        &self,
        bounds: [Point; 2],
        title_top: f64,
    ) -> Result<(), DrawError> {
        let [lo, hi] = bounds;
        let [w, h] = self.info.paper.size_mm(self.info.orientation);
        if lo[0] < MARGIN || lo[1] < title_top || hi[0] > w - MARGIN || hi[1] > h - MARGIN {
            return Err(self.layout_error("placed viewport"));
        }
        Ok(())
    }
}

fn wrap(value: &str, max: f64, height: f64) -> Option<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for word in value.split_whitespace() {
        if font::width(word, height) > max {
            return None;
        }
        let space = if row.is_empty() { "" } else { " " };
        if font::width(&row, height) + font::width(space, height) + font::width(word, height) > max
        {
            rows.push(std::mem::take(&mut row));
        } else {
            row.push_str(space);
        }
        row.push_str(word);
    }
    rows.push(row);
    Some(rows)
}

/// Status note printed on every services sheet.
pub const SERVICES_NOTE: &str = "Preliminary: requires MEP engineer design and stamp";
