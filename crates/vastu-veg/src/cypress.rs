//! A continuous flame-shaped crown with overlapping sprays of foliage.

use super::{DVec2, DVec3, PI, TAU, Tree};

fn flame(t: f64) -> f64 {
    1.75 * vastu_math::powf(vastu_math::sin(PI * (0.12 + 0.88 * t)), 0.8)
        * vastu_math::powf(1. - t, 0.35)
}

struct Crown {
    phases: [f64; 3],
}

impl Crown {
    // Integer angular frequencies keep the displacement continuous at the seam.
    // All levels sample the same field, bounded to ±4.8% of the flame radius.
    fn radius(&self, angle: f64, t: f64) -> f64 {
        let [a, b, c] = self.phases;
        let warp = vastu_math::sin(3. * angle + 19. * t + c);
        let folds = vastu_math::sin(7. * angle + 1.5 * warp + a);
        let sprays = vastu_math::cos(13. * angle - 39. * t + b) * vastu_math::sin(51. * t + warp);
        let grain = vastu_math::sin(23. * angle + 83. * t + 2. * warp + c);
        flame(t) * (1. + 0.022 * folds + 0.016 * sprays + 0.010 * grain)
    }

    fn surface(&self, angle: f64, t: f64, scale: f64) -> (DVec3, DVec3) {
        let dir = DVec2::from_angle(angle);
        let r = self.radius(angle, t);
        let position = (dir * (r * scale)).extend(0.5 + 10. * t);

        // Sample slopes over a small patch to soften the highest frequencies.
        // In cylindrical coordinates the two run lengths are r Δθ and 10 Δt.
        let around = (self.radius(angle + 0.08, t) - self.radius(angle - 0.08, t)) / (0.16 * r);
        let lo = (t - 0.015).max(0.);
        let hi = (t + 0.015).min(1.);
        let slope = (self.radius(angle, hi) - self.radius(angle, lo)) / (10. * (hi - lo));
        let normal = (dir - dir.perp() * (0.55 * around)).extend(-slope);
        (position, normal)
    }
}

impl Tree {
    pub(super) fn cypress(&mut self) {
        self.branch(DVec3::ZERO, DVec3::Z, 0.19);
        let crown = Crown {
            phases: std::array::from_fn(|_| TAU * self.rng.unit()),
        };
        self.loft(1, [(72, 72), (48, 44), (20, 26)], |row, rings, p| {
            if row == 0 {
                return (DVec3::Z * 0.45, -DVec3::Z);
            }
            if row > rings {
                return (DVec3::Z * 10.5, DVec3::Z);
            }
            crown.surface(p.to_angle(), (row - 1) as f64 / rings as f64, 1.)
        });

        // Grow in the shell's coordinates so even the highest sprays taper with
        // the tip. Only the outer part of each spray breaks the silhouette.
        const COUNT: usize = 480;
        for i in 0..COUNT {
            let t = 0.045 + 0.91 * (i as f64 + self.rng.unit()) / COUNT as f64;
            let angle = 2.4 * i as f64 + 0.65 * self.rng.unit();
            let width = 0.13 + 0.08 * self.rng.unit();
            let height = (0.028 + 0.015 * self.rng.unit()) * (1. - 0.5 * t * t);
            let depth = 0.09 + 0.023 * self.rng.unit();
            let lean = 0.08 * (self.rng.unit() - 0.5);
            self.loft(1, [(6, 5), (4, 3), (4, 1)], |row, rings, p| {
                let (r, z) = vastu_math::sin_cos(PI * row as f64 / (rings + 1) as f64);
                let theta = angle + p.y * r * width - z * lean;
                let (point, outward) = crown.surface(theta, t - z * height, 0.93 + p.x * r * depth);
                let dir = DVec2::from_angle(theta);
                let local = ((dir * p.x + dir.perp() * p.y) * r).extend(-z);
                (point, outward + local * 0.25)
            });
        }
    }
}
