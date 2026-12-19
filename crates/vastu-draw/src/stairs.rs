use vastu_bim::{Stair, StairKind};

use crate::ir::*;

pub(crate) struct Step {
    pub from: Point,
    pub to: Point,
    pub side: Point,
    pub index: u32,
}

impl Step {
    pub fn footprint(&self) -> [Point; 4] {
        [
            sub(self.from, self.side),
            sub(self.to, self.side),
            add(self.to, self.side),
            add(self.from, self.side),
        ]
    }
}

pub(crate) struct StairLayout {
    pub steps: Vec<Step>,
    pub landing: Option<[Point; 4]>,
}

pub(crate) fn layout(stair: &Stair) -> StairLayout {
    let d = unit(stair.direction_deg);
    let normal = left(d);
    let half = stair.width / 2.0;
    let first = match stair.kind {
        StairKind::Straight => stair.risers,
        _ => stair.risers.div_ceil(2),
    };
    let mut steps = Vec::new();
    let mut flight = |origin, d, first, end| {
        for i in first..end {
            let from = add(origin, mul(d, f64::from(i - first) * stair.going));
            steps.push(Step {
                from,
                to: add(from, mul(d, stair.going)),
                side: mul(left(d), half),
                index: i,
            });
        }
    };
    flight(stair.origin, d, 0, first);
    let landing_start = add(stair.origin, mul(d, f64::from(first) * stair.going));
    let point = |x, y| add(landing_start, add(mul(d, x), mul(normal, y)));
    let depth = stair.landing_depth;
    let landing = match stair.kind {
        StairKind::Straight => None,
        StairKind::DogLeg => {
            flight(point(0.0, stair.width), mul(d, -1.0), first, stair.risers);
            Some([
                point(0.0, -half),
                point(depth, -half),
                point(depth, 3.0 * half),
                point(0.0, 3.0 * half),
            ])
        }
        StairKind::LShaped => {
            flight(point(depth / 2.0, half), normal, first, stair.risers);
            Some([
                point(0.0, -half),
                point(depth, -half),
                point(depth, half),
                point(0.0, half),
            ])
        }
    };
    StairLayout { steps, landing }
}

pub(crate) fn arrow(view: &mut View, layer: &str, from: Point, tip: Point, size: f64) {
    let d = sub(tip, from);
    let len = distance(from, tip);
    if len <= EPS {
        return;
    }
    let u = mul(d, 1.0 / len);
    let size = size.min(len / 2.0);
    let back = sub(tip, mul(u, size));
    view.line(layer, from, tip);
    view.push(
        layer,
        path(
            [
                add(back, mul(left(u), size / 2.0)),
                tip,
                sub(back, mul(left(u), size / 2.0)),
            ],
            false,
        ),
    );
}

pub(crate) fn draw_plan(view: &mut View, stair: &Stair, up: bool, cut: f64, rise: f64, mm: f64) {
    let parts = layout(stair);
    let steps = &parts.steps;
    let cut_index = if up {
        (cut / rise).floor() as usize
    } else {
        steps.len() / 2
    };
    for (i, step) in steps.iter().enumerate() {
        let layer = if up && i > cut_index {
            "A-STAIR-CUT"
        } else {
            "A-STAIR"
        };
        let [a, b, c, d] = step.footprint();
        view.push(layer, path([d, a, b], false));
        view.line(layer, d, c);
        if i + 1 == steps.len() {
            view.line(layer, b, c);
        }
    }
    if let Some(landing) = parts.landing {
        view.push("A-STAIR", path(landing, true));
    }
    let first = &steps[0];
    let last = &steps[steps.len() - 1];
    if up {
        for pair in steps.windows(2) {
            view.line("A-STAIR-WALK", pair[0].from, pair[1].from);
        }
        arrow(view, "A-STAIR-WALK", last.from, last.to, 3.0 * mm);
    } else {
        for pair in steps.windows(2) {
            view.line("A-STAIR-WALK", pair[1].from, pair[0].to);
            view.line("A-STAIR-WALK", pair[0].to, pair[0].from);
        }
        view.line("A-STAIR-WALK", last.to, last.from);
        arrow(view, "A-STAIR-WALK", first.to, first.from, 3.0 * mm);
    }
    if let Some(step) = steps.get(cut_index) {
        let d = mul(sub(step.to, step.from), 0.20);
        let side = mul(step.side, 1.15);
        view.push(
            "A-STAIR",
            path(
                [
                    sub(step.from, side),
                    sub(add(step.from, d), mul(side, 0.30)),
                    add(sub(step.from, d), mul(side, 0.30)),
                    add(step.from, side),
                ],
                false,
            ),
        );
    }
    let at = if up {
        sub(first.from, first.side)
    } else {
        sub(last.to, last.side)
    };
    let direction = if up { "UP" } else { "DN" };
    view.push(
        "A-STAIR",
        text(
            add(at, [0.0, -4.0 * mm]),
            2.2 * mm,
            Align::Left,
            format!("{direction} {} R", stair.risers),
        ),
    );
}
