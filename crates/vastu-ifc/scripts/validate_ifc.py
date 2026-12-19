# External validation of a Vastu IFC file with IfcOpenShell (used only as a validator).
# Usage: /Applications/FreeCAD.app/Contents/Resources/bin/python -I validate_ifc.py FILE.ifc [EXTRA_SYS_PATH]
# EXTRA_SYS_PATH may point at a directory providing pytest, which ifcopenshell needs for
# EXPRESS rule checks; without it only schema-level validation runs.
import sys, collections, logging
if len(sys.argv) > 2: sys.path.append(sys.argv[2])
import ifcopenshell, ifcopenshell.guid, ifcopenshell.validate
f = ifcopenshell.open(sys.argv[1])
print("schema", f.schema)
c = collections.Counter(e.is_a() for e in f)
print("counts", {k: c[k] for k in sorted(c) if k.startswith("IfcWall") or k in (
 "IfcProject","IfcSite","IfcBuilding","IfcBuildingStorey","IfcSpace","IfcDoor","IfcWindow","IfcOpeningElement","IfcSlab","IfcRoof","IfcStair",
 "IfcSanitaryTerminal","IfcOutlet","IfcLightFixture","IfcSwitchingDevice","IfcSensor","IfcWasteTerminal","IfcElectricAppliance",
 "IfcRelVoidsElement","IfcColumn","IfcBeam","IfcFooting","IfcGrid","IfcGridAxis","IfcElementQuantity","IfcPropertySet","IfcRelFillsElement","IfcRelContainedInSpatialStructure","IfcRelAggregates","IfcMaterialLayerSetUsage")})
probs = []
for w in f.by_type("IfcWall"):
    reps = [r.RepresentationIdentifier for r in (w.Representation.Representations if w.Representation else [])]
    if "Body" not in reps: probs.append(f"wall {w.Name} no body")
for s in f.by_type("IfcBuildingStorey"):
    n = sum(len(r.RelatedElements) for r in s.ContainsElements)
    sp = sum(len(r.RelatedObjects) for r in s.IsDecomposedBy)
    print(f"storey {s.Name} elev={s.Elevation} contains={n} spaces={sp}")
    if n == 0: probs.append(f"storey {s.Name} empty")
for o in f.by_type("IfcOpeningElement"):
    if not o.VoidsElements or not o.HasFillings: probs.append(f"opening {o.Name} not voided/filled")
for e in f.by_type("IfcRoot"):
    g = e.GlobalId
    if ifcopenshell.guid.compress(ifcopenshell.guid.expand(g)) != g: probs.append(f"guid {g}")
gs = [e.GlobalId for e in f.by_type("IfcRoot")]
if len(gs) != len(set(gs)): probs.append("duplicate guids")
for el in f.by_type("IfcElement"):
    if el.is_a("IfcOpeningElement"): continue
    if not el.ContainedInStructure and not el.Decomposes: probs.append(f"{el.is_a()} {el.Name} not in structure")
print("structure problems:", probs[:20], len(probs))
log = logging.getLogger("v"); log.setLevel(logging.ERROR)
h = ifcopenshell.validate.json_logger()
ifcopenshell.validate.validate(f, h, express_rules=len(sys.argv) > 2)
print("validate issues:", len(h.statements))
for s in h.statements[:15]: print("  ", str(s)[:300])
try:
    import ifcopenshell.geom
    st = ifcopenshell.geom.settings()
    fails = []; vols = {}
    for el in f.by_type("IfcWall") + f.by_type("IfcSlab") + f.by_type("IfcSpace") + f.by_type("IfcStair") + f.by_type("IfcDoor") + f.by_type("IfcWindow") + f.by_type("IfcFlowTerminal"):
        try:
            sh = ifcopenshell.geom.create_shape(st, el)
            v = sh.geometry.verts
            if not v: fails.append(el.Name)
        except Exception as ex:
            fails.append(f"{el.is_a()} {el.Name}: {ex}")
    print("geom failures:", len(fails), fails[:10])
    # opening cut check: volume of first wall with openings vs without
    import ifcopenshell.util.shape as us
    w = next(w for w in f.by_type("IfcWall") if w.HasOpenings)
    s1 = ifcopenshell.geom.create_shape(st, w)
    st2 = ifcopenshell.geom.settings(); st2.set("disable-opening-subtractions", True)
    s2 = ifcopenshell.geom.create_shape(st2, w)
    print("wall", w.Name, "volume with openings", round(us.get_volume(s1.geometry),4), "without", round(us.get_volume(s2.geometry),4))
    bb = []
    for s in f.by_type("IfcSlab"):
        g = ifcopenshell.geom.create_shape(st, s).geometry
        zs = g.verts[2::3]; bb.append((s.Name, round(min(zs),3), round(max(zs),3)))
    print("slab z ranges (world):", bb)
except Exception as ex:
    print("geom error", ex)

# Structure: geometry builds, and members sit at their world Z (placement chain resolved).
try:
    import ifcopenshell.geom, ifcopenshell.util.placement as up
    sw = ifcopenshell.geom.settings(); sw.set("use-world-coords", True)
    sfail = []; zr = {}
    for cls in ("IfcColumn", "IfcBeam", "IfcFooting"):
        els = f.by_type(cls)
        for el in els:
            try:
                v = ifcopenshell.geom.create_shape(sw, el).geometry.verts
                zs = v[2::3]
                lo, hi = min(zs), max(zs)
                r = zr.setdefault(cls, [1e9, -1e9]); r[0] = min(r[0], lo); r[1] = max(r[1], hi)
                if not v: sfail.append(el.Name)
            except Exception as ex:
                sfail.append(f"{el.is_a()} {el.Name}: {ex}")
    print("structure geom failures:", len(sfail), sfail[:10])
    print("structure world Z ranges:", {k: [round(a, 3), round(b, 3)] for k, (a, b) in zr.items()})
    # column bottoms must equal the placement-chain Z of the element (base elevation)
    bad = [c.Name for c in f.by_type("IfcColumn") if abs(up.get_local_placement(c.ObjectPlacement)[2][3] - min(ifcopenshell.geom.create_shape(sw, c).geometry.verts[2::3])) > 1e-6]
    print("columns whose geometry bottom != placement Z:", len(bad))
    site = f.by_type("IfcSite")[0]
    print("site RefElevation", site.RefElevation, "footprint", bool(site.Representation))
except Exception as ex:
    print("structure geom error", ex)
