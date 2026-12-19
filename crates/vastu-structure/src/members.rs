//! Member sizing, checks and reinforcement.
//!
//! Formulas (general principles named, no code text reproduced):
//! - Column axial capacity, tied column: φPn = 0.80·φ·[0.85·f'c·(Ag − Ast) + fy·Ast],
//!   φ = 0.65 (ACI 318 principle). Slenderness: k·lu/r ≤ 40 for braced frames with
//!   r = 0.3·(least dimension), k = 0.85 assumed (ACI 318 principle).
//! - Flexure, singly reinforced rectangular section: K = M/(b·d²·fck) ≤ 0.167,
//!   z = d·(0.5 + √(0.25 − K/1.134)) ≤ 0.95·d, As = M/(0.87·fy·z) (BS EN 1992 simplified
//!   stress block). Beam As,min = max(0.25·√f'c/fy, 1.4/fy)·b·d; slab and footing
//!   As,min = max(0.0014, 0.0018·420/fy)·b·h (ACI 318 principles).
//! - Shear: Vc = 0.17·√f'c·b·d, Vs ≤ 0.66·√f'c·b·d, φ = 0.75 (ACI 318 principle).
//! - Punching at d/2 from the column faces: Vc = 0.33·√f'c·b0·d, φ = 0.75.
//! - Beam depth for deflection: h ≥ L/16 (simply supported limit, ACI 318 table principle).
//! - Slabs: one-way h ≥ ln/24 (one end continuous); two-way on beams
//!   h ≥ ln·(0.8 + fy/1400)/(36 + 9β) (ACI 318 principle), at least 125 mm (practice).
//!   Two-way moments by the Rankine–Grashof strip split α = ly⁴/(lx⁴ + ly⁴), m = α·w·lx²/10.
//! - Footings: area = N_service / (q_allow − γc·t − γs·(Df − t)); thickness at least half
//!   the projection beyond the column (rigid pad, practice) and enough for punching.
//! - Bar shapes in the style of BS 8666: 00 straight, 11 one 90° bend, 51 closed link with
//!   cut length 2(A + B) + 20d; cut lengths rounded up to 25 mm.
use crate::geom::{ceil_to, floor_to, mm};
use crate::loads::Dl;
use vastu_bim::{self as bim, ElementClass, MemberCheck};

pub const PHI_COLUMN: f64 = 0.65;
pub const K_LIMIT: f64 = 0.167;
pub const SLENDER_LIMIT: f64 = 40.0;
pub const K_EFFECTIVE: f64 = 0.85;
pub const SPAN_DEPTH_BEAM: f64 = 16.0;

/// Material context: strengths in MPa, covers in metres.
pub struct Mat<'a> {
    pub m: &'a bim::StructuralMaterials,
    pub loads: &'a bim::Loads,
}

impl Mat<'_> {
    pub fn spec(&self, e: ElementClass) -> &bim::ConcreteSpec {
        self.m
            .concrete
            .iter()
            .find(|c| c.element == e)
            .expect("all classes")
    }
    pub fn fck(&self, e: ElementClass) -> f64 {
        self.spec(e).fck_mpa
    }
    pub fn cover(&self, e: ElementClass) -> f64 {
        self.spec(e).cover_mm / 1000.0
    }
    pub fn fy(&self) -> f64 {
        self.m.steel_main_fy_mpa.value
    }
    pub fn fyt(&self) -> f64 {
        self.m.steel_links_fy_mpa.value
    }
    pub fn rho_min_slab(&self) -> f64 {
        (0.0018 * 420.0 / self.fy()).max(0.0014)
    }
}

pub fn check(
    element: &str,
    check: &str,
    value: f64,
    limit: f64,
    unit: &str,
    basis: &str,
) -> MemberCheck {
    let utilisation = if limit > 0.0 {
        value / limit
    } else {
        f64::INFINITY
    };
    MemberCheck {
        element: element.into(),
        check: check.into(),
        value: mm(value),
        limit: mm(limit),
        unit: unit.into(),
        utilisation: mm(utilisation),
        pass: utilisation <= 1.0 + 1e-9,
        basis: basis.into(),
    }
}

/// Lower-limit check: passes when `value >= minimum`.
pub fn check_min(
    element: &str,
    check: &str,
    value: f64,
    minimum: f64,
    unit: &str,
    basis: &str,
) -> MemberCheck {
    let utilisation = if value > 0.0 {
        minimum / value
    } else {
        f64::INFINITY
    };
    MemberCheck {
        element: element.into(),
        check: check.into(),
        value: mm(value),
        limit: mm(minimum),
        unit: unit.into(),
        utilisation: mm(utilisation),
        pass: utilisation <= 1.0 + 1e-9,
        basis: basis.into(),
    }
}

/// Tied column design capacity, kN.
pub fn column_capacity(ag: f64, rho: f64, fc: f64, fy: f64) -> f64 {
    0.80 * PHI_COLUMN * (0.85 * fc * ag * (1.0 - rho) + fy * rho * ag) * 1000.0
}

/// Steel ratio needed for `nu` (kN), at least 1 %.
pub fn column_rho(nu: f64, ag: f64, fc: f64, fy: f64) -> f64 {
    let need = (nu / 1000.0 / (0.80 * PHI_COLUMN) - 0.85 * fc * ag) / (fy - 0.85 * fc) / ag;
    need.max(0.01)
}

/// K factor and lever arm for moment `m` (kNm) on width `b`, effective depth `d` (m).
pub fn flexure(m: f64, b: f64, d: f64, fck: f64) -> (f64, f64) {
    let k = m / 1000.0 / (b * d * d * fck);
    let z = if k < 0.25 * 1.134 {
        (d * (0.5 + (0.25 - k / 1.134).sqrt())).min(0.95 * d)
    } else {
        0.5 * d
    };
    (k, z)
}

/// Steel area for moment `m` (kNm) and lever arm `z` (m), mm2.
pub fn steel(m: f64, z: f64, fy: f64) -> f64 {
    m / 1000.0 / (0.87 * fy * z) * 1e6
}

pub fn bar_area(d: u32) -> f64 {
    std::f64::consts::PI * (d as f64).powi(2) / 4.0
}

/// Bar diameter and spacing (mm) for `as_mm2_per_m`, spacing at most `max_s`.
pub fn mesh(as_mm2_per_m: f64, max_s: f64) -> (u32, u32) {
    for d in [10, 12, 16, 20, 25] {
        let s = floor_to((1000.0 * bar_area(d) / as_mm2_per_m).min(max_s), 25.0);
        if s >= 125.0 {
            return (d, s as u32);
        }
    }
    (25, 100)
}

pub fn cut(mm_len: f64) -> u32 {
    ceil_to(mm_len, 25.0) as u32
}

/// Closed link length in the style of BS 8666 shape 51: 2(A + B) + 20d (mm).
pub fn link_length(a_mm: f64, b_mm: f64, d: u32) -> u32 {
    cut(2.0 * (a_mm + b_mm) + 20.0 * d as f64)
}

/// Beam demand from its total load and span.
pub struct BeamDemand {
    pub wu: f64,
    pub mu: f64,
    pub vu: f64,
}

pub fn beam_demand(load: Dl, span: f64, continuous: bool, loads: &bim::Loads) -> BeamDemand {
    let wu = load.uls(loads) / span.max(0.1);
    let coef = if continuous { 10.0 } else { 8.0 };
    BeamDemand {
        wu,
        mu: wu * span * span / coef,
        vu: wu * span / 2.0,
    }
}

/// Effective depth of a beam with T8 links and T16 bars.
pub fn beam_d(h: f64, cover: f64) -> f64 {
    h - cover - 0.008 - 0.008
}

/// Shear utilisation and required link spacing (m) for 2-leg T8 links.
pub fn beam_shear(vu: f64, b: f64, d: f64, fc: f64, fyt: f64) -> (f64, f64) {
    let vc = 0.17 * fc.sqrt() * b * d * 1000.0;
    let vs_max = 0.66 * fc.sqrt() * b * d * 1000.0;
    let util = vu / (0.75 * (vc + vs_max));
    let av = 2.0 * bar_area(8) / 1e6;
    let need = vu / 0.75 - vc;
    let s = if need > 0.0 {
        av * fyt * 1000.0 * d / need
    } else {
        f64::INFINITY
    };
    (util, s.min(d / 2.0).min(0.3))
}

/// Punching shear utilisation at d/2 from a c1 × c2 column carrying `nu` (kN) on a
/// pad of area `area` (m2) and effective depth `d`.
pub fn punching(nu: f64, c1: f64, c2: f64, d: f64, area: f64, fc: f64) -> f64 {
    let b0 = 2.0 * (c1 + d) + 2.0 * (c2 + d);
    let v = nu * (1.0 - ((c1 + d) * (c2 + d) / area).min(1.0));
    let vc = 0.33 * fc.sqrt() * b0 * d * 1000.0;
    v / (0.75 * vc)
}

/// Minimum slab thickness (m) for a panel with spans lx ≤ ly (centreline).
pub fn slab_thickness(lx: f64, ly: f64, support_width: f64, fy: f64) -> (bim::SpanDirection, f64) {
    let (cx, cy) = ((lx - support_width).max(0.5), (ly - support_width).max(0.5));
    let beta = cy / cx;
    if beta > 2.0 {
        (bim::SpanDirection::OneWayX, (cx / 24.0).max(0.125))
    } else {
        let h = cy * (0.8 + fy / 1400.0) / (36.0 + 9.0 * beta);
        (bim::SpanDirection::TwoWay, h.max(0.125))
    }
}

/// Rankine–Grashof share of the load carried in the short direction.
pub fn short_share(lx: f64, ly: f64) -> f64 {
    ly.powi(4) / (lx.powi(4) + ly.powi(4))
}

/// Stock bar length; longer runs are made of lapped pieces, mm (practice: 12 m bars).
pub const STOCK_MM: f64 = 12_000.0;
/// Tension lap length in bar diameters (practice for C30–C40 and fy 460).
pub const LAP_D: f64 = 50.0;

/// Split a run of `len_mm` into stock-length pieces lapped by [`LAP_D`]·d: returns the
/// number of pieces and the cut length of each (all equal).
pub fn lapped(len_mm: f64, d: u32) -> (u32, f64) {
    if len_mm <= STOCK_MM {
        return (1, len_mm);
    }
    let lap = LAP_D * d as f64;
    let n = ((len_mm - lap) / (STOCK_MM - lap)).ceil().max(2.0);
    (n as u32, (len_mm + (n - 1.0) * lap) / n)
}

/// Link layout along a member: `n` links in the end zones at `s_end` and the rest at
/// `s_mid` (mm). Zone lengths and member length in mm.
pub struct Links {
    pub s_end: u32,
    pub n_end: u32,
    pub s_mid: u32,
    pub n_mid: u32,
}

/// Links for a member `len` long with `zones` mm of end zones in total (both ends and any
/// joint), spaced `s_end` there and `s_mid` elsewhere, the first link 50 mm from each end.
pub fn links(len: f64, zones: f64, s_end: f64, s_mid: f64) -> Links {
    let zones = zones.min(len);
    let s_end = s_end.min(s_mid);
    let n_end = if zones > 0.0 {
        ((zones / s_end).ceil() as u32).max(2)
    } else {
        0
    };
    let rest = (len - zones - 100.0).max(0.0);
    let n_mid = (rest / s_mid).ceil() as u32 + 1;
    Links {
        s_end: s_end as u32,
        n_end,
        s_mid: s_mid as u32,
        n_mid,
    }
}

/// One-way (beam) shear utilisation of a pad at d from the column face, per metre width:
/// Vu = qu·(a − d), φVc = 0.75·0.17·√f'c·d (ACI 318 principle).
pub fn oneway_shear(qu: f64, proj: f64, d: f64, fc: f64) -> f64 {
    let vu = qu * (proj - d).max(0.0);
    vu / (0.75 * 0.17 * fc.sqrt() * d * 1000.0)
}

/// Upper slenderness limit of the moment-magnifier method for braced columns.
pub const SLENDER_MAX: f64 = 100.0;

/// Slender braced column check (ACI 318 non-sway moment magnifier principle).
pub struct Slender {
    /// Critical load Pc, kN.
    pub pc: f64,
    /// Moment magnifier δ = Cm/(1 − Pu/(0.75 Pc)), Cm = 1 (infinite when Pu ≥ 0.75 Pc).
    pub delta: f64,
    /// Magnified minimum moment δ·Pu·(0.015 + 0.03 t), kNm.
    pub mc: f64,
    /// Linear interaction Pu/φPo + Mc/φMo (conservative inside the P–M curve).
    pub interaction: f64,
}

/// Column `t` deep in the buckling direction and `w` wide, clear height `lu`, steel ratio
/// `rho` split equally between the two faces across `t`, `sustained` = βdns, cover in mm
/// (T8 links, T16 bars). Ec = 4700√f'c, EI = 0.4·Ec·Ig/(1 + βdns),
/// Pc = π²·EI/(k·lu)², φPo = 0.65·(0.85 f'c (Ag − Ast) + fy Ast),
/// φMo = 0.9·(Ast/2)·fy·(t − 2d').
#[allow(clippy::too_many_arguments)]
pub fn slender(
    nu: f64,
    t: f64,
    w: f64,
    lu: f64,
    rho: f64,
    sustained: f64,
    fc: f64,
    fy: f64,
    cover_mm: f64,
) -> Slender {
    let ec = 4700.0 * fc.sqrt(); // MPa
    let ig = w * t.powi(3) / 12.0; // m4
    let ei = 0.4 * ec * ig / (1.0 + sustained); // MN·m²
    let pc = std::f64::consts::PI.powi(2) * ei / (K_EFFECTIVE * lu).powi(2) * 1000.0;
    let delta = if nu < 0.75 * pc {
        (1.0 / (1.0 - nu / (0.75 * pc))).max(1.0)
    } else {
        f64::INFINITY
    };
    let mc = delta * nu * (0.015 + 0.03 * t);
    let ag = t * w;
    let ast = rho * ag;
    let po = PHI_COLUMN * (0.85 * fc * (ag - ast) + fy * ast) * 1000.0;
    let dp = (cover_mm + 8.0 + 8.0) / 1000.0;
    let mo = 0.9 * ast / 2.0 * fy * (t - 2.0 * dp).max(0.0) * 1000.0;
    Slender {
        pc,
        delta,
        mc,
        interaction: nu / po + if mo > 0.0 { mc / mo } else { f64::INFINITY },
    }
}
