# The ideal UAE villa: master plan from bare plot to completion

**Status:** design document, version 0.1 (December 2026). **Audience:** the licensed engineer who reviews and stamps the work, the site team who build from it, and the agents and developers who extend Vastu.

**What this is.** This document sets out what a G+1+roof private villa in Abu Dhabi needs, from the empty plot to the occupancy certificate. It covers the stages, documents, approvals, inspections, sheets and requirements, and says what Vastu must model so an agent can design the villa as text and compile it into artifacts that engineers can stamp and workers can build from. The companion rule pack is [`rules/uae-ad-villa.toml`](../rules/uae-ad-villa.toml).

> **Licensed-engineer disclaimer.** Nothing in this document or in Vastu's output is a statement of code compliance. Every value here was extracted from a public document and is **unverified** until a person checks it against the source edition in force for the project. Several governing documents are not public (see 1.3). Drawings, calculations and specifications used for a permit or for construction must be prepared or reviewed, signed and stamped by an engineer licensed in the emirate, and the authority's current requirements prevail over anything written here. Vastu output carries the line *"Not for construction: requires review and stamp by a licensed engineer"*.

## Contents

1. [Scope, jurisdiction and precedence](#1-scope-jurisdiction-and-precedence)
2. [Reference villa brief](#2-reference-villa-brief)
3. [Lifecycle: 13 stages from bare plot to handover](#3-lifecycle-13-stages-from-bare-plot-to-handover)
4. [Deliverables matrix](#4-deliverables-matrix)
5. [Consolidated requirements by discipline](#5-consolidated-requirements-by-discipline)
6. [Gap analysis against Vastu](#6-gap-analysis-against-vastu)
7. [Cost and manpower module (design)](#7-cost-and-manpower-module-design)
8. [Implementation roadmap](#8-implementation-roadmap)
9. [Sources](#9-sources)

### How to read citations and status

Citations look like **[ADCDC p17 VR]**: source short name, PDF page, then clause or table. The short names are defined in [section 9](#9-sources). Requirement ids such as `AD-PL-021` or `EL-083` refer to rows of the extraction tables in `vastu-swarm/refs/uae/extract/`, which hold the paraphrased requirement, value, file, page and clause for each row.

Every value has a status:

| Status | Meaning |
|---|---|
| `cited` | One source gives the value. It is still unverified for this project until someone checks it. **`cited (RAK proxy)`, `cited (SHJ proxy)` or `cited (UAE proxy)`** marks a value cited from another emirate's document (RAK, Sharjah or Dubai), used because the Abu Dhabi document that governs is not public. |
| `conflict` | Sources give different values. Both are shown. The **stricter** value is the design value, and the text says so. |
| `practice` | General engineering practice. No UAE source was found. It is never a requirement and is clearly labelled. |

All values in the rule pack carry `status = "unverified"`. This is the engine's status, and it is separate from the document status above.

---

## 1. Scope, jurisdiction and precedence

### 1.1 Scope

- **Building type:** one detached private villa for one family, with its ancillary blocks (majlis annex, service block, electrical intake, carport). It sits on a plot in the Abu Dhabi **VR** (villa residential) base district of the Abu Dhabi Capital Development Code [ADCDC p17 VR]. The code allows one villa per plot [ADCDC p18 VR use table L-2] and forbids subdividing it into more units [ADCDC p172 601.01].
- **Plot size:** about 30 × 25 m (750 m²). VR development regulations apply to plots from 350 m² up to 10,000 m² [ADCDC p17 N-1, N-3, N-5].
- **Height:** G+1+roof, at most 18 m [ADCDC p17 VR].
- **Primary jurisdiction:** the Emirate of Abu Dhabi.
  - **Planning and permit:** DMT / ADM (Department of Municipalities and Transport, Abu Dhabi Municipality).
  - **Electricity:** ADDC, the distribution company named in the DoE Electricity Wiring Regulations.
  - **Fire:** Abu Dhabi Civil Defence.
  - **Sustainability:** Estidama, Pearl Villa Rating System.
  - **Telecom:** the telecom operator.
- **Other emirates:** Dubai (DM, Trakhees, DDA, DEWA) and RAK are noted where they differ. Sharjah values appear only as proxies.

### 1.2 Precedence

Apply the documents in this order. The more restrictive of two overlapping rules governs [ADCDC p161 501.01].

1. **Plot-specific approvals.** These are the plot's affection plan or site plan, any detailed master plan, and the community or master-developer rules. Examples of such community rules are the Al Raha Gardens regulations [ARG p1–5]. Master-plan rules override default tables [RAK26 p18 Art 4, 6.1]. That source is RAK's, but every emirate follows the same pattern.
2. **Abu Dhabi Private Villas Design and Construction Provisions.** Where it conflicts with the Capital Development Code, this document prevails [ADCDC p17 N-9]. **It is not public** (see 1.3).
3. **Abu Dhabi Capital Development Code 2022.** It covers VR use, coverage, height, setbacks, roof structures and GFA rules [ADCDC p17–18, p161–178]. Compliance with it does not remove other statutory requirements [ADCDC p17 note].
4. **Discipline regulations:**
   - DoE Electricity Wiring Regulations 2020 [DOE p27 3.1.1]. These prevail over BS 7671 where they differ.
   - Structural review checklist for villas (Tasareeh / Aldar). Its basis is ADIBC 2013, ACI 318-08 and ASCE 7-05 [ALD p1 2A].
   - Estidama PVRS mandatory credits [PVRS p12 Table 1].
   - DMT rooftop concealment manual [DMT-RF p8–13].
   - UAE Fire and Life Safety Code (Civil Defence). Its text is not in hand.
5. **Occupancy:** DMT Administrative Decision 1 of 2024 on occupancy certificates [DMT-OC p1–3].
6. **Proxies.** Where Abu Dhabi text is missing, use the RAK Building Conditions and Specifications Regulation 2026 [RAK26] and the Sharjah villa audit checklist 2023 [SHJ] for room sizes, stairs, doors and parapets. Use Dubai documents (Trakhees, DBC overview, DDA circulars) for envelope and submission formats. Every proxy is labelled `cited (... proxy)`.

Within one document, the text controls over its graphics, and "shall" is mandatory while "should/may" is permissive [ADCDC p173 602.01 C, F].

### 1.3 Key documents that are not public (or not in hand)

| Document | Why it matters | Effect on this spec |
|---|---|---|
| **Abu Dhabi Private Villas Design and Construction Provisions** (DMT) | Governs VR villas: room sizes, ceiling heights, majlis and annex rules, gates, fences, parking, stairs, privacy. It prevails over ADCDC [ADCDC p17 N-9]. | Room, stair, door, parapet and corridor values are `proxy` (RAK 2026, Sharjah). The fence, gate and majlis-on-fence rules in ADCDC are R12 text, marked `(?)` in AD-PL-069 to AD-PL-080. |
| **UAE Fire and Life Safety Code 2018**, official full text (Civil Defence) | Villa fire alarm, detector types and spacing, extinguishers, fire ratings, means of escape. | Fire values are `practice` unless a cited proxy exists. The Hassantuk connection is cited only from the Dubai DBC Part K overview [DBC-OV p16]. |
| **Full Dubai Building Code**, Part K (Villas) | Dubai villa rules. Only the overview slides are in hand [DBC-OV p4–16]. | Dubai items are given at overview level only. |
| **DEWA Regulations for Electrical Installations** and DEWA villa meter guidelines | Dubai electricity and water metering. URLs are recorded, but the files were not retrieved. | Not used. Abu Dhabi electricity follows DoE [DOE]. |
| **ADM LOD matrix, CAD/BIM template, drawing standards**, GIS as-built standard v1.7.3 | Model content and naming for ADM submissions [ADM-BIM p22 3.4; p24 4.6]. | BIM format rules in section 4 are marked "infrastructure scope, villa applicability unconfirmed". |
| **ADSSC / sewerage connection rules, telecom (e& / du) villa provisioning, ADDC metering procedures** | Drainage connection, telecom duct and entry, meter cabinet. | Marked `practice` with the authority named. Confirm through TAMM. |
| **Estidama PVRS current edition** | The PVRS in hand is v1.0 (2010) [PVRS p12]; the URL's "Version-10" most likely means v1.0. A newer edition may exist. | PVRS values are `cited` against v1.0. Check for a newer edition before verifying. |

---

## 2. Reference villa brief

### 2.1 The ideal villa in one paragraph

The villa is an Emirati family home, G+1+roof, on a 30 × 25 m plot (750 m²) with the street to the south.

- **Main villa:** 20 × 14 m footprint. It holds the formal and family living spaces, the kitchen and service rooms on the ground floor, and five bedroom suites (four upstairs, one on the ground floor for elderly parents).
- **Men's majlis:** a detached annex on the street fence with its own WC and pantry. Guests never enter the family house.
- **Service block:** on the east boundary, with the driver's room, laundry yard and gas store.
- **Front-fence utility rooms:** the electrical intake room and the waste store.
- **Carport:** shaded, for three cars.
- **Rear garden.**
- **Roof:** a screened plant zone for AC condensers, water tanks and solar water heaters, plus a shaded roof terrace.

Every room meets or exceeds the cited minimum. Where a minimum is a proxy, the target is set with margin so that the stricter Abu Dhabi rule is likely to be met too.

### 2.2 Site layout (plot 30 × 25 m, origin at the south-west plot corner, +y north)

| Element | Target | Requirement | Source | Status |
|---|---|---|---|---|
| Plot coverage (all roofed structures, incl. carport and covered porches) | about 425 m² = **57 %** (villa 280, annex 36, service block 48, intake + waste 11, carport 50) | ≤ 70 % | [ADCDC p17 VR; p178 603.06] AD-PL-010, AD-PL-011 | cited |
| Eaves or overhang excluded from coverage | ≤ 1.0 m projection | excluded if ≤ 1.0 m | [ADCDC p178 603.06 item 2] AD-PL-013 | cited |
| Villa setback, street (south) | 6.0 m (forecourt and parking) | ≥ 2.0 m | [ADCDC p17 VR] AD-PL-021 | cited |
| Villa setback, other sides | west 3.0 m, east 7.0 m, north 5.0 m | ≥ 1.5 m | [ADCDC p17 VR] AD-PL-022 | cited |
| Setback measurement | horizontal, exterior wall face to plot line; underground structures excluded | — | [ADCDC p177–178 603.04, 603.07] AD-PL-023 | cited |
| Height | top of stair head about 12.4 m above grade (FFL +0.9, G 4.0, F 3.8, head 3.2, slab and finishes 0.5) | ≤ 18 m from grade to highest point | [ADCDC p17 VR N-8] AD-PL-015, AD-PL-017 | cited |
| Storeys | G + 1 + roof | max 3 (G+1+Roof) | [ADCDC p17 VR] AD-PL-016 | cited |
| Roof structures (stair head, store) | about 20 m² = 7 % of roof | ≤ 70 % of floor below; stair towers and mechanical housing ≤ 25 % of roof; all roof structures ≤ 50 % | [ADCDC p17 VR; p175 Table 603-A] AD-PL-024, AD-PL-059, AD-PL-067 | cited |
| Roof setback (front and street) | stair head ≥ 6 m from the south roof edge | ≥ 2 m front and street; 0 m elsewhere | [ADCDC p17 VR] AD-PL-025 to AD-PL-027 | cited |
| Roof structures not habitable | stair head and store only | required | [ADCDC p174 603.01 C] AD-PL-055 | cited |
| Majlis annex (detached) | 8.0 × 4.5 m on the west half of the street fence, single storey, 4.5 m high | max 6 m high, ground only; 0 m street setback for up to 50 % of frontage; ≥ 1.5 m from buildings in the plot | [ADCDC p17 VR accessory] AD-PL-034, AD-PL-036 to AD-PL-038 | cited |
| Street-fence share of ancillary blocks | annex 8 m + intake and waste 5 m = 13 m of 30 m (43 %) | ≤ 50 % (AD accessory, and RAK proxy for service blocks) | [ADCDC p17 VR accessory; RAK26 p25 6.4(6)] AD-PL-038, RAK-057 | cited |
| Majlis windows on the street | glazing ≥ 8 % of majlis floor area, facing the street | 8 % (R12 text, VR unconfirmed) | [ADCDC p161 501.04 A6] AD-PL-079 | cited (?) |
| No other openings from fence-line blocks to the outside; roof water drains inward | required | required (R12 text) | [ADCDC p161 501.04 A7] AD-PL-080 | cited (?) |
| Service block | 4 × 12 m on the east boundary; driver's room, bath, laundry, store | 0 m setback, or 1.5 m if it has openings (RAK proxy); ≥ 1.5 m from the villa (AD accessory) | [RAK26 p20 Table 1; ADCDC p17] RAK-015, AD-PL-037 | cited (RAK proxy) / cited |
| Parking | 3 bays, 2.5 × 5.5 m each, under a shade structure | ≥ 2 bays inside the plot; bay 2.5 × 5.5 m | [RAK26 p31 6.9 C; p129 Table 55] RAK-084, RAK-085. AD has no villa stall count [ADCDC p163 501.08 A1] AD-PL-083 | cited (RAK proxy) |
| Vehicle gate | 5.5 m clear, at least 6 m from the corner | 3.00–6.10 m; ≥ 6 m from an intersection | [RAK26 p30–31 6.9 A] RAK-092, RAK-094 | cited (RAK proxy) |
| Pedestrian gate | 1.2 m | 1.00–2.00 m | [RAK26 p31 6.9 B] RAK-096 | cited (RAK proxy) |
| Entrances and ramps do not obstruct the public sidewalk | required | required | [ADCDC p163 501.08 B3] AD-PL-084 | cited |
| Fire-appliance distance to the building entrance | ≤ 15 m from the street kerb to the villa door | ≤ 15 m (canopy regulation) | [CANOPY p8 B.2] AD-PL-096 | cited |
| Boundary wall height | 2.4 m solid on neighbour sides, 2.4 m on the street | min 2.20 m, max 4 m; solid to 2.20 m on neighbour sides (R12 text, VR unconfirmed). Sharjah: solid ≥ 1.8 m, total ≤ 2.5 m | [ADCDC p161 501.04 A2–A3] AD-PL-071, AD-PL-072, AD-PL-074; [SHJ p14] GS-177 | conflict: AD (R12) min 2.20 and SHJ max 2.5. Design value 2.4 m satisfies both. |
| Street-fence base | ≥ 0.15 m above the road axis level | 0.15 m (R12 text) | [ADCDC p161 501.04 A2] AD-PL-073 | cited (?) |
| Electrical intake room | built into the front fence, height ≥ 2.0 m and not above the fence | required (R12 text) | [ADCDC p161 501.04 A4] AD-PL-075; [DOE p33–34 4.2] EL-015 to EL-023 | cited (?) |
| Waste store | 2.8 × 1.0 m for four 240 L bins, near the road, lockable, screened ≥ 1.8 m, tiled full height, water and drain | required for 1 Pearl | [PVRS p107 SM-R3] GS-058, GS-060, GS-061 | cited |
| Underground water tank, septic tank | ≥ 1.5 m from building walls (septic only if there is no sewer: ≥ 1.0 m) | RAK proxy | [RAK26 p103 Art 23(8); p173 Art 48.3] RAK-022, RAK-196 | cited (RAK proxy) |
| Ground floor level | FFL +0.90 m above the adjacent road level, per the plot level certificate | ≥ 0.90 m above external ground and road; ≤ 1.50 m above design level (RAK proxy) | [RAK26 p22 6.3(1); p148 Art 38(2)] RAK-025, RAK-026, RAK-029 | cited (RAK proxy) |
| Shaded walkways, villa entrance, patios, roof terrace | ≥ 50 % of each area shaded at 13:00 on 21 March and 21 June | required for 1 Pearl | [PVRS p46 LV-R2] GS-016, GS-017 | cited |
| Hardscape and roof reflectance | paving SRI ≥ 29; roof ≥ 75 % at SRI ≥ 78 | Dubai Trakhees only | [TRK p27 G2, G3] GS-153, GS-154 | cited (DXB); `practice` for AD |
| Landscape | min 0 % in VR; owner maintains any planting provided | — | [ADCDC p17 VR; p163 501.09] AD-PL-028, AD-PL-029 | cited |
| Building orientation | main façade to the main street per the detailed master plan | — | [ADCDC p166 501.20] AD-PL-031 | cited |
| Overlays | check heritage buffer and airport (ADAC) overlays before design | — | [ADCDC p17 N-4; p153–154; p165–166] AD-PL-008, AD-PL-009 | cited |
| Swimming pool (optional) | rear garden, ≥ 1.5 m from walls, 1.5 m non-slip deck, 1.2 m child-proof fence | RAK and SHJ proxies | [RAK26 p175 Art 49.1(3); SHJ p13–14] RAK-206, GS-176 | cited (UAE proxy) |

### 2.3 Room programme

Targets are **net clear** dimensions, measured between finished wall faces. Vastu's rule engine works the same way: it subtracts half the wall thickness from the centreline boundary. A room drawn 2.0 m wide on centrelines between 150 mm partitions measures 1.85 m net. Room minimum areas and widths are `proxy` values [RAK26 p33–34 6.12 Table 3], because the Abu Dhabi Villa Provisions are not public.

| Level | Room | Target net (L × W, m) | Target area (m²) | Minimum (area / least dimension) | Source | Status |
|---|---|---|---|---|---|---|
| G | Entrance foyer | 4.0 × 4.0 | 16.0 | none found | — | practice |
| G | Formal living / women's majlis | 6.0 × 5.0 | 30.0 | 12.0 / 3.00 | [RAK26 p33 Table 3 row 1] RAK-098 | cited (RAK proxy) |
| G | Dining | 5.0 × 4.5 | 22.5 | 12.0 / 3.00 | same | cited (UAE proxy) |
| G | Family living | 6.0 × 5.5 | 33.0 | 12.0 / 3.00 | same | cited (UAE proxy) |
| G | Main kitchen (closed) | 5.0 × 4.0 | 20.0 | 7.0 / 2.50 (open kitchen row; no closed-kitchen row) | [RAK26 p33 Table 3 row 4] RAK-101 | cited (RAK proxy) |
| G | Preparation pantry | 2.4 × 2.0 | 4.8 | 4.0 / 1.80 | [RAK26 p33 Table 3 row 5] RAK-102 | cited (RAK proxy) |
| G | Guest / parents' bedroom | 4.5 × 4.2 | 18.9 | 12.0 / 3.00 | [RAK26 p33 Table 3 row 2] RAK-099 | cited (RAK proxy) |
| G | Its bathroom (step-free) | 2.6 × 2.0 | 5.2 | 3.0 / 1.50 | [RAK26 p34 Table 3 row 7] RAK-104 | cited (RAK proxy) |
| G | Powder room (guest WC) | 1.8 × 1.4 | 2.5 | 1.8 / 1.10 | [RAK26 p34 Table 3 row 8] RAK-105 | cited (RAK proxy) |
| G | Maid's room | 3.2 × 3.0 | 9.6 | 7.0 / 2.20 | [RAK26 p33 Table 3 row 6] RAK-103 | cited (RAK proxy) |
| G | Maid's bathroom | 2.0 × 1.6 | 3.2 | 3.0 / 1.50 | [RAK26 p34 Table 3 row 7] RAK-104 | cited (RAK proxy) |
| G | Laundry (opens to the service yard) | 3.0 × 2.0 | 6.0 | none found | — | practice |
| G | Store | 2.0 × 2.0 | 4.0 | none found | — | practice |
| G | Lift shaft provision (future lift) | 1.6 × 1.6 | — | lift not mandatory in villas | [RAK26 p157 Art 42] RAK-166 | practice |
| G, F | Corridors | 1.5 wide | — | ≥ 1.20 | conflict: RAK 2026 villa clause 1.10 [RAK26 p33 6.11]; RAK 2023 villa and RAK 2026 general 1.20 [RAK23 p27 6.11; RAK26 p150 Art 39.2]. Design value **1.20** (stricter). | conflict |
| G–R | Main stair | 1.2 m clear, two flights per storey, at most 14 risers each | — | see 2.4 | — | cited (UAE proxy) |
| F | Master bedroom | 5.5 × 5.0 | 27.5 | 12.0 / 3.00 | [RAK26 p33 Table 3 row 2] | cited (RAK proxy) |
| F | Master bathroom | 3.5 × 3.0 | 10.5 | 3.0 / 1.50 | [RAK26 p34 Table 3 row 7] | cited (RAK proxy) |
| F | Master walk-in wardrobe | 3.0 × 2.5 | 7.5 | none found | — | practice |
| F | Bedrooms 2–5 (4 rooms) | 4.5 × 4.0 | 18.0 each | 12.0 / 3.00 | [RAK26 p33 Table 3 row 2] | cited (RAK proxy) |
| F | Ensuite bathrooms (4) | 2.6 × 2.0 | 5.2 each | 3.0 / 1.50 | [RAK26 p34 Table 3 row 7] | cited (RAK proxy) |
| F | Family lounge | 6.0 × 5.0 | 30.0 | 12.0 / 3.00 | [RAK26 p33 Table 3 row 1] | cited (RAK proxy) |
| F | Prayer room (optional) | 3.0 × 3.0 | 9.0 | none found | — | practice |
| R | Stair head lobby and store | 4.0 × 5.0 gross | 20 gross | not habitable; must not count as a storey | [ADCDC p174 603.01 C] AD-PL-055 | cited |
| R | Screened plant zone | condensers, 2 × 2,500 L tanks, solar water heaters | — | screen ≥ 2.0 m from the parapet, ≤ 4 m high, fully enclosing, with maintenance access | [ADCDC p175 Table 603-A; DMT-RF p8–9] AD-PL-057, AD-PL-058, GS-097, GS-099 | cited |
| R | Reserved renewables area | ≥ 15 % of roof (about 42 m²), unshaded, shown on plans | required for 1 Pearl | [PVRS p82–83 RE-R1] GS-047 | cited |
| Annex | Men's majlis | 6.0 × 4.0 | 24.0 | 12.0 / 3.00 | [RAK26 p33 Table 3 row 1] | cited (RAK proxy) |
| Annex | Majlis WC and wash | 2.0 × 1.5 | 3.0 | 1.8 / 1.10 | [RAK26 p34 Table 3 row 8] | cited (RAK proxy) |
| Annex | Majlis pantry | 2.0 × 2.0 | 4.0 | 4.0 / 1.80 | [RAK26 p33 Table 3 row 5] | cited (RAK proxy) |
| Service | Driver's room | 3.2 × 3.0 | 9.6 | 7.0 / 2.20 | [RAK26 p33 Table 3 row 6] | cited (RAK proxy) |
| Service | Driver's bathroom | 2.0 × 1.6 | 3.2 | 3.0 / 1.50 | [RAK26 p34 Table 3 row 7] | cited (RAK proxy) |
| Service | Gas cylinder cage | outside, covered, ventilated, away from the kitchen and living areas | required (RAK proxy) | [RAK26 p177 Art 50] RAK-203 | cited (RAK proxy) |
| Service | Electrical intake room | 2.0 × 2.0 net if a room is needed; below 400 A the MDB may instead be an IP65 outdoor wall unit | LV switchroom 2.0 × 2.0 for a 200–300 A main breaker; room mandatory from 400 A | [DOE p145 A12(b); p60 7.8.15 note 2; p61 7.8.17] EL-024, EL-123, EL-124 | cited |

**Approximate GFA** (practice estimate, no FAR in VR [ADCDC p17]): ground 280 + first 280 + roof 20 + annex 36 + service block 48 = **about 664 m²**. GFA counts at the exterior face of walls, includes stairs on each floor, and excludes uncovered terraces and roof equipment enclosures up to 25 % of the roof [ADCDC p176 603.02] AD-PL-041 to AD-PL-048.

### 2.4 Heights, stairs, doors, openings (design values)

| Item | Design value | Requirement | Source | Status |
|---|---|---|---|---|
| Floor-to-floor | G 4.0 m, F 3.8 m (room for ducted AC above false ceilings) | — | — | practice |
| Clear internal height, residential floor | 3.0 m to the false ceiling; ≥ 2.70 m to the structure everywhere | 2.70 min, 4.50 max | [RAK26 p24 6.3(6) Table 2] RAK-038 | cited (RAK proxy) |
| Clear height under the stair, where used | ≥ 2.30 m | 2.30 min (RAK); 2.5 / 2.2 m (SHJ) | [RAK26 p24 Table 2; SHJ p12] RAK-042, GS-171 | conflict. Design value **2.50 m** in living spaces (SHJ, stricter) and 2.30 m elsewhere. |
| Stair riser | 3.8 m / 22 risers = 0.173 m (G 4.0 m / 23 = 0.174) | ≤ 0.18 m | [RAK26 p154 41.2(2)] RAK-152 | cited (RAK proxy) |
| Stair going | 0.29 m | 0.28–0.32 m | same, RAK-153 | cited (RAK proxy) |
| 2R + G | 0.636 m | 0.60–0.65 m | same, RAK-154 | cited (RAK proxy) |
| Risers per flight | ≤ 12 (two flights of 11–12 per storey) | ≤ 14 consecutive | [RAK26 p154 41.2(2), (5)] RAK-155 | cited (RAK proxy) |
| Stair and landing width | 1.20 m clear | conflict: RAK 1.10 [RAK26 p154 41.2(1)]; SHJ 1.20 [SHJ p4, p6, p9]. Design value **1.20** (stricter). | RAK-151, GS-163 | conflict |
| Stair headroom | ≥ 2.40 m above any nosing | 2.40 min | [RAK26 p154 41.2(4)] RAK-156 | cited (RAK proxy) |
| Stair guard | 1.20 m high, gaps < 0.13 m | RAK 1.10 m, gaps ≤ 13 cm [RAK26 p156 41.4(3)]; SHJ handrails ≥ 1.2 m [SHJ p8, p10, p13]. Design value **1.20 m** (stricter). | RAK-158, GS-164 | conflict |
| Stair structure | fire resistance 2 h; structural design by a specialised company | 2 h | [RAK26 p32 6.10] RAK-149 | cited (RAK proxy) |
| Main door | 1.6 m double leaf (≥ 1.10 m clear on one leaf pair) | ≥ 1.10 m | [RAK26 p111 Table 49] RAK-110 | cited (RAK proxy) |
| Bedroom, office, kitchen doors (including maid's and driver's rooms, and the pantry as part of the kitchen) | 1.00 m | ≥ 1.00 m | [RAK26 p111 Table 49] RAK-111 | cited (RAK proxy) |
| Bathroom and WC doors | 0.90 m | ≥ 0.90 m | [RAK26 p112 Table 49] RAK-112 | cited (RAK proxy) |
| Door height | 2.40 m | ≥ 2.20 m | [RAK26 p112 29.2] RAK-113 | cited (RAK proxy) |
| Opening area, residential rooms | openable area ≥ 10 % of floor area | 10 % | [RAK26 p111 29.1(1)] RAK-115 | cited (RAK proxy) |
| Opening area, service rooms (kitchen, stair) | ≥ 5 %; bathrooms and WCs mechanically ventilated | 5 %; mechanical ventilation allowed for wet rooms | [RAK26 p111 29.1(1); p112 29.3(3)] RAK-116, RAK-120 | cited (RAK proxy) |
| Total glazing | ≤ 15 % of conditioned floor area | < 15 % (prescriptive route) | [PVRS p82 RE-R1] GS-037 | cited |
| Facade glazing | ≤ 40 % of facade | ≤ 40 % | [RAK26 p98 Art 21(3)] RAK-133 | cited (RAK proxy) |
| Window opening limiter (upper floors) | 100 mm restrictor on all first-floor windows | 10 cm | [SHJ p11] GS-168 | cited (SHJ proxy) |
| Privacy sills | ground 1.8 m and first 1.5 m where windows face neighbours; frosted bathroom glass | SHJ only | [SHJ p11] GS-169 | cited (SHJ proxy) |
| Windows near the neighbour line | none in shared walls; none within 2 m of a demising line (community precedent) | ARG only | [ARG p4 5.2 c] AD-PL-114 | cited (community) |
| Roof parapet | **1.50 m** (1.80 m where the roof is within 10 m of a neighbour wall) | conflict: AD max 2.0 m [ADCDC p175 Table 603-A]; RAK 1.00–2.00 m [RAK26 p23 6.3(5)]; SHJ min 1.20 m and privacy 1.80 m [SHJ p9]. Design range 1.20–2.00 m (strictest bounds). A 1.5 m figure label near the height diagrams (AD-PL-020, doubtful) is not used, because the code's text controls over its graphics [ADCDC p173 602.01 C] AD-PL-089, so the 2.0 m in Table 603-A governs. | AD-PL-056, RAK-035, GS-165, GS-167 | conflict |
| Roof fall to outlets | 1:60 | 1:50 to 1:70 | [RAK26 p174 Art 48.4(2)] RAK-186 | cited (RAK proxy) |
| Gutters and rainwater pipes, fall | ≥ 1:90 | ≥ 1:90 | [RAK26 p174 Art 48.4(3)] RAK-187 | cited (RAK proxy) |
| Wall thickness | external 0.20 m block plus insulation; partitions between rooms and corridors 0.20 m | ≥ 0.20 m | [RAK26 p149 Art 38(7)] RAK-176 | cited (RAK proxy) |

### 2.5 Comparison with `examples/villa` (Dar Al Yasmin)

The example now follows this brief. It was rebuilt from the earlier 18 × 14 m G+1 villa (34 rooms, `generic` pack only, 282 pass and 45 fail with both packs).

**Model.**
- **Levels:** site 0.00, service block +0.15, majlis annex +0.30, ground FFL +0.90 (4.0 m), first +4.90 (3.8 m), roof +8.70 (stair head 3.2 m). Road −0.15.
- **Footprints:** villa 20 × 14 m with setbacks south 6.0, west 3.0, east 7.0 and north 5.0 m. Men's majlis annex 9.0 × 4.5 m on the west of the street fence. Electrical intake room and waste store 5.0 × 2.6 m on the east of the street fence, so fence-line blocks take 14 of 30 m (47 %). Service block 4 × 12 m on the east boundary. Carport 8 × 5.5 m for 3 cars.
- **Rooms:** 40 rooms. Five bedroom suites: master and bedrooms 2 to 4 upstairs, and the parents' suite on the ground floor. §2.1 and the task ask for five suites; the table in §2.3 lists master plus bedrooms 2 to 5, which would make six. The example follows §2.1.
- **Room sizes and widths:** the pantry is 2.37 × 1.97 m net (4.7 m²). The maid's bathroom is 1.97 m wide net. The majlis is 6.14 × 3.90 m net.
- **Glazing:** 35 windows, 65.5 m². That is about 10.6 % of the 620 m² centreline conditioned area, under the 15 % PVRS limit (manual check). Habitable rooms have at least 10 % openings. Upper windows that face neighbours have 1.5 m sills.
- **Walls:**
  - external: 0.30 m (200 block, 60 insulation, render);
  - partitions: 0.23 m (200 block, plastered both faces);
  - boundary: 0.24 m, 2.40 m high, with strip footings that run below grade under the fence-line blocks.
- **Stairs:**
  - main stair: 24 risers of 0.167 m, going 0.29 m, two flights of 12, width 1.2 m, headroom 2.58 m;
  - roof stair: 22 risers of 0.173 m, two flights of 11, headroom 2.51 m.
- **Doors:** main door 1.8 m double. Bedroom, staff-room, kitchen and pantry doors 1.0 m. Bathroom doors 0.9 m. All doors 2.4 m high (2.2 m on the utility rooms).
- **Roof:** parapet 1.80 m and fall 1:60. The screened plant zone sits 2.15 m inside the parapet, behind louvres 2.6 m high. The 15 % renewables reserve is marked by a kerb, and a pergola shades the roof terrace.
- **Services (model elements; networks not routed):**
  - every bathroom and WC has a WC with shattaf, a basin on a vanity and a floor drain; bathrooms also have a shower;
  - kitchen sink and dishwasher; two washing machines and a utility sink in the laundry;
  - lights, switches and sockets per room (DoE minimum socket counts), data and TV outlets;
  - a smoke detector in every dry room, and heat detectors in the kitchen and laundry. Wet rooms have none, because steam causes false alarms;
  - a gas detector, a Hassantuk fire alarm panel and emergency luminaires;
  - meter and main board in the intake room, and a final board on each floor and outbuilding;
  - 16 ducted indoor units, 10 outdoor units, 9 electric water heaters and 2 solar heaters, 3 tanks and 3 pumps, and 3 manholes;
  - 57 final circuits.
- **Drawings:** 17 sheets.

**Rule-pack run** (`vastu check --world examples/villa/world.toml`): **393 pass, 0 fail, 0 not applicable**. Of these, 154 are from `generic` and 239 from `uae-ad-villa`. The 28 geometry assertions pass, and `--strict-rules` passes. All rule results are advisory; the UAE values remain `unverified`.

**Still manual or outside the engine** (see section 6):
- plot coverage and setbacks;
- glazing share;
- privacy sills;
- the plant-screen distance from the parapet;
- shaded walkways;
- the fire-appliance distance.

The contract cannot hold the following, so the example models them another way:
- **Shading and site elements:** roof screens, the carport, gates, the gas cage and fence copings are `[[structure]]` geometry.
- **Rooftop isolators:** outdoor AC units have no isolator devices, because a device must sit in a room.
- **Fire detectors:** these are on the panel loop, not on board circuits.
- **Underground tank and manholes:** these are equipment below grade with surface covers.

**Engine limits found:**
- A section cut along y = 17.3 m from x = 24 to x = 2, through the stair well and the first-floor slab opening, fails with E-DRAW-001 (degenerate wall-hatch ring). Each half of that cut draws on its own. Section B-B therefore cuts at y = 8.0 m.
- Roof plans and elevations do not draw parapets.

---

## 3. Lifecycle: 13 stages from bare plot to handover

Each stage has one table. **Activities** are listed in execution order. Entries marked *(practice)* are general engineering practice with no UAE source in hand; they are not requirements. **Hold points** are inspections that must be passed before the next activity starts. The column "Vastu model elements" names what the model must hold to produce the stage's artifacts automatically; names in *italics* do not exist yet (see section 6).

### 3.1 Stage 1: Plot and survey

| Aspect | Content |
|---|---|
| Activities | 1. Obtain the Government site plan (affection plan): owner, plot size, allocated use, sector and plot number [ADCDC p171 def. Site Plan].<br>2. Check overlay districts (heritage buffer, airport). Get ADAC approval if aviation limits apply [ADCDC p17 N-4; p153–154; p165–166] AD-PL-008, AD-PL-009.<br>3. Obtain the plot level certificate (approved design level), which is the datum for floor and drainage levels [RAK26 p22 6.3(3)] RAK-217 *(proxy; AD equivalent via TAMM, practice)*.<br>4. Commission a topographic and boundary survey by a licensed surveyor, and peg the plot corners and benchmarks *(practice)*. Dubai requires third-party survey reports with a shaded-area diagram plus CAD [DDA400 p2] SBE-028.<br>5. Natural Systems Assessment by an ecologist (≥ 2 years' experience) before design and site clearance. Map trees and assets to protect [PVRS p37 NS-R1] GS-012.<br>6. Urban Systems Assessment covering transit, utilities, solar orientation and context, with an aerial photo [PVRS p45 LV-R1] GS-014.<br>7. Geotechnical investigation: boreholes, groundwater level, lab tests, bearing capacity, foundation recommendations. The structural review requires an **approved geotechnical report**, and the design must use its bearing capacity and groundwater table [ALD p1 Submission 3–4; p2–3 2.3.2–2.3.3] GS-065, GS-078, GS-079. Borehole count and depth *(practice: at least 2–3 boreholes for a villa footprint, to below the influence depth)*.<br>8. Record existing utilities, trees and neighbouring structures. Perennial trees need approval before removal [RAK26 p144 Art 35.2(3)] RAK-181 *(proxy)*. |
| Inputs | Title deed or plot allocation, owner ID, TAMM account *(practice)*; brief from the owner. |
| Outputs | Site (affection) plan; level certificate; topographic survey (DWG + PDF, coordinates in the emirate grid); geotechnical report; NSA and USA reports with dated photos. |
| Authority / third party | DMT/ADM (site plan, level); licensed land surveyor; accredited geotechnical contractor and lab *(practice)*; ADAC (aviation) and DCT (heritage) if applicable. |
| Inspections and hold points | **H1.1:** survey pegs and benchmarks checked by the consultant before design *(practice)*. **H1.2:** geotechnical report approved before the structural design is submitted [ALD p1] GS-065. |
| Cited requirement ids | AD-PL-001 to AD-PL-009; GS-012, GS-014, GS-065, GS-078, GS-079; SBE-028 |
| Vastu model elements | *`Site`* (plot polygon, plot number, datum, level certificate, overlays); *`SurveyPoint`* / terrain TIN (the terrain crate exists for worlds, not for surveyed plots); *`Borehole`* with soil layers and groundwater level. |
| Worker artifacts | Plot corner and benchmark coordinate list; borehole location plan with coordinates; site photo log. |

### 3.2 Stage 2: Design (concept to detailed)

| Aspect | Content |
|---|---|
| Activities | 1. Form the integrated design team (architecture, structure, MEP, landscape, sustainability) and hold the inception workshop that sets the Pearl target [PVRS p24 IDP-R1] GS-002, GS-003.<br>2. **Concept (CD):** massing against coverage, setbacks, height and roof limits (section 2.2) [ADCDC p17, p175].<br>3. **Preliminary (PD):** plans, sections, elevations; structural scheme; MEP strategy; shade plan at 13:00 on the equinox and solstice [PVRS p46 LV-R2] GS-016, GS-017.<br>4. **Detailed (DD):** full drawings and specifications per discipline (section 4).<br>— Structure: analysis model (3D preferred), calculations for foundations and for vertical and horizontal elements, to ADIBC 2013, ACI 318-08 and ASCE 7-05 [ALD p1] GS-063, GS-066.<br>— Electrical: connected load per DB and diversified load in DoE format A20(e), wiring diagrams with A11 symbols [DOE p27–28 3.2.2, 3.2.7] EL-001, EL-004.<br>— Envelope: U-values and SHGC; glazing area [PVRS p82 RE-R1] GS-031 to GS-039.<br>— HVAC: ventilation per IMC 2009 ch.4 and fresh-air calculations [PVRS p47 LV-R3] GS-019 to GS-021; cooling load.<br>— Plumbing: Pearl water calculator [PVRS p66 PW-R1] GS-022.<br>— Roof: concealment of services [DMT-RF p8–10] GS-097 to GS-101.<br>5. Coordination and clash review *(practice)*; BOQ and specifications. |
| Inputs | Stage 1 outputs; owner brief; rule packs; product data. |
| Outputs | Drawing set (section 4); structural model and calculations; electrical load schedule; energy, water and ventilation calculations; specifications; BOQ; IFC model. |
| Authority / third party | Licensed consultant (architect and engineers). Structural drawings carry the consultant stamp, logo and engineer card [ALD p1 Submission 3] GS-064. |
| Inspections and hold points | **H2.1:** stage reviews at CD, PD and DD (ADM milestone codes; infrastructure scope, villa use unconfirmed) [ADM-BIM p25 5.1] SBE-015. **H2.2:** owner sign-off of DD before submission *(practice)*. |
| Cited requirement ids | GS-002 to GS-004, GS-016 to GS-047, GS-063 to GS-096, EL-001 to EL-004, SBE-002 to SBE-013 |
| Vastu model elements | `Building` (levels, walls, rooms, openings, slabs, roofs, stairs, services, sheets); *`StructuralModel`* (grid, columns, beams, slabs, foundations, loads); *`EnvelopeSpec`* (U-values per wall, roof and glazing type); `RulePack`. |
| Worker artifacts | None issued for construction at this stage. Vastu exports IFC, DXF, PDF and BOQ for review only. |

### 3.3 Stage 3: Approvals

| Aspect | Content |
|---|---|
| Activities | 1. Submit for the **ADM building permit** through the municipality / TAMM portal. Building works need the ADM permit, **ADDC** approval and **Civil Defence** approval, and no works may start before the stamped approved set exists [ARG p2 4.1] AD-PL-107. (ARG is community text; the three-authority rule matches general practice.)<br>2. **Structural review** (Tasareeh): model, calculations, stamped drawings, approved geotechnical report, consultant trade licence. The drawings carry an Emirates Steel reinforcement note (Circular 4-2022) [ALD p1] GS-063 to GS-065. Structural works need an approved structural report plus ADM-stamped drawings [ARG p4 5.3] AD-PL-109.<br>3. **ADDC electrical design approval** before construction starts, and the application for a new connection [DOE p27 3.2.1–3.2.2] EL-001, EL-002. Only licensed contractors approved by the distribution company may do electrical work [DOE p29 3.4.1] EL-005.<br>4. **Civil Defence** approval of fire and life safety (fire alarm, Hassantuk). MEP works need a licensed MEP engineer report and documents stamped by ADM and Civil Defence [ARG p5 5.4] AD-PL-110.<br>5. **Estidama Pearl Design Rating** (1 Pearl minimum: all 14 mandatory credits) [PVRS p12–13] GS-001.<br>6. Telecom and sewerage connection NOCs *(practice: operator and ADSSC; not in the sources)*.<br>7. NOCs from service providers and asset owners for any off-plot works [ADCDC p166 501.22] AD-PL-087; Transportation Impact Study with ITC NOC if required (likely waived for one villa) [ADCDC p163 501.08 A2] AD-PL-085.<br>8. Off-plot car canopy permit through TAMM, if one is wanted [CANOPY p6 A.2] AD-PL-093. |
| Inputs | Stage 2 drawing set and reports; owner and consultant documents; fees. |
| Outputs | Building permit; stamped approved drawings (architecture, structure, MEP); ADDC approval; Civil Defence approval; Pearl Design Rating; NOCs. |
| Authority / third party | ADM (DMT); ADDC; Abu Dhabi Civil Defence; Estidama (DMT); telecom operator; ADSSC; ITC; ADAC; DCT. |
| Inspections and hold points | **H3.1:** no site works before the permit and the stamped set [ARG p2 4.1] AD-PL-107. **H3.2:** no electrical construction before ADDC design approval [DOE p27 3.2.2] EL-001. |
| Cited requirement ids | AD-PL-085, AD-PL-087, AD-PL-093, AD-PL-107 to AD-PL-111; EL-001 to EL-005; GS-001, GS-063 to GS-065 |
| Vastu model elements | `Sheet` set per authority (section 4); *`Submission`* record (authority, sheets, revision, status code); rule-pack report with sources attached. |
| Worker artifacts | The approved stamped set kept on site; permit board *(practice)*. |

### 3.4 Stage 4: Site mobilisation

| Aspect | Content |
|---|---|
| Activities | 1. Site hoarding, gate, site office, welfare, signage *(practice)*.<br>2. Construction and Demolition Waste Management Plan before work starts, with monthly monitoring [PVRS p106 SM-R2] GS-056.<br>3. Erosion, sedimentation and dust control plan [TRK p26 G1] GS-152 *(DXB)*. Dust control measures and noise limits of 55 dB by day and 45 dB by night [RAK26 p144–145 Art 35.2] RAK-179, RAK-180 *(proxy)*.<br>4. Protect retained trees and ecological assets [PVRS p37 NS-R1] GS-013.<br>5. Temporary power: armoured or conduit cables, IP55 outdoors, assemblies to BS 4363 and BS EN 61439-4 [DOE p70 9.6.2] EL-143. Construction sites are tested every year [DOE p64 8.1.5].<br>6. Site fire safety: fire risk assessment, hot-work and temporary-electrical permits, housekeeping, flammables and fuel storage, extinguishers, clear escape routes [DDA667 p1] SBE-034 to SBE-040 *(Dubai circular quoting UAE FLSC; adopt as practice in AD)*.<br>7. Setting out: building grid and levels from survey control *(practice)*.<br>8. Neighbour protection; shoring beyond the plot needs neighbour consent [RAK26 p108 Art 26(8)] RAK-072 *(proxy)*. |
| Inputs | Permit; approved set; survey control; contractor method statements *(practice)*. |
| Outputs | CDWMP; dust and erosion plan; site layout plan; setting-out record. |
| Authority / third party | Contractor; consultant (supervision); ADDC (temporary supply). |
| Inspections and hold points | **H4.1:** setting-out of grid lines and levels checked by the consultant before excavation *(practice)*. **H4.2:** temporary electrical installation tested before use [DOE p63–64] EL-153. |
| Cited requirement ids | GS-013, GS-056, GS-152, EL-143, SBE-034 to SBE-041, RAK-072, RAK-179, RAK-180 |
| Vastu model elements | *`Site`* with gridlines and benchmarks; *`Phase`* and *`Task`* (mobilisation); *`TempWorks`* (hoarding, cabins, temporary power). |
| Worker artifacts | Site layout plan (laydown, cabins, gate, skip); setting-out sheet (grid coordinates in the emirate grid with offsets); permit-to-work forms. |

### 3.5 Stage 5: Substructure

| Aspect | Content |
|---|---|
| Activities | 1. Excavate to the formation level in the geotechnical report; dewater if the design groundwater level requires it [ALD p3 2.3.3] GS-079.<br>2. Compact the formation and test it (field density or plate load) *(practice)*.<br>3. Apply anti-termite treatment under the ground slab [RAK26 p144 Art 35.2(1)] RAK-178 *(proxy)*.<br>4. Blinding concrete *(practice: 50–75 mm)*.<br>5. Install the earth electrode: 15 mm steel-cored copper rod, at least 3 m deep, in a labelled 300 × 300 × 300 mm pit. Use a separate electrode at buildings more than 30 m from the intake. Keep the LPS electrodes ≥ 7 m away [DOE p46 6.4.3; p49 6.8.2] EL-060, EL-061, EL-072.<br>6. Fix footing or raft reinforcement with **75 mm cover** [ALD p2 2.1] GS-072, steel to ASTM A615 at 460 MPa (main bars) and 420 MPa (ties) [ALD p2 2.2] GS-074, GS-075.<br>7. Pour concrete with sampling for slump and cubes *(practice)*.<br>8. Neck columns and tie beams.<br>9. Waterproof below-ground concrete and run moisture protection up to 30 cm above natural ground [RAK26 p148 Art 37(3)] RAK-173 *(proxy)*; DBC villa detail extends it 1.0 m at the floor edge [DBC-INS detail 5A] SBE-058 *(DXB)*.<br>10. Lay underground drainage: separate ground-floor connection to an inspection chamber, chambers at each change of direction or gradient and at junctions, at most 15 m apart [RAK26 p171–172 Art 48.1(3), (8)–(9)] RAK-193, RAK-194 *(proxy)*.<br>11. Build the underground RC water tank, designed for soil, water and vehicle loads [RAK26 p171 Art 47(10)] RAK-191 *(proxy)*. Design the walls for earth and water pressure and crack width [ALD p6] GS-093.<br>12. Backfill in compacted layers *(practice)*.<br>13. Ground slab: PCC on insulation with a vapour barrier [DBC-INS detail 5] SBE-057 *(DXB)*. Floor U-value per section 5. |
| Inputs | Approved structural drawings; geotechnical report; setting-out. |
| Outputs | Pour records, cube results, as-built foundation levels, waterproofing records, drainage test records. |
| Authority / third party | Contractor; consultant; testing lab *(practice)*; municipality inspector where the permit requires one *(practice; inspection stages are not listed in the sources)*. |
| Inspections and hold points | **H5.1:** formation inspection *(practice)*. **H5.2:** reinforcement and cover check before every pour (covers per GS-068 to GS-072) *(hold point is practice; values cited)*. **H5.3:** waterproofing inspected before backfill *(practice)*. **H5.4:** buried soil pipes tested airtight and watertight to a 3 m water head [RAK26 p172 Art 48.1(6)] RAK-195 *(proxy)*. **H5.5:** buried earth conductors protected in ducts with marker tiles [DOE p47 6.5.4] EL-066; electrode resistance ≤ 10 Ω measured before energising [DOE p45–46 6.2.1, 6.4.1] EL-059. |
| Cited requirement ids | GS-068 to GS-080, GS-086, GS-093, GS-095, GS-096; EL-059 to EL-066; RAK-022, RAK-069, RAK-173, RAK-178, RAK-191, RAK-193 to RAK-197; SBE-057, SBE-058 |
| Vastu model elements | *`Grid`*, *`Foundation`* (isolated, strip, raft, pile), *`Column`* (neck), *`Beam`* (tie), *`RebarSet`* (bar marks, shapes), *`Excavation`*; *`DrainageNode`* with invert levels; `Equipment::WaterTank` (exists; needs underground placement and structure); *`EarthElectrode`*. |
| Worker artifacts | Foundation setting-out plan with grid offsets; excavation level sheet; **bar bending schedule** per footing (bar mark, diameter, shape code, cut length, count); pour card per element (volume, grade, cover, slump); pre-pour checklist; drainage invert-level sheet. |

### 3.6 Stage 6: Superstructure

| Aspect | Content |
|---|---|
| Activities | 1. Ground-floor columns: covers 30 mm to the main reinforcement [ALD p2 2.1] GS-071.<br>2. First-floor beams and slab: slab cover 25 mm, beam cover 30 mm [ALD p2 2.1] GS-068, GS-070. If the column f'c is below 1.4 × the slab f'c, a detail is needed [ALD p3 2.5] GS-077.<br>3. Stairs: slabs supported at floors and landings [ALD p6–7] GS-094; stair structure 2 h fire-resistant [RAK26 p32 6.10] RAK-149 *(proxy)*.<br>4. Repeat for the roof slab, stair head and parapets.<br>5. Blockwork: external walls and partitions between rooms and corridors at least 20 cm [RAK26 p149 Art 38(7)] RAK-176 *(proxy)*; lintels over openings *(practice)*.<br>6. Pipe and duct sleeves through beams only with approved preformed openings [RAK26 p172 Art 48.1(12)] RAK-197 *(proxy)*. |
| Inputs | Structural drawings; BBS; formwork design *(practice)*. |
| Outputs | Pour records, cube results, as-built levels, blockwork inspection records. |
| Authority / third party | Contractor; consultant. |
| Inspections and hold points | **H6.1:** formwork, reinforcement and cover before each pour *(practice; covers cited)*. **H6.2:** concrete cubes *(practice: 7 and 28 days)*. **H6.3:** blockwork setting-out (openings, sleeves) before building *(practice)*. |
| Cited requirement ids | GS-066 to GS-077, GS-081 to GS-092, GS-094; RAK-149, RAK-176, RAK-197 |
| Vastu model elements | *`Column`*, *`Beam`*, `Slab` (exists, without reinforcement), `Stair` (exists, architectural only), `Wall` (exists; needs a block course and lintel model), *`Lintel`*, *`Sleeve`*. |
| Worker artifacts | Column schedule and setting-out; slab reinforcement plans (top and bottom); BBS per pour; formwork layout; blockwork elevations with opening and sleeve positions; task cards per pour. |

### 3.7 Stage 7: Envelope

| Aspect | Content |
|---|---|
| Activities | 1. External wall insulation to the chosen type: cavity, thermal block, cladding, AAC or internal insulation [DBC-INS types 1–6] SBE-062 to SBE-067 *(DXB details)*. Keep insulation continuous and minimise thermal bridges [TRK p5 B2] GS-119 *(DXB)*. U-values per section 5.<br>2. Products: standard products need pre-testing certificates before installation; custom cladding is prototype-tested [PVRS p26 IDP-R2] GS-009.<br>3. Windows and doors: double glazing with SHGC per section 5 [PVRS p82] GS-038; reflective double glazing note on sections [SHJ p12] GS-172 *(proxy)*.<br>4. Roof: screed to falls (1:50 to 1:70), waterproofing, insulation, protection and tiles [RAK26 p148 Art 37(2); p174 Art 48.4(2)] RAK-171, RAK-186; build-up per [DBC-INS detail 1] SBE-056 *(DXB)*.<br>5. Waterproof wet-room floors [RAK26 p148 Art 37(1)] RAK-172 *(proxy)*.<br>6. External render and paint; sealants within VOC limits [TRK p25, p40 Table 6] GS-149, GS-150 *(DXB)*. |
| Inputs | Envelope specification; window schedule; roof details. |
| Outputs | Product certificates; envelope test report; thermography report (Dubai). |
| Authority / third party | Contractor; envelope Competent Professional [PVRS p26] GS-011. |
| Inspections and hold points | **H7.1:** insulation inspected before it is covered *(practice)*. **H7.2:** roof waterproofing flood test before the protection screed *(practice: 24–48 h)*. **H7.3:** installed envelope tested for water ingress and air tightness [PVRS p26 IDP-R2] GS-010; infiltration target ≤ 0.35 ACH [PVRS p82, p84] GS-039. **H7.4 (DXB):** thermographic survey [TRK p6] GS-120. |
| Cited requirement ids | GS-009 to GS-011, GS-031 to GS-039, GS-111 to GS-121, GS-149, GS-150; SBE-056 to SBE-068; RAK-171, RAK-172, RAK-174, RAK-186 |
| Vastu model elements | `WallType` layers (exist) plus *thermal properties per material*; `Window.glazing` (string today) to become a *`GlazingType`* (U, SHGC, VLT); `Roof` with a *layer build-up*. |
| Worker artifacts | Wall-type and roof build-up details 1:5–1:20; window schedule with glazing specification; flood-test record; facade setting-out. |

### 3.8 Stage 8: MEP first fix

| Aspect | Content |
|---|---|
| Activities | 1. **Electrical:** conduits chased at least 50 mm deep (plastic), at most two 90° bends between pull points, bend radius at least 2.5 × the diameter, all withdrawable [DOE p54–57 7.4.6, 7.4.11, 7.5.13] EL-129 to EL-131. Each final circuit in its own conduit [DOE p55] EL-113. Fire barriers at fire-separating walls [DOE p55 7.4.15] EL-132.<br>2. **Fire alarm and emergency lighting circuits:** metal conduit, MICC or PH 120 cable, segregated from mains and telecom [DOE p55–56 7.4.17, 7.5.3] EL-098, EL-099.<br>3. **ELV:** data, TV, CCTV and intercom conduits to an ELV panel *(practice)*.<br>4. **Water supply:** pipes from the tank and pumps to fixtures; external water sub-meter [PVRS p68 PW-R2] GS-030. Pipe sizes *(practice)*.<br>5. **Drainage:** branches, stacks and vents. Vent branches ≥ 5 cm and stacks ≥ 7.5 cm, terminating 1 m above the highest opening and 2 m horizontally from it [RAK26 p171 Art 48.1(5)] RAK-192 *(proxy)*. Condensate and balcony water go to the sewer, never to the street [RAK26 p174 Art 48.4(5)] RAK-188 *(proxy)*.<br>6. **HVAC:** refrigerant and condensate pipes, ducts, fresh-air ducts.<br>7. **Sub-meter provisions:** lighting, small power, AC, and any plant over 20 kW [PVRS p86 RE-R2] GS-050, GS-051. |
| Inputs | MEP drawings; circuit schedule; riser diagrams. |
| Outputs | Test records; photographs of concealed work before closing [PVRS p66 PW-R1] GS-029. |
| Authority / third party | Licensed electrical contractor [DOE p29] EL-005; ADDC (may inspect concealed work). |
| Inspections and hold points | **H8.1:** concealed conduits, buried cables and earths may be inspected by the distribution company before final inspection [DOE p65 8.2.2] EL-160. **H8.2:** water pipes pressure-tested before they are closed in *(practice: 1.5 × working pressure)*. **H8.3:** drainage tested [RAK26 p172] RAK-195 *(proxy)*. **H8.4:** refrigerant pipework pressure and vacuum test *(practice)*. |
| Cited requirement ids | EL-098, EL-099, EL-113, EL-129 to EL-133, EL-160; GS-029, GS-030, GS-050, GS-051; RAK-188, RAK-192, RAK-197 |
| Vastu model elements | `System`, `Node`, `Segment` (exist; routes and sizes); `Circuit.route` (exists); *conduit model* (diameter, bends, fill); *`Sleeve`*; *fire alarm and ELV devices*. |
| Worker artifacts | Conduit layout per room with heights; plumbing isometrics with pipe sizes and lengths; **drainage long-sections with invert levels**; sleeve schedule; first-fix checklists per room. |

### 3.9 Stage 9: Finishes

| Aspect | Content |
|---|---|
| Activities | 1. Internal plaster and screeds.<br>2. False ceilings, with access panels at AC units and valves *(practice)*.<br>3. Wall and floor tiling; the waste store is tiled full height [PVRS p107 SM-R3] GS-060.<br>4. Joinery, wardrobes, kitchen cabinets, with cupboard space for 3 waste bins [PVRS p107] GS-062.<br>5. Doors and ironmongery.<br>6. Paint within VOC limits [TRK p40 Table 6] GS-149 *(DXB)*; RAL colours from the approved guide [SHJ p10–11] GS-174 *(proxy)*.<br>7. No asbestos-containing materials and no CCA-treated timber for touched external items [PVRS p105 SM-R1] GS-054, GS-055. |
| Inputs | Finishes schedule; room data sheets *(practice)*. |
| Outputs | Material approvals; inspection records. |
| Authority / third party | Contractor; consultant. |
| Inspections and hold points | **H9.1:** surface preparation before paint and tile *(practice)*. **H9.2:** ceilings closed only after MEP first fix is tested (H8.x) *(practice)*. |
| Cited requirement ids | GS-054, GS-055, GS-060, GS-062, GS-149, GS-150, GS-174 |
| Vastu model elements | `Room.floor_finish` (exists); *wall and ceiling finishes per room*; *`Ceiling`* (false ceiling height, access panels); joinery as furniture blocks (exists, visual only). |
| Worker artifacts | Room finish sheets (floor, skirting, wall, ceiling, with quantities); tile setting-out per room; door hardware schedule. |

### 3.10 Stage 10: MEP second fix

| Aspect | Content |
|---|---|
| Activities | 1. **Accessories:** sockets BS 1363 13 A switched [DOE p51 7.1.1] EL-075, mounted at 300/450 mm or 100 mm above the worktop [DOE p51] EL-077; switches at 1.3 m [DOE p52] EL-086. Minimum sockets per room: bedroom 3 double, lounge or dining 4 double, hall 1 double, kitchen 2 double plus one per 2 m of worktop [DOE p152 A15] EL-083, EL-084.<br>2. **Wet rooms:** no sockets except a shaver unit, no wall switches inside, 30 mA RCD, IPX5 equipment, supplementary bonding. Wudu areas count as bathrooms [DOE p51–52, p68] EL-076, EL-087, EL-134 to EL-136.<br>3. **Distribution boards:** type-tested to BS EN 61439, at least 2 RCD zones per final DB, 10 % spare ways, one DB per floor, not within 2 m of water [DOE p59–61] EL-118 to EL-125; labels and load schedules [DOE p30–31] EL-046, EL-127, EL-128.<br>4. **Sanitary fixtures** at the flow rates in section 5 [PVRS p66–67; TRK p39]; solar water heating supplying ≥ 50 % of hot-water energy [PVRS p82] GS-046.<br>5. **AC units:** COP ≥ 3.4 [PVRS p82] GS-040; zero-ODP refrigerants [PVRS p87] GS-053; programmable thermostats [TRK p18 D1] GS-134 *(DXB)*. Indoor units with double-pole isolation [DOE p42] EL-033.<br>6. **Lighting:** EU energy class B or better [PVRS p82] GS-041; external lighting on daylight sensors [PVRS p82] GS-045.<br>7. **Fire alarm:** detectors, sounders, panel and Hassantuk monitoring gateway (see section 5.8; mostly *practice* for AD).<br>8. **ELV:** data outlets, TV, intercom, CCTV *(practice)*.<br>9. **EV charger:** at least one point recommended, on a dedicated radial, 30 mA RCD, outlet at 0.75–1.2 m [DOE p88–90] EL-148 to EL-152. |
| Inputs | Device layouts; schedules; approved products. |
| Outputs | Installed-product data sheets and photos [PVRS p66] GS-029. |
| Authority / third party | Licensed electrical contractor; fire alarm contractor approved by Civil Defence *(practice)*. |
| Inspections and hold points | **H10.1:** device positions and heights checked against layouts *(practice)*. **H10.2:** DB labelling and schedules complete before energising [DOE p30–31] EL-127. |
| Cited requirement ids | EL-033, EL-034, EL-046, EL-075 to EL-095, EL-118 to EL-128, EL-134 to EL-140, EL-148 to EL-152; GS-023 to GS-029, GS-040 to GS-046, GS-053, GS-133 to GS-137 |
| Vastu model elements | `Device`, `Fixture`, `Equipment`, `Circuit` (exist); *fire alarm and ELV device kinds*; *`DeviceKind::Socket` heights checked by rule*; *fixture flow rate*. |
| Worker artifacts | Device schedule per room (type, height, circuit); DB schedules; fixture schedule with model and flow rate; second-fix checklists. |

### 3.11 Stage 11: External works

| Aspect | Content |
|---|---|
| Activities | 1. Boundary walls and gates (section 2.2).<br>2. Electrical intake and meter room on the fence [ADCDC p161 501.04 A4] AD-PL-075 *(R12 text)*; intake design per [DOE p33–34 4.2] EL-015 to EL-023.<br>3. External drainage, manholes and the sewer connection *(practice: ADSSC)*. Stormwater stays within the plot unless an approved connection exists [RAK26 p148–149 Art 38(3)] RAK-185 *(proxy)*.<br>4. Paving with SRI ≥ 29 or 50 % open grid [TRK p27 G2] GS-153 *(DXB)*; owner paves from the plot to the street with dropped kerbs [RAK26 p135–136 Art 33] RAK-211 *(proxy)*.<br>5. Carport shade structure; any off-plot canopy per DMT 2023 (Teflon or UPVC cover, no corrugated sheet, clear height 2.5–4.5 m, ≤ 1 per 10 m of frontage) [CANOPY p8–13] AD-PL-091 to AD-PL-106.<br>6. Landscape and irrigation: drip irrigation with sensors [TRK p22 E3] GS-145 *(DXB)*; external water sub-meter [PVRS p68] GS-030.<br>7. External lighting: single-phase, RCD-protected, IP55 cut-outs [DOE p72 9.8] EL-141.<br>8. Pool (optional): all circuits 30 mA RCD, SELV underwater lighting at 12 V AC [DOE p68–69 9.4] EL-137 to EL-139.<br>9. Off-plot external works to the listed AD manuals, with NOCs; restore the area afterwards [ADCDC p166 501.22] AD-PL-086, AD-PL-087. |
| Inputs | Landscape, external works and utility drawings; NOCs. |
| Outputs | As-built external services; utility connection records. |
| Authority / third party | ADDC (connection); ADSSC *(practice)*; telecom operator *(practice)*; DMT (canopy, off-plot works). |
| Inspections and hold points | **H11.1:** external drainage CCTV or water test before backfill *(practice)*. **H11.2:** off-plot works inspected by the asset owner *(practice)*. |
| Cited requirement ids | AD-PL-069 to AD-PL-080, AD-PL-086, AD-PL-087, AD-PL-091 to AD-PL-106; EL-015 to EL-023, EL-137 to EL-142; GS-030, GS-145, GS-146, GS-153; RAK-185, RAK-211 |
| Vastu model elements | *`Site`* (hardscape, softscape, gates, fences as typed elements); *external `System` networks to the plot boundary*; *`Manhole`* with cover and invert levels (an `EquipmentKind::Manhole` stub exists). |
| Worker artifacts | External works setting-out (paving levels and falls); manhole schedule (cover level, invert, depth, size); irrigation layout; fence and gate elevations. |

### 3.12 Stage 12: Testing and commissioning

| Aspect | Content |
|---|---|
| Activities | 1. **Electrical tests** by the licensed contractor before energising. Before supply: earth and bonding continuity, ring continuity, polarity, insulation (500 V DC, ≥ 0.5 MΩ), electrode resistance (≤ 10 Ω). After supply: Ze, polarity, Zs, prospective fault current, RCD times (200 ms at IΔn, 40 ms at 5 IΔn), switches [DOE p63, p170–172] EL-153 to EL-158; EL-036, EL-059.<br>2. **Utility inspection:** earth resistance at the MET, labelling, cable sizing, voltage drop (≤ 4 %), fire barriers, isolation; a ≥ 10 % sample [DOE p64–65 8.2] EL-159, EL-160; EL-100.<br>3. **Systems commissioning** by a Competent Professional (≥ 2 years, independent): HVAC, hot water, renewables, pool water treatment, stormwater [PVRS p26–27 IDP-R2] GS-006, GS-007. Dubai adds ASHRAE-guideline commissioning and lighting levels [TRK p14] GS-131.<br>4. **Envelope:** water ingress and air tightness [PVRS p26] GS-010.<br>5. **Plumbing:** pressure test, flushing and disinfection, tank cleaning *(practice)*.<br>6. **Fire alarm:** cause-and-effect test, Hassantuk signal test, Civil Defence inspection *(practice)*.<br>7. **Solar PV** (if fitted): DC tests to BS EN 62446 and utility test before energising [DOE p74, p77] EL-144. **EV charger:** contractor test before energising [DOE p91 13.7.1]. |
| Inputs | Installed systems; test procedures; calibrated instruments *(practice)*. |
| Outputs | Test reports (DoE forms A20(b)–(d)); commissioning report; envelope test report. |
| Authority / third party | Licensed contractor; ADDC; Competent Professional; Civil Defence. |
| Inspections and hold points | **H12.1:** the utility verifies and seals the connection point and metering [DOE p35 4.3.1] EL-025. **H12.2:** Civil Defence final inspection *(practice)*. |
| Cited requirement ids | EL-025, EL-036, EL-059, EL-100, EL-144, EL-153 to EL-160; GS-006, GS-007, GS-010, GS-120, GS-121, GS-131 |
| Vastu model elements | *`TestRecord`* (element, test, value, limit, date, witness) linked to model elements; circuit data for Zs and voltage-drop limits (`Circuit` exists). |
| Worker artifacts | Test sheets pre-filled from the model (circuit list with maximum Zs for each MCB rating from [DOE p115 A5(h)] EL-048); commissioning checklists per system. |

### 3.13 Stage 13: Completion and handover

| Aspect | Content |
|---|---|
| Activities | 1. **Electrical Installation Certificate** signed by the licensed contractor and designer, with test reports: two originals (owner and utility) plus a copy at the MDB [DOE p65 8.3] EL-161.<br>2. **Building completion certificate** from ADM *(practice: the procedure is not in the sources; RAK withholds completion until external paving is done [RAK26 p136 Art 33(7)] RAK-218 proxy)*.<br>3. **Civil Defence completion approval and Hassantuk connection** *(practice; DBC Part K requires Hassantuk in Dubai [DBC-OV p16] SBE-052)*.<br>4. **Initial Occupancy Certificate** issued to the contractor once all MEP, electrical and firefighting works are installed and tested (valid up to 10 years) [DMT-OC p1–2 Art 1(1)] GS-108.<br>5. **Occupancy Certificate** obtained by the owner before anyone occupies the villa (valid up to 5 years) [DMT-OC p2 Art 1(2)] GS-107. Tenancy authentication also needs Civil Defence approval and safe gas fittings [DMT-OC p3] GS-110.<br>6. **Utility connections** energised and water connected; meters sealed [DOE p35] EL-025.<br>7. **As-built documents:** as-built drawings; as-built site plan in context [PVRS p45] GS-015; as-built model in native format plus IFC with a QA checklist [ADM-BIM p23–24 4.5] SBE-019 *(infrastructure scope (?))*.<br>8. **Occupant handbook:** systems, commissioning certificates, O&M, isolation points [PVRS p26] GS-008; Pearl Construction Rating [PVRS p13] GS-001.<br>9. **Maintenance schedule:** electrical periodic inspection every 3 years [DOE p64 8.1.5] EL-162; tank cleaning every 6 months [RAK26 p170 Art 47] RAK-190 *(proxy)*; warranties and asset data [ADM-BIM p19–20 2.5] SBE-021. |
| Inputs | All test and commissioning records; snag list closed *(practice)*. |
| Outputs | Completion certificate; Civil Defence certificate; Initial Occupancy and Occupancy Certificates; EIC; as-built set; handbook; Pearl Construction Rating. |
| Authority / third party | ADM/DMT; Civil Defence; ADDC; Estidama. |
| Inspections and hold points | **H13.1:** snagging inspection and defects list closed before handover *(practice)*. **H13.2:** no occupation before the Occupancy Certificate [DMT-OC p2] GS-107. |
| Cited requirement ids | EL-025, EL-161, EL-162; GS-001, GS-008, GS-015, GS-106 to GS-110; SBE-019 to SBE-021; RAK-190, RAK-218 |
| Vastu model elements | *As-built revision* of the model (the same `Building` with an as-built flag and recorded deviations); *`TestRecord`*, *`Certificate`* records; asset data on `Equipment` (manufacturer, warranty). |
| Worker artifacts | Snag list per room; O&M index; isolation-point plan (valves, breakers, gas) generated from the model. |

---

## 4. Deliverables matrix

### 4.1 Format rules

| Rule | Value | Source | Status |
|---|---|---|---|
| Sheet size | **A1** | [DDA400 p1] SBE-022 (Dubai). Sharjah uses **A2** grayscale [SHJ p1] GS-158. | conflict between emirates. **Abu Dhabi: A1 by practice**; confirm with ADM. |
| Colour | Monochrome, except perspectives and shaded area diagrams | [DDA400 p1] SBE-024 (Dubai) | cited (DXB); practice for AD |
| File per sheet | One DWF per sheet; combined files rejected | [DDA400 p1–2] SBE-023; [DM-DB p76–80] SBE-031 (Dubai) | cited (DXB) |
| Sheet naming | Discipline prefix, e.g. `A-00-xxx` | [DDA400 p1] SBE-026 (Dubai; full standard not in hand) | cited (DXB) |
| Revisions | Clouds; issue "As Approved" and "As Proposed" sets | [DDA400 p1–2] SBE-027 | cited (DXB) |
| Stamp space | 8 × 10 cm free for the municipal stamp | [SHJ p1] GS-158 | cited (SHJ proxy) |
| Scales | Site plan 1:100 or 1:200; plans, elevations, sections 1:100 or 1:50; stair 1:20; openings 1:5–1:50 | [SHJ p1] GS-157 | cited (SHJ proxy) |
| Structural submission | 3D analysis model, PDF calculations, DWF drawings stamped by the consultant | [ALD p1] GS-063, GS-064 | cited (AD) |
| BIM | Native model plus IFC (ISO 16739-1); 2D drawings extracted as PDF + DWG; geo-referenced; CSI Uniformat II classification; ≤ 150 MB per file; CD/PD/DD milestone codes | [ADM-BIM p21–25] SBE-006 to SBE-011, SBE-015 | cited, but scoped to ADM infrastructure projects; villa applicability unconfirmed (?) |
| Electrical symbols | DoE Appendix A11 standard symbols | [DOE p27 3.2.2; p142–143] EL-001 | cited |

Vastu sheet numbering (below) follows the `<discipline>-<series><nn>` pattern already used by `examples/villa` (`A-101`). It maps one-to-one onto the Dubai `A-00-xxx` style if an authority asks.

### 4.2 Sheet list

Status of each sheet in Vastu today: **built** (generated now), **partial** (the model has the data but there is no sheet), or **new** (needs model additions from section 6).

| Sheet | Title | Scale | Receives | Vastu today |
|---|---|---|---|---|
| **General** | | | | |
| G-000 | Cover, drawing index, project data, rule-pack and unverified-rules note | — | all | partial |
| G-001 | General notes, legends, abbreviations, DoE symbol legend | — | all | new |
| G-002 | Code analysis: coverage, GFA, height, setbacks, roof structures, parking (section 2.2 table) | — | ADM | new |
| **Site and civil** | | | | |
| C-100 | Survey and existing conditions (topography, boreholes, trees, utilities) | 1:200 | ADM | new |
| A-100 | Site plan / setting-layout: plot dimensions, setbacks, levels, gates, parking, annexes, north arrow | 1:200 | ADM, Civil Defence | built (needs plot, setbacks, levels) |
| C-101 | Setting-out plan (grid coordinates, benchmarks) | 1:200 | contractor | new |
| C-102 | Grading and levels, external drainage and stormwater | 1:200 | ADM, ADSSC | new |
| C-103 | External utilities: water, sewer, power, telecom entries; manhole schedule | 1:200 | ADDC, ADSSC, telecom | new |
| C-501 | External works details (paving, kerbs, gates, fence) | 1:20 | ADM | new |
| **Architecture** | | | | |
| A-101 / A-102 / A-103 | Ground, first and roof plans (roof: screens, tanks, renewables reserve, falls) | 1:100 | ADM | built |
| A-104 | Majlis annex and service block plans, sections, elevations | 1:100 | ADM | new |
| A-201 / A-202 | Sections (through the stair; through the wet core) | 1:100 | ADM | A-201 built; A-202 new |
| A-301 to A-304 | Elevations (S, N, E, W) with RAL codes | 1:100 | ADM | built |
| A-401 | Stair details (risers, going, guard) | 1:20 | ADM, Civil Defence | new |
| A-402 | Wall-type and roof build-up details (insulation, waterproofing) | 1:10 | ADM, Estidama | new |
| A-403 | Boundary wall plan, section, elevations | 1:50 | ADM | new |
| A-404 | Wet-room enlarged plans and interior elevations | 1:50 | contractor | new |
| A-501 | Shade plan (13:00 equinox and solstice) | 1:200 | Estidama | new |
| A-601 / A-602 / A-603 | Room, door and window schedules | — | ADM | built |
| A-604 | Finishes schedule | — | contractor | new |
| **Structure** | | | | |
| S-001 | General notes: codes, f'c, exposure, covers, steel grades, Emirates Steel note, loads | — | ADM (Tasareeh) | new |
| S-101 | Foundation plan and grid | 1:100 | ADM | new |
| S-102 | Foundation details and sections | 1:20 | ADM | new |
| S-103 | Column layout and schedule | 1:100 | ADM | new |
| S-201 / S-202 / S-203 | Ground, first and roof slab and beam layouts (top and bottom reinforcement) | 1:100 | ADM | new |
| S-301 | Beam details and schedules | 1:20 | ADM | new |
| S-401 | Stair, water tank, parapet and canopy details | 1:20 | ADM | new |
| S-901 | Bar bending schedules | — | contractor | new |
| **Plumbing and drainage** | | | | |
| P-101 / P-102 / P-103 | Water supply plans per level | 1:100 | ADM | new |
| P-201 / P-202 / P-203 | Drainage plans per level (with vents) | 1:100 | ADM, ADSSC | new |
| P-301 | Water riser and schematic (tanks, pumps, solar HW, sub-meter) | — | ADM, Estidama | new |
| P-302 | Drainage riser and stack schematic | — | ADM | new |
| P-401 | Fixture schedule with flow rates and water calculator summary | — | Estidama | partial (fixtures exist) |
| **Electrical** | | | | |
| E-001 | Load schedule (connected and diversified, A20(e)) | — | ADDC | new |
| E-101 / E-102 / E-103 | Lighting layouts per level | 1:100 | ADDC | new |
| E-201 / E-202 / E-203 | Power layouts per level | 1:100 | ADDC | partial (devices exist) |
| E-301 | Single-line diagram (MDB, SMDBs, sub-meters, EV, PV) | — | ADDC | new (`SheetView::SingleLine` exists in the contract) |
| E-302 | DB schedules | — | ADDC | partial (`ScheduleOf::Circuits`) |
| E-401 | Earthing and lightning protection | 1:100 | ADDC | new |
| E-402 | Intake room layout | 1:50 | ADDC | new |
| **ELV** | | | | |
| T-101 / T-102 | Data, TV, telephone, intercom, CCTV, access control layouts | 1:100 | telecom operator | new |
| T-301 | ELV riser and rack schematic | — | telecom operator | new |
| **Fire alarm** | | | | |
| F-101 / F-102 / F-103 | Fire alarm device layouts (detectors, call points, sounders, panel) | 1:100 | Civil Defence | new |
| F-301 | Fire alarm riser, cause and effect, Hassantuk interface | — | Civil Defence | new |
| **HVAC** | | | | |
| M-101 / M-102 / M-103 | HVAC layouts (indoor units, ducts, fresh air, extract) | 1:100 | ADM, Estidama | new |
| M-104 | Roof plant layout with screening | 1:100 | ADM | new |
| M-301 | Refrigerant and condensate schematic; AC equipment schedule (COP, refrigerant) | — | Estidama | partial (equipment exists) |
| **Landscape** | | | | |
| L-101 | Landscape plan (hard and soft, shading, SRI) | 1:200 | ADM, Estidama | new |
| L-102 | Irrigation layout | 1:200 | ADM | new |
| **Documents** | | | | |
| SPEC | Specifications by trade (CSI or NRM sections) | — | contractor | new |
| BOQ | Bill of quantities (CSV / XLSX) | — | owner, contractor | built (architecture only) |
| CALC | Structural, electrical, HVAC load, water, energy, ventilation calculations | — | ADM, ADDC, Estidama | new |
| RULES | Rule-pack report with sources and status | — | engineer | built (`vastu check --json`) |
| IFC | IFC4 model | — | ADM (if requested) | built |

---

## 5. Consolidated requirements by discipline

Columns: **design value** (what the reference villa uses), **unit**, **status** (section "How to read"), **sources** (with extract ids). Where sources conflict, both values appear and the stricter is the design value. "AD" means Abu Dhabi, "DXB" Dubai (Trakhees or DM), "RAK" Ras Al Khaimah, "SHJ" Sharjah.

### 5.1 Planning (Abu Dhabi VR)

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Use: one single-family villa per plot; no mixed use; no subdivision | 1 | villa | cited | [ADCDC p18 L-2; p183 L-3; p172 601.01] AD-PL-002, AD-PL-003, AD-PL-040 |
| Maximum plot coverage (incl. garages, carports, covered balconies and porches) | 70 (design 57) | % | cited | [ADCDC p17; p178 603.06] AD-PL-010, AD-PL-011 |
| Maximum FAR | none set for VR | — | cited | [ADCDC p17] AD-PL-014 |
| Maximum height (grade to highest point) | 18 (design about 12.4) | m | cited | [ADCDC p17 N-8] AD-PL-015, AD-PL-017 |
| Height bonus note (+1 m per 8 m of side, max +6 m) | not used | m | cited (?) unclear scope | [ADCDC p17 N-2] AD-PL-018 |
| Storeys | G+1+Roof | — | cited | [ADCDC p17] AD-PL-016 |
| Villa setback: street / other sides | ≥ 2.0 / ≥ 1.5 | m | cited | [ADCDC p17] AD-PL-021, AD-PL-022 |
| Roof floor coverage | ≤ 70 % of floor below | % | cited | [ADCDC p17] AD-PL-024 |
| Roof setback: front / street / others | 2 / 2 / 0 | m | cited | [ADCDC p17] AD-PL-025 to AD-PL-027 |
| Detached accessory: height majlis / service block; storeys | 6 / 6; G only | m | cited | [ADCDC p17] AD-PL-034 to AD-PL-036 |
| Accessory setbacks: from buildings / street (≤ 50 % frontage) / others | 1.5 / 0 / 0 | m | cited | [ADCDC p17] AD-PL-037 to AD-PL-039 |
| GFA counting threshold (average floor-to-ceiling height) | 2.10 | m | cited | [ADCDC p171, p176] AD-PL-041 |
| Basement: parking or services only; within the plot; not a storey | — | — | cited | [ADCDC p166 501.18; p174 603.01 D] AD-PL-051 to AD-PL-053 |
| Projections into setbacks | ADCDC table 501-C does not apply to VR; follow the Villa Provisions (not public) | — | cited | [ADCDC p163 501.10] AD-PL-030 |
| Parking | AD: per the concerned authority (no villa count). Design: 3 bays (RAK proxy ≥ 2) | bays | cited (RAK proxy) | [ADCDC p163] AD-PL-083; [RAK26 p31] RAK-084 |
| Boundary fence: height, solid part | 2.20–4.0 (R12 text); design 2.4 | m | cited (?) | [ADCDC p161 501.04] AD-PL-069 to AD-PL-074 |
| Off-plot car canopy footprint (if one is built) | **3 × 3** per canopy | m | conflict: body text 3 × 6 m [CANOPY p10 B.3 i]; Table 1 3 × 3 m [CANOPY p13 Table 1 3.2]. Stricter 3 × 3 used. | AD-PL-101 |
| Off-plot canopies: number; clearance | ≤ 1 per 10 m of frontage, max 4; 2.5 m low point, 4.5 m high point | count, m | cited | [CANOPY p10–13] AD-PL-099, AD-PL-100 |

### 5.2 Architecture

Room sizes, heights, stairs, doors and openings are listed in full in sections 2.3 and 2.4. They are all `proxy` or `conflict`, taken from [RAK26] and [SHJ], because the Abu Dhabi Villa Provisions are not public. Items not covered there:

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Minimum programme: living room, ≥ 2 bedrooms, services; one family suite per floor | 5 suites | — | cited (RAK proxy) | [RAK26 p19 6.1] RAK-007 |
| Room depth over 3 × width needs cross ventilation | ≤ 3 | ratio | cited (RAK proxy) | [RAK26 p112 29.3(1)] RAK-119 |
| Windows fitted with an AC unit do not count as ventilation | — | — | cited (RAK proxy) | [RAK26 p113 29.3(7)] RAK-123 |
| No window-type or facade-mounted AC; AC on roof, not visible | — | — | cited (RAK proxy) | [RAK26 p100, p149] RAK-136 |
| Laundry drying hidden from view; dishes and equipment screened | — | — | cited (RAK proxy) | [RAK26 p169 Art 45] RAK-202 |
| No fixed bars on upper-floor windows unless easily openable | — | — | cited (RAK proxy) | [RAK26 p147 Art 36(8)] RAK-164 |
| Natural and mechanical ventilation per IMC 2009 ch.4 or the local code, whichever is stricter | — | — | cited | [PVRS p47 LV-R3] GS-019 |
| Facade harmonised with street and fence; follow DMT manuals | — | — | cited | [ADCDC p166 501.17] AD-PL-032 |
| Accessibility: private villas not specifically required. Design: step-free ground-floor suite, ramp ≤ 1:12, 1.20 m wide (proxy) | 1:12 | ratio | cited (RAK proxy) | [RAK26 p136–142 Art 34] RAK-167, RAK-168 |

### 5.3 Structure

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Design codes (AD structural review basis) | ADIBC 2013, ACI 318-08, ASCE 7-05 | — | cited | [ALD p1 2A] GS-066 |
| Dubai villa basis (for comparison) | DBC Part K; seismic per ASCE 7-16 cl. 11.1.2, unlikely to govern | — | cited (DXB) | [DBC-OV p12, p16] SBE-047, SBE-054 |
| f'c and Ec defined for each element; fr = 0.62 √f'c | — | MPa | cited | [ALD p2 2.1] GS-067 |
| Concrete grade | C35 superstructure, C40 with sulphate-resisting cement below ground | MPa | practice (exposure class and cement must be stated on the drawings [ALD p3 2.4] GS-076) | — |
| Cover: slabs / walls / beams / columns / foundations | 25 / 30 / 30 / 30 / 75 | mm | cited (raise where the fire rating needs more [ALD p2] GS-073) | [ALD p2 2.1] GS-068 to GS-072 |
| Steel yield: main bars / ties | 460 / 420 (ASTM A615); Emirates Steel note on drawings | MPa | cited | [ALD p2 2.2; p1] GS-074, GS-075, GS-064 |
| Column or wall f'c < 1.4 × slab f'c needs a detail | 1.4 | ratio | cited | [ALD p3 2.5] GS-077 |
| Live load: accessible roof / corridors / inaccessible RC roof / inaccessible steel roof | 2.00 / 4.80 / 1.00 / 0.60 | kN/m² | cited | [ALD p3 Loads B] GS-081 to GS-084 |
| Live load, residential rooms | 2.0 | kN/m² | practice (ASCE 7 residential value; not in sources) | — |
| Wind, dead loads | ADIBC 2013 s1609 / ASCE 7-05 ch.6; ADIBC s1606 densities | — | cited | [ALD p3–4] GS-085 |
| Earth, groundwater, uplift | design for them where applicable | — | cited | [ALD p4] GS-086 |
| Thermal load | only if the building is longer than 60 m | m | cited | [ALD p4] GS-087 |
| Load combinations | ULS U1–U7 (f1 = 0.5); SLS S1–S8 | — | cited | [ALD p5] GS-088, GS-089 |
| Factor of safety against overturning and sliding | ≥ 1.50 | — | cited | [ALD p5] GS-090 |
| Soil stress ≤ bearing capacity in the approved geotechnical report; same groundwater level | — | — | cited | [ALD p2–3 2.3.2, 2.3.3] GS-078, GS-079 |
| Piles: capacity and stiffness per the report | — | — | cited | [ALD p2, p8] GS-080, GS-096 |
| Member checks: minimum thickness, minimum steel, deflection, punching, torsion, slenderness; crack width (ACI 224R) for tanks, basements, rafts | — | — | cited | [ALD p6–7] GS-091 to GS-095 |
| Stair structure fire resistance | 2 | h | cited (RAK proxy) | [RAK26 p32 6.10] RAK-149 |
| Underground tank: RC, designed for soil, water and vehicle loads | — | — | cited (RAK proxy) | [RAK26 p171 Art 47(10)] RAK-191 |
| Basement waterproofing (if a basement is built) | approved method plus drainage | — | cited (RAK proxy) | [RAK26 p27, p108] RAK-069 |
| Structural submission | 3D model, PDF calculations, stamped DWF drawings, approved geotechnical report, consultant licence | — | cited | [ALD p1] GS-063 to GS-065 |
| Canopy steel: rust-protected, durable, fireproof | — | — | cited | [CANOPY p10 B.3 ii] AD-PL-104 |
| Foundation or pile earth electrode only with approval and structural engineer consent | — | — | cited | [DOE p46 6.4.8] EL-065 |

### 5.4 Envelope and green building (PVRS against Trakhees)

PVRS is the Abu Dhabi Estidama Pearl Villa Rating System, v1.0 (2010) in hand. Trakhees covers Dubai Trakhees areas only. The prompt asks for the stricter value where they differ, so the design value below is the stricter of the two, **even though Trakhees does not apply in Abu Dhabi**. PVRS prints U-values in "W/mK"; this is almost certainly W/m²K (?) [PVRS p82].

| Requirement | PVRS (AD) | Trakhees (DXB) | Design value | Unit | Status | Sources |
|---|---|---|---|---|---|---|
| U-value, external wall | 0.32 | 0.28 | **0.28** | W/m²K | conflict | [PVRS p82 RE-R1] GS-033; [TRK p32 Table 1] GS-111 |
| U-value, roof | 0.14 | 0.2555 | **0.14** | W/m²K | conflict | GS-032; GS-112 |
| U-value, floor | 0.15 | 0.57 | **0.15** | W/m²K | conflict | GS-035; GS-113 |
| U-value, glazing | 2.2 | 2.1 (WWR < 30 %); 1.9 (WWR > 30 %) | **2.1** (keep WWR < 30 %) | W/m²K | conflict | GS-031; GS-114, GS-115 |
| SHGC, glazing | 0.4 | 0.252 (WWR < 30 %) | **0.25** | — | conflict | GS-038; GS-114 |
| Visible light transmittance | — | ≥ 25 % (WWR < 30 %) | ≥ 25 % | % | cited (DXB) | GS-114 |
| Skylights | — | U 1.9, SHGC 0.174, VLT ≥ 40 % | as DXB if skylights are used | — | cited (DXB) | GS-116 |
| Basement wall / crawl-space wall U | 0.28 / 0.36 | — | 0.28 / 0.36 | W/m²K | cited | GS-034, GS-036 |
| Glazing area | < 15 % of conditioned floor area | — | < 15 % | % | cited | GS-037 |
| Infiltration | ≤ 0.35 ACH (calculated) | blower door ≤ 10 m³/h·m² at 50 Pa (voluntary) | both: design 0.35 ACH and test to ≤ 10 m³/h·m² | — | cited (different metrics) | GS-039; GS-121 |
| Envelope test | water ingress and air tightness by a Competent Professional | thermography (mandatory) | both | — | cited | GS-010; GS-120 |
| Insulation continuity and thermal bridges | — | mandatory | continuous insulation | — | cited (DXB) | GS-119 |
| Roof reflectance | — | ≥ 75 % of roof at SRI ≥ 78 (low slope) | SRI ≥ 78 on ≥ 75 % of roof | SRI | cited (DXB) | GS-154 |
| AC efficiency | seasonal COP ≥ 3.4 | EER ≥ 11.8 (units < 5.4 TR; cassette 11.5) | **EER 11.8 (about COP 3.46)** | — | conflict (different metrics, rated against seasonal; compare with care) | GS-040; GS-124, GS-125 |
| Fan power | ≤ 2.8 | — | ≤ 2.8 | W/(L/s) | cited | GS-043 |
| Lighting power density | ASHRAE 90.1 section 9 | whole villa ≤ 0.7 W/ft² (about 7.5 W/m²); corridor 0.5; toilet 0.5 | ≤ 7.5 W/m² overall | W/m² | conflict, stricter DXB | GS-042; GS-126 |
| Lamps | EU class B or better | LED/CFL/induction only | LED only | — | cited | GS-041; GS-133 |
| External lighting control | daylight sensors | photocell, motion or timer | daylight sensor plus timer | — | cited | GS-045; GS-135 |
| Renewable hot water | ≥ 50 % of annual hot-water energy | solar water heating mandatory, electric backup | solar thermal, ≥ 50 % | % | cited | GS-046; GS-128 |
| Roof reserved for future renewables | 15 % of roof, unshaded | — | 15 % | % | cited | GS-047 |
| Sub-metering | lighting, small power, AC; plant over 20 kW separately; external water | ≥ 90 % of incoming electricity metered | both | — | cited | GS-050, GS-051, GS-030; GS-130 |
| Refrigerants | ODP = 0 | ODP = 0; no CFC | ODP = 0 (R410A, R32) | — | cited | GS-053; GS-151 |
| Construction waste diverted | ≥ 30 % | — | ≥ 30 % | % | cited | GS-057 |
| Waste store; kitchen bins | 4 × 240 L, 2.8 × 1.0 m; 3-compartment kitchen bin | 3-compartment bin | both | — | cited | GS-058 to GS-062; GS-155 |
| Prohibited materials | no asbestos; no CCA timber in touched external items | — | — | — | cited | GS-054, GS-055 |
| VOC limits (paints, adhesives, sealants) | — | e.g. interior flat paint 50 g/L | DXB limits | g/L | cited (DXB) | GS-149, GS-150 |
| Wall build-up options (Dubai villa insulation sheets) | — | types 1–6: cavity, thermal block, cladding, AAC, internal insulation, uninsulated frame with better glazing | type 2 (25 cm thermal block + 5 cm insulation at the frame) | cm | cited (DXB) | SBE-062 to SBE-067 |
| External walls 20 cm thermal block; reflective double glazing | — | — | as stated | cm | cited (SHJ proxy) | [SHJ p12] GS-172 |

### 5.5 Plumbing and water

PVRS fixture values are **baselines** for the whole-villa water calculator: the design must not exceed the baseline consumption, and recycled water does not count [PVRS p66 PW-R1] GS-022. Trakhees values are per-fixture maximums (DXB).

| Requirement | PVRS baseline (AD) | Trakhees max (DXB) | Design value | Unit | Status | Sources |
|---|---|---|---|---|---|---|
| Basin tap | 6 @ 417.7 kPa | 6.0 @ 413.7 kPa | 6.0 | L/min | cited (agree) | GS-023; GS-141 |
| Shower | 9.5 @ 551.6 kPa | hand shower 8.0 @ 551.6 kPa | **8.0** | L/min | conflict | GS-024; GS-142 |
| Kitchen sink | 6 @ 417.7 kPa | 6.0 | 6.0 | L/min | cited (agree) | GS-025; GS-141 |
| Bidet / shattaf | 6 | shattaf: no limit | 6 | L/min | cited | GS-026; GS-144 |
| WC (dual flush, full/low) | 6/4 | 6/3 | **6/3** | L/flush | conflict | GS-027; GS-139 |
| Urinal (if any) | — | 2.0 or waterless | 2.0 | L/flush | cited (DXB) | GS-140 |
| External water sub-meter (pulsed, remote-readable) | required | — | 1 | meter | cited | GS-030 |
| Potable tank: raised, cleaning hatch, outlet ≥ 6 cm above the tank floor, cleaned every 6 months, away from sewers | — | — | as stated | — | cited (RAK proxy) | [RAK26 p170–171 Art 47] RAK-190 |
| Tank storage volume | — | — | about 1 day's demand: 12 people × 250 L ≈ 3,000 L underground plus 2 × 2,500 L on the roof | L | practice | — |
| Water heater discharge above 37 °C cooled before the sewer | 37 | — | 37 | °C | cited (RAK proxy) | [RAK26 p173 Art 48.1(14)] RAK-198 |
| Pipe materials and sizes | — | — | PP-R or PEX supply, uPVC drainage; sizes from loading units | — | practice | — |
| Grey-water recycling | — | voluntary with feasibility study | not used | — | cited (DXB) | GS-138 |
| Irrigation | — | drip plus sensors and timers; zero-potable irrigation voluntary | drip with sensors | — | cited (DXB) | GS-145, GS-146 |
| Pool (optional): overflow gutter at 3.8 m² or more, ladders over 0.6 m depth, 1.5 m deck at 1:40 | — | — | as stated | — | cited (RAK proxy) | [RAK26 p175–177 Art 49] RAK-208, RAK-209 |

### 5.6 Drainage

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Ground floor drains to its own inspection chamber, not to the upper stacks | — | — | cited (RAK proxy) | [RAK26 p171 48.1(3)] RAK-193 |
| Inspection chambers at changes of direction and gradient and at junctions; max spacing | 15 (cleanouts under floors 10) | m | cited (RAK proxy) | [RAK26 p172 48.1(8)–(9)] RAK-194 |
| Soil pipe test | airtight and watertight to 3 m head | m water | cited (RAK proxy) | [RAK26 p172 48.1(6)] RAK-195 |
| Vent pipes: branch / stack diameter; termination above and away from openings | ≥ 50 / ≥ 75 mm; 1 m above, 2 m away | mm, m | cited (RAK proxy) | [RAK26 p171 48.1(5)] RAK-192 |
| Gradient, 100 mm soil drain | 1:60 (between 1:40 and 1:80) | ratio | practice | — |
| Pipes through structure only through approved preformed openings with flexible joints | — | — | cited (RAK proxy) | [RAK26 p172 48.1(12)] RAK-197 |
| Roof slope to outlets | 1:60 (range 1:50 to 1:70) | ratio | cited (RAK proxy) | [RAK26 p174 48.4(2)] RAK-186 |
| Gutters and rainwater pipes | ≥ 1:90 | ratio | cited (RAK proxy) | [RAK26 p174 48.4(3)] RAK-187 |
| Rainwater not to sewer, septic or neighbours; AC condensate and balcony water to the sewer, not to the street | — | — | cited (RAK proxy) | [RAK26 p174 48.4(4)–(5)] RAK-188 |
| Stormwater kept in the plot unless an approved connection exists | — | — | cited (RAK proxy) | [RAK26 p148–149 Art 38(3)] RAK-185 |
| Fence-line block roofs drain inward | — | — | cited (?) R12 | [ADCDC p161 501.04 A7] AD-PL-080 |
| Septic tank (only without sewer): watertight RC, vented, ≥ 1.0 m from buildings | — | m | cited (RAK proxy) | [RAK26 p173–174 48.3] RAK-196 |
| Sewer connection and chamber | per ADSSC | — | practice (authority rules not in hand) | — |

### 5.7 Electrical (Abu Dhabi DoE Wiring Regulations 2020)

All rows are `cited` from [DOE].

| Requirement | Design value | Unit | Sources |
|---|---|---|---|
| Supply | 230 V 1-ph / 400 V 3-ph, 50 Hz; +10 / −6 % | V, Hz | [DOE p33 4.1.2–4.1.4] EL-011, EL-012 |
| Design ambient: outdoor shaded / indoor non-AC / indoor AC; ground at 1 m | 50 / 40 / 30; 35 | °C | [DOE p31 3.7.1] EL-009, EL-010 |
| Earthing | TN-S plus local TT; no N–E link downstream of the connection point; electrode ≤ 10 Ω | Ω | [DOE p45–46 6.2] EL-057 to EL-059 |
| Earth electrode | 15 mm copper-bonded rod, ≥ 3 m deep, 300 mm pit; 1 electrode and 16 mm² earth conductor for a 60–100 A main | mm, m | [DOE p46 6.4.3; p118 A5(k)] EL-061, EL-064 |
| Bonding: main / supplementary | ≥ 6 / ≥ 4 | mm² | [DOE p117 A5(j)] EL-054 |
| Disconnection; Zs for a 32 A type B MCB | 0.4 s; ≤ 1.37 Ω | s, Ω | [DOE p40, p115 A5(h)] EL-047, EL-048 |
| RCD: sockets, wet rooms, kitchen, outdoor, pool / lighting and AC | 30 / 100 | mA | [DOE p40 5.4.8; p120 A5(m)] EL-037, EL-038, EL-040 |
| Intake-level RCD (supply ≤ 200 A) | 300 mA, 200 ms delay | mA, ms | [DOE p39, p121] EL-042 |
| Sockets | BS 1363 13 A switched; 300 or 450 mm above floor, 100 mm above worktop; ≥ 1 m from sinks | — | [DOE p51–52, p153] EL-075, EL-077, EL-078 |
| Minimum sockets | bedroom 3 double; lounge or dining 4 double; hall 1 double; kitchen 2 double plus one per 2 m of worktop | count | [DOE p152 A15] EL-083, EL-084 |
| Switches | 1.3 m high; none inside bathrooms; kitchen switches ≥ 2 m from the sink | m | [DOE p52] EL-086, EL-087 |
| Bathrooms and wudu areas | 30 mA, IPX5, zone 2.5 m up and 1.25 m across, supplementary bonding | — | [DOE p68 9.3] EL-134 to EL-136 |
| Circuits | lighting 6/10 A on 1.5 mm²; sockets 32 A ring 4 mm² or 20 A radial 4 mm²; cooker 32 A 6 mm²; water heater 20 A 4 mm² via DP switch | A, mm² | [DOE p127 A6(f); p150 A14] EL-103, EL-104 |
| Cable rating | ≥ 1.15 × device rating; derate 0.87 at 40 °C; grouping 0.80 for 2 circuits | factor | [DOE p127, p137, p138] EL-102, EL-107, EL-108 |
| Voltage drop, connection point to the end of any final circuit | ≤ 4 | % | [DOE p56 7.5.10] EL-100 |
| Design loads | socket 200 W; water heater 1,500 W; cooker 3,000 W plus the largest ring; AC full rating; lighting point 100 W | W | [DOE p191 G2] EL-092, EL-114 |
| Diversity (villa SMDB) | lighting 75 %, sockets 50 %, AC 90 %; about 0.9 per DB level | % | [DOE p192 G2] EL-115, EL-116 |
| Demand benchmark | 30–80 W/m² (average 55), AC 70–80 % of summer demand | W/m² | [DOE p193] EL-117 |
| DBs | BS EN 61439; ≥ 2 RCD zones; ≤ 9 circuits per RCD; 10 % spare; one final DB per floor; not within 2 m of water | — | [DOE p59–61] EL-118 to EL-122, EL-125 |
| MDB location | < 400 A: outdoor wall-mounted IP65 allowed; ≥ 400 A: dedicated room | A | [DOE p60–61] EL-123, EL-124 |
| Intake | one per premises, dedicated, accessible from the perimeter, not under wet rooms or tanks, door opens outward, 3 h emergency light | — | [DOE p33–34 4.2] EL-015 to EL-022 |
| Conduit | ≥ 50 mm deep in walls; ≤ 2 bends between pull points; 20 mm conduit max 5 × 2.5 mm² | mm | [DOE p54–55, p140 A9] EL-109, EL-129, EL-130 |
| Fire alarm and emergency lighting circuits | metal conduit, MICC or PH 120; segregated | — | [DOE p55–56] EL-098, EL-099 |
| Emergency luminaires | BS 5266, ≥ 3 h | h | [DOE p54 7.3.14] EL-094 |
| Lightning protection | BS EN 62305 risk assessment; SPD at the MDB if an LPS is fitted | — | [DOE p49] EL-072, EL-073 |
| EV charging | ≥ 1 point recommended; Mode 2 or Mode 3 ≤ 32 A with approval; 30 mA; 0.75–1.2 m | — | [DOE p87–90] EL-148 to EL-152 |
| Solar PV | utility approval and test; DC cable ≥ 1.25 × Isc | — | [DOE p74–76] EL-144 to EL-146 |
| Standby generator | prior utility approval; changeover breaker; no paralleling | — | [DOE p85] EL-147 |
| Tests | insulation 500 V DC, ≥ 0.5 MΩ; RCD at IΔn and 5 IΔn | — | [DOE p63, p170–172] EL-153 to EL-158 |
| Certificate and periodic tests | EIC in 2 originals plus a copy; domestic retest every 3 years | years | [DOE p64–65] EL-161, EL-162 |

### 5.8 Fire and life safety

The UAE Fire and Life Safety Code text is not in hand, so most villa fire values below are `practice`. They describe what UAE villas typically install, and Civil Defence's approved design governs.

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Civil Defence approval before works; MEP documents stamped by ADM and Civil Defence | — | — | cited (community text) | [ARG p2 4.1; p5 5.4] AD-PL-107, AD-PL-110 |
| Villa fire alarm connected to Civil Defence monitoring (Hassantuk) | Hassantuk-connected system | — | cited for Dubai only [DBC-OV p16] SBE-052; **practice** for AD | — |
| Smoke detectors | in every bedroom, corridor, living room, majlis, stair and store | — | practice | — |
| Heat detector | kitchens and laundry | — | practice | — |
| Gas detector with shut-off (if LPG) | kitchen | — | practice | — |
| Fire extinguisher and fire blanket | 1 × 6 kg ABC per floor plus a blanket in the kitchen | — | practice | — |
| Fire alarm and emergency lighting cabling | PH 120 or MICC, segregated | — | cited | [DOE p55–56] EL-098, EL-099 |
| Fire circuits excluded from RCD protection | declare them on the certificate; fit an earth-leakage alarm | — | cited | [DOE p40 5.4.9] EL-045 |
| Stair structure | 2 h fire-resistant | h | cited (RAK proxy) | [RAK26 p32 6.10] RAK-149 |
| Upper-floor windows | no fixed bars unless easily openable (escape and rescue) | — | cited (RAK proxy) | [RAK26 p147 36(8)] RAK-164 |
| Fire appliance access | ≤ 15 m from the building entrance to the fire truck | m | cited | [CANOPY p8 B.2] AD-PL-096 |
| Basement kitchen | Civil Defence requirements apply | — | cited (RAK proxy) | [RAK26 p26–27 6.5(2)] RAK-064 |
| Gas cylinders | outside, covered, ventilated, away from combustibles | — | cited (RAK proxy) | [RAK26 p177 Art 50] RAK-203 |
| Occupancy needs Civil Defence approval and safe gas fittings | — | — | cited | [DMT-OC p3] GS-110 |
| Firefighting installed and tested before the Initial Occupancy Certificate | — | — | cited | [DMT-OC p1–2] GS-108 |
| Construction-site fire safety | risk assessment, hot-work permits, extinguishers, escape routes | — | cited (DXB circular, UAE FLSC) | [DDA667 p1] SBE-034 to SBE-040 |

### 5.9 HVAC

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Ventilation standard | IMC 2009 ch.4 or the local code, stricter governs; fresh-air spreadsheet per IMC 403 (staff rooms count as bedrooms) | — | cited | [PVRS p47 LV-R3] GS-019 to GS-021 |
| Dubai ventilation | ASHRAE 62.2-2007; bathroom fan 50 cfm intermittent or 20 continuous; kitchen 100 cfm or 5 ACH | cfm | cited (DXB) | [TRK p24, p43] GS-147, GS-148 |
| AC efficiency, refrigerant | see 5.4 | — | conflict | GS-040, GS-053, GS-124 |
| Load estimate (Dubai sheet): thermal 0.160 kW/m², electrical 0.077 kW/m² of BUA, for DX systems | design check only | kW/m² | cited (DXB) | [DBC-INS AC box] SBE-069, SBE-070 |
| Indoor units preferably in wet areas for maintenance and drain safety | — | — | cited (DXB) | [DBC-INS notes] SBE-074 |
| Heat-load calculation drives AC sizing | — | — | cited (DXB) | [TRK p8 B5] GS-122 |
| Thermostats | programmable, on an interior wall | — | cited (DXB) | [TRK p18 D1] GS-134 |
| Bathroom extract | interlocked with the light or a timer | — | cited (DXB) | [TRK p19 D3] GS-136 |
| AC isolators | double-pole within reach | — | cited | [DOE p42 5.6.3–5.6.4] EL-032, EL-033 |
| AC units ≥ 1 m from neighbouring boundaries; on the roof and not visible | 1.0 | m | cited (RAK proxy) | [RAK26 p169 Art 45; p100] RAK-137, RAK-136 |
| Condensate | to the drainage system, not the street | — | cited (RAK proxy) | [RAK26 p174] RAK-188 |
| Condensate recovery | only for buildings at 350 kW cooling or more (not this villa) | kW | cited (DXB) | [DBC-AC note] SBE-078 |
| System type | ducted DX split units, one per zone; inverter compressors | — | practice | — |

### 5.10 Rooftop screening and roof structures

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Parapet height | 1.50 (range 1.20–2.00; the AD 1.5 m figure label is overridden by the Table 603-A text, since text controls over graphics [ADCDC p173 602.01 C]) | m | conflict (see 2.4) | AD-PL-056, AD-PL-020, AD-PL-089, GS-165, RAK-035 |
| Screening wall around equipment, tanks and telecom: max height; distance from the parapet | ≤ 4; ≥ 2.0 on all sides | m | cited | [ADCDC p175 Table 603-A] AD-PL-057, AD-PL-058 |
| Equipment must be concealed by integrated design (parapet, louvres at 45°, trellis, panels); fully surrounded with maintenance access | — | — | cited | [DMT-RF p8–10] GS-097, GS-099, GS-101 |
| Screen up to the top of the tallest element; colours harmonise | — | — | cited | [DMT-RF p9] GS-100 |
| Villa roof may host services only if the screening stays within the height limit and roof access exists | — | — | cited | [DMT-RF p8 B10] GS-098 |
| Indicative heights to screen: cooling units 2.5, water tanks 2.0, pumps 2.0, solar panels 2.0 | 2.0–2.5 | m | cited | [DMT-RF p13 Table 2] GS-103, GS-104 |
| Equipment set back so it cannot be seen from the street needs no screen | — | — | cited | [DMT-RF p11] GS-105 |
| No exposed conduits, stored goods or residential units on the roof | — | — | cited | [DMT-RF p8] GS-102 |
| Mechanical housing and stair towers ≤ 25 % of roof, ≤ 5 m above the top floor, ≥ 1.0 m from walls and service lines | 25; 5; 1.0 | %, m | cited | [ADCDC p175 Table 603-A] AD-PL-059 to AD-PL-061 |
| Solar panels, trellis, shades: no coverage limit, ≤ 4 m high | 4 | m | cited | [ADCDC p175] AD-PL-062, AD-PL-063 |
| Skylights ≤ 50 % of roof, ≥ 2 m from the edge, ≤ 1 m high | — | — | cited | [ADCDC p175] AD-PL-064 |
| All roof structures combined | ≤ 50 % of roof | % | cited | [ADCDC p175] AD-PL-067 |
| Dishes not visible from the street; cabling inside (community rule) | — | — | cited (community) | [ARG p4 5.2 d] AD-PL-116 |

### 5.11 ELV (low-voltage systems)

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Telecom room | not required for a single villa | — | cited (RAK proxy) | [RAK26 p166 Table 68] RAK-201 |
| Segregation of fire and emergency circuits from telecom | required | — | cited | [DOE p55 7.4.17] EL-099 |
| Sub-meter data logging if central data collection is installed | hourly to annual readouts | — | cited | [PVRS p86 RE-R2] GS-052 |
| Data outlets | 1 per bedroom, 2 in the family lounge and living rooms, Wi-Fi access point per floor | count | practice | — |
| TV outlets | 1 per bedroom and living space | count | practice | — |
| Intercom | gate stations at the vehicle and pedestrian gates; indoor station per floor | — | practice | — |
| CCTV | gates, forecourt, service yard; NVR in the ELV rack | — | practice | — |
| Telecom entry | duct from the plot boundary to the ELV rack, coordinated with the operator | — | practice (operator rules not in hand) | — |

### 5.12 Site, civil and construction

See 2.2 for setbacks, fences, gates, parking and levels, and 3.4 for site controls.

| Requirement | Design value | Unit | Status | Sources |
|---|---|---|---|---|
| Ground FFL | +0.90 above external ground and road; ≤ 1.50 above design level | m | cited (RAK proxy) | RAK-025, RAK-026, RAK-029 |
| Level differences resolved inside the plot; no steps outside | — | — | cited (RAK proxy) | RAK-030 |
| Noise: 55 dB by day, 45 dB by night; no work 20:00–06:00 in inhabited areas | — | dB | cited (RAK proxy) | RAK-179 |
| Waste plan; ≥ 30 % diverted | — | % | cited | GS-056, GS-057 |
| Off-plot works: manuals, NOCs, reinstatement | — | — | cited | AD-PL-086, AD-PL-087 |
| Changes to the permitted drawings need approval | — | — | cited (RAK proxy) | RAK-216 |

---

## 6. Gap analysis against Vastu

### 6.1 What the contract and compiler lack

The `vastu-bim` contract today holds one `Building`: levels, wall types, walls, rooms, slabs, roofs, stairs, shafts, doors, windows, fixtures, devices, equipment, systems, circuits, rule packs and sheets. The compiler, drawings, IFC and BOQ crates read it. Measured against the lifecycle in section 3:

| Area | Today | Missing for the villa lifecycle | Needed by stages |
|---|---|---|---|
| Plot and site | Site elements are visual `[[structure]]` boxes, plus boundary walls modelled as building `Wall`s. No plot polygon, setbacks, datum or level certificate. | `Site` with plot boundary, street edges, setbacks, datum and FFL relation, gates, fences, hardscape, softscape, parking bays; coverage and GFA computed from it | 1, 2, 3, 11 |
| Survey and geotechnics | None (`vastu-terrain` makes artistic terrain, not surveyed ground) | Survey points and a TIN, benchmarks, boreholes with layers, groundwater level, bearing capacity | 1, 5 |
| Structure | Slabs and stairs as architecture only; walls carry a structure layer, no frame | Grid, columns, beams, foundations (isolated, strip, raft, pile), slab reinforcement zones, rebar sets with bar marks and shape codes, concrete grade and exposure, loads and load cases | 2, 5, 6 |
| Envelope physics | Wall layers with material names; `Window.glazing` is a string | Material thermal conductivity, U-value per wall, roof and floor type, glazing U, SHGC and VLT, openable area of windows | 2, 7 |
| Drainage | `System` / `Node` / `Segment` with 3D points; `EquipmentKind::Manhole` stub | Invert levels and falls per segment, gullies, floor traps, cleanouts, inspection chambers with cover and invert, vent terminations, sewer connection | 2, 5, 8, 11 |
| Water storage and pumping | `WaterTank { litres }`, `Pump { kw }`, `WaterHeater` | Underground or roof placement, tank structure, booster set with duty and head, solar collector, sub-meters | 2, 5, 10 |
| Fire alarm | `SystemKind::FireAlarm` and `DeviceKind::SmokeDetector` only | Heat and gas detectors, call points, sounders, panel, Hassantuk gateway, zones, cause-and-effect | 2, 8, 10, 12 |
| ELV | `DeviceKind::DataPoint` only | TV, intercom, CCTV, access control, Wi-Fi, ELV rack, telecom entry | 2, 8, 10 |
| Electrical detail | Boards, circuits, devices, loads | Intake room, MDB/SMDB hierarchy, RCD zones, earth electrodes, sub-meters, EV and PV, conduit runs with sizes | 2, 8, 10, 12 |
| Annexes | One `Building` per world | Several buildings on one site (villa, majlis annex, service block) sharing services and rules | 2, 11 |
| Phases and tasks | None (`vastu-replay` replays the build visually, not a schedule) | Stages, work packages, tasks with predecessors, quantities, crews and durations; 4D link to elements | 4–13 |
| Resources and cost | `vastu-boq` quantities only | Work items, resources, productivity, rates, cost, manpower and cash flow (section 7) | 2–13 |
| Records | None | Submissions, approvals, inspection and test records, certificates, as-built deviations | 3, 12, 13 |
| Rules engine | Selectors for room, door, window, stair, wall, level and roof; units of length, area, angle and ratio | Selectors for site, building, structure, fixtures, devices, circuits, equipment and systems; filters by destination room and by level; aggregates; electrical, load and flow units | all |

### 6.2 Proposed contract additions

A sketch in Rust-like pseudocode, following `vastu-bim` conventions: metres unless the name says otherwise, ids are snake_case, `BTreeMap` and `Vec` give deterministic order, and serde uses snake_case with `kind` tags. These need lead approval before they go into `vastu-bim` (docs/BUILDINGS.md). The top level becomes a `Project`, so compounds and communities later hold many sites and buildings.

```rust
/// New top level. A world.toml with only building tables still loads as one Project
/// with one Building, so existing worlds keep working.
pub struct Project {
    pub id: Id,
    pub site: Site,
    pub buildings: Vec<Building>,   // villa, majlis_annex, service_block
    pub structure: Vec<StructuralModel>, // one per building, by building id
    pub schedule: Schedule,         // phases, tasks (section 7)
    pub records: Records,           // submissions, inspections, tests, certificates
}

pub struct Site {
    pub plot: Plot,
    pub survey: Option<Survey>,
    pub boreholes: Vec<Borehole>,
    pub fences: Vec<Fence>,
    pub gates: Vec<Gate>,
    pub parking: Vec<ParkingBay>,
    pub hardscape: Vec<Area>,       // paving, with material and SRI
    pub softscape: Vec<Area>,
    pub external_systems: Vec<Id>,  // System ids that run outside buildings
}

pub struct Plot {
    pub number: String,             // sector and plot number from the affection plan
    pub boundary: Vec<P2>,          // closed polygon, plot lines
    pub street_edges: Vec<usize>,   // indices of boundary edges that face a street
    pub district: String,           // "VR"
    pub datum: Datum,               // emirate grid offset, rotation, level datum
    pub design_level: f64,          // from the level certificate, metres above datum
    pub building_offsets: BTreeMap<Id, PlacedBuilding>, // building id -> origin, rotation, FFL
}

pub struct Survey { pub points: Vec<SurveyPoint>, pub benchmarks: Vec<SurveyPoint>, pub surveyor: String, pub date: String }
pub struct SurveyPoint { pub id: Id, pub at: P3, pub code: String }

pub struct Borehole {
    pub id: Id, pub at: P2, pub ground_level: f64, pub depth: f64,
    pub layers: Vec<SoilLayer>,     // top depth, description, SPT N, unit weight
    pub groundwater_depth: Option<f64>,
    pub allowable_bearing_kpa: Option<f64>,
}

pub struct Fence { pub id: Id, pub path: Vec<P2>, pub height: f64, pub solid_height: f64, pub wall_type: Id }
pub struct Gate  { pub id: Id, pub fence: Id, pub offset: f64, pub width: f64, pub kind: GateKind } // vehicle | pedestrian
pub struct ParkingBay { pub id: Id, pub origin: P2, pub direction_deg: f64, pub width: f64, pub length: f64, pub covered: bool }

// ---------- structure ----------
pub struct StructuralModel {
    pub building: Id,
    pub grid: Grid,                 // named axes "A".."F", "1".."6"
    pub materials: Vec<ConcreteGrade>, // id, fck_mpa, exposure, cement, cover_mm by element kind
    pub columns: Vec<Column>,
    pub beams: Vec<Beam>,
    pub slabs: Vec<SlabDesign>,     // links architectural Slab id; thickness, reinforcement zones
    pub foundations: Vec<Foundation>,
    pub rebar: Vec<RebarSet>,
    pub loads: Vec<AreaLoad>,       // kind (dead, live, roof_live, wind), kN/m2, region
}
pub struct Grid { pub axes: Vec<Axis> }      // Axis { name, from: P2, to: P2 }
pub struct Column { pub id: Id, pub at_grid: (String, String), pub from_level: Id, pub to_level: Id,
                    pub section: Section, pub grade: Id }       // Section::Rect { b, h } | Circle { d }
pub struct Beam   { pub id: Id, pub level: Id, pub from: P2, pub to: P2, pub section: Section,
                    pub top: f64, pub grade: Id }
pub enum FoundationKind { Isolated { l: f64, b: f64, d: f64 }, Strip { b: f64, d: f64, path: Vec<P2> },
                          Raft { outline: Vec<P2>, d: f64 }, Pile { diameter: f64, length: f64 } }
pub struct Foundation { pub id: Id, pub kind: FoundationKind, pub at: P2, pub founding_level: f64,
                        pub supports: Vec<Id>, pub grade: Id }
pub struct RebarSet {
    pub mark: String,               // "F1-B1"
    pub host: Id,                   // element id
    pub diameter_mm: u32, pub shape_code: String, // BS 8666 style shape code
    pub dims_mm: Vec<u32>, pub count: u32, pub spacing_mm: Option<u32>, pub layer: String,
}

// ---------- envelope ----------
pub struct MaterialThermal { pub material: String, pub conductivity_w_mk: f64, pub density: f64 }
pub struct GlazingType { pub id: Id, pub u_w_m2k: f64, pub shgc: f64, pub vlt: f64 }
// Window gains: glazing_type: Id, openable_fraction: f64, restrictor_mm: Option<u32>
// Roof gains:   layers: Vec<Layer>  (same as WallType)

// ---------- services ----------
// Node gains:    invert: Option<f64>          (drainage, rainwater, condensate)
// Segment gains: fall: Option<f64>            (computed or set), conduit: Option<Conduit>
pub enum DrainageFitting { Gully, FloorTrap, Cleanout, InspectionChamber { cover: f64, size: (f64, f64) },
                           VentTerminal, SewerConnection }
// EquipmentKind gains:
//   WaterTank { litres, placement: TankPlacement /* underground | roof */ }
//   BoosterPump { duty_lps, head_m, kw }, SolarCollector { area_m2 }, SubMeter { serves: MeterScope },
//   Intake { main_rating_a }, EarthElectrode { depth }, EvCharger { amps, mode },
//   FireAlarmPanel { zones }, HassantukGateway, ElvRack
// DeviceKind gains:
//   HeatDetector, GasDetector, CallPoint, Sounder, Beacon,
//   TvOutlet, Intercom { station: Gate | Indoor }, Camera, AccessReader, WifiAp

// ---------- schedule, resources, records ----------
pub struct Schedule { pub stages: Vec<Stage>, pub tasks: Vec<Task>, pub calendar: Calendar }
pub struct Stage { pub id: Id, pub number: u8, pub name: String }   // the 13 stages of section 3
pub struct Task {
    pub id: Id, pub stage: Id, pub work_item: Id,   // link to the rate library (section 7)
    pub elements: Vec<Id>,           // model elements this task builds (4D link)
    pub quantity: f64, pub unit: String,
    pub predecessors: Vec<(Id, Link)>, // finish_to_start, start_to_start, with lag days
    pub hold_point: Option<Id>,      // inspection that must pass before successors start
}
pub struct Records { pub submissions: Vec<Submission>, pub inspections: Vec<Inspection>,
                     pub tests: Vec<TestRecord>, pub certificates: Vec<Certificate> }
pub struct TestRecord { pub id: Id, pub element: Id, pub test: String, pub value: f64,
                        pub limit: f64, pub unit: String, pub date: String, pub witness: String, pub pass: bool }
```

### 6.3 Rule-engine extensions needed

**Built (w17-rules-site, `crates/vastu-rules`).** Selectors `plot` (alias `site`), `column`, `beam` (`floor`, `roof`, `ground`), `footing`, `concrete` (by element class) and `load` (by room use, or `inaccessible_roof`); door filters by room use or group (`door:bedroom,kitchen`, using the room the leaf opens into); units `kN/m2`, `kPa`, `MPa` (plain numbers).

| Selector | New properties |
|---|---|
| `plot` | `area`, `footprint`, `coverage`, `setback_street`, `setback_other`, `setback_min`, `setback_south/north/east/west`, `height` |
| `level` | `floor_area`, `window_area`, `window_floor_ratio` |
| `roof` | `area`, `structure_area`, `structure_coverage` |
| `stair` | `flight_risers` |
| `column` | `width`, `height`, `slenderness`, `kl_r` |
| `beam` | `span`, `depth`, `width`, `span_depth` |
| `footing` | `thickness`, `bearing_utilisation` (from the structure's `bearing_pressure` member check) |
| `concrete` | `cover`, `fck` |
| `load` | `live` |

**Checks added** (all `unverified` or `default`): generic `struct.column.slenderness`, `struct.column.size`, `struct.beam.width`, `struct.beam.span_depth`, `struct.footing.bearing`; `uae_ad.plot.coverage`, `.setback_street`, `.setback_other`, `.height`, `uae_ad.roof.structure_floor_below` (70 %), `.structure_all` (50 %), `uae_ad.door.bedroom_width`, `uae_ad.stair.flight_risers`, `uae_ad.struct.cover_*` (five classes, GS-068 to GS-072), `uae_ad.struct.live_*` (corridor, accessible roof, inaccessible roof, residential; GS-081 to GS-083).

**Villa result.** 1,153 pass, 2 fail, 0 not applicable. The two failures are `uae_ad.plot.setback_street` and `uae_ad.plot.setback_other` (0.0 m measured against 2.0 m and 1.5 m). The main villa clears them (south 5.95, west 2.95, east 6.95, north 4.95 m). The cause is the majlis annex (0 m on the south and west lines), the service block (0 m on the east line) and the utility block (0 m south and east). AD allows an accessory annex at 0 m for up to 50 % of the frontage [AD-PL-036 to AD-PL-038], so this is a limit of the check, not necessarily a design fault: either the check needs to know which buildings are principal, or the reviewer accepts the accessory exception. Coverage is 51.9 % (limit 70 %; the model has no carport roof, which VILLA-SPEC 2.2 counts, giving 57 %), height is 11.9 m (limit 18 m), roof structures are 6.2 % of the roof, all covers meet the table, all footings are under 1.0 bearing utilisation, and all design live loads meet the table. The villa needs no change except a decision on the accessory setbacks.

**Still missing:**
1. Selectors `building` (principal versus accessory flag), `fixture`, `device`, `circuit`, `equipment`, `system`, `segment`, `fence`, `gate`, `parking`; filters by level and wall type.
2. A street edge on `Site` (the plot check takes the south edge as the street) and a principal/accessory flag per building or level group, so setbacks can apply to the villa and the accessory rules to the annex.
3. Units A, mA, V, W, kW, kVA, Ω, h, s, L/min, L, W/m²K, SRI with their own dimensions; kN/m2, kPa and MPa are dimensionless numbers today, so a check can compare them with other plain numbers.
4. Aggregates `count`, `sum`, `max` over related elements, and building properties `gfa`, `storeys`; coverage uses a 0.1 m grid, counts slabs and roofs (not eaves up to 1.0 m, not the carport, which the model lacks) and assumes a convex plot.
5. Properties: windows `openable_area`, `level`; walls `type`, `u_value`; rooms `depth_to_width`, `openable_ratio`; circuits `voltage_drop_pct`, `zs_ohm`, `rcd_ma`.
6. A `status` field per check (today only values carry status).
7. Roof-edge setback of roof structures (AD-PL-025) and screen distance from the parapet; the 25 % stair-tower share (AD-PL-059) needs structure kinds on rooms.

### 6.4 New rule-pack checks (to add once 6.2 and 6.3 exist)

| Check | Expression (sketch) | Source |
|---|---|---|
| Plot coverage | `building:* coverage <= 70%` | AD-PL-010 |
| Setbacks | `site:* setback_street >= 2m and setback_other >= 1.5m` | AD-PL-021, AD-PL-022 |
| Height to highest point | `building:* height_top <= 18m` | AD-PL-015 |
| Roof structures | `roof_structure_area / roof_area <= 25%` (towers) and `<= 50%` (all) | AD-PL-059, AD-PL-067 |
| Roof screen offset | `equipment:screen distance_to_parapet >= 2m` | AD-PL-058 |
| Accessory annex | `building:accessory height <= 6m and storeys == 1` | AD-PL-034 to AD-PL-036 |
| Parking | `count(parking) >= 2` | RAK-084 (proxy) |
| Gates | `gate:vehicle width >= 3m and width <= 6.1m`; `gate:pedestrian width >= 1m and width <= 2m` | RAK-092, RAK-096 (proxy) |
| Fence | `fence:* height >= 2.2m and height <= 4m` | AD-PL-071, AD-PL-072 (?) |
| Door by room | `door:to=bedroom,kitchen width >= 1.0m` | RAK-111 (proxy) |
| Stair flights | `max_flight_risers <= 14` | RAK-155 (proxy) |
| Openable area | `room:habitable openable_ratio >= 10%` | RAK-115 (proxy) |
| Glazing ratio | `building:* glazing_area / conditioned_area < 15%` | GS-037 |
| Envelope | `wall:external u_value <= 0.28`; `roof u_value <= 0.14`; `window shgc <= 0.25` | GS-031 to GS-038, GS-111 to GS-114 |
| Sockets per room | `room:bedroom count(device:socket2) >= 3`; living 4; kitchen `2 + worktop/2m` | EL-083, EL-084 |
| Socket and switch heights | `device:socket height in {0.3, 0.45}` or worktop + 0.1; `device:switch height == 1.3m` | EL-077, EL-086 |
| Wet-room devices | `room:bathroom count(device:socket) == 0 and count(device:switch) == 0` | EL-076, EL-087 |
| RCD rating | `circuit:sockets rcd_ma <= 30`; `circuit:lighting rcd_ma <= 100` | EL-037 |
| Voltage drop | `circuit:* voltage_drop_pct <= 4%` | EL-100 |
| Zs | `circuit:* zs_ohm <= zs_max(protective_device_a)` | EL-048 |
| DB spare ways | `equipment:distribution_board spare_ways / ways >= 10%` | EL-122 |
| Concrete cover | `foundation:* cover >= 75mm`; `slab cover >= 25mm`; `beam, column cover >= 30mm` | GS-068 to GS-072 |
| Drain fall | `segment:drainage fall >= 1/80` (practice) | practice |
| Chamber spacing | `system:drainage max_chamber_spacing <= 15m` | RAK-194 (proxy) |
| Vent size | `segment:vent diameter >= 50mm`; stack ≥ 75 mm | RAK-192 (proxy) |
| Fixture flow | `fixture:shower flow <= 8 L/min`; `fixture:wc flush_full <= 6 L` | GS-139, GS-142 |
| Waste store | `room:waste_store area >= 2.8m2` | GS-058 |
| Intake room | `room:electrical_intake width >= 2m and depth >= 2m` (only when main ≥ 200 A) | EL-024 |

---

## 7. Cost and manpower module (design)

This is a design to build later, as a new crate `vastu-cost` that reads `vastu-boq` output and the schedule. It must be **deterministic**: the same model, library and options always give byte-identical outputs. That means no clock, no random numbers, sorted maps, and fixed rounding at the output boundary only.

### 7.1 Pipeline

```
Building/Project ──► vastu-boq quantities (item, unit, qty, source element ids)
                 ──► work-item mapping (rules: BOQ section + element kind + material → work item id)
                 ──► resources per work item (materials with waste, labour by trade, equipment)
                 ──► rate library (user-supplied, dated, sourced; shipped defaults flagged practice)
                 ──► schedule (tasks from stages × elements; durations from crew productivity)
                 ──► outputs: cost plan, manpower histogram, procurement schedule, cash flow, 4D sequence
```

### 7.2 Concepts

- **Work item:** a unit of construction work with a measurement unit, for example "200 mm hollow block wall, external, m²" or "RC suspended slab C35, m³".
  - Each work item maps to the BOQ quantities it consumes.
  - Each work item lists its **resources per unit**.
- **Material resource:** quantity per unit of work, times **(1 + waste factor)**. Each one has a purchase unit and a pack size; the order quantity is rounded up to whole packs.
- **Labour resource:** a crew made of trades (for example 1 mason + 1 helper) with a **productivity norm** in work units per crew-hour.
  - Crew-hours = quantity ÷ productivity.
  - Trade hours = crew-hours × crew members of that trade.
- **Equipment resource:** hours per unit, or a fixed hire per task (pump, crane, vibrator).
- **Rate:** a price per resource unit, with **currency, date, source and status**.
  - `cited`: a supplier quote or published index, with a date.
  - `practice`: a shipped default. It is always flagged in outputs as *"indicative default rate, replace with a dated UAE quote"*.
  - Rates have no authority-derived values: the user supplies them.
- **Calendar:** working days, hours per day, Fridays and holidays, summer midday work ban hours *(practice; set by the user)*.

### 7.3 Outputs

1. **Cost plan** per stage (section 3) and per element group (substructure, frame, walls, envelope, finishes, MEP by discipline, external works). Each line shows the quantity, rate, amount, rate source and status. Totals list how much of the amount rests on `practice` rates.
2. **Manpower histogram:** trade-hours per trade per ISO week from the scheduled tasks. Shown as headcount, which is hours ÷ (days × hours per day), plus the peak per trade.
3. **Material procurement schedule:** order quantity per material in packs, need date (task start minus lead time), order date, and supplier field.
4. **Cash flow:** cost per week from task progress, assuming straight-line spend over each task's duration. Cumulative S-curve; retention and advance payment as options.
5. **4D build sequence:** task start and finish per model element, exported for `vastu-replay` (elements appear in the viewer in build order) and as CSV. MS Project or Primavera XML later.

### 7.4 Scheduling rule (deterministic)

- Each task's duration is ceil(crew-hours ÷ (crews × hours per day)) working days. The crew count comes from the library or a per-stage override.
- Predecessors are generated from the stage order in section 3 and from element relationships: a column on a footing, a slab on its columns, a wall on its slab, finishes after first fix, second fix after finishes.
- Hold points (section 3) are zero-duration milestones that successors must wait for.
- Ties are broken by stage number, then level elevation, then element id. Forward pass only; no resource levelling in version 1.

### 7.5 Data files (TOML)

The library lives in `cost/` under the world, or in a shared library folder. Files:

- `work_items.toml`
- `resources.toml`
- `rates/<source>-<date>.toml`
- `calendar.toml`

Every number has `status` and `source`, as rule values do.

```toml
# cost/resources.toml : resource definitions (no prices here)
[resources."mat.block_200_hollow"]
kind = "material"
unit = "no"                 # one block 400 x 200 x 200
purchase_unit = "pallet"
pack_size = 60
lead_time_days = 7
status = "practice"
source = "typical UAE block pallet; confirm with supplier"

[resources."mat.mortar_1_4"]
kind = "material"
unit = "m3"
status = "practice"
source = "site-mixed cement-sand 1:4"

[resources."mat.concrete_c35"]
kind = "material"
unit = "m3"
lead_time_days = 1
status = "practice"
source = "ready-mix, order 24 h ahead"

[resources."mat.rebar_t12"]
kind = "material"
unit = "t"
lead_time_days = 5
status = "cited"
source = "grade 460 per ALD p2 2.2 (GS-074); Emirates Steel per ALD p1 (GS-064)"

[resources."lab.mason"]
kind = "labour"
trade = "mason"
unit = "h"

[resources."lab.helper"]
kind = "labour"
trade = "helper"
unit = "h"

[resources."lab.steel_fixer"]
kind = "labour"
trade = "steel_fixer"
unit = "h"

[resources."lab.carpenter"]
kind = "labour"
trade = "carpenter"
unit = "h"

[resources."eq.concrete_pump"]
kind = "equipment"
unit = "h"
```

```toml
# cost/work_items.toml : what one unit of work consumes. Productivity and waste are
# shipped as `practice` defaults; replace them with the contractor's measured norms.

[work_items."blockwork.200_hollow"]
description = "200 mm hollow concrete block wall, laid in cement-sand mortar 1:4"
unit = "m2"
boq_match = { section = "Walls", layer_material = "block", thickness = 0.20 }
stage = "superstructure"

  [[work_items."blockwork.200_hollow".materials]]
  resource = "mat.block_200_hollow"
  per_unit = 12.5          # blocks per m2 (400 x 200 face with 10 mm joints)
  waste = 0.05
  status = "practice"
  source = "geometric count; 5 % breakage allowance is a common default"

  [[work_items."blockwork.200_hollow".materials]]
  resource = "mat.mortar_1_4"
  per_unit = 0.015         # m3 mortar per m2 of 200 hollow block
  waste = 0.10
  status = "practice"
  source = "common estimating default; verify against site records"

  [work_items."blockwork.200_hollow".crew]
  members = { "lab.mason" = 1, "lab.helper" = 1 }
  productivity = 1.25      # m2 per crew-hour (about 10 m2 per 8 h day)
  status = "practice"
  source = "indicative norm; replace with the contractor's measured output"

[work_items."rc.slab_suspended_c35"]
description = "Reinforced concrete suspended slab, C35, formwork, rebar, pour and cure"
unit = "m3"
boq_match = { section = "Substructure/Slabs", element = "slab", level_not = "ground" }
stage = "superstructure"
hold_point = "pre_pour_inspection"   # section 3.6 H6.1

  [[work_items."rc.slab_suspended_c35".materials]]
  resource = "mat.concrete_c35"
  per_unit = 1.0
  waste = 0.03
  status = "practice"
  source = "ready-mix over-order allowance"

  [[work_items."rc.slab_suspended_c35".materials]]
  resource = "mat.rebar_t12"
  per_unit = 0.110         # t of steel per m3 of slab: placeholder until RebarSet quantities exist
  waste = 0.05
  status = "practice"
  source = "typical slab reinforcement ratio; replace with the bar bending schedule"

  [work_items."rc.slab_suspended_c35".crew]
  members = { "lab.carpenter" = 4, "lab.steel_fixer" = 3, "lab.helper" = 4 }
  productivity = 0.6       # m3 per crew-hour, averaged over formwork, fixing and pouring
  status = "practice"
  source = "indicative norm; replace with the contractor's measured output"

  [[work_items."rc.slab_suspended_c35".equipment]]
  resource = "eq.concrete_pump"
  per_unit = 0.05          # pump hours per m3
  status = "practice"
  source = "indicative"
```

```toml
# cost/rates/owner-quote-2026-12.toml : prices are always user-supplied and dated.
currency = "AED"
date = "2026-12-01"
source = "contractor quotation ref. ___ (fill in)"
status = "cited"            # becomes cited once a real dated quote is entered

[rates]
"mat.block_200_hollow" = 0.0     # AED per block  (fill in)
"mat.mortar_1_4"       = 0.0     # AED per m3
"mat.concrete_c35"     = 0.0     # AED per m3
"mat.rebar_t12"        = 0.0     # AED per t
"lab.mason"            = 0.0     # AED per hour
"lab.helper"           = 0.0
"lab.steel_fixer"      = 0.0
"lab.carpenter"        = 0.0
"eq.concrete_pump"     = 0.0     # AED per hour
```

Vastu ships **no** AED prices as facts. If the cost module ships a default rate file, every rate in it is `status = "practice"`, and every output that uses it is watermarked *"indicative rates"*.

### 7.6 Worked example (quantities only)

Take 100 m² of 200 mm block wall:

- Blocks: 100 × 12.5 × 1.05 = 1,312.5, so 1,313 blocks, or 22 pallets of 60.
- Mortar: 100 × 0.015 × 1.10 = 1.65 m³.
- Crew-hours: 100 ÷ 1.25 = 80, that is 80 mason hours and 80 helper hours.
- Duration: with 2 crews at 8 h per day, ceil(80 ÷ 16) = 5 working days.

All these figures rest on `practice` norms and are illustrative.

### 7.7 Acceptance for the module

- Golden-file tests on `examples/villa`: the same inputs give byte-identical CSV and XLSX.
- Each cost line traces to BOQ lines and model element ids.
- Summing the trade-hours in the histogram equals the total labour hours.
- Summing the cash flow equals the cost plan total.
- Material totals reconcile with the BOQ quantities × (1 + waste).

---

## 8. Implementation roadmap

Model tier: **haiku** (easy, mechanical), **sonnet** (normal engineering code), **opus** (hardest: new contract design, geometry, sizing).

| # | Work package | Owner crate(s) | Acceptance test | Tier |
|---|---|---|---|---|
| 0 | Verify this rule pack: a person checks each `uae_ad.*` value against its source page and marks it `verified` only then. Fix the reference villa to pass it (section 2.5 list). | `rules/`, `examples/villa` | `vastu check --strict-rules` with `["generic","uae-ad-villa"]` passes on the updated villa; the pack loads without errors. | haiku |
| 1 | **Contract v2:** `Project`, `Site`, `Plot`, multi-building; structural types (`Grid`, `Column`, `Beam`, `Foundation`, `RebarSet`); serde round-trip; old worlds still load. Needs lead approval. | `vastu-bim`, `vastu-schema` | Existing worlds parse unchanged; new tables round-trip; schema errors carry spans and codes. | opus |
| 2 | **Structure first:** compile grid, columns, beams and footings to geometry; S-sheets (S-101 to S-301); BBS from `RebarSet`; cover and load checks; IFC `IfcColumn`, `IfcBeam`, `IfcFooting`, `IfcReinforcingBar`. | `vastu-building`, `vastu-draw`, `vastu-ifc`, `vastu-boq`, `vastu-rules` | The villa has a full frame; S-sheets render; BBS totals match rebar mass; IfcOpenShell validation shows 0 issues; cover checks pass. | opus |
| 3 | **Plumbing and drainage:** fixtures in every wet room, router, inverts and falls, chambers, vents, tanks and pumps; P-sheets and risers; flow-rate and fall checks. | `vastu-bim`, a new services crate, `vastu-draw`, `vastu-rules` | Generic fixture checks pass; no open ends; every drainage segment falls ≥ the pack minimum; P-sheets render; pipe lengths in the BOQ reconcile. | opus |
| 4 | **Electrical, fire and ELV:** board hierarchy, circuits, loads (DoE G2 diversity), cable sizing, voltage drop, Zs; fire alarm and ELV devices; E, F and T sheets; SLD. | services crate, `vastu-draw`, `vastu-rules` | Every device is on a circuit; DoE socket-count, RCD, voltage-drop and Zs checks pass; the SLD and DB schedules render; the load schedule matches the A20(e) layout. | opus |
| 5 | **HVAC:** room loads (documented method), units, refrigerant and condensate routes, fresh air; screened roof plant; M-sheets. | services crate, `vastu-draw` | Loads within ±10 % of a hand calculation on 3 rooms; roof screen ≥ 2 m from the parapet; M-sheets render. | sonnet |
| 6 | **Site and civil:** plot, setbacks, coverage, GFA, fences, gates, parking, levels, external drainage, landscape; G-002 code-analysis sheet; C and L sheets. | `vastu-bim`, `vastu-building`, `vastu-draw`, `vastu-rules` | Coverage, setback, height and roof-structure checks run from data; G-002 matches a hand calculation. | sonnet |
| 7 | **Worker artifacts:** setting-out sheets, BBS, pour cards, drainage invert sheets, device schedules, room finish sheets, inspection checklists per hold point (section 3). | `vastu-draw`, a new `vastu-site` crate | Every hold point in section 3 has a generated checklist; every element appears on exactly one setting-out sheet. | sonnet |
| 8 | **Cost and manpower** (section 7): work items, resources, rate library, schedule, histogram, procurement, cash flow, 4D export. | new `vastu-cost`, `vastu-replay` | Determinism and reconciliation tests (7.7); the 4D replay shows build order. | sonnet |
| 9 | **Permit-ready sheet set:** the full sheet list of section 4 with title blocks, revision clouds, stamp space, an unverified-rules note on every sheet; DWF or PDF per sheet; submission package per authority. | `vastu-draw`, `vastu-cli` | The `vastu drawings --set permit` output lists every sheet in 4.2; a licensed engineer's checklist review records no missing sheet. | sonnet |
| 10 | **Rule packs for the other emirates** (`uae-dxb-villa`, `uae-rak-villa`) and **engine extensions** (6.3): units, aggregates, new selectors. | `vastu-rules`, `rules/` | Unit-dimension errors are caught when packs load; aggregates are tested; the same villa is checked under each pack. | sonnet (engine: opus) |
| 11 | **Scale-out:** compounds (several plots, shared infrastructure), then community and city layers using the same `Project`/`Site` contract. | `vastu-bim`, new crates | A 10-villa compound compiles and checks in under 60 s. | opus |

The order matters. Structure comes first because every later trade (sleeves, conduits, drainage under slabs, BBS, pours, the schedule) refers to the frame.

---

## 9. Sources

Local copies are in `vastu-swarm/refs/uae/` (file stem given), and the paraphrased extraction tables are in `refs/uae/extract/`. Page numbers are PDF pages unless the extract notes otherwise. Text is paraphrased throughout; no passage longer than 25 words is quoted.

| Short name | Title | File | URL |
|---|---|---|---|
| ADCDC | Abu Dhabi Capital Development Code (2022), Department of Municipalities and Transport | `dmt-capital-development-code-2022` | https://www.dmt.gov.ae/-/media/Project/DMT/DMT/E-Library/Abu-Dhabi-Capital-Development-Code.pdf |
| CANOPY | Off-Plot Car Canopy Regulations for Residential Plots, Version 1 (2023), DMT | `dmt-car-canopy-2023` | https://www.dmt.gov.ae/-/media/Project/DMT/DMT/E-Library/05-23/Off-Plot-Car-Canopy-Regulations-for-Residential-Plots_Version-1.pdf |
| ARG | Al Raha Gardens Development Control Regulations (Oct 2015), ADM download 6-3. Community-specific; indicative only | `adm-download-6-3` | https://www.dmt.gov.ae/adm/-/media/Project/DMT/ADM/E-Library/ADM-Download-6-3.pdf |
| ADM-BIM | ADM BIM Code of Practice v1.1 (Oct 2020). Scoped to ADM infrastructure projects | `adm-bim-code-of-practice` | https://www.dmt.gov.ae/adm/-/media/Project/DMT/ADM/E-Library/0001-Dec-2021-Doc/Code-of-Practice.pdf |
| DOE | Abu Dhabi DoE Electricity Wiring Regulations 2020 (DoE/PD/R01/001) | `doe-wiring-regs-2020` | https://www.doe.gov.ae/-/media/Project/DOE/Department-Of-Energy/Media-Center-Publications/EWR-2020-EN-V8-B-Online.pdf |
| PVRS | Estidama Pearl Villa Rating System, Design and Construction. The copy in hand reads v1.0 (April 2010); check the current edition | `pvrs-villa-rating-v1` | https://dmt.gov.ae/-/media/Project/DMT/DMT/E-Library/0001-Manuals/PVRS/PVRS-Version-10.pdf |
| ALD | Tasareeh Structural Design Review checklist (Villa) v1.0 (Feb 2025), Aldar | `aldar-structural-checklist-villa` | https://asset.aldar.com/damascus/Tesareeh/06-Structural/01-Structural_CheckLists/01-Strcutural_Checklist-Villa-V01.pdf |
| DMT-RF | Manual for Concealment of Services on Building Rooftops, Version 2 (2022), DMT | `dmt-rooftop-services-concealment-v2` | https://www.dmt.gov.ae/-/media/Project/DMT/DMT/E-Library/10-24/Manual-for-Concealment-of-Services-on-Building-Rooftops---Version-2.pdf |
| DMT-OC | DMT Administrative Decision No. 1 of 2024 on the Buildings Occupancy Certification System | `dmt-pages-0E6A6EEB` | https://pages.dmt.gov.ae/-/media/0E6A6EEBFFFF4FA68DC6868F0AE85DD0.ashx |
| TRK | Trakhees (PCFC) Green Building Regulations for Villas and Residential Development (Dubai, Trakhees areas) | `trakhees-green-villas` | https://pcfc.ae/en/Rules%20and%20Regulations/Trakhees/Civil%20Engineering%20Department/Permits%20(Green%20Buildings)/Rules%20&%20Regulations/greenbuilding-regulations-villas-residential-development.pdf |
| SHJ | Sharjah Municipality Architectural Drawing Audit Checklist, residential villa (2023) | `shj-architectural-audit-checklist` | Sharjah Municipality portal, portal.shjmun.gov.ae (exact file URL not recorded) |
| RAK26 | RAK Building Conditions and Specifications Regulation, Resolution No. 7 of 2026 (English, 22 May 2026) | `rak-architectural-regulation-2026` | https://mun.rak.ae/wp-content/uploads/Final-Updated-Architectural-Regulation-English-22.05.2026.pdf |
| RAK23 | RAK Building Regulations and Construction Specifications, Architecture Requirements V4 (2023), superseded by RAK26 | `rak-building-regs-architecture-2023` | https://mun.rak.ae/wp-content/uploads/2024/09/Building-Regulations-and-Construction-Specifications-Architecture-Requirments-V4-2023-.pdf |
| DDA400 | Dubai Development Authority Circular 400: Drawings Submission Standards (29 Sep 2021) | `dda-436DDFA5` | dda.gov.ae circulars (exact file URL not recorded) |
| DDA667 | Dubai Development Authority Circular 667: Fire and Life Safety Requirements During Construction Activities (19 May 2026) | `dda-4B489270` | dda.gov.ae circulars (exact file URL not recorded) |
| DBC-OV | Dubai Building Code overview presentation (Parts A–K) | `dda-B6D27743` | dda.gov.ae (exact file URL not recorded) |
| DBC-INS | Dubai Building Code villa thermal insulation detail sheets, types 1–6 (image-only, read visually) | `dbc-villa-insulation-type1..6` | URL not recorded in `refs/uae/urls.txt` |
| DBC-AC | Dubai Building Code AC unit schedule workbook (v 14-01-2022) | `dbc-ac-unit-schedule.xlsx` | URL not recorded in `refs/uae/urls.txt` |
| DM-DB | Dubai Municipality Design and Build manual (BPS permit steps) | `dm-design-build-manual` | https://dmpmedia.dm.gov.ae/uploads/2020/11/Design-Build-Manual.pdf |

**Recorded but not used** (not retrieved, or retrieved without usable content): Dubai Building Code 2021 full edition (https://u.ae/-/media/Documents-2023/Dubai-Building-Code_English_2021-Edition_compressed-(1).pdf; the local file is a 96 KB stub); DEWA Regulations for Electrical Installations 2017 (https://dewa.gov.ae/-/media/DEWA_Regulations_for_Electrical_Installations_2017_Edition.ashx); DEWA villa meter and water meter guidelines 2026; DEWA DBC circular; DM residential permit procedures, permit FAQ, UAE Fire Code type 1 drawing, DM green building regulations. All these URLs are in `refs/uae/urls.txt`.

**Not public or not in hand:** Abu Dhabi Private Villas Design and Construction Provisions; UAE Fire and Life Safety Code 2018 official text; full Dubai Building Code Part K; DEWA regulations (not retrieved); ADM LOD matrix and CAD standards; ADSSC connection rules; telecom villa provisioning rules; ADDC metering procedures; Estidama PVRS current edition.

---

*Not for construction: requires review and stamp by a licensed engineer. All values are unverified until checked against the source edition in force.*
