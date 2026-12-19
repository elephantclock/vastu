//! Default design values for an Abu Dhabi villa, from docs/VILLA-SPEC.md §5.3 and the
//! GS- rows of docs/uae-requirements/green-structural-checklists.md. Cited values are
//! `unverified` (not yet checked against the source by a person); the rest are `practice`.
//! World overrides (from `[structural]`) replace the matching entry.
use vastu_bim::{
    ConcreteSpec, DesignValue, ElementClass, LiveLoad, Loads, RoomUse, StructuralMaterials,
    ValueStatus::{Practice, Unverified},
};

const ALD: &str = "Aldar structural checklist [ALD p2 2.1]";

fn concrete(
    element: ElementClass,
    grade: &str,
    fck: f64,
    cover: f64,
    gs: &str,
    exposure: &str,
) -> ConcreteSpec {
    ConcreteSpec {
        element,
        grade: grade.into(),
        fck_mpa: fck,
        cover_mm: cover,
        exposure: exposure.into(),
        source: format!("grade: practice (VILLA-SPEC 5.3); cover: {ALD} {gs}"),
        status: Practice,
    }
}

/// Default materials. Cover values are cited (GS-068 to GS-072); grades are practice.
pub fn materials() -> StructuralMaterials {
    use ElementClass::*;
    let below =
        "below ground: sulphate-resisting cement (practice; state exposure class per GS-076)";
    let above = "above ground, external exposure (practice; state exposure class per GS-076)";
    StructuralMaterials {
        concrete: vec![
            concrete(Foundation, "C40", 40.0, 75.0, "GS-072", below),
            concrete(
                GroundBeam,
                "C40",
                40.0,
                75.0,
                "GS-072 (applied to members cast against earth, practice)",
                below,
            ),
            concrete(Column, "C35", 35.0, 30.0, "GS-071", above),
            concrete(Beam, "C35", 35.0, 30.0, "GS-070", above),
            concrete(Slab, "C35", 35.0, 25.0, "GS-068", above),
            concrete(Wall, "C35", 35.0, 30.0, "GS-069", above),
        ],
        steel_main_fy_mpa: DesignValue::new(
            460.0,
            "ASTM A615 main bars [ALD p2 2.2] GS-074",
            Unverified,
        ),
        steel_links_fy_mpa: DesignValue::new(
            420.0,
            "ASTM A615 ties and stirrups [ALD p2 2.2] GS-075",
            Unverified,
        ),
    }
}

/// Merge world overrides into the defaults (overrides win per element class).
pub fn merge_materials(input: &StructuralMaterials) -> StructuralMaterials {
    let mut m = materials();
    for c in &input.concrete {
        let slot = m
            .concrete
            .iter_mut()
            .find(|d| d.element == c.element)
            .expect("all classes");
        let cover = if c.cover_mm > 0.0 {
            c.cover_mm
        } else {
            slot.cover_mm
        };
        let exposure = if c.exposure.is_empty() {
            slot.exposure.clone()
        } else {
            c.exposure.clone()
        };
        *slot = ConcreteSpec {
            cover_mm: cover,
            exposure,
            ..c.clone()
        };
    }
    if input.steel_main_fy_mpa.value > 0.0 {
        m.steel_main_fy_mpa = input.steel_main_fy_mpa.clone();
    }
    if input.steel_links_fy_mpa.value > 0.0 {
        m.steel_links_fy_mpa = input.steel_links_fy_mpa.clone();
    }
    m
}

fn live(room_use: RoomUse, kn_m2: f64, source: &str, cited: bool) -> LiveLoad {
    LiveLoad {
        room_use,
        kn_m2,
        source: source.into(),
        status: if cited { Unverified } else { Practice },
    }
}

/// Default loads.
pub fn loads() -> Loads {
    use RoomUse::*;
    let residential = "practice: ASCE 7 residential value (VILLA-SPEC 5.3; not in the sources)";
    let mut list = vec![
        live(
            Roof,
            2.0,
            "accessible RC roof [ALD p3 Loads B] GS-081",
            true,
        ),
        live(
            Terrace,
            2.0,
            "accessible RC roof [ALD p3 Loads B] GS-081",
            true,
        ),
        live(Corridor, 4.8, "corridors [ALD p3 Loads B] GS-082", true),
        live(
            Stair,
            4.8,
            "practice: stairs and exits as corridors (GS-082 value)",
            false,
        ),
        live(
            Lobby,
            4.8,
            "practice: lobbies as corridors (GS-082 value)",
            false,
        ),
        live(
            Balcony,
            3.0,
            "practice: balconies 1.5 x residential (ASCE 7 principle)",
            false,
        ),
        live(
            Garage,
            2.5,
            "practice: passenger vehicles (ASCE 7 principle)",
            false,
        ),
        live(
            Plant,
            7.5,
            "practice: plant rooms; add equipment weights",
            false,
        ),
        live(Store, 2.5, "practice: light storage", false),
    ];
    for u in [
        Entrance,
        Majlis,
        Living,
        Dining,
        Family,
        Kitchen,
        Pantry,
        Bedroom,
        MasterBedroom,
        MaidRoom,
        Bathroom,
        Wc,
        Laundry,
    ] {
        list.push(live(u, 2.0, residential, false));
    }
    list.sort_by(|a, b| a.room_use.cmp(&b.room_use));
    Loads {
        live: list,
        default_live: DesignValue::new(2.0, residential, Practice),
        superimposed_dead: DesignValue::new(
            1.5,
            "practice: screed, tiles, ceiling and services (ADIBC s1606 densities GS-085 not in hand)",
            Practice,
        ),
        roof_superimposed_dead: DesignValue::new(
            3.0,
            "practice: insulation, screed to falls, membrane and tiles",
            Practice,
        ),
        inaccessible_roof_live: DesignValue::new(
            1.0,
            "inaccessible RC roof [ALD p3 Loads B] GS-083",
            Unverified,
        ),
        concrete_density: DesignValue::new(25.0, "practice: reinforced concrete", Practice),
        masonry_density: DesignValue::new(20.0, "practice: solid block with plaster", Practice),
        dead_factor: 1.2,
        live_factor: 1.6,
    }
}

/// Merge world overrides into the default loads.
pub fn merge_loads(input: &Loads) -> Loads {
    let mut l = loads();
    for o in &input.live {
        l.live.retain(|d| d.room_use != o.room_use);
        l.live.push(o.clone());
    }
    l.live.sort_by(|a, b| a.room_use.cmp(&b.room_use));
    if !input.superimposed_dead.source.is_empty() {
        l.superimposed_dead = input.superimposed_dead.clone();
    }
    l
}

/// Factor source for the report (GS-088: ULS combination 1.2D + 1.6L).
pub const FACTORS: &str = "ULS 1.2D + 1.6L [ALD p5] GS-088 (unverified); service D + L for bearing";
