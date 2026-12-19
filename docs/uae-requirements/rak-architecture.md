# RAK architecture and construction requirements for a private G+1 villa

Sources (Ras Al Khaimah Municipality, `refs/uae/`):
- **2026** = `rak-architectural-regulation-2026.txt` (Resolution No. 7 of 2026, Building Conditions and Specifications Regulation). Current text, takes precedence.
- **2023** = `rak-building-regs-architecture-2023.txt` (Version 4, 2023; replaced by the 2026 text). Rows tagged "2023 only / differs" are kept for conflict awareness; do not use them where a 2026 row exists.

Page numbers = PDF page = printed page number. Clause = article/section in the source. `(?)` = doubtful (garbled table or ambiguous wording). The 2026 text states several cross-references with wrong article numbers; the clause cited here is where the rule actually sits.
Where the source says "per planning requirements/master plan", those override the default values below (Abu Dhabi/Dubai plots will not follow RAK defaults; RAK values are used here only as the published UAE reference).

## 1. Requirements table

| id | discipline | lifecycle phase | requirement (paraphrased) | value | unit | applies | source file | page | clause |
|---|---|---|---|---|---|---|---|---|---|
| RAK-001 | planning | plot-and-survey | Master-plan planning requirements govern use, FAR, height, floors, setbacks, projections, parking; table defaults apply only when silent | n/a | - | RAK | 2026 | 18 | Art 4, 6.1 |
| RAK-002 | planning | design | Building coverage follows master plan; if unspecified, maximum coverage allowed once setbacks, services, entrances, parking and open recreation space are provided | max coverage (unspecified) | - | RAK | 2026 | 18 | 6.1(1a) |
| RAK-003 | planning | design | 2023 only / differs: built-up ratio capped at 65% of plot; remaining 35% open/recreational | 65 | % plot | RAK | 2023 | 14 | 6.1(1) |
| RAK-004 | planning | design | 2023 only / differs: 50% of the open/recreational area may be covered by light open shades or temporary majlis | 50 | % of open area | RAK | 2023 | 14 | 6.1(1) |
| RAK-005 | planning | design | Part of open area may be covered by light open structures (tents, Bayt Al Sha'ar, canopies, temporary majlis) | n/a | - | RAK | 2026 | 18 | 6.1(1a) |
| RAK-006 | planning | design | Only one residential villa per plot; it is the principal building | 1 | villa/plot | RAK | 2026 | 19 | 6.1 Villa |
| RAK-007 | architecture | design | Villa minimum programme: living room, two bedrooms and associated services; one family suite per floor | 2 | bedrooms min | RAK | 2026 | 19 | 6.1 Villa |
| RAK-008 | architecture | design | 2023 only / differs: villa must contain at least three living spaces, a hall and services | 3 | living spaces | RAK | 2023 | 14 | 6.1(3a) |
| RAK-009 | architecture | design | Villa may not be subdivided into apartments/independent units; private residential use only, no commercial use | n/a | - | RAK | 2026 | 35 | 6.16(1) |
| RAK-010 | architecture | design | Villa extension must connect via a direct primary internal space on all floors; single main entrance; facade integrated with existing | 1 | main entrance | RAK | 2026 | 35 | 6.16(2) |
| RAK-011 | planning | design | Townhouse configuration between adjacent plots allowed per Municipality conditions | n/a | - | RAK | 2026 | 18 | 6.1(1b) |
| RAK-012 | planning | design | Villa setback from street/building line and from neighbour/other boundaries (merged cell in table; image checked) | 1.50 | m | RAK | 2026 | 20 | 6.2 Table 1 |
| RAK-013 | planning | design | 2023 only / differs: villa front (street) setback 2.00 m, side/other 1.50 m | 2.00 / 1.50 | m | RAK | 2023 | 15 | 6.2 Table 1 |
| RAK-014 | planning | design | Majlis and guard service blocks: no setback required | 0 | m | RAK | 2026 | 20 | 6.2 Table 1 |
| RAK-015 | planning | design | Service block: no setback, or 1.50 m where it has openings or is not on the boundary | 0 or 1.50 | m | RAK | 2026 | 20 | 6.2 Table 1 |
| RAK-016 | planning | design | Where majlis/guard/garage block sits on front boundary, first-floor setbacks still apply; vehicle access/manoeuvring not impaired | n/a | - | RAK | 2026 | 20-21 | 6.2(2) |
| RAK-017 | planning | design | Service block merged with villa: villa setbacks apply to the outer boundary of the combined building | n/a | - | RAK | 2026 | 21 | 6.2(3) |
| RAK-018 | planning | design | No structure inside required setbacks except open shelters (pergolas) and open car parking | n/a | - | RAK | 2026 | 21 | 6.2(4) |
| RAK-019 | civil-site | design | Account for utility lines in setbacks; no architectural/structural element may extend past plot boundary | 0 | m overhang | RAK | 2026 | 21 | 6.2(5) |
| RAK-020 | planning | design | 2023 only: internal setback between villa and service blocks, or between service blocks, not under 1.50 m (not restated in 2026) (?) | 1.50 | m | RAK | 2023 | 16 | 6.2(2) |
| RAK-021 | planning | design | Setbacks measured from plot boundary and applied from ground floor up | n/a | - | RAK | 2026 | 102 | Art 23(1-2) |
| RAK-022 | civil-site | design | Underground water tanks, septic tanks and similar kept 1.50 m from building walls | 1.50 | m | RAK | 2026 | 103 | Art 23(8) |
| RAK-023 | planning | design | Caravans/temporary structures kept 1.20 m from building walls | 1.20 | m | RAK | 2026 | 103 | Art 23(9) |
| RAK-024 | planning | design | Fire engine access route within plot may be required, per UAE Fire Code Ch.2 | n/a | - | RAK | 2026 | 103 | Art 23(11) |
| RAK-025 | architecture | design | Ground-floor finished level of villa/service blocks: at most 1.50 m above approved design level at main entrance | 1.50 | m max | RAK | 2026 | 22 | 6.3(1) |
| RAK-026 | architecture | design | Ground-floor finished level at least 0.90 m above external ground level | 0.90 | m min | RAK | 2026 | 22 | 6.3(1) |
| RAK-027 | architecture | design | Majlis/guard room on boundary wall: floor at least 0.30 m above outside sidewalk | 0.30 | m min | RAK | 2026 | 22 | 6.3(1) |
| RAK-028 | architecture | design | 2023 only / differs: floor at least 0.45 m above outside ground; majlis/guard 0.15 m above sidewalk | 0.45 / 0.15 | m | RAK | 2023 | 18 | 6.3(1) |
| RAK-029 | civil-site | design | Finished floor at least 0.90 m above adjacent road level to protect from rainwater | 0.90 | m min | RAK | 2026 | 148 | Art 38(2) |
| RAK-030 | civil-site | design | Level differences to road resolved inside plot per approved level certificate; no steps or works outside plot | 0 | m outside plot | RAK | 2026 | 22-23 | 6.3(3) |
| RAK-031 | civil-site | design | Service-block excavation level referenced to lower of adjacent design levels if the difference is within 1.50 m | 1.50 | m max diff | RAK | 2026 | 22 | 6.3(2) |
| RAK-032 | planning | design | Default floors: villa = ground + first + roof floor + basement; service blocks = ground + basement only | G+1+roof+B | floors | RAK | 2026 | 23 | 6.3(4) |
| RAK-033 | planning | design | 2023 only: service block external height max 6.00 m from street/sikka/neighbour side | 6.00 | m | RAK | 2023 | 18 | 6.3(4) |
| RAK-034 | architecture | design | 2023 only: ground-floor-only villa may have roof floor up to 4.50 m clear for future conversion to first floor | 4.50 | m | RAK | 2023 | 18 | 6.3(5) |
| RAK-035 | architecture | design | Roof parapet height after finishes and insulation (Art 6 villa rule) | 1.00-2.00 | m | RAK | 2026 | 23 | 6.3(5) |
| RAK-036 | architecture | design | General roof-floor rule: parapet 1.00-1.80 m (villa clause 6.3 allows up to 2.00; use villa clause) | 1.00-1.80 | m | RAK | 2026 | 101,110 | Art 22(3), 28(3) |
| RAK-037 | architecture | design | Unusable aesthetic roof-parapet projection allowed | 1.00 | m | RAK | 2026 | 34 | 6.14(b) |
| RAK-038 | architecture | design | Residential floor clear internal height, floor finish to underside of structural ceiling | 2.70 min / 4.50 max | m | RAK | 2026 | 24 | 6.3(6) Table 2 |
| RAK-039 | architecture | design | 2023 only / differs: residential floor clear height 3.00 min | 3.00 | m min | RAK | 2023 | 19 | Table 2 |
| RAK-040 | architecture | design | Basement clear height (below beams and suspended services) | 2.50 min / 3.50 max | m | RAK | 2026 | 24 | Table 2 |
| RAK-041 | architecture | design | Roof floor clear height | 2.70 min / 3.50 max | m | RAK | 2026 | 24 | Table 2 |
| RAK-042 | architecture | design | Clear height under staircase | 2.30 min | m | RAK | 2026 | 24 | Table 2 |
| RAK-043 | architecture | design | Corridor clear height in other residential buildings | 2.70 min | m | RAK | 2026 | 101 | Art 22(5) |
| RAK-044 | architecture | design | Covered parking clear height below beams and services | 2.50 min | m | RAK | 2026 | 101 | Art 22(4) Table 48 |
| RAK-045 | planning | design | Building height may not exceed the master-plan approved height | n/a | - | RAK | 2026 | 24 | Table 2 note |
| RAK-046 | planning | design | Height-exempt elements: chimneys, tanks, lift/stair shafts, antennas, pergolas, parapet parts; not usable for residence | n/a | - | RAK | 2026 | 101-102 | Art 22(8) |
| RAK-047 | architecture | design | Permitted service blocks: majlis, kitchen block (store, ironing, laundry), maid-room block, guard/driver room, gate/garage, sports, electrical/pool-pump room | 7 | block types | RAK | 2026 | 24-25 | 6.4 |
| RAK-048 | architecture | design | One extra bedroom allowed within each of the majlis annex and kitchen annex | 1 | bedroom per annex | RAK | 2026 | 25 | 6.4(1) |
| RAK-049 | architecture | design | 2023 only / differs: two bedrooms total in majlis + kitchen blocks; max six service blocks | 2 / 6 | count | RAK | 2023 | 19-20 | 6.4 |
| RAK-050 | architecture | design | Service blocks serve the villa only; no independent or commercial use; roofs may hold tanks and A/C | n/a | - | RAK | 2026 | 25 | 6.4(2) |
| RAK-051 | architecture | design | No main stair to roof of service block adjoining neighbours, nor private street entrance, unless approved | n/a | - | RAK | 2026 | 25 | 6.4(2) |
| RAK-052 | planning | design | Vacant-plot service block application: at least one block holds a living room and two bedrooms | 2 | bedrooms | RAK | 2026 | 25 | 6.4(3a) |
| RAK-053 | planning | design | Total service-block area on vacant plot (2026) | 50 | % of plot max | RAK | 2026 | 25 | 6.4(3b) |
| RAK-054 | planning | design | 2023 only / differs: service blocks max 25% of plot and 70% of villa ground-floor area | 25 / 70 | % | RAK | 2023 | 20 | 6.4(2-3) |
| RAK-055 | architecture | design | Service spaces distributed by corridor, liwan or lobby | n/a | - | RAK | 2026 | 25 | 6.4(4) |
| RAK-056 | architecture | design | Gate counts as a service block if roofed with width at least 1.00 m; columns-only gate does not | 1.00 | m roof width | RAK | 2026 | 25 | 6.4(5) |
| RAK-057 | planning | design | Service blocks may occupy at most this share of street-side boundary-wall length | 50 | % | RAK | 2026 | 25 | 6.4(6) |
| RAK-058 | architecture | design | Service blocks linear along boundary or L-shaped, without harming vehicle access/manoeuvring | n/a | - | RAK | 2026 | 25 | 6.4(6) |
| RAK-059 | architecture | design | No service-room openings (bath, kitchen) or A/C units facing street/lane; rain from block not directed to neighbours | n/a | - | RAK | 2026 | 25-26 | 6.4(7) |
| RAK-060 | architecture | design | First floor may extend over service blocks as villa expansion, with villa setbacks; accessed only through the villa | n/a | - | RAK | 2026 | 26 | 6.4(8-9) |
| RAK-061 | architecture | design | 2023 only: sports block gym must be at least 70% of the sports block | 70 | % | RAK | 2023 | 20 | 6.4(7) |
| RAK-062 | architecture | design | Basement allowed with 1.50 m minimum setback from plot boundary on all sides | 1.50 | m | RAK | 2026 | 26 | 6.5(1) |
| RAK-063 | architecture | design | 2023 only / differs: one basement only; front setback 2.00 m, others 1.50 m | 2.00 / 1.50 | m | RAK | 2023 | 21 | 6.5(1) |
| RAK-064 | architecture | design | Villa basement not for residential/living/kitchen use unless level/light solutions via open-to-sky courtyard and escape exit; Civil Defence applies to kitchens | n/a | - | RAK | 2026 | 26-27 | 6.5(2) |
| RAK-065 | architecture | design | General basement uses: parking, building utilities, building recreational (play, gym, health club); never independent of main building | n/a | - | RAK | 2026 | 107-108 | Art 26(3) |
| RAK-066 | architecture | design | Basement reached by internal stair from villa/service block; at least one external escape courtyard | 1 | courtyard min | RAK | 2026 | 27 | 6.5(3) |
| RAK-067 | architecture | design | If escape courtyard deeper than 1.20 m, its shortest side must be at least the depth below design level | 1.20 | m trigger | RAK | 2026 | 27 | 6.5(3) |
| RAK-068 | architecture | design | Secondary basement emergency exit independent of main escape stair | 1 | exit | RAK | 2026 | 27 | 6.5(3) |
| RAK-069 | structure | substructure | Prevent groundwater seepage through basement walls/floor and stormwater entry; waterproof basement by approved methods; provide drainage means | n/a | - | RAK | 2026 | 27,108 | 6.5(4), Art 26(8-9) |
| RAK-070 | architecture | design | Basement not counted in coverage; may span full plot but roof outside ground footprint no higher than design level; max finished basement ceiling above design level | 1.20 | m max | RAK | 2026 | 107-108 | Art 26(1,2,5) |
| RAK-071 | architecture | design | No basement part, foundation or ramp outside plot boundary or street building line | 0 | m outside | RAK | 2026 | 108 | Art 26(7) |
| RAK-072 | construction | site-mobilisation | Excavation shoring beyond plot needs neighbour consent and structural design approval; protect neighbours during excavation, dewatering, piling, basement pours | n/a | - | RAK | 2026 | 108,185 | Art 26(8), 56(3) |
| RAK-073 | architecture | design | Basement parking: parking dimensions, ramp slope and width rules apply | n/a | - | RAK | 2026 | 27 | 6.5(6) |
| RAK-074 | architecture | design | Roof floor allowed up to full first-floor roof area with 1.50 m setback from all building boundaries; RC or equivalent frame | 1.50 | m setback | RAK | 2026 | 28 | 6.6(1) |
| RAK-075 | architecture | design | General (non-villa) roof floor cap is 35% of top-floor area, 1.50 m front setback (villa clause 6.6 overrides) | 35 | % | RAK | 2026 | 110 | Art 28(2) |
| RAK-076 | architecture | design | 2023 only / differs: villa roof floor max 50% of first-floor area | 50 | % | RAK | 2023 | 22 | 6.6(3) |
| RAK-077 | architecture | design | Residential rooms and living spaces allowed on villa roof floor; distribution lobby in front of stair/lift, enclosed against rain | n/a | - | RAK | 2026 | 28 | 6.6(2-3) |
| RAK-078 | architecture | design | Roof-floor pool allowed with pergola; pool height above roof level max | 2.40 | m | RAK | 2026 | 28 | 6.6(4) |
| RAK-079 | architecture | design | No structures above roof-floor ceiling/pool except lift machine room (minimum height), water tanks, central A/C equipment | n/a | - | RAK | 2026 | 28 | 6.6(5) |
| RAK-080 | architecture | design | Roof-pool pergola: setback from building boundary, overhang beyond pool, height above pool level | 1.50 / 1.50 / 3.00 | m | RAK | 2026 | 105 | Art 25.1(2) |
| RAK-081 | architecture | design | Pergolas in open areas/setbacks need open void at least this share and height max | 50 / 3.00 | % / m | RAK | 2026 | 105 | Art 25.1(1) |
| RAK-082 | architecture | design | Rooftop residential spaces accessed only via lift lobby or stair core | n/a | - | RAK | 2026 | 149 | Art 38(9) |
| RAK-083 | architecture | design | Roof equipment (tanks, dishes, A/C) located and concealed in plans; none on roofs adjoining boundary wall unless hidden in parapet/enclosure; counts toward height | n/a | - | RAK | 2026 | 110,149 | Art 28(4), 38(5) |
| RAK-084 | planning | design | Minimum parking spaces inside villa plot | 2 | spaces | RAK | 2026 | 31 | 6.9 C |
| RAK-085 | architecture | design | Parking space size, 90 degree, 2.5 m wide; up to 5.1 m long allowed for small cars within caps (25% if plot under 30 m long, 10% if 30 m+) | 2.5 x 5.5 | m | RAK | 2026 | 129 | Table 55 |
| RAK-086 | architecture | design | Aisle width for 90 degree parking (one-way / two-way, 2 values shown) | 5.5 / 6.0 | m | RAK | 2026 | 129 | Table 55 |
| RAK-087 | civil-site | design | Parking-area entrance width for villa on plot under 1,000 m2: single combined entry 4.5 m; separate entry/exit 3.0 m each (? merged table) | 4.5 / 3.0 | m | RAK | 2026 | 123 | Table 52 (?) |
| RAK-088 | civil-site | design | Parking floor longitudinal or cross slope max; 2% max on routes for wheelchairs | 4 / 2 | % | RAK | 2026 | 127 | 32.2 |
| RAK-089 | civil-site | design | Basement ramp slope max straight / curved / spiral; min single-lane width 2.50 m (straight 3.00 m) | 12 / 12 / 8 | % | RAK | 2026 | 126 | Table 53 |
| RAK-090 | civil-site | design | Wheel stops where parking faces wall/boundary; max height / min width | 12 / 20 | cm | RAK | 2026 | 120 | 32.2.1(4) |
| RAK-091 | electrical | design | EV charging provision per Barjeel regulation item 403.03 / Table 15 | n/a | - | RAK | 2026 | 120 | 32.1(15) |
| RAK-092 | civil-site | design | Vehicular entrance clear width | 3.00-6.10 | m | RAK | 2026 | 31 | 6.9 A |
| RAK-093 | civil-site | design | Main gate canopy clear height; may be reduced only if fire-appliance stop is within 60 m of every point of plot | 4.50 | m min | RAK | 2026 | 31 | 6.9 A |
| RAK-094 | civil-site | design | One vehicular entrance unless planning says otherwise; not on plot corner chamfer; at least 6 m from local-road intersection and from three-way junction | 6 | m | RAK | 2026 | 30-31 | 6.9 A |
| RAK-095 | civil-site | design | 2023 only / differs: entrance 4.00 m from chamfer; gate max total height 6.00 m | 4.00 / 6.00 | m | RAK | 2023 | 25 | 6.9 A |
| RAK-096 | civil-site | design | Pedestrian entrance width | 1.00-2.00 | m | RAK | 2026 | 31 | 6.9 B |
| RAK-097 | civil-site | design | Pedestrian entrances: max two facing main road, one from other roads/sikka | 2 / 1 | count | RAK | 2026 | 31 | 6.9 B |
| RAK-098 | architecture | design | Minimum room area and dimension: living/dining | 12.00 / 3.00 | m2 / m | RAK | 2026 | 33 | 6.12 Table 3 |
| RAK-099 | architecture | design | Bedroom | 12.00 / 3.00 | m2 / m | RAK | 2026 | 33 | Table 3 |
| RAK-100 | architecture | design | Office | 10.00 / 2.50 | m2 / m | RAK | 2026 | 33 | Table 3 |
| RAK-101 | architecture | design | Open kitchen | 7.00 / 2.50 | m2 / m | RAK | 2026 | 33 | Table 3 |
| RAK-102 | architecture | design | Pantry / preparation kitchen | 4.00 / 1.80 | m2 / m | RAK | 2026 | 33 | Table 3 |
| RAK-103 | architecture | design | Guard / servant (maid) room | 7.00 / 2.20 | m2 / m | RAK | 2026 | 33 | Table 3 |
| RAK-104 | architecture | design | Bathroom, incl. maid/guard bathroom | 3.00 / 1.50 | m2 / m | RAK | 2026 | 34 | Table 3 |
| RAK-105 | architecture | design | Toilet (WC) | 1.80 / 1.10 | m2 / m | RAK | 2026 | 34 | Table 3 |
| RAK-106 | architecture | design | Villa provides bathrooms, toilets, kitchens with all sanitary fixtures | n/a | - | RAK | 2026 | 34 | 6.13 |
| RAK-107 | architecture | design | Internal corridor clear width between rooms in villa (2026) | 1.10 min | m | RAK | 2026 | 33 | 6.11 |
| RAK-108 | architecture | design | Internal corridors between units (general) | 1.20 min | m | RAK | 2026 | 150 | Art 39.2 |
| RAK-109 | architecture | design | 2023 only: villa internal corridor 1.20 m min | 1.20 | m | RAK | 2023 | 27 | 6.11 |
| RAK-110 | architecture | design | Main door of residence; stair door | 1.10 min | m | RAK | 2026 | 111 | Art 29.2 Table 49 |
| RAK-111 | architecture | design | Bedroom and office doors; kitchen doors | 1.00 min | m | RAK | 2026 | 112 | Table 49 |
| RAK-112 | architecture | design | Bathroom and toilet doors | 0.90 min | m | RAK | 2026 | 112 | Table 49 |
| RAK-113 | architecture | design | Minimum door height; typical-floor doors must not open straight onto outdoors or stair steps | 2.20 | m | RAK | 2026 | 112 | Art 29.2 |
| RAK-114 | architecture | design | Every habitable room, kitchen, hall, corridor, stairwell needs a lighting/ventilation opening | n/a | - | RAK | 2026 | 111 | Art 29.1(1) |
| RAK-115 | architecture | design | Opening area for residential rooms | 10 | % floor area min | RAK | 2026 | 111 | Art 29.1(1) |
| RAK-116 | architecture | design | Opening area for service rooms (kitchen, bath, WC, store, stair) | 5 | % floor area min | RAK | 2026 | 111 | Art 29.1(1) |
| RAK-117 | architecture | design | Ceiling openings may count if open to outside air, not in sleeping rooms, with mechanical opener at 1.00 m | 1.00 | m | RAK | 2026 | 111 | Art 29.1(2) |
| RAK-118 | architecture | design | Villa main staircase may use indirect ventilation/lighting; mechanical/artificial lighting needs Civil Defence approval | n/a | - | RAK | 2026 | 111 | Art 29.1(3) |
| RAK-119 | architecture | design | Cross/secondary ventilation needed where room depth exceeds this multiple of width | 3 | x width | RAK | 2026 | 112 | Art 29.3(1) |
| RAK-120 | architecture | design | Toilets, bathrooms, stairs, small pantries, corridors may use mechanical vent and artificial light instead of natural | n/a | - | RAK | 2026 | 112 | Art 29.3(3) |
| RAK-121 | architecture | design | Open kitchen may merge with living room if living room is ventilated from opposite side plus mechanical kitchen ventilation | n/a | - | RAK | 2026 | 112 | Art 29.3(4) |
| RAK-122 | architecture | design | No openings toward neighbours unless required setback met | n/a | - | RAK | 2026 | 112 | Art 29.3(5) |
| RAK-123 | architecture | design | Windows with A/C unit attached do not count as ventilation openings; only openable part open to outside air counts | n/a | - | RAK | 2026 | 113 | Art 29.3(7) |
| RAK-124 | architecture | design | Window sill min height unless balcony or guard of this height; guards where level change exceeds 1.00 m | 1.00 | m | RAK | 2026 | 112 | Art 29.3(6) |
| RAK-125 | architecture | design | Light well for bath/toilet; pantry light well alike (or mechanical vent) | 0.64 area / 0.80 width | m2 / m | RAK | 2026 | 113 | Art 30.1 |
| RAK-126 | architecture | design | Closed kitchen light well | 7.00 area / 2.00 width | m2 / m | RAK | 2026 | 113 | Art 30.1 |
| RAK-127 | architecture | design | Open-plan kitchens need no light well but villas with a main kitchen are excepted; mechanical ventilation required | n/a | - | RAK | 2026 | 113 | Art 30.1 |
| RAK-128 | architecture | design | External courtyard: width at least depth; its openings not counted if window-to-boundary distance exceeds courtyard width | n/a | - | RAK | 2026 | 29 | 6.7(3-4) |
| RAK-129 | architecture | design | 2023 only / differs: external courtyard min width 1.50 m if depth over 1.50 m | 1.50 | m | RAK | 2023 | 23 | 6.7 |
| RAK-130 | architecture | design | Internal courtyard serving all rooms of unit | 20.25 area / 4.50 side | m2 / m | RAK | 2026 | 114 | Art 30.2(1) |
| RAK-131 | architecture | design | Courtyard where some rooms also face street: area (H/3)^2 | 9.00 / 3.00 side | m2 / m | RAK | 2026 | 114 | Art 30.2(2) |
| RAK-132 | architecture | design | Courtyard/light-well: maintenance access width, drainage fittings, wall thickness, open top (or lateral openings 1x or 1.5x area if roofed) | 0.70 / 20 | m / cm | RAK | 2026 | 114-115 | Art 30 general |
| RAK-133 | architecture | design | Maximum glazing share of facade in residential buildings | 40 | % | RAK | 2026 | 98 | Art 21(3) |
| RAK-134 | architecture | design | Facade guidance (colours, cladding) applies to non-private buildings; private villas excluded, but harmony with boundary wall required | n/a | - | RAK | 2026 | 34,97 | 6.15, Art 21 |
| RAK-135 | architecture | finishes | Facade cladding tiles mechanically fixed; adhesive-only fixing banned on upper floors (from Art 21, general; applicability to villas (?)) | n/a | - | RAK | 2026 | 98 | Art 21(2) |
| RAK-136 | architecture | design | No projecting or window-type A/C units on facades; all A/C on roofs and not visible from outside | n/a | - | RAK | 2026 | 100,149 | Art 21(8), 38(6) |
| RAK-137 | architecture | design | A/C unit at least 1.00 m from neighbouring property boundaries | 1.00 | m | RAK | 2026 | 169 | Art 45 |
| RAK-138 | architecture | design | Entrance canopy clear height and street projection (Art 21 general) | 2.50 / 1.50 | m | RAK | 2026 | 100 | Art 21(6) |
| RAK-139 | architecture | design | Aesthetic unusable projection from window sill within setbacks, max 0.30 m, starting at least 1.00 m high | 0.30 | m | RAK | 2026 | 34 | 6.14(a) |
| RAK-140 | architecture | design | Boundary-wall ornament projection facing street: 0.30 m if at least 2.50 m above design level; 0.15 m below | 0.30 / 0.15 | m | RAK | 2026 | 34 | 6.14(c) |
| RAK-141 | architecture | design | No projection or structural works outside plot on neighbour sides | 0 | m | RAK | 2026 | 34,103 | 6.14(d), Art 24(2) |
| RAK-142 | architecture | design | Boundary walls allowed on all plot sides including structure; height approved from full perimeter wall design | n/a | - | RAK | 2026 | 29-30 | 6.8(1,4) |
| RAK-143 | architecture | design | 2023 only: boundary wall height 2.20 to 4.00 m from design level | 2.20-4.00 | m | RAK | 2023 | 24 | 6.8(4) |
| RAK-144 | architecture | design | No internal boundary walls inside the villa plot | n/a | - | RAK | 2026 | 30 | 6.8(3) |
| RAK-145 | architecture | design | Boundary wall may be set back inside plot on street side for level steps; steps never outside plot | n/a | - | RAK | 2026 | 30 | 6.8(2) |
| RAK-146 | architecture | design | No service openings outward on blocks/boundary buildings except majlis entrance/windows, guard window, gates facing sikka | n/a | - | RAK | 2026 | 30 | 6.8(5) |
| RAK-147 | electrical | design | Electricity room may sit on front boundary wall, joined to service block at same height | n/a | - | RAK | 2026 | 30 | 6.8(6) |
| RAK-148 | architecture | design | 2023 only: boundary wall permitted only once roof built to at least 10% of plot area on granted plots (?) | 10 | % | RAK | 2023 | 24 | 6.8(7) |
| RAK-149 | architecture | design | Villa needs at least one internal stair connecting all floors, structural material fire-resistant 2 hours; structural design/calcs by specialised company | 2 | h fire rating | RAK | 2026 | 32 | 6.10 |
| RAK-150 | architecture | design | External stair for maintenance only; not on street-facing facade | n/a | - | RAK | 2026 | 32 | 6.10 |
| RAK-151 | architecture | design | Stair clear width in residential buildings; landing no narrower than stair | 1.10 min | m | RAK | 2026 | 154 | Art 41.2(1) |
| RAK-152 | architecture | design | Riser height max | 18 | cm | RAK | 2026 | 154 | Art 41.2(2) |
| RAK-153 | architecture | design | Tread (going) | 28-32 | cm | RAK | 2026 | 154 | Art 41.2(2) |
| RAK-154 | architecture | design | Proportion rule: 2 x riser + tread | 60-65 | cm | RAK | 2026 | 154 | Art 41.2(2) |
| RAK-155 | architecture | design | Max consecutive steps in one flight (spiral/special excepted); uniform steps per floor | 14 | steps | RAK | 2026 | 154 | Art 41.2(2-3) |
| RAK-156 | architecture | design | Stair headroom above any step | 2.40 | m min | RAK | 2026 | 154 | Art 41.2(4) |
| RAK-157 | architecture | design | Door at stair edge: minimum clear distance between door and first step; no winders | 1.10 | m | RAK | 2026 | 154 | Art 41.1(3) |
| RAK-158 | architecture | design | Stair guardrail height; openings max width; slip-resistant non-combustible rule excludes villas | 1.10 / 13 | m / cm | RAK | 2026 | 156 | Art 41.4 |
| RAK-159 | fire | design | Single exit stair allowed where one residential unit served, height up to 15 m, 2 h enclosure discharging outside, 1.20 m wide (applicability to villa per Civil Defence (?)) | 15 / 1.20 | m | RAK | 2026 | 152 | Table 61 R-C |
| RAK-160 | fire | design | Exit stairs (non-villa buildings): width 1.20 m; riser max 17 cm; 3-14 steps per flight; 1 h smoke-proof self-closing doors opening outward | 1.20 / 17 | m / cm | RAK | 2026 | 154-156 | Art 41.3 |
| RAK-161 | fire | design | Escape stair serving upper floors must not continue to basement; separate basement stair or fire barrier | n/a | - | RAK | 2026 | 155 | Art 41.3(10) |
| RAK-162 | fire | design | Fire-engine access rules table not applicable to private villas; villa compounds: stop point within 60 m of any point on plot | 60 | m | RAK | 2026 | 147-148 | Table 60 notes |
| RAK-163 | fire | design | Civil Defence "UAE Fire Prevention, Safety and Life Protection Code" is primary reference; external cladding and fire-rated doors per Civil Defence | n/a | - | RAK | 2026 | 146-147 | Art 36 |
| RAK-164 | fire | design | No fixed barriers on upper-floor window openings unless easily openable | n/a | - | RAK | 2026 | 147 | Art 36(8) |
| RAK-165 | fire | design | Villas may use approved modern structural systems, all fire-resistant per Civil Defence | n/a | - | RAK | 2026 | 35 | 6.16(3) |
| RAK-166 | architecture | design | Elevator: not mandatory for villas; travel-distance and machine-room rules apply if fitted (machine room 10-32 C, sealed vs dust/rain); shaft has no expansion joints | 10-32 | deg C | RAK | 2026 | 157,160-161 | Art 42 |
| RAK-167 | architecture | design | Accessibility reference: UAE Code for Built Environment for People of Determination (Cabinet Res 1/1 of 2019); private villas not specifically required | n/a | - | RAK | 2026 | 136 | Art 34 |
| RAK-168 | architecture | design | Ramp (when provided): width at least 1.20 m, slope max 1:12 (1:10 if justified), single run max 10 m with landing, solid side rail above 0.50 m rise | 1.20 / 1:12 | m | RAK | 2026 | 137,141-142 | Art 34.1, 34.4 |
| RAK-169 | architecture | design | Wheelchair turning space in accessible restroom; entrance level approach min width 1.20 m | 1.50 / 1.20 | m dia / m | RAK | 2026 | 138,142 | Art 34.1(3), 34.4(13) |
| RAK-170 | thermal-envelope | design | Thermal and acoustic insulation in roofs and walls; follow Barjeel Green Building regulation for envelope, cooling load, lighting | n/a | - | RAK | 2026 | 143,148 | Art 35.1(1), 37(6) |
| RAK-171 | thermal-envelope | envelope | Roof slab gets moisture and thermal insulation layers per consultant's approved design | n/a | - | RAK | 2026 | 148 | Art 37(2) |
| RAK-172 | thermal-envelope | envelope | Moisture insulation on bathroom, kitchen and toilet floors | n/a | - | RAK | 2026 | 148 | Art 37(1) |
| RAK-173 | thermal-envelope | substructure | Moisture insulation around foundations up to this height above natural ground | 30 | cm | RAK | 2026 | 148 | Art 37(3) |
| RAK-174 | construction | envelope | External wall and roof materials homogeneous, non-absorbent, durable, dimensionally stable, fire-resistant where exposed, resistant to fungus, rodents, insects | n/a | - | RAK | 2026 | 148 | Art 37(5) |
| RAK-175 | construction | envelope | Corrosion-prone metals (esp. drainage/water pipes) coated and maintained | n/a | - | RAK | 2026 | 148 | Art 37(4) |
| RAK-176 | construction | superstructure | Minimum thickness, all external walls and internal partitions between rooms and corridors | 20 | cm | RAK | 2026 | 149 | Art 38(7) |
| RAK-177 | construction | superstructure | 2023 only: external walls min thickness (partitions not stated) | 20 | cm | RAK | 2023 | 27 | 6.12 note |
| RAK-178 | construction | substructure | Approved pesticide (termite control) in ground-floor slab and wherever needed | n/a | - | RAK | 2026 | 144 | Art 35.2(1) |
| RAK-179 | construction | site-mobilisation | Noise at site limit: 55 dB (07:00-20:00), 45 dB (20:00-07:00); work not after 20:00 or before 06:00 in inhabited areas | 55 / 45 | dB | RAK | 2026 | 144 | Art 35.2(4,7b) |
| RAK-180 | construction | site-mobilisation | Dust control: water spray, covered vehicle entrances, no direct debris dropping from upper floors, safe materials transport | n/a | - | RAK | 2026 | 145 | Art 35.2(7d) |
| RAK-181 | construction | site-mobilisation | Existing perennial trees cannot be removed without EPDA approval; stop work on finding antiquities or damaging utilities | n/a | - | RAK | 2026 | 144 | Art 35.2(3,6) |
| RAK-182 | construction | site-mobilisation | Store materials in proportion to site size; petroleum/chemicals in confined supervised area; sort and remove waste | n/a | - | RAK | 2026 | 145 | Art 35.2(10-11) |
| RAK-183 | architecture | design | No asbestos roofing or other health-harming material | n/a | - | RAK | 2026 | 143 | Art 35.1(5) |
| RAK-184 | architecture | design | Privacy and screening via approved boundary walls separating plots | n/a | - | RAK | 2026 | 144 | Art 35.1(7) |
| RAK-185 | civil-site | design | Stormwater kept within plot (courtyards, entrances, roofs, basements); no discharge outside plot into right-of-way except approved connection or tanks | n/a | - | RAK | 2026 | 148-149 | Art 38(3) |
| RAK-186 | plumbing | design | Roof slope to outlets | 1:50 to 1:70 | ratio | RAK | 2026 | 174 | Art 48.4(2) |
| RAK-187 | drainage | design | Gutters, outlets, rain pipes minimum fall; durable material, watertight joints | 1:90 | ratio | RAK | 2026 | 174 | Art 48.4(3) |
| RAK-188 | drainage | design | Rainwater not to sewer/septic/neighbours; A/C condensate and balcony water go to sewer, not street | n/a | - | RAK | 2026 | 174 | Art 48.4(4-5) |
| RAK-189 | plumbing | design | Water supply materials/network per EWE; building connected to public water network | n/a | - | RAK | 2026 | 170 | Art 46 |
| RAK-190 | plumbing | design | Potable tank: raised above floor, cleaning hatch, outlet 6 cm above floor, cleaned each six months, kept from sewer lines | 20 / 6 / 6 | cm / cm / months | RAK | 2026 | 170-171 | Art 47 |
| RAK-191 | plumbing | design | Underground tank reinforced concrete, designed for soil, water and vehicle loads | n/a | - | RAK | 2026 | 171 | Art 47(10) |
| RAK-192 | drainage | design | Sanitary vent pipes: min diameter 5 cm (branches), 7.5 cm (stacks); extend 1 m above highest opening and 2 m horizontally away | 5 / 7.5 / 1 / 2 | cm / cm / m / m | RAK | 2026 | 171 | Art 48.1(5) |
| RAK-193 | drainage | design | Ground-floor drainage connects separately to inspection chamber, not to upper-floor stacks | n/a | - | RAK | 2026 | 171 | Art 48.1(3) |
| RAK-194 | drainage | design | Inspection chamber at each change of direction/gradient/junction; max spacing; cleanouts under floors | 15 / 10 | m | RAK | 2026 | 172 | Art 48.1(8-9) |
| RAK-195 | drainage | design | Buried soil pipes airtight, withstand pressure; bidets to soil stack via deep trap | 3 | m water head | RAK | 2026 | 172 | Art 48.1(6-7) |
| RAK-196 | drainage | design | Septic tank where no public sewer: watertight RC, within plot near street, 1.00 m from buildings/walls, depth below inlet invert, vented, future sewer connection | 1.00 / 1.50 | m | RAK | 2026 | 173-174 | Art 48.3 |
| RAK-197 | drainage | design | Pipes not run through columns, beams, foundations unless approved with pre-formed openings and flexible joints | n/a | - | RAK | 2026 | 172 | Art 48.1(12) |
| RAK-198 | plumbing | design | Water-heater discharge above this temperature cooled before public sewer | 37 | deg C | RAK | 2026 | 173 | Art 48.1(14) |
| RAK-199 | electrical | design | One water meter and one electricity meter per unit; no extra meters for villa annexes, rooftop gym or per-floor split | 1 / 1 | meters | RAK | 2026 | 169 | Art 45 |
| RAK-200 | electrical | design | Meter/electrical rooms approved by EWE; non-combustible door with ventilation and fan; service-room doors open outward | n/a | - | RAK | 2026 | 165,169 | Art 45(2) |
| RAK-201 | ELV | design | Telecom room: single villa and villa complex have no room requirement | n/a | - | RAK | 2026 | 166 | Table 68 |
| RAK-202 | architecture | design | Laundry drying spaces hidden from external view; satellite dishes and equipment architecturally screened | n/a | - | RAK | 2026 | 169 | Art 45 |
| RAK-203 | civil-site | design | Gas cylinders stored covered and ventilated, outside kitchen/living area; no combustibles stored with cylinders | n/a | - | RAK | 2026 | 177 | Art 50 |
| RAK-204 | civil-site | design | Waste collection area inside plot boundary near street; villa (bldg under 250 m2, up to G+3): room 1.00 x 1.50 m, mechanical ventilation, 0.90 m self-closing door (applicability to private villa (?)) | 1.00 x 1.50 | m | RAK | 2026 | 178-179 | Art 51 |
| RAK-205 | civil-site | design | Waste room: floor and walls tiled full height, water point, drain, outward-opening aluminium door, insect screens | n/a | - | RAK | 2026 | 178 | Art 51.1(2) |
| RAK-206 | civil-site | design | Pool setback from building walls and foundations; not beyond street building line | 1.50 | m | RAK | 2026 | 175 | Art 49.1(3) |
| RAK-207 | civil-site | design | Pool permit only after building permit; structural review plus Public Health approval (private pools may be exempted from some rules) | n/a | - | RAK | 2026 | 174 | Art 49.1 |
| RAK-208 | civil-site | design | Overflow-gutter system for water surface 3.8 m2 or larger; skimmer allowed below | 3.80 | m2 | RAK | 2026 | 175 | Art 49.2 |
| RAK-209 | civil-site | design | Pool: ladders where depth over 0.60 m (one per 30 m perimeter); steps-only pools max depth 1 m; deck min width 1.50 m, slope 1:40 away | 0.60 / 1.50 | m | RAK | 2026 | 175-177 | Art 49.3 |
| RAK-210 | civil-site | design | Pool lighting, GFCI on every circuit, child safety cover, depth markings, filtration and disinfection; public pools fenced 1.29 m | 1.29 | m fence | RAK | 2026 | 175-177 | Art 49 |
| RAK-211 | civil-site | external-works | Owner paves (interlock) from plot boundary to street asphalt incl. walkways and parking, with dropped kerbs; completion certificate withheld until done | n/a | - | RAK | 2026 | 135-136 | Art 33 |
| RAK-212 | planning | design | Access/movement study exempt for private villas | n/a | - | RAK | 2026 | 187 | Art 60 |
| RAK-213 | architecture | design | Parts of villa can be reviewed by Technical Committee; its interpretation is official; manuals prevail over regulation where they conflict | n/a | - | RAK | 2026 | 186 | Art 58-59 |
| RAK-214 | approvals | approvals | Material quality: authority may require tests for materials not approved in the Emirate per Building Materials Quality Guide | n/a | - | RAK | 2026 | 183 | Art 52 |
| RAK-215 | approvals | approvals | Permit conditions: site safety, neighbour protection, consultant certificates for specialised inspections, notify authority if supervising office withdraws | n/a | - | RAK | 2026 | 185 | Art 56 |
| RAK-216 | approvals | construction | Changes to permitted drawings or design office during works need approval; may need amended/additional permit | n/a | - | RAK | 2026 | 185-186 | Art 57 |
| RAK-217 | approvals | approvals | Plot level certificate (approved design level) is baseline for all floor and drainage levels | n/a | - | RAK | 2026 | 22 | 6.3(3) |
| RAK-218 | approvals | completion-handover | Completion certificate and utility connection approval issued only after parking and walkways executed per approved design | n/a | - | RAK | 2026 | 136 | Art 33(7) |

## 2. Required drawings and documents

- Master-plan planning requirements / site plan and approved design (level) certificate for the plot (2026 p18, p22).
- Architectural plans showing setbacks, levels, heights, floors, entrances, parking (2026 p20-23, 30-31).
- Full perimeter boundary-wall design for height approval (2026 p30).
- Structural design, specification and calculations for the villa staircase, prepared by a specialised company (2026 p32).
- Excavation shoring structural design where shoring goes beyond plot (2026 p108).
- Roof plan locating tanks, dishes, A/C and facade treatment (2026 p110-111).
- Sanitary works plans approved by the authority (2026 p171).
- Structural/engineering review documents for swimming pool; Public Health preliminary approval (2026 p174).
- Cladding fixing details and glass samples with U-value, shading coefficient, light transmittance, on request (2026 p98; facade rule, mainly non-private).
- Consultant certificates for specialised inspection/monitoring works (2026 p185).
- Modified plans and data when changing permitted design or design office (2026 p185-186).
- Structural canopy calculations for parking canopies (2026 p106; outside-plot canopies).
- Civil Defence approval of stair-enclosure and pump-room areas within architectural plans (2026 p146).
- Utility coordination: EWE electrical-room approval; service inlet/outlet locations before final drawings (2026 p165).
- Environmental approval (EPDA) where uses cause pollution (2026 p143).
- 2023 edition notes the same permit conditions at Art 51-52 (2023 p136-137).

## 3. Inspections, tests, certificates

- Building permit before pool construction (2026 p174).
- Level certificate (approved design level) (2026 p22).
- Civil Defence approvals for stairs, cladding, gate height reduction, kitchens in basement, mechanical lighting of stairs (2026 p27, 31, 111, 146).
- Authority-requested material tests (2026 p183).
- Specialised-inspection certificates from engineering offices (2026 p185).
- EWE approval for electrical rooms (2026 p165).
- Public Health Department approval for pool licensing (2026 p174).
- Hydrostatic/airtight standard for soil pipes: 3 m water head (2026 p172).
- Annual gas connection and pipeline inspection by owner (2026 p177).
- Water tank cleaning at least every six months (2026 p170).
- Municipality inspectors may enter to check water tanks (2026 p171).
- Completion certificate and utility connection approval conditional on external paving/parking built to plan (2026 p136).
- Environmental/pesticide treatment for termites in ground slab (2026 p144).

## 4. Gaps (not covered by these two RAK files)

- Concrete grades, cover, rebar, structural loads, soil investigation and foundation design: refer to structural codes cited only by name; no values in these files.
- Blockwork type, density, strength, mortar, plaster thickness and finish specifications: only a 20 cm minimum wall thickness is stated.
- Waterproofing membrane types and test methods (ponding), insulation thickness and U-values: delegated to the Barjeel Green Building regulation; not in these files.
- Fire: travel distances, alarms, extinguishers, sprinklers, fire-rated door ratings for villas: delegated to Civil Defence UAE Fire Code.
- MEP: electrical circuit/cable/socket counts, DB, earthing, lighting levels, HVAC sizing, plumbing sizes, water tank capacity: not given (EWE and Barjeel).
- Inspection stages (foundation, slab, MEP, final) and the exact permit/NOC/completion workflow: only referenced, not described.
- Boundary-wall height in 2026 (no number); service-block height limit in 2026; majlis/maid-room special room sizes beyond Table 3; kitchen service counters; fence/railing detail for villa balconies.
- Accessibility inside private villas: no mandatory requirements (only public-building rules); no villa lift requirement.
- Abu Dhabi and Dubai values (setbacks, coverage, heights) differ; RAK defaults here are a reference only.
- Two editions conflict (2023 vs 2026: setback front 2.00 vs 1.50 m, floor heights 3.00 vs 2.70 m, coverage cap, boundary-wall height, corridors 1.20 vs 1.10 m); use 2026 unless the target emirate says otherwise.
