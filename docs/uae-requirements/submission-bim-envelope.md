# Submission, BIM and thermal envelope extract

Sources: ADM BIM Code of Practice v1.1 Oct 2020; DDA Circulars 400 and 667; DBC overview slides; DBC villa insulation Types 1-6; DM Design&Build manual; DBC AC unit schedule xlsx. Page = PDF page. Paraphrased.

| id | discipline | lifecycle phase | requirement | value | unit | applies | source file | page | clause |
|---|---|---|---|---|---|---|---|---|---|
| SBE-001 | submission | design | BIM Code of Practice is a prerequisite for design/construction permits of ADM-run infrastructure projects; as-built BIM handed to asset mgmt | - | - | AD | adm-bim-code-of-practice.txt | 11 (printed 10) | 1.1 (?) scope is infrastructure; villa applicability not stated |
| SBE-002 | submission | design | Appointed party issues pre-appointment BEP and project BEP stating software, data security, compliance | BEP | - | AD | adm-bim-code-of-practice.txt | 20,23 | 3.1, 4.3 |
| SBE-003 | submission | design | Authoring formats accepted: DWG or RVT (design authoring, site planning, existing conditions); structural RVT | RVT 2021 base | version | AD | adm-bim-code-of-practice.txt | 20 | Table 02 |
| SBE-004 | submission | design | 3D coordination files: NWC per discipline, NWD federated model | NWC/NWD 2021 | format | AD | adm-bim-code-of-practice.txt | 20,21 | Table 02, 3.2 |
| SBE-005 | submission | design | 4D planning format SP; 5D cost estimation format ESF | SP / ESF | format | AD | adm-bim-code-of-practice.txt | 20,21 | Table 02, 3.2 |
| SBE-006 | submission | design | Each model submission in native format plus IFC (ISO 16739-1) | native + IFC | format | AD | adm-bim-code-of-practice.txt | 21 | 3.2 |
| SBE-007 | submission | design | 2D drawings extracted from the BIM model delivered as PDF and DWG | PDF + DWG | format | AD | adm-bim-code-of-practice.txt | 21 | 3.2 |
| SBE-008 | submission | design | Models geo-referenced to ADM GIS; BEP defines datum, units, offsets, origin rotation, shared coordinates | shared coords | - | AD | adm-bim-code-of-practice.txt | 21 | 3.3 |
| SBE-009 | submission | design | Models follow Employer LOD Matrix and ADM template/central library modelling element strategy; per-model detail in MIDP | ADM LOD matrix (not in file) | - | AD | adm-bim-code-of-practice.txt | 22 | 3.4 |
| SBE-010 | submission | design | Elemental classification standard to use on model objects | CSI Uniformat II | - | AD | adm-bim-code-of-practice.txt | 22 | 4.2 |
| SBE-011 | submission | design | Maximum single model file size; split model if exceeded | 150 | MB | AD | adm-bim-code-of-practice.txt | 23 | 4.4 |
| SBE-012 | submission | design | Applied standards: ISO 19650-1/-2, ISO 16739-1 (IFC), BS 1192:2007+A2:2016, PAS 1192-5:2015 | - | - | AD | adm-bim-code-of-practice.txt | 15 | 1.2 |
| SBE-013 | submission | design | Materials assigned to modelled objects with specification, manufacturer and properties for material review and quantity take-off | - | - | AD | adm-bim-code-of-practice.txt | 19 | 2.4 |
| SBE-014 | submission | approvals | Submissions go via SmartHub/PMWeb with status code and revision code; auto-mapped to ADM CDE | - | - | AD | adm-bim-code-of-practice.txt | 24 | 5.1 |
| SBE-015 | submission | approvals | Milestone phase codes: Conceptual Design CD, Preliminary Design PD, Detailed Design DD | CD/PD/DD | code | AD | adm-bim-code-of-practice.txt | 25 | 5.1 |
| SBE-016 | submission | approvals | Status codes: S1 coordination, S2 info, S3 internal review, S4 stage approval, S6 PIM authorisation, S7 AIM authorisation; D1 costing, D2 tender, D3 utility approval | S1-S7, D1-D3 | code | AD | adm-bim-code-of-practice.txt | 26 | 5.1 sample table |
| SBE-017 | submission | approvals | Revision codes: P1 for first issues, Pn for later/approval issues | P1/Pn | code | AD | adm-bim-code-of-practice.txt | 26 | 5.1 |
| SBE-018 | submission | approvals | Partial submissions acceptable for stakeholder approval or costing | - | - | AD | adm-bim-code-of-practice.txt | 25 | 5.1 |
| SBE-019 | submission | completion-handover | As-built Project Information Model (PIM) in native plus IFC with QA-QC checklist, keeping origin/levels/units | native+IFC+QA | - | AD | adm-bim-code-of-practice.txt | 23-24 | 4.5 |
| SBE-020 | submission | completion-handover | Asset information (AIM) delivered using ADM template; GIS as-built per ADM standards v1.7.3 (not in file) | - | - | AD | adm-bim-code-of-practice.txt | 24 | 4.6 |
| SBE-021 | submission | handover | Asset data in model: equipment specs, O&M manuals, maintenance, warranties, cost data | - | - | AD | adm-bim-code-of-practice.txt | 19-20 | 2.5 |
| SBE-022 | submission | approvals | All drawings on A1 sheets | A1 | size | DXB | dda-436DDFA5.txt | 1 | Circular 400 |
| SBE-023 | submission | approvals | Drawings submitted in DWF format, one sheet per file; combined files rejected | DWF | format | DXB | dda-436DDFA5.txt | 1-2 | Circular 400 |
| SBE-024 | submission | approvals | Drawings monochrome except perspectives and shaded area diagrams | B/W | - | DXB | dda-436DDFA5.txt | 1 | Circular 400 |
| SBE-025 | submission | approvals | Drawings uploaded under discipline tabs Architecture, Structural, Mechanical, Fit-out (if applicable) | 4 tabs | - | DXB | dda-436DDFA5.txt | 1 | Circular 400 |
| SBE-026 | submission | approvals | Sheet naming starts with discipline prefix e.g. A-00-xxx then drawing name; full list in linked standard (not in file) | A-00-xxx | - | DXB | dda-436DDFA5.txt | 1 | Circular 400 |
| SBE-027 | submission | approvals | Revisions: cloud changes, yellow for approved stamped, red for proposed; issue "As Approved" and "As Proposed" sets | yellow/red | - | DXB | dda-436DDFA5.txt | 1-2 | Circular 400 |
| SBE-028 | submission | plot-and-survey | Third-party survey reports submitted with coloured shaded-area diagram plus AutoCAD and polyline drawing | - | - | DXB | dda-436DDFA5.txt | 2 | Circular 400 |
| SBE-029 | approvals | approvals | Dubai Municipality building permit: consultant logs into Dubai BPS, creates project, new application type Final New Building | - | - | DXB | dm-design-build-manual.txt (pdf dm-design-build-manual.pdf) | ~45-50 | Section III |
| SBE-030 | approvals | approvals | Permit application steps: design engineers listed, building card created, services screens filled (Telecom, DEWA-W, DEWA-E) | - | - | DXB | dm-design-build-manual.txt (pdf dm-design-build-manual.pdf) | 50-75 | Section III |
| SBE-031 | approvals | approvals | Attachments checklist: documents any format; drawings DWF only; same scale size for drawings; tick undertaking statements | DWF | - | DXB | dm-design-build-manual.txt (pdf dm-design-build-manual.pdf) | 76-80 | Steps 32-36 |
| SBE-032 | approvals | approvals | Permit fees paid via voucher after submit; follow up comments, stamped drawings and permit via notifications | - | - | DXB | dm-design-build-manual.txt (pdf dm-design-build-manual.pdf) | 87-89 | Steps 38-41, III-III |
| SBE-033 | approvals | approvals | Contractor company needs Design & Build activity and technical staff approval (exam) before consultant account | - | - | DXB | dm-design-build-manual.txt (pdf dm-design-build-manual.pdf) | 4-12 | Sections I-II (?) process is for Design and Build firms |
| SBE-034 | fire | site-mobilisation | Maintain updated fire risk assessments on site | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-035 | fire | site-mobilisation | Hot works and temporary electrical works under approved permit procedures | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-036 | fire | site-mobilisation | Regular housekeeping and removal of combustible waste | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-037 | fire | site-mobilisation | Store flammable materials away from ignition sources | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-038 | fire | site-mobilisation | LPG cylinders, diesel tanks, fuel stores secured in approved locations; obtain authority approvals for fuel storage | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-039 | fire | site-mobilisation | Extinguishers/firefighting equipment available, accessible, maintained | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-040 | fire | site-mobilisation | Keep clear emergency access and escape routes on site | - | - | DXB (UAE FLSC) | dda-4B489270.txt | 1 | Circular 667 (May 2026) |
| SBE-041 | fire | site-mobilisation | Non-compliance can bring violations, work stoppage, service suspension | - | - | DXB | dda-4B489270.txt | 2 | Circular 667 |
| SBE-042 | planning | design | DBC Part A - General: scope, applies to new buildings and changes (Tables A.1/A.2); English text prevails; projects with final approved design before adoption exempt | - | - | DXB | dda-B6D27743.txt | 4-7 | DBC overview |
| SBE-043 | planning | design | DBC Part B - Architecture: planning limits per DCR, gross/net area, height and setbacks, gate level, parking, minimum spaces, courtyards, max space height, guards, stairs, landings, doors (aligned with UAE FLSC) | - | - | DXB | dda-B6D27743.txt | 8 | DBC overview |
| SBE-044 | planning | design | DBC Part C - Accessibility (Universal Design Code content) | - | - | DXB | dda-B6D27743.txt | 9 | DBC overview |
| SBE-045 | planning | design | DBC Part D - Vertical transportation: lifts/escalators; only if villa has lift | - | - | DXB | dda-B6D27743.txt | 10 | DBC overview |
| SBE-046 | planning | design | DBC Part E - Building envelope: facade/roof, energy conservation, moisture control by wall type, max glazing % by orientation, impact resistance | - | - | DXB | dda-B6D27743.txt | 11 | DBC overview |
| SBE-047 | planning | design | DBC Part F - Structure (ASCE 7-16, ACI 318-19); explicitly says villas/townhouses follow Part K instead | - | - | DXB | dda-B6D27743.txt | 12 | DBC overview |
| SBE-048 | planning | design | DBC Part G - Incoming utilities: electrical (BS 7671 aligned, DEWA), EV charging, LPG, water metering, district cooling, telecom | - | - | DXB | dda-B6D27743.txt | 13 | DBC overview |
| SBE-049 | planning | design | DBC Part H - Indoor environment: HVAC (ASHRAE), water supply, drainage, lighting, commissioning, fire safety, acoustics, ICT | - | - | DXB | dda-B6D27743.txt | 14 | DBC overview |
| SBE-050 | planning | design | DBC Part J - Security (SIRA manual v3.1 summary) | - | - | DXB | dda-B6D27743.txt | 15 | DBC overview |
| SBE-051 | planning | design | DBC Part K - Villas: stand-alone part for detached villas/townhouses up to 3 storeys; follows main-code order; cross-refs only for unusual spaces/systems | - | - | DXB | dda-B6D27743.txt | 16 | DBC overview |
| SBE-052 | fire | design | Villa fire alarm must connect to Dubai Civil Defence command control via Hassantuk | - | - | DXB | dda-B6D27743.txt | 16 | Part K |
| SBE-053 | HVAC | design | Villa outdoor-air duct to return side of FCU/air-handler plenum may serve as supply ventilation | - | - | DXB | dda-B6D27743.txt | 16 | Part K |
| SBE-054 | structure | design | Villa seismic loading per ASCE 7-16 cl.11.1.2, unlikely to govern | ASCE 7-16 | - | DXB | dda-B6D27743.txt | 16 | Part K |
| SBE-055 | planning | design | Villas converted to retail/restaurant/clinic must follow Parts A-J | - | - | DXB | dda-B6D27743.txt | 16 | Part K |
| SBE-056 | thermal-envelope | envelope | Roof build-up (all types, detail 1): roof tiles 1.5, cement-sand mortar 1.5, screed to falls 5-15, thermal insulation 7.5, RC slab 15, plaster 1.5 | 7.5 insul; 15 slab | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 of each | Detail 1A-1D |
| SBE-057 | thermal-envelope | envelope | Ground floor insulated build-up (detail 5): tiles 1.5, mortar 2.5, plain concrete 10, thermal insulation 5 with vapour barrier both sides | 5 insul; 10 PCC | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Detail 5A-5D |
| SBE-058 | thermal-envelope | substructure | Waterproof layer on below-ground wall; insulation/waterproofing extends min 1.00 m horizontally at ground floor edge (?) | 1.00 | m | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Detail 5A note |
| SBE-059 | thermal-envelope | envelope | Non-insulated ground floor option (detail 8): tiles 1.5, mortar 2.5, plain concrete 15 | 15 PCC | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Detail 8A |
| SBE-060 | thermal-envelope | envelope | Typical intermediate floor (detail 7): tiles 1.5, mortar 5, RC slab 15, plaster 1.5 | 15 slab | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Detail 7A |
| SBE-061 | thermal-envelope | envelope | Internal partition (detail 6): plaster 1.5, block 20, plaster 1.5 | 20 block | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Detail 6A |
| SBE-062 | thermal-envelope | envelope | Type 1 cavity wall (sheet titled 35 cm): plaster, 20 block, 5 insulation w/ vapour barrier both sides, 10 concrete block, plaster; column 20 RCC with same 5 insulation + 10 block | 5 insul | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type1) | Detail 3A,4A |
| SBE-063 | thermal-envelope | envelope | Type 2 cavity wall: external wall = 25 cm thermal block (sandwich concrete / clay with polystyrene / lightweight sandwich / AAC) + 10 concrete block, plasters 1.5; column 20 RCC with 5 insulation + 10 block | 25 + 10 | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type2) | Detail 4A |
| SBE-064 | thermal-envelope | envelope | Type 3 cladding: external wall = 2.5 cladding, 5 insulation (vapour barrier both sides), 20 block, plaster 1.5; columns/beams same with 20 RCC | 2.5/5/20 | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type3) | Detail 1B-4B |
| SBE-065 | thermal-envelope | envelope | Type 4 AAC: external wall = 25 cm AAC block between 1.5 plasters; columns/beams faced with 5 cm AAC block over 20 RCC | 25 AAC; 5 AAC | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type4) | Detail 1C-4C |
| SBE-066 | thermal-envelope | envelope | Type 5 internal insulation: 25 cm thermal block wall (options as type 2) with plasters; columns/beams lined with 5 cm mineral wool with facing plus gypsum/plaster board | 25; 5 | cm | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type5) | Detail 1D-4D |
| SBE-067 | thermal-envelope | envelope | Type 6 non-insulated beams/columns: min 20 cm RCC beam/column, min 20 cm approved thermal block wall; glazing U-value must be 10% better (example 2.1 to 1.9) | 20 min; -10% U | cm / W/m2K | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 (type6) | Type 6 note |
| SBE-068 | thermal-envelope | envelope | Sheet values give no U-values, only layers; U-value, shading coefficient, light transmittance must meet DBC (limits not on sheets) | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-069 | HVAC | design | DX AC thermal load estimate = total built-up area x 0.160 | 0.160 | kW/m2 | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | AC load box |
| SBE-070 | HVAC | design | DX AC electric power demand = total built-up area x 0.077; area excludes non-AC car park and external pool | 0.077 | kW/m2 | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | AC load box |
| SBE-071 | HVAC | design | If not DX (chilled water, VRF): attach VAC drawings, glazing schedule, AC load schedule and load calculation program | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-072 | HVAC | design | Consultant confirms AC electric demand does not exceed allowed load before approving/installing units | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-073 | HVAC | design | Minimum EER of HVAC equipment per DBC; mechanical ventilation, air quality, noise per DBC | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-074 | HVAC | design | Indoor AC units sited in wet areas to ease maintenance and avoid drain-leak damage, else written client approval | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-075 | thermal-envelope | approvals | Insulated aluminium sandwich panel roof must be shown on sections and details if used | - | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Notes |
| SBE-076 | submission | approvals | Undertaking letter for insulation signed by consultant/contractor: approved materials/glass, sections match architectural and structural details | letter | - | DXB | dbc-villa-insulation-type1..6.pdf (image-only; read visually) | 1 | Letter on sheet |
| SBE-077 | submission | approvals | AC unit schedule workbook (v 14-01-2022 V1) header: project, plot no., consultant; "Summary of thermal load calculation" | - | - | DXB | dbc-ac-unit-schedule.xlsx | sheet Unit Schedule | row 1-5 |
| SBE-078 | HVAC | approvals | New buildings with cooling load >= 350 kW must recover AC condensate for irrigation/flushing | 350 | kW | DXB | dbc-ac-unit-schedule.xlsx | Unit Schedule | note AH5 |
| SBE-079 | HVAC | approvals | Treated outdoor air over 1000 L/s requires energy recovery (not villa-scale) | 1000 | L/s | DXB | dbc-ac-unit-schedule.xlsx | Unit Schedule | note AH6 |

## Required drawings/documents
- ADM: BEP (pre-appointment and project), MIDP/TIDP Gantt, federated NWD plus NWC per discipline, native model plus IFC, 2D PDF+DWG extracts, QA-QC checklist, as-built PIM (p.20-26).
- DDA/DXB: A1 monochrome DWF sheets, one file each, discipline prefixes, As Approved / As Proposed sets with clouds; survey shaded diagram plus AutoCAD (Circular 400, p.1-2).
- DM portal: documents (any format) and drawings (DWF) per attachment checklist; undertaking statements (manual p.76-80).
- Thermal insulation sections: roof, ground floor, drop beam, external column, external wall, partition, typical floor (details 1-8) plus section key and insulation undertaking letter (insulation sheets p.1).
- AC: unit schedule workbook with thermal load summary; if non-DX, VAC drawings, glazing schedule, AC load schedule, load calc (insulation sheets; xlsx).

### AC unit schedule columns (sheet "Unit Schedule")
Units reference/no.; AC system and type; location; number of typical floors; area m2; no. of people; outdoor air L/s; occupant density per 100 m2; demand control ventilation requirement; calculated AC load (total kW, sensible kW, flow L/s); check figures (kW/m2, L/s.m2); first selection and second selection (quantity, total kW, sensible kW, flow L/s, indoor and outdoor electric kW); indoor/outdoor unit supply V/PH/Hz; then minimum efficiency lookups (EER, COP, IPLV) driven by system type. Many formulas show #REF! in the copy (lookup tables lost). System types: DX (ducted, decorative, packaged, cassette, floor stand), chilled water (FCU, AHU, FAHU), inverter compressor, other.

## Inspections/tests/certificates
- Undertaking letter for insulation (consultant/contractor); hot-work and temporary-electrical permits; fire risk assessment on site; fuel storage approvals (Circular 667); technical staff exam (DM, firm-level); Hassantuk fire-alarm connection (Part K); QA-QC checklist with PIM. No test values given.

## Gaps
- No U-value limits, SC/LT limits or EER minimums on the sheets (only layers; DBC Part E/H needed).
- ADM code is infrastructure BIM, not villa permit rules; LOD matrix, template/library, naming convention and ADM drawing standards are referenced but not included.
- Dubai sheet-naming list (Drawings Submission Standards link) not included; no Abu Dhabi (Estidama/ADM) villa submission list here.
- DM manual gives portal clicks only, no permit stage list, inspections or completion certificate steps.
- DBC Part K contents themselves (setbacks, rooms, stairs) not in these sources; overview only.
- Insulation sheet dimensions are nominal; the Type 1 sheet title says 35 cm while layers read about 38 cm, flagged (?).
