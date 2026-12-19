//! Setting-out data: grid intersections, footing centres, column bases and levels in plot
//! coordinates (metres from the south-west corner of the plot).

use vastu_bim::{Building, FootingShape, GridDirection};

use crate::WorkerError;

/// One grid intersection.
#[derive(Clone, Debug, PartialEq)]
pub struct GridPoint {
    /// Label such as "B/3" (x axis name / y axis name).
    pub label: String,
    /// Easting in plot coordinates, m.
    pub x: f64,
    /// Northing in plot coordinates, m.
    pub y: f64,
    /// Column lines that start within 0.30 m of the intersection.
    pub columns: Vec<String>,
}

/// One footing centre.
#[derive(Clone, Debug, PartialEq)]
pub struct FootingPoint {
    /// Footing id.
    pub id: String,
    /// Shape and size text.
    pub size: String,
    /// Easting of the pad centre, m.
    pub x: f64,
    /// Northing of the pad centre, m.
    pub y: f64,
    /// Offset from the nearest vertical axis, e.g. "A +0.425".
    pub from_x_axis: String,
    /// Offset from the nearest horizontal axis, e.g. "1 +0.425".
    pub from_y_axis: String,
    /// Underside level, m.
    pub bottom: f64,
    /// Top of pad level, m.
    pub top: f64,
}

/// One column base.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnPoint {
    /// Column segment id.
    pub id: String,
    /// Easting, m.
    pub x: f64,
    /// Northing, m.
    pub y: f64,
    /// Grid reference where the model has one.
    pub grid: String,
    /// Base level, m.
    pub base: f64,
    /// Top level, m.
    pub top: f64,
}

/// A named level.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelRow {
    /// Name.
    pub name: String,
    /// Level, m from the site datum.
    pub value: f64,
    /// Note.
    pub note: String,
}

/// Setting-out data for a building.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingOut {
    /// Model coordinates of plot coordinate (0, 0).
    pub origin: [f64; 2],
    /// Datum text from the site.
    pub datum: String,
    /// Plot corners in plot coordinates.
    pub plot: Vec<[f64; 2]>,
    /// Grid intersections, x axes in offset order then y axes.
    pub grid: Vec<GridPoint>,
    /// Footing centres in id order.
    pub footings: Vec<FootingPoint>,
    /// Lowest segment of each column line.
    pub columns: Vec<ColumnPoint>,
    /// Levels.
    pub levels: Vec<LevelRow>,
}

fn r4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

fn nearest(axes: &[(&str, f64)], v: f64) -> String {
    axes.iter()
        .min_by(|a, b| (a.1 - v).abs().total_cmp(&(b.1 - v).abs()))
        .map_or(String::new(), |(n, o)| format!("{n} {:+.3}", v - o))
}

pub fn setting_out(b: &Building) -> Result<SettingOut, WorkerError> {
    let st = b.structure.as_ref().ok_or(WorkerError::NoStructure)?;
    let site = b.site.as_ref();
    let origin = site.filter(|s| !s.plot.is_empty()).map_or([0.0, 0.0], |s| {
        [
            s.plot.iter().map(|p| p[0]).fold(f64::MAX, f64::min),
            s.plot.iter().map(|p| p[1]).fold(f64::MAX, f64::min),
        ]
    });
    let to_plot = |p: [f64; 2]| [r4(p[0] - origin[0]), r4(p[1] - origin[1])];
    let mut xs: Vec<(&str, f64)> = Vec::new();
    let mut ys: Vec<(&str, f64)> = Vec::new();
    for a in &st.grid {
        match a.direction {
            GridDirection::X => xs.push((&a.name, a.offset)),
            GridDirection::Y => ys.push((&a.name, a.offset)),
        }
    }
    xs.sort_by(|a, b| a.1.total_cmp(&b.1));
    ys.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut grid = Vec::new();
    for (xn, xo) in &xs {
        for (yn, yo) in &ys {
            let at = [*xo, *yo];
            let mut columns: Vec<String> = st
                .columns
                .iter()
                .filter(|c| ((c.at[0] - at[0]).powi(2) + (c.at[1] - at[1]).powi(2)).sqrt() <= 0.30)
                .map(|c| c.line.clone())
                .collect();
            columns.sort();
            columns.dedup();
            let p = to_plot(at);
            grid.push(GridPoint {
                label: format!("{xn}/{yn}"),
                x: p[0],
                y: p[1],
                columns,
            });
        }
    }
    let mut footings: Vec<FootingPoint> = st
        .footings
        .iter()
        .map(|f| {
            let size = match &f.shape {
                FootingShape::Isolated { l, w } => {
                    format!("isolated {:.0} x {:.0}", l * 1000.0, w * 1000.0)
                }
                FootingShape::Combined { l, w } => {
                    format!("combined {:.0} x {:.0}", l * 1000.0, w * 1000.0)
                }
                FootingShape::Strip { width, .. } => format!("strip {:.0} wide", width * 1000.0),
                FootingShape::Raft { .. } => "raft".into(),
            };
            let p = to_plot(f.at);
            FootingPoint {
                id: f.id.clone(),
                size: format!("{size} x {:.0} thick", f.thickness * 1000.0),
                x: p[0],
                y: p[1],
                from_x_axis: nearest(&xs, f.at[0]),
                from_y_axis: nearest(&ys, f.at[1]),
                bottom: f.bottom,
                top: r4(f.bottom + f.thickness),
            }
        })
        .collect();
    footings.sort_by(|a, c| a.id.cmp(&c.id));
    let mut low: std::collections::BTreeMap<&str, &vastu_bim::Column> = Default::default();
    for c in &st.columns {
        let e = low.entry(c.line.as_str()).or_insert(c);
        if c.base < e.base {
            *e = c;
        }
    }
    let columns = low
        .into_values()
        .map(|c| {
            let p = to_plot(c.at);
            ColumnPoint {
                id: c.id.clone(),
                x: p[0],
                y: p[1],
                grid: c.grid.clone().unwrap_or_default(),
                base: c.base,
                top: c.top,
            }
        })
        .collect();
    let mut levels = Vec::new();
    if let Some(s) = site {
        levels.push(LevelRow {
            name: "Finished ground level".into(),
            value: s.ground_level,
            note: s.datum.clone(),
        });
    }
    let mut bottoms: Vec<f64> = st.footings.iter().map(|f| f.bottom).collect();
    bottoms.sort_by(f64::total_cmp);
    bottoms.dedup_by(|a, c| (*a - *c).abs() < 1e-6);
    for v in bottoms {
        levels.push(LevelRow {
            name: "Founding level (underside of footing)".into(),
            value: v,
            note: "before blinding".into(),
        });
    }
    for l in &b.levels {
        levels.push(LevelRow {
            name: format!("{} FFL", l.name),
            value: l.elevation,
            note: format!("floor-to-floor {:.2} m", l.height),
        });
    }
    Ok(SettingOut {
        origin,
        datum: site.map_or(String::new(), |s| s.datum.clone()),
        plot: site
            .map(|s| s.plot.iter().map(|p| to_plot(*p)).collect())
            .unwrap_or_default(),
        grid,
        footings,
        columns,
        levels,
    })
}
