use std::{error::Error, fs, path::Path};

use vastu_bim::{Building, Compass, ScheduleOf, Sheet as Definition, SheetView};
use vastu_draw::{Orientation, Paper, ScheduleKind, Sheet, SheetInfo, dxf, pdf, schedule, svg};

pub fn emit(
    building: &Building,
    paper: Paper,
    scale: u32,
    directory: &str,
) -> Result<(), Box<dyn Error>> {
    let level = &building.levels[0].id;
    let [from, to] = building.slabs[0].outline[..2] else {
        unreachable!("sample slab has a rectangular footprint");
    };
    let middle_y = (from[1] + building.slabs[0].outline[2][1]) / 2.0;
    let definitions = [
        (
            "A101",
            "Ground floor plan",
            SheetView::Plan {
                level: level.clone(),
                cut_height: 1.2,
            },
        ),
        (
            "A201",
            "Section A-A",
            SheetView::Section {
                from: [from[0] - 0.5, middle_y],
                to: [to[0] + 0.5, middle_y],
            },
        ),
        (
            "A301",
            "South elevation",
            SheetView::Elevation {
                facing: Compass::South,
            },
        ),
        (
            "A302",
            "East elevation",
            SheetView::Elevation {
                facing: Compass::East,
            },
        ),
        (
            "A303",
            "North elevation",
            SheetView::Elevation {
                facing: Compass::North,
            },
        ),
        (
            "A304",
            "West elevation",
            SheetView::Elevation {
                facing: Compass::West,
            },
        ),
        (
            "A601",
            "Room schedule",
            SheetView::Schedule {
                of: ScheduleOf::Rooms,
            },
        ),
        (
            "A602",
            "Door schedule",
            SheetView::Schedule {
                of: ScheduleOf::Doors,
            },
        ),
        (
            "A603",
            "Window schedule",
            SheetView::Schedule {
                of: ScheduleOf::Windows,
            },
        ),
        (
            "P601",
            "Fixture schedule",
            SheetView::Schedule {
                of: ScheduleOf::Fixtures,
            },
        ),
    ];
    let notes = vec!["Local code requirements and service clearances require verification.".into()];
    let date = "2026-12-19";
    let revision = "P01";
    let mut sheets = Vec::new();
    for (id, title, view) in definitions {
        sheets.push(Sheet::from_building(
            building,
            &Definition {
                id: id.into(),
                title: title.into(),
                scale,
                paper: format!("{paper:?}"),
                view,
            },
            date,
            revision,
            &notes,
        )?);
    }
    sheets.push(Sheet::with_table(
        SheetInfo {
            project: building.name.clone(),
            title: "Device schedule".into(),
            id: "E601".into(),
            scale,
            paper,
            orientation: Orientation::Landscape,
            date: date.into(),
            revision: revision.into(),
            status: String::new(),
            revisions: vec![],
            unverified_rules: notes,
            notes: vec![],
        },
        schedule(building, ScheduleKind::Devices)?,
    )?);

    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/drawings-smoke")
        .join(directory);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("sheet-set.pdf"), pdf(&sheets)?)?;
    for sheet in &sheets {
        fs::write(dir.join(format!("{}.svg", sheet.info.id)), svg(sheet)?)?;
        fs::write(dir.join(format!("{}.dxf", sheet.info.id)), dxf(sheet)?)?;
    }
    Ok(())
}
