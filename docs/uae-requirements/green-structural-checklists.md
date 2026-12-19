# Green / structural / rooftop / occupancy / Sharjah audit checklists - villa extract

Sources (short codes used in the table; all in refs/uae/):
- PVRS = pvrs-villa-rating-v1.txt - Abu Dhabi Estidama Pearl Villa Rating System, Design & Construction v1.0 (UPC, April 2010). Page = PDF page (= printed page + 10). Only the 14 MANDATORY credits (needed for 1 Pearl) are tabulated; optional credits (IDP-1..4, NS-1/2, LV-1..9, PW-1..3, RE-1..3, SM-1..8, IP) are excluded. Pearl levels: all mandatory = 1 Pearl; +30 pts = 2, +44 = 3, +57 = 4, +70 = 5 (p12).
- ALD = aldar-structural-checklist-villa.txt - "Tasareeh" Structural Design Review (Villa) checklist v1.0, 04/02/2025 (Abu Dhabi, ADIBC 2013 / ACI 318-08 / ASCE 7-05 basis). Page = PDF page.
- DMT-RF = dmt-rooftop-services-concealment-v2.txt - DMT Manual for Concealment of Services on Building Rooftops v2.0 (2022). Page = PDF page (= printed page).
- DMT-OC = dmt-pages-0E6A6EEB.txt - identified as: DMT Administrative Decision No. (1) of 2024 on implementing the Buildings Occupancy Certification System in Abu Dhabi (issued 2 Jan 2024; 4 pages, English). It is NOT a design rule; it governs occupancy certificates after completion, incl. private villas.
- TRK = trakhees-green-villas.txt - Trakhees (Dubai, PCFC Trakhees jurisdiction) Green Building Regulations for Villas: credit table (items A-H) plus Annexure Tables 1-7. Page = PDF page. NOC-BP = building-permit stage evidence; NOC-BCC = building completion certificate (post-construction) evidence. Applies = DXB (Trakhees areas only, not Dubai Municipality).
- SHJ = shj-architectural-audit-checklist.txt - Sharjah Municipality Architectural Drawing Audit Checklist, residential unit (villa), 2023 edition, Arabic/English bilingual. Page = PDF page. Applies = "SHJ" (Sharjah; not in the AD/DXB/RAK/UAE set of the common prompt, but flagged separately).

Units note: PVRS prints U-values as "W/mK"; this is almost certainly W/m2K (?). Many SHJ requirements say "per specifications approved by the municipality" without a number; only numbers actually printed are tabulated.

## 1. Requirements table

| id | discipline | lifecycle phase | requirement | value | unit | applies | source file | page | clause/section |
|---|---|---|---|---|---|---|---|---|---|
| GS-001 | approvals | design | Villa needs all 14 mandatory credits to earn 1 Pearl (minimum Estidama rating for villas) | 1 | Pearl | AD | PVRS | 12 | Table 1 |
| GS-002 | approvals | design | Assemble integrated development team covering sustainability, architecture, MEP, structure, building science, landscape, civil, ecology, construction, verification, O&M | team set up | - | AD | PVRS | 24 | IDP-R1 |
| GS-003 | approvals | design | Hold project-inception meeting setting Pearl vision/targets, plus regular workshops on site/ecology, orientation, energy, water, waste, indoor comfort, materials | 7 topics | - | AD | PVRS | 24 | IDP-R1 |
| GS-004 | submission | design | Submit IDP process chart: team, milestones/workshops, vision narrative, implementation strategy, minutes | - | - | AD | PVRS | 24-25 | IDP-R1 |
| GS-005 | submission | completion-handover | Construction stage: updated IDP chart narrative of changes, successes, challenges, and updated implementation strategy | - | - | AD | PVRS | 25 | IDP-R1 |
| GS-006 | inspection-testing | testing-commissioning | All installed systems and controls must be verified by a Competent Professional (>=2 yrs experience, independent of design/construction) | 2 | years experience | AD | PVRS | 26-27 | IDP-R2 |
| GS-007 | inspection-testing | testing-commissioning | Commissioning must cover heating, ventilation, A/C, service hot water, on-site renewables, pool water treatment, stormwater systems | 7 systems | - | AD | PVRS | 26-27 | IDP-R2 |
| GS-008 | handover | completion-handover | Give owner an Occupant Handbook: system explanations, commissioning certificates, O&M instructions, isolation points | handbook | - | AD | PVRS | 26 | IDP-R2 |
| GS-009 | inspection-testing | envelope | Envelope: prototype custom cladding tested off-site; standard products need pre-testing certificates before installation | certificates | - | AD | PVRS | 26 | IDP-R2 |
| GS-010 | inspection-testing | testing-commissioning | Installed building envelope tested by Competent Professional for water ingress and air tightness | pass | - | AD | PVRS | 26 | IDP-R2 |
| GS-011 | submission | design | Design-stage submission: verification narrative plus CVs of systems-verification and envelope-verification professionals | 2 CVs | - | AD | PVRS | 26 | IDP-R2 |
| GS-012 | planning | plot-and-survey | Natural Systems Assessment before design and site clearance by competent ecologist (>=2 yrs): flora/fauna, microclimate, soils, contamination; map assets to protect | 2 | years experience | AD | PVRS | 37 | NS-R1 |
| GS-013 | construction | site-mobilisation | Valuable ecological assets (e.g. healthy native trees) retained and protected during construction; post-completion dated photos | photos | - | AD | PVRS | 37 | NS-R1 |
| GS-014 | planning | plot-and-survey | Urban Systems Assessment before design: community facilities, transit, street pattern, solar orientation/shading, utilities, land uses, with aerial photo and site-context plan | report | - | AD | PVRS | 45 | LV-R1 |
| GS-015 | submission | completion-handover | As-built site plan with wider context marking pre-existing, new and under-construction elements | as-built plan | - | AD | PVRS | 45 | LV-R1 |
| GS-016 | architecture | design | Shade >=50% by area of each: inter-building walkways, entrance-to-plot-gate walkways, villa entrances, patios/courtyards, balconies/accessible roofs, water features | 50 | % shaded | AD | PVRS | 46 | LV-R2 |
| GS-017 | architecture | design | Shade measured at 1:00 pm on equinox (21 Mar) and summer solstice (21 Jun); must be in shade on both dates | 13:00 | clock time | AD | PVRS | 46 | LV-R2 |
| GS-018 | architecture | design | Dappled shade over 60% (grid/lattice) counts as full shade; tree canopy assumed at 3 years growth | 60 / 3 | % / years | AD | PVRS | 46 | LV-R2 |
| GS-019 | HVAC | design | Natural and mechanical ventilation must meet International Mechanical Code 2009 Ch.4 or local code, whichever is stricter | IMC 2009 ch.4 | - | AD | PVRS | 47 | LV-R3 |
| GS-020 | architecture | design | Show window positions, sizes, max openable distance and openable-area calculations for all occupied spaces (incl. staff rooms) | - | - | AD | PVRS | 47 | LV-R3 |
| GS-021 | HVAC | design | Mechanical fresh-air rate spreadsheet per IMC section 403 for all zones; staff accommodation counted as bedrooms | - | - | AD | PVRS | 47 | LV-R3 |
| GS-022 | plumbing | design | Predicted interior potable water use no greater than baseline, via efficiency measures only (recycled water cannot be counted); use Pearl Villa Water Calculator | <= baseline | - | AD | PVRS | 66 | PW-R1 |
| GS-023 | plumbing | design | Baseline bathroom (private) basin tap flow | 6 | L/min at 417.7 kPa | AD | PVRS | 66 | PW-R1 |
| GS-024 | plumbing | design | Baseline shower head flow | 9.5 | L/min at 551.6 kPa | AD | PVRS | 66 | PW-R1 |
| GS-025 | plumbing | design | Baseline kitchen sink faucet flow | 6 | L/min at 417.7 kPa | AD | PVRS | 66 | PW-R1 |
| GS-026 | plumbing | design | Baseline bidet flow | 6 | L/min | AD | PVRS | 67 | PW-R1 |
| GS-027 | plumbing | design | Baseline dual-flush WC volume (full/low) | 6/4 | L per flush | AD | PVRS | 67 | PW-R1 |
| GS-028 | submission | design | Submit water calculator, conservation narrative, spec extracts of fixtures (flow rates, regulators) and appliances' water use | - | - | AD | PVRS | 66 | PW-R1 |
| GS-029 | submission | testing-commissioning | Construction stage: updated calculator, manufacturer data for installed fixtures/appliances, photos of installation | - | - | AD | PVRS | 66 | PW-R1 |
| GS-030 | plumbing | MEP-first-fix | Provide accessible, labelled sub-meter on all external water use, with pulsed output and remote-monitoring capability | 1 meter | - | AD | PVRS | 68 | PW-R2 |
| GS-031 | thermal-envelope | design | Area-weighted U-value, fenestration (prescriptive route) | 2.2 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-032 | thermal-envelope | design | Area-weighted U-value, roof | 0.14 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-033 | thermal-envelope | design | Area-weighted U-value, external wall | 0.32 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-034 | thermal-envelope | design | Area-weighted U-value, basement wall | 0.28 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-035 | thermal-envelope | design | Area-weighted U-value, floor | 0.15 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-036 | thermal-envelope | design | Area-weighted U-value, crawl-space wall | 0.36 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-037 | architecture | design | Glazing area limited to less than 15% of conditioned floor area | <15 | % of conditioned floor area | AD | PVRS | 82 | RE-R1 |
| GS-038 | thermal-envelope | design | Maximum SHGC for all glazed fenestration | 0.4 | - | AD | PVRS | 82 | RE-R1 |
| GS-039 | thermal-envelope | envelope | Maximum infiltration rate (calc per ASHRAE Fundamentals 2009 ch.16) | 0.35 | ACH | AD | PVRS | 82, 84 | RE-R1 |
| GS-040 | HVAC | design | A/C unit minimum seasonal average COP | 3.4 | COP | AD | PVRS | 82 | RE-R1 |
| GS-041 | electrical | design | All appliances, light fittings, other electrical items not otherwise specified: EU energy rating B or equivalent (Energy Star / EU label) | B | rating | AD | PVRS | 82, 84 | RE-R1 |
| GS-042 | electrical | design | Lighting power density not above ASHRAE 90.1 Section 9 values | per ASHRAE 90.1 s9 | - | AD | PVRS | 82 | RE-R1 |
| GS-043 | HVAC | design | Maximum fan power for all fans | 2.8 | W per L/s | AD | PVRS | 82 | RE-R1 |
| GS-044 | architecture | design | Heated/cooled swimming pools need covers; minimum cover U-value | 0.47 | W/m2K (?) | AD | PVRS | 82 | RE-R1 |
| GS-045 | electrical | design | All external lighting switched by daylight sensors | daylight sensor | - | AD | PVRS | 82 | RE-R1 |
| GS-046 | plumbing | design | At least 50% of annual hot-water energy (incl. staff usage) from renewable sources (solar thermal) | 50 | % | AD | PVRS | 82 | RE-R1 |
| GS-047 | architecture | design | Unshaded roof space equal to 15% of total roof area (excl. solar/plant) reserved for future renewables; mark on plans with indicative service routing | 15 | % of roof area | AD | PVRS | 82-83 | RE-R1 |
| GS-048 | submission | design | RE-R1 alt route: dynamic energy model vs ANSI/ASHRAE 90.2-2007 baseline (climate zone 1B); template submitted | performance method | - | AD | PVRS | 83-85 | RE-R1 |
| GS-049 | submission | design | Prescriptive submissions: HWS schematics, facade sections with glazing type/areas, appliance list with ratings, manufacturer details | - | - | AD | PVRS | 83 | RE-R1 |
| GS-050 | electrical | MEP-first-fix | Provide accessible, labelled sub-meters on: lighting DB (internal+external), small-power DB, air-conditioning (all condensers + associated pumps/AHUs) | 3 meters min | - | AD | PVRS | 86 | RE-R2 |
| GS-051 | electrical | MEP-first-fix | Separate meter for every single plant item above 20 kW | 20 | kW | AD | PVRS | 86 | RE-R2 |
| GS-052 | ELV | MEP-second-fix | If central data collection is installed, sub-meters must data-log with hourly/daily/weekly/monthly/annual readouts and peak recording | - | - | AD | PVRS | 86 | RE-R2 |
| GS-053 | HVAC | design | All refrigerants on site must have zero ozone depletion potential (HFC-410a, 134a, 407c OK; CFC-12, HCFC-22 not) | ODP = 0 | - | AD | PVRS | 87 | RE-R3 |
| GS-054 | construction | construction | No asbestos-containing materials anywhere in the villa works | 0 | - | AD | PVRS | 105 | SM-R1 |
| GS-055 | construction | construction | No CCA-treated timber for external items with frequent contact (shades, handrails, play equipment) | 0 | - | AD | PVRS | 105 | SM-R1 |
| GS-056 | construction | site-mobilisation | Contractor prepares Construction & Demolition Waste Management Plan before work starts; monthly monitoring | monthly | - | AD | PVRS | 106 | SM-R2 |
| GS-057 | construction | construction | Achieve final recycling/salvage rate of at least 30% of construction/demolition waste (weight or volume, consistent) | 30 | % | AD | PVRS | 106 | SM-R2 |
| GS-058 | architecture | design | Operational waste store holding at least four 240 L wheelie bins (about 2.8 m x 1.0 m) | 4 bins; 2.8x1.0 | bins; m | AD | PVRS | 107 | SM-R3 |
| GS-059 | architecture | design | Bins colour-coded: green (plastic/glass/metal), blue (paper/cardboard), black (residual), optional brown (organics) | 3-4 | bins | AD | PVRS | 107 | SM-R3 |
| GS-060 | architecture | design | Waste store near road/passage with suitable ramps; lit; floor and walls full-height ceramic tile; water and drain connected | full-height tile | - | AD | PVRS | 107 | SM-R3 |
| GS-061 | architecture | design | Waste store enclosed, lockable, screened to at least 1.8 m; ventilated with fly screen if enclosed | 1.8 | m | AD | PVRS | 107 | SM-R3 |
| GS-062 | architecture | design | Kitchen cupboard space for 3 litter bins or one 3-compartment combi-bin | 3 | compartments | AD | PVRS | 107 | SM-R3 |
| GS-063 | approvals | design | Structural submission: 3D-preferred analysis model, PDF calculations (foundation, vertical and horizontal elements) and DWF drawings | - | - | AD | ALD | 1 | Submission 1-3 |
| GS-064 | submission | design | Structural drawings stamped by consultant, show consultant logo and engineer card; note that all reinforcement is by Emirates Steel (Circular 4-2022) | - | - | AD | ALD | 1 | Submission 3 |
| GS-065 | submission | design | Smart-building Excel sheet needed only for buildings above 2000 m2 BUA or compound villas; valid consultant trade licence; approved geotechnical report | 2000 | m2 BUA | AD | ALD | 1 | Submission 3-4 |
| GS-066 | structure | design | Design codes: ADIBC 2013, ACI 318-08, ASCE 7-05 (design criteria stated in report) | - | - | AD | ALD | 1 | Section 2A |
| GS-067 | structure | design | Concrete f'c and Ec defined for every concrete element; modulus of rupture fr = 0.62*sqrt(f'c) (MPa) | 0.62 | x sqrt(f'c) MPa | AD | ALD | 2 | 2.1 |
| GS-068 | structure | substructure | Minimum concrete cover, slabs, to main reinforcement | 25 | mm | AD | ALD | 2 | 2.1 |
| GS-069 | structure | superstructure | Minimum concrete cover, walls, to main reinforcement | 30 | mm | AD | ALD | 2 | 2.1 |
| GS-070 | structure | superstructure | Minimum concrete cover, beams, to outer edge of main reinforcement | 30 | mm | AD | ALD | 2 | 2.1 |
| GS-071 | structure | superstructure | Minimum concrete cover, columns (stirrups) to outer edge of main reinforcement | 30 | mm | AD | ALD | 2 | 2.1 |
| GS-072 | structure | substructure | Minimum concrete cover, foundation, to main reinforcement | 75 | mm | AD | ALD | 2 | 2.1 |
| GS-073 | structure | design | Cover above must be raised where fire rating (ADIBC Table 601) demands more | - | - | AD | ALD | 2 | 2.1 |
| GS-074 | structure | design | Reinforcing steel yield strength, longitudinal bars (ASTM A615) | 460 | MPa | AD | ALD | 2 | 2.2 |
| GS-075 | structure | design | Reinforcing steel yield strength, ties/stirrups | 420 | MPa | AD | ALD | 2 | 2.2 |
| GS-076 | structure | design | Exposure class / cement type for durability stated on drawings (ACI 318 ch.4) | - | - | AD | ALD | 3 | 2.4 |
| GS-077 | structure | design | Detail/note required if column or wall f'c is below 1.4x slab/beam f'c | 1.4 | ratio | AD | ALD | 3 | 2.5 |
| GS-078 | structure | substructure | Soil stresses under footings kept below design bearing capacity of the approved geotechnical report (envelope of working combinations) | <= capacity | - | AD | ALD | 2-3 | 2.3.2 |
| GS-079 | structure | substructure | Design groundwater table must equal that in the approved geotechnical report | match | - | AD | ALD | 3 | 2.3.3 |
| GS-080 | structure | substructure | Pile capacity (compression/tension) not above approved report values; pile stiffness equals report value | match | - | AD | ALD | 2 | 2.3.1 |
| GS-081 | structure | design | Live load, accessible RC roof | 2.00 (1.92) | kN/m2 | AD | ALD | 3 | Loads B |
| GS-082 | structure | design | Live load, corridors | 4.80 (4.79) | kN/m2 | AD | ALD | 3 | Loads B |
| GS-083 | structure | design | Live load, inaccessible RC roof (add equipment weight and footings) | 1.00 (0.96) | kN/m2 | AD | ALD | 3 | Loads B |
| GS-084 | structure | design | Live load, inaccessible steel roof (add equipment weight and supports) | 0.60 | kN/m2 | AD | ALD | 3 | Loads B |
| GS-085 | structure | design | Wind loads per ADIBC 2013 s1609 / ASCE 7-05 ch.6; dead loads per ADIBC s1606, ASCE 7-05 Table C3-2 densities | - | - | AD | ALD | 3-4 | Loads A, 2 |
| GS-086 | structure | design | Design for lateral earth and groundwater pressure plus uplift where applicable | - | - | AD | ALD | 4 | Loads 4 |
| GS-087 | structure | design | Thermal load only needed if building length exceeds 60 m | 60 | m | AD | ALD | 4 | Loads 5 |
| GS-088 | structure | design | ULS combinations U1-U7 (e.g. 1.2D+1.6L+..., 1.2D+1.0E+f1 L, 0.9D+1.6W+1.6H) with f1 = 0.5 for ordinary live loads | 0.5 | f1 | AD | ALD | 5 | Load combinations |
| GS-089 | structure | design | SLS combinations S1-S8 per ADIBC 2013 (D+H+F+L+T etc.) | - | - | AD | ALD | 5 | Load combinations |
| GS-090 | structure | design | Minimum factor of safety against overturning and sliding | 1.50 | FoS | AD | ALD | 5 | Combos note |
| GS-091 | structure | design | Check slab/beam minimum thickness, minimum flexural and shear reinforcement, deflection limits, punching shear of flat slabs, torsion | - | - | AD | ALD | 6 | Slab & Beam |
| GS-092 | structure | design | Columns/walls: min/max main and horizontal reinforcement, slenderness checked | - | - | AD | ALD | 6 | Column & Shear Wall |
| GS-093 | structure | substructure | Basement walls and RC water-tank walls designed for earth+water pressure and crack width; raft checked for punching, uplift moments, crack width | - | - | AD | ALD | 6 | Basement/Raft |
| GS-094 | structure | superstructure | Stair and ramp slabs: supports at floor and landing, thickness and reinforcement detailed | - | - | AD | ALD | 6-7 | Staircase & Ramp |
| GS-095 | structure | substructure | Foundation design/drawings must match approved geotech report (depth, bearing, subgrade); check punching, uplift, crack width (ACI 224R) | - | - | AD | ALD | 7 | Shallow foundation |
| GS-096 | structure | substructure | Deep foundation: pile capacity and stiffness match report; top/bottom reinforcement in model equals drawings | - | - | AD | ALD | 8 | Deep foundation |
| GS-097 | architecture | design | Rooftop mechanical equipment, vents, tanks must be concealed by integrated design (parapet, canopy, louvre, trellis, perforated panel, etc.) | SHALL | - | AD | DMT-RF | 8-10 | B General; Table 1 |
| GS-098 | architecture | design | Villa top roof may host mechanical services only if screening stays within allowed building height and roof access is provided | within height limit | - | AD | DMT-RF | 8 | B General 10 |
| GS-099 | architecture | design | Screening must fully surround equipment while allowing maintenance access; passageways between screened elements | - | - | AD | DMT-RF | 8-9 | B General 4; New 8 |
| GS-100 | architecture | design | Screen all roof elements up to highest point of the tallest rooftop element (cranes excepted); colours harmonise with building | - | - | AD | DMT-RF | 9 | New 5 |
| GS-101 | architecture | design | Parapet may serve as concealment (may need secondary screen); louvres typically at 45 degrees for view protection | 45 | degrees | AD | DMT-RF | 10 | Table 1 |
| GS-102 | MEP | design | No exposed electrical conduits from roof; no stored goods; no residential units on roof (unless codes allow); remove unused equipment | - | - | AD | DMT-RF | 8 | B General 1-9 |
| GS-103 | architecture | design | Estimated rooftop heights to screen: chillers 3.0, cooling units 2.5, cooling pumps 2.0, electrical rooms 3.0, AHUs 2.5, fans 2.0 | 2.0-3.0 | m | AD | DMT-RF | 13 | Table 2 |
| GS-104 | architecture | design | Estimated rooftop heights: water tanks 2.0, pumps/filters 2.0, solar panels 2.0, drainage fans 2.0, central gas tanks 2.0, gas pipe network 1.0 | 1.0-2.0 | m | AD | DMT-RF | 13 | Table 2 |
| GS-105 | architecture | design | Equipment set back so it is invisible from the street needs no concealment | not visible | - | AD | DMT-RF | 11 | Table 1 |
| GS-106 | approvals | completion-handover | Occupancy: new buildings incl. private villas must satisfy initial-occupancy-certificate requirements after completion certificate | applies | - | AD | DMT-OC | 2-3 | Art. 1, Art. 2 Phase 1 |
| GS-107 | handover | completion-handover | Villa cannot be occupied until owner obtains and submits Occupancy Certificate (validity 5 yr max, may be reduced) | 5 | years | AD | DMT-OC | 2 | Art. 1(2) |
| GS-108 | handover | completion-handover | Initial Occupancy Certificate issued to contractor after all MEP, electrical and firefighting works installed and tested; validity up to 10 years | 10 | years | AD | DMT-OC | 1-2 | Art. 1(1) |
| GS-109 | handover | completion-handover | Temporary occupancy certificate possible for fully completed parts; max period 2 extendable years | 2 | years | AD | DMT-OC | 2 | Art. 1(4) |
| GS-110 | approvals | completion-handover | Tenancy-contract authentication blocked unless Civil Defence approval and safe gas fittings are confirmed | - | - | AD | DMT-OC | 3 | Art. 2 Ph.1 cl.3 |
| GS-111 | thermal-envelope | design | Max U-value, external walls (Trakhees) | 0.28 | W/m2K | DXB | TRK | 32 | Table 1 |
| GS-112 | thermal-envelope | design | Max U-value, roof | 0.2555 | W/m2K | DXB | TRK | 32 | Table 1 |
| GS-113 | thermal-envelope | design | Max U-value, floors | 0.57 | W/m2K | DXB | TRK | 32 | Table 1 |
| GS-114 | thermal-envelope | design | Glass, window-wall ratio <30%: U max 2.1 W/m2K; SC max 0.29; SHGC max 0.252; VLT min 25% | 2.1 / 0.252 / 25% | W/m2K / - / % | DXB | TRK | 32 | Table 1 |
| GS-115 | thermal-envelope | design | Glass, window-wall ratio >30%: U max 1.9 W/m2K; SC max 0.24; SHGC max 0.209; VLT min 11% | 1.9 / 0.209 / 11% | W/m2K / - / % | DXB | TRK | 32-33 | Table 1 |
| GS-116 | thermal-envelope | design | Skylights/domes: U max 1.9 W/m2K; SC max 0.20; SHGC max 0.174; VLT min 40% | 1.9 / 0.174 / 40% | W/m2K / - / % | DXB | TRK | 33 | Table 1 |
| GS-117 | thermal-envelope | design | Door U-value limit is listed as a component but no number printed in the table (?) | none printed | - | DXB | TRK | 4, 32 | B1 |
| GS-118 | thermal-envelope | design | Envelope values must feed AC heat-load sizing; fill envelope commitment sheet (GBF-09) | - | - | DXB | TRK | 4 | B1 |
| GS-119 | thermal-envelope | envelope | Continuous insulation layer; minimise thermal bridges at design review | mandatory | - | DXB | TRK | 5 | B2 |
| GS-120 | inspection-testing | testing-commissioning | Thermal-imaging (thermography) envelope survey by qualified thermographer for air-conditioned spaces; defects rectified | mandatory | - | DXB | TRK | 6, 34-35 | B3, Table 2 |
| GS-121 | inspection-testing | testing-commissioning | Blower-door test voluntary: leakage max 10 m3/h per m2 of envelope at 50 Pa | 10 at 50 | m3/h/m2 at Pa | DXB | TRK | 7 | B4 |
| GS-122 | HVAC | design | Heat-load calc for all conditioned areas drives AC sizing; ventilation calc for ERV sizing | - | - | DXB | TRK | 8 | B5 |
| GS-123 | HVAC | design | Use energy-recovery on central air handling units where applicable and practical | where applicable | - | DXB | TRK | 8 | B6 |
| GS-124 | HVAC | design | Minimum EER split/packaged units: <5.4 TR 11.8; 5.4-11.4 TR 11.5; 11.4-19.8 TR 11.3; 19.8-63.4 TR 10.5; >=63.4 TR 10.0 | 10.0-11.8 | EER | DXB | TRK | 9, 37 | B7, Table 3 |
| GS-125 | HVAC | design | Cassette-type units minimum EER | 11.5 | EER | DXB | TRK | 37 | Table 3 |
| GS-126 | electrical | design | Interior LPD limits: whole villa 0.7; family dining 2.0; corridor 0.5; toilet/wash 0.5; others 20% below ASHRAE 90.1-2007 | 0.5-2.0 | W/ft2 | DXB | TRK | 10, 38 | C9, Table 4 |
| GS-127 | electrical | design | Exterior LPD limit, canopies and overhangs | 0.5 | W/ft2 | DXB | TRK | 38 | Table 4 |
| GS-128 | plumbing | design | Solar water heating mandatory for domestic hot water; piped with insulation; electric heater as backup | mandatory | - | DXB | TRK | 11 | B11 |
| GS-129 | electrical | design | Solar PV for external/security lighting is voluntary (DEWA grid-connection approval required) | voluntary | - | DXB | TRK | 12 | B12 |
| GS-130 | electrical | design | Sub-metering to cover at least 90% of incoming electricity: A/C + mechanical ventilation, and lighting + small power; labelled and accessible | 90 | % | DXB | TRK | 13 | B13 |
| GS-131 | inspection-testing | testing-commissioning | Commissioning per ASHRAE guideline for HVAC, domestic water, renewables, lighting (levels checked); design-intent report; train FM staff | mandatory | - | DXB | TRK | 14 | B14 |
| GS-132 | HVAC | design | Energy simulation (20% better than ASHRAE 90.1-2007) and independent commissioning agent only for A/C area over 2000 m2; not applicable to normal villa | 2000 | m2 | DXB | TRK | 14-15 | B15-16 |
| GS-133 | electrical | design | Lighting: LED/CFL/induction lamps only; electronic ballasts only | mandatory | - | DXB | TRK | 17 | C2, C3 |
| GS-134 | ELV | design | Programmable (timer) thermostat on every A/C/cooling system, on interior wall away from heat/draught sources | mandatory | - | DXB | TRK | 18 | D1 |
| GS-135 | electrical | design | External lighting controlled by photocell, motion, or timer | mandatory | - | DXB | TRK | 19 | D2 |
| GS-136 | electrical | design | Bathroom/toilet extract fans interlocked with lighting switch/timer/sensor | mandatory | - | DXB | TRK | 19 | D3 |
| GS-137 | electrical | design | Occupancy/motion sensors for dining, pantry, prayer room, corridors, ablution (where appropriate) | mandatory | - | DXB | TRK | 20 | D4 |
| GS-138 | plumbing | design | Grey-water recycling for flushing: voluntary, with feasibility study | voluntary | - | DXB | TRK | 21 | E1 |
| GS-139 | plumbing | design | WC flush | 3/6 dual | L/flush | DXB | TRK | 21, 39 | E2, Table 5 |
| GS-140 | plumbing | design | Urinal | 2.0 or waterless | L/flush | DXB | TRK | 39 | Table 5 |
| GS-141 | plumbing | design | Basin / sink / bath mixer faucets | 6.0 at 413.7 kPa | L/min | DXB | TRK | 39 | Table 5 |
| GS-142 | plumbing | design | Hand shower | 8.0 at 551.6 kPa | L/min | DXB | TRK | 39 | Table 5 |
| GS-143 | plumbing | design | Half-inch water tap | 6.0-9.0 at 413.7 kPa | L/min | DXB | TRK | 39 | Table 5 |
| GS-144 | plumbing | design | Shattaf (bidet spray): no flow limit listed | none | - | DXB | TRK | 39 | Table 5 |
| GS-145 | civil-site | external-works | All irrigation by drip system plus moisture sensors/timers/controllers; sprinklers need high efficiency + timer | mandatory | - | DXB | TRK | 22 | E3 |
| GS-146 | civil-site | external-works | Zero-potable irrigation (rainwater, treated wastewater, condensate) voluntary; night-only irrigation lock | voluntary | - | DXB | TRK | 23 | E4 |
| GS-147 | HVAC | design | Ventilation to ASHRAE 62.2-2007 (Table 7 whole-villa rate by floor area and bedrooms: 30 for under 1500 ft2 with 0-1 bedrooms, up to 165 for over 7500 ft2 with 7+) | 30-165 | cfm (?) | DXB | TRK | 24, 43 | F1, Table 7 |
| GS-148 | HVAC | design | Bathroom fan min 50 cfm intermittent or 20 cfm continuous; kitchen fan min 100 cfm intermittent or 5 ACH continuous | 50/20; 100/5 | cfm; cfm/ACH | DXB | TRK | 43 | Table 7 |
| GS-149 | construction | construction | Interior adhesives, sealants, paints must meet VOC limits: e.g. interior flat paint 50, non-flat 150, exterior flat 100, non-flat 200 | 50-200 | g/L | DXB | TRK | 25, 40 | F3, Table 6 |
| GS-150 | construction | construction | More VOC limits: anti-corrosive 250; floor coatings 100; waterproofing sealers 250; stains 250; ceramic tile adhesive 65; multipurpose adhesive 70 | various | g/L | DXB | TRK | 40-42 | Table 6 |
| GS-151 | HVAC | design | No CFC refrigerants; zero ODP; R22 discouraged; insulation and fire suppressants with zero ODP | ODP = 0 | - | DXB | TRK | 26 | F4 |
| GS-152 | construction | site-mobilisation | Erosion, sedimentation and dust control plan by contractor | mandatory | - | DXB | TRK | 26 | G1 |
| GS-153 | civil-site | external-works | Non-roof hardscape (paving, parking shades): SRI at least 29, or open-grid paving 50% pervious, or covered parking SRI 29 | 29 | SRI | DXB | TRK | 27 | G2 |
| GS-154 | architecture | design | At least 75% of roof area reflective: low slope SRI min 78; high slope SRI min 29 | 75 / 78 / 29 | % / SRI | DXB | TRK | 27 | G3 |
| GS-155 | architecture | design | Recycling bin with at least three labelled compartments per villa | 3 | compartments | DXB | TRK | 28 | H1 |
| GS-156 | handover | completion-handover | Appliances: Energy Star/equivalent if supplied, otherwise give the owner ratings info; Building User Guide (maintenance schedule, controls, recycling, walk-through) mandatory | mandatory | - | DXB | TRK | 29-30 | H2, H3 |
| GS-157 | submission | approvals | Drawings to scale: site/setting plan 1:100 or 1:200; plans/elevations/sections 1:100 or 1:50; stairs 1:20; openings/doors/windows 1:5-1:50 | scales | - | SHJ | SHJ | 1 | General |
| GS-158 | submission | approvals | Submit grayscale A2 sheets; 8x10 cm free space for municipal stamp; drawing title on every sheet; window/door schedule on separate sheet | A2; 8x10 | size; cm | SHJ | SHJ | 1 | General notes |
| GS-159 | submission | approvals | Setting layout: consultant contract and signature, affection plan, urban planning statement, plot dimensions, neighbours, setbacks, plot limits, fee schedule with BUA and %, INTL/FFL levels | - | - | SHJ | SHJ | 2 | Setting layout |
| GS-160 | submission | approvals | Show swimming pool, roof access, external sheds (height/details), north arrow on setting plan, matching structure and drainage drawings | - | - | SHJ | SHJ | 2-3 | Setting layout |
| GS-161 | architecture | design | Parking ramp slope | 14 | % | SHJ | SHJ | 4, 6 | Ground floor |
| GS-162 | architecture | design | Pedestrian ramp slope | 1:12 (8.33) | ratio (%) | SHJ | SHJ | 6 | Ground floor |
| GS-163 | architecture | design | Minimum width of stairs and landings | 1.2 | m | SHJ | SHJ | 4, 6, 7, 9, 13 | Plans / stair |
| GS-164 | architecture | design | Handrail height at stairs and balconies at least | 1.2 | m | SHJ | SHJ | 8, 10, 13 | Plans/elevations |
| GS-165 | architecture | design | Roof parapet minimum height | 1.2 | m | SHJ | SHJ | 9, 10 | Roof plan |
| GS-166 | architecture | design | Privacy rule: first-floor and upper balconies within 10.0 m of neighbour's separating wall need handrail raised to 1.8 m (GRC/arabesque) | 10.0 / 1.8 | m | SHJ | SHJ | 8, 11 | Plans, elevations |
| GS-167 | architecture | design | Roof privacy: where roof within 10.0 m of neighbour wall, parapet raised to 1.8 m | 10.0 / 1.8 | m | SHJ | SHJ | 9 | Roof plan |
| GS-168 | architecture | design | Windows and balcony doors need opening-limiter limiting opening to 10 cm (child fall prevention) | 10 | cm | SHJ | SHJ | 11 | Elevations |
| GS-169 | architecture | design | Window sill height for privacy: ground floor min 1.8 m above interlock level, upper floor 1.5 m; bathroom windows frosted or false | 1.8 / 1.5 | m | SHJ | SHJ | 11 | Elevations |
| GS-170 | architecture | design | Staircase window sill 1.2 m above landing FFL | 1.2 | m | SHJ | SHJ | 11, 12 | Elevations, stair |
| GS-171 | architecture | design | Clear height under stairs: living spaces 2.5 m (2.2 m if only part used); other spaces (entrance) 2.2 m | 2.5 / 2.2 | m | SHJ | SHJ | 12 | Sections |
| GS-172 | thermal-envelope | envelope | Notes required on sections: all external walls at least 20 cm thermal block; all windows reflective double glazed | 20 | cm | SHJ | SHJ | 12 | Sections |
| GS-173 | architecture | design | Section must show floor layers + insulation + anti-termite treatment, and roof layers with waterproofing, humidity and heat insulation; show false ceiling | - | - | SHJ | SHJ | 12 | Sections |
| GS-174 | architecture | design | Finishing: RAL colour code per approved colour guide; stone in white or related colours | RAL | - | SHJ | SHJ | 10-11 | Elevations |
| GS-175 | architecture | design | Service-block sandwich-panel roofs: show slope and gutter; ceiling calcium silicate board 1 hr fire rated, at least 12 mm | 12 | mm | SHJ | SHJ | 9 | Roof plan |
| GS-176 | architecture | design | Swimming pool: 1.5 m non-slip walkway; floor slope max 1:10 (shallow part start 1:3 max); 1.2 m child-proof rail; insulation inside/outside/floor; tiled | 1.5 / 1:10 / 1.2 | m / ratio / m | SHJ | SHJ | 13-14 | Pool detail |
| GS-177 | civil-site | external-works | Compound wall: solid part at least 1.8 m, total height max 2.5 m (else Town Planning approval); no decoration on neighbour face; neighbour agreement letter if shared | 1.8 / 2.5 | m | SHJ | SHJ | 14 | Compound wall |
| GS-178 | architecture | design | Plans must show natural ventilation to municipal spec, mechanical ventilation for wet rooms matched to drainage drawings, ducts, grid axes and columns matched to structure | - | - | SHJ | SHJ | 3-8 | Plans |

## 2. Required drawings / documents

PVRS (Abu Dhabi Pearl, p. = PDF page)
- IDP process chart, team structure, workshop minutes, vision narrative (p24-25).
- Competent-professional CVs for systems and envelope verification (p26); commissioning report; envelope test report; product pre-test certificates (p26).
- Natural Systems Assessment Report with site plan and dated photos (p37).
- Urban Systems Assessment report with site-context plan and aerial photo (p45); as-built context plan (p45).
- Shade plan at 1 pm equinox/solstice with % shaded and narrative (p46); installation photos.
- Natural and mechanical ventilation narrative, plans/elevations/sections with openable areas, spreadsheet of IMC 403 rates, mechanical drawings (p47).
- Villa Water Calculator, fixture/appliance spec extracts, water sub-meter drawings (p66-68).
- Energy: HWS schematics, facade sections, appliance list/ratings, roof area for future renewables, metering schematics (p82-86), or energy model template.
- Refrigerant spec extracts showing ODP = 0 (p87); no-ACM/CCA spec extracts (p105); CDWMP and recycling schedule/receipts (p106); waste-store drawings, water/drain connection, bin sheets (p107-108).

ALD (Abu Dhabi structural, p. = PDF page)
- 3D analysis model; PDF calculations (foundation, vertical and horizontal elements); DWF drawings stamped by consultant with logo and engineer card (p1).
- Approved geotechnical soil report and consultant valid trade licence (p1); smart-building sheet if over 2000 m2 BUA (p1).
- Drawings must carry: concrete grade/exposure/cement type, covers, steel grades, Emirates Steel note, lap/development details (p1-3).

DMT-RF
- Roof plan/elevation showing equipment layout and screening method; no explicit submission list is printed (p8-10, 13).

DMT-OC
- Construction safety report, Civil Defence approval, gas-fittings safety, elevator safety (for conditional certificates, existing buildings) (p3); for new villas: completion certificate plus occupancy certificate application after MEP and firefighting tested (p1-3).

TRK (Dubai Trakhees; NOC-BP = permit stage, NOC-BCC = completion stage)
- NOC-BP: integrated-design meeting minutes/photos; spec extracts; envelope calculations and typical sections; HVAC heat-load, ventilation calculation and equipment schedule with EER; LPD comparison table; solar HW schematics; electrical SLD with sub-meters; plumbing drawings with flow rates; irrigation plan; waste-bin plan; commissioning and thermography specs (p2-30).
- NOC-BCC: as-built envelope, as-built MEP drawings, material data sheets, date-stamped photographs, thermography report, commissioning report, green briefing minutes, building user guide, VOC product list (p3-30).
- Submission booklet forms GBF-09 (envelope commitment, EER) and GBF-10, part 5 EER table, part 6 energy statement (p4, 9, 15).

SHJ
- Setting Layout Plan; basement plan (if any); ground floor plan; upper floor plans; roof plan; top-roof plan (with water tank); elevations; sections; stair detail; swimming pool detail; compound wall plan, section and elevations (p2-14); window/door schedule on separate sheet (p1); checklist attached to drawings (p14).
- Supporting: affection plan, urban planning statement, demarcation plan for irregular plots, consultant contract, neighbour letter and Emirates ID for shared walls, owner letter for pool in setback, developer letter for investment villas (p2, 13, 14).

## 3. Inspections / tests / certificates

- Systems commissioning by Competent Professional with signed report and Occupant Handbook (PVRS p26).
- Envelope water-ingress and air-tightness test (PVRS p26); thermography (TRK p6, mandatory); blower-door test <= 10 m3/h/m2 at 50 Pa (TRK p7, voluntary), testers ATTMA/BINDT-qualified (TRK p34-35).
- ASHRAE-guideline commissioning of HVAC, domestic water, renewables, lighting (TRK p14); independent commissioning agent for >2000 m2 conditioned area (TRK p15).
- Waste diversion records >=30% (PVRS p106); erosion-control photos (TRK p26).
- Occupancy: Initial Occupancy Certificate (contractor, up to 10 yr), Occupancy Certificate (owner, up to 5 yr), Temporary (max 2 yr), Conditional (existing buildings), with Civil Defence approval and gas/lift safety (DMT-OC p1-3).
- Pearl Design Rating and Pearl Construction Rating (PVRS p13).
- Building envelope/thermal compliance sheets for BP and BCC (TRK p33); Trakhees NOC-BP and NOC-BCC.
- Sharjah: municipal approval stamp on A2 drawings and audit by architectural audit section (SHJ p1).

## 4. Gaps (not covered by these sources)

- No plot setbacks, coverage, FAR, height limits, room minimum areas/widths, ceiling heights, door widths, window ratios (Abu Dhabi: Development Code / Tasareeh villa rules; SHJ only says "per municipality spec").
- No Civil Defence/fire values (egress, smoke alarms, extinguishers, fire ratings), no plumbing pipe sizes, drainage gradients, septic/sewer, tank sizing, no cable or circuit ratings (see ad-electrical extract), no ELV/CCTV, no geotech/foundation depth values or seismic zone parameters, no concrete grade or w/c ratio, no wind speed, no formwork/curing or site-safety (OSHAD) rules.
- PVRS v1.0 is from 2010; the mandatory U-values (roof 0.14, wall 0.32) differ from Trakhees (roof 0.2555, wall 0.28); later Abu Dhabi rules (Estidama 2.0 / ADIBC 2013 energy chapter) are not in these sources; check currency before coding rules.
- Trakhees values are Dubai (not Dubai Municipality villas); Sharjah items are Sharjah only. RAK not covered here.
- ALD gives structural checks, not member sizes or reinforcement quantities; no material/BOQ data.
