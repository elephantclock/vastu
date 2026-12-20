use vastu_bim::{Building, DeviceKind, FixtureKind};

use crate::DrawError;
use crate::ir::Table;
use crate::model::{Model, Opening, anchor, sorted};

/// Architectural and service schedules supported by the drawing engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleKind {
    /// Room areas, ceiling heights, and floor finishes.
    Rooms,
    /// Door sizes, handing, and fire ratings.
    Doors,
    /// Window sizes, sills, and operation.
    Windows,
    /// Plumbing fixture inventory.
    Fixtures,
    /// Electrical and low-voltage device inventory.
    Devices,
}

/// Create an ID-sorted schedule from BIM data. Door and window tags match the plan.
pub fn schedule(building: &Building, kind: ScheduleKind) -> Result<Table, DrawError> {
    let model = Model::new(building)?;
    let level = |wall: &str| model.walls[wall].level.id.clone();
    let rows;
    let (title, columns): (_, &[&str]) = match kind {
        ScheduleKind::Rooms => {
            rows = model
                .rooms
                .values()
                .map(|r| {
                    vec![
                        r.id.clone(),
                        r.name.clone(),
                        r.level.clone(),
                        format!("{:.2}", r.gross_area()),
                        format!("{:.2}", model.ceiling(r, anchor(&r.boundary))),
                        r.floor_finish.clone().unwrap_or_else(|| "-".into()),
                    ]
                })
                .collect();
            (
                "Room schedule",
                &["ID", "Name", "Level", "Area (m²)", "Ceiling (m)", "Finish"],
            )
        }
        ScheduleKind::Doors => {
            rows = model
                .doors
                .values()
                .map(|d| {
                    vec![
                        Opening::Door(d).tag(),
                        level(&d.wall),
                        d.wall.clone(),
                        mm(d.width),
                        mm(d.height),
                        format!("{:?}", d.operation),
                        d.frame_material.clone(),
                        d.leaf_material.clone(),
                        d.fire_rating_min
                            .map_or_else(|| "-".into(), |m| m.to_string()),
                    ]
                })
                .collect();
            (
                "Door schedule",
                &[
                    "Tag",
                    "Level",
                    "Wall",
                    "W (mm)",
                    "H (mm)",
                    "Operation",
                    "Frame",
                    "Leaf",
                    "Fire (min)",
                ],
            )
        }
        ScheduleKind::Windows => {
            rows = model
                .windows
                .values()
                .map(|w| {
                    vec![
                        Opening::Window(w).tag(),
                        level(&w.wall),
                        w.wall.clone(),
                        mm(w.width),
                        mm(w.height),
                        mm(w.sill),
                        format!("{:?}", w.operation),
                        w.panes.to_string(),
                        w.frame_material.clone(),
                        w.glazing.clone(),
                    ]
                })
                .collect();
            (
                "Window schedule",
                &[
                    "Tag",
                    "Level",
                    "Wall",
                    "W (mm)",
                    "H (mm)",
                    "Sill (mm)",
                    "Operation",
                    "Panes",
                    "Frame",
                    "Glazing",
                ],
            )
        }
        ScheduleKind::Fixtures => {
            rows = sorted(&building.fixtures, |f| &f.id)
                .into_iter()
                .map(|f| {
                    vec![
                        f.id.clone(),
                        f.room.clone(),
                        model.rooms[f.room.as_str()].level.clone(),
                        match &f.kind {
                            FixtureKind::Other(name) => name.clone(),
                            kind => format!("{kind:?}"),
                        },
                    ]
                })
                .collect();
            ("Fixture schedule", &["ID", "Room", "Level", "Type"])
        }
        ScheduleKind::Devices => {
            rows = sorted(&building.devices, |d| &d.id)
                .into_iter()
                .map(|d| {
                    vec![
                        d.id.clone(),
                        d.room.clone().unwrap_or_default(),
                        model
                            .building
                            .device_level(d)
                            .unwrap_or_default()
                            .to_owned(),
                        device_type(&d.kind).into(),
                        mm(d.height),
                        format!("{:.1}", d.load_w),
                    ]
                })
                .collect();
            (
                "Device schedule",
                &["ID", "Room", "Level", "Type", "Height (mm)", "Load (W)"],
            )
        }
    };
    Ok(Table {
        title: title.into(),
        columns: columns.iter().map(|c| (*c).into()).collect(),
        rows,
    })
}

fn mm(metres: f64) -> String {
    format!("{:.0}", metres * 1000.0)
}

fn device_type(kind: &DeviceKind) -> &str {
    match kind {
        DeviceKind::Socket { .. } => "Socket",
        DeviceKind::Switch { .. } => "Switch",
        DeviceKind::Light { .. } => "Light",
        DeviceKind::Isolator { .. } => "Isolator",
        DeviceKind::DataPoint => "Data point",
        DeviceKind::SmokeDetector => "Smoke detector",
        DeviceKind::HeatDetector => "Heat detector",
        DeviceKind::ManualCallPoint => "Manual call point",
        DeviceKind::Sounder => "Sounder",
        DeviceKind::ExtractFan { .. } => "Extract fan",
        DeviceKind::Diffuser { supply: true, .. } => "Supply diffuser",
        DeviceKind::Diffuser { supply: false, .. } => "Return grille",
        DeviceKind::Thermostat => "Thermostat",
        DeviceKind::EmergencyLight => "Emergency light",
        DeviceKind::Other { name } => name,
    }
}
