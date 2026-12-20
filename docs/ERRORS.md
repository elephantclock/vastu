# Vastu diagnostics

<!-- Generated from `vastu_core::CODES`; do not edit by hand. -->

## E-ARGS

### E-ARGS — Invalid example arguments

- Cause: An example program received an invalid argument list.
- Fix: Supply the required input and distinct output paths.
- Example: `vastu-arch example with one path`

## E-ASSERT

### E-ASSERT-001 — Assertion failed

- Cause: A requested geometric assertion is outside its tolerance.
- Fix: Inspect the measured value and adjust the scene or assertion tolerance.
- Example: `top(dome) == 64`

### E-ASSERT-002 — Unknown assertion node

- Cause: The assertion names no built node or matching glob.
- Fix: Choose a built node ID or a glob that matches one or more nodes.
- Example: `size_y(passage) == 7`

### E-ASSERT-003 — Invalid assertion

- Cause: The verifier could not parse the expression or assertion file.
- Fix: Use a supported expression and provide one expression per line.
- Example: `top(dome) ==`

## E-BOOL

### E-BOOL-002 — Non-watertight result

- Cause: The cut leaves open edges.
- Fix: Adjust cutter depth and avoid coincident faces.
- Example: `Gap at a reveal`

### E-BOOL-003 — Invalid boolean input

- Cause: Boolean mesh buffers or attributes are invalid.
- Fix: Check finite vertices, buffer lengths and triangle indices.
- Example: `Missing triangle indices`

### E-BOOL-004 — Degenerate boolean face

- Cause: A boolean triangle collapsed to zero area.
- Fix: Separate coincident edges or change the opening dimensions.
- Example: `Coincident vertices`

### E-BOOL-005 — Invalid boolean volume

- Cause: A boolean solid has no positive volume.
- Fix: Reduce the opening size or depth and check winding.
- Example: `Opening removes entire wall`

## E-BOQ

### E-BOQ-001 — No building to quantify

- Cause: The world has no building tables, so there is no bill of quantities.
- Fix: Add [[level]], [[wall]] and related building tables, or run boq on a world that has a building.
- Example: `vastu boq on a scenery-only world`

## E-BOUNDS

### E-BOUNDS-001 — Bounds check failed

- Cause: A measured bound differs from the requested target beyond its tolerance.
- Fix: Correct the geometry or increase the explicitly justified tolerance.
- Example: `top = 63.8, expected = 64`

## E-BUDGET

### E-BUDGET-001 — Budget exceeded

- Cause: A resource limit was exceeded.
- Fix: Reduce scene complexity.
- Example: `Too many triangles`

### E-BUDGET-002 — Memory budget exceeded

- Cause: The generated scene uses more memory than its configured budget.
- Fix: Reduce scene complexity, texture sizes or the configured workload.
- Example: `memory_mb = 512`

### E-BUDGET-003 — Build-time budget exceeded

- Cause: The build took longer than its configured budget.
- Fix: Reduce scene complexity or raise the budget deliberately.
- Example: `build_seconds = 10`

### E-BUDGET-004 — Texture budget exceeded

- Cause: Embedded textures use more memory than their configured budget.
- Fix: Use smaller textures or fewer texture maps.
- Example: `textures_mb = 128`

### E-BUDGET-005 — Share budget exceeded

- Cause: The generated share file exceeds its configured size budget.
- Fix: Lower share quality, remove assets or raise the budget deliberately.
- Example: `share_mb = 60`

## E-BUILD

### E-BUILD-001 — Unsupported structure

- Cause: The selected backend cannot construct this kind.
- Fix: Choose a supported structure kind or expand the group into individual structures.
- Example: `kind = 'group'`

### E-BUILD-002 — Prefab expansion failed

- Cause: Prefab arguments or dimensions could not be evaluated.
- Fix: Check prefab declarations, numeric arguments and divisors.
- Example: `height = 'h/0'`

## E-CLI

### E-CLI-001 — Destination is not empty

- Cause: Scaffolding only writes into a new or empty directory.
- Fix: Choose a new or empty --dir path, or move existing files before scaffolding.
- Example: `vastu new minaret --dir existing-project`

### E-CLI-002 — Invalid world name

- Cause: The world name is not a valid single-line TOML string.
- Fix: Supply a non-empty --name without quotes or line breaks.
- Example: `vastu new minaret --name ''`

### E-CLI-020 — Help target unavailable

- Cause: The requested help target is not a command or alias.
- Fix: Use vastu --help or vastu help to list command names and aliases.
- Example: `vastu help build`

## E-DRAW

### E-DRAW-001 — Invalid drawing input

- Cause: Building data or drawing primitives cannot be drawn.
- Fix: Correct the model element or sheet field named in the message.
- Example: `Door wider than its wall`

### E-DRAW-002 — Unsupported drawing view

- Cause: The sheet requests a view the drawing engine does not produce.
- Fix: Select a plan, section, elevation or supported schedule.
- Example: `view = riser_diagram`

### E-DRAW-003 — Drawing does not fit

- Cause: Content cannot be placed on the paper at the requested true scale.
- Fix: Use larger paper, a larger scale denominator or shorter annotations.
- Example: `Villa plan at 1:50 on A4`

### E-DRAW-004 — No building to draw

- Cause: The world has no building tables, so there are no sheets to draw.
- Fix: Add [[level]], [[wall]] and related building tables, or draw a world that has a building.
- Example: `vastu drawings on a scenery-only world`

## E-ELE

### E-ELE-001 — Circuit or board overloaded

- Cause: A circuit protective device is below the circuit design current, or a board incomer or the main incomer is below its diversified demand. Preliminary: requires MEP engineer design and stamp.
- Fix: Raise the protective device and cable, split the circuit, or move load to another board.
- Example: `c_ground_sockets_1 carries 31 A on a 20 A device`

### E-ELE-002 — No cable size fits the circuit

- Cause: No standard cable size meets the rating, derating and voltage-drop limits of the circuit (cable at least 1.15 times the device rating, DoE EL-102).
- Fix: Shorten the run, split the circuit or lower the device rating.
- Example: `c_ev_charger needs more than 35 mm2`

### E-ELE-003 — Voltage drop above 4 percent

- Cause: Voltage drop from the connection point to the end of a final circuit, including its sub-main share, exceeds the 4 percent limit (DoE EL-100).
- Fix: Use a larger cable, shorten the run or move the board closer to the load.
- Example: `c_service_sockets drops 4.6 %`

### E-ELE-004 — RCD grouping wrong

- Cause: A final board needs at least 2 RCD zones, at most 9 circuits per RCD and a 30 mA RCD on sockets, wet areas, kitchens and outdoors (DoE EL-118 to EL-121).
- Fix: Group the circuits into at least two RCD zones of 9 circuits or fewer.
- Example: `db_ground has 1 RCD zone`

### E-ELE-005 — Spare ways below 10 percent

- Cause: A board must keep at least 10 percent of its ways spare (DoE EL-122), and cannot hold more circuits than ways.
- Fix: Use a board with more ways or fewer circuits.
- Example: `db_first has 36 ways, 34 used`

### E-ELE-007 — Too few sockets in room

- Cause: A room has fewer double-socket equivalents than the minimum for its type (DoE EL-083, EL-084).
- Fix: Add sockets to the room.
- Example: `bedroom_2 has 2 of 3 double sockets`

### E-ELE-008 — Socket or switch in a wet room or near a sink

- Cause: A switch or socket stands in a bathroom or WC (EL-076, EL-087), a socket is within 1 m of a sink (EL-078) or a kitchen switch is within 2 m of the sink (EL-087).
- Fix: Move the device or use a ceiling pull-cord or an outside switch.
- Example: `sw_kitchen_1 is 1.2 m from the kitchen sink`

### E-ELE-010 — Fire or emergency circuit not segregated

- Cause: Fire alarm and emergency circuits must be outside RCD protection (EL-045) and run in PH 120 or MICC cable (EL-098, EL-099).
- Fix: Move the circuit out of the RCD zones and give it PH 120 cable.
- Example: `c_ground_emergency is in an RCD zone`

## E-ENV

### E-ENV-001 — Cannot read world

- Cause: The input file is inaccessible.
- Fix: Check --file and file permissions.
- Example: `Missing build.toml`

### E-ENV-002 — Output unavailable

- Cause: The build or preview could not write an output or create workers.
- Fix: Check permissions, free space and the requested worker count.
- Example: `Unwritable .vastu/out`

### E-ENV-003 — No build file found

- Cause: No --file was given and the current directory has neither build.toml nor the old name world.toml.
- Fix: Run from the directory that holds build.toml, pass --file <PATH>, or create one with vastu new.
- Example: `vastu build in an empty directory`

### E-ENV-REPLAY-IO — Cannot publish replay output

- Cause: Replay output could not be written to the requested path.
- Fix: Choose a writable path with free space.
- Example: `vastu replay --out /read-only/replay.html`

## E-EXPORT

### E-EXPORT-001 — Invalid export

- Cause: The scene cannot be encoded as the requested export.
- Fix: Check mesh, dimensions and camera parameters.
- Example: `Coincident camera position and target`

### E-EXPORT-002 — Export too large

- Cause: The GLB exceeds the format's representable size limit.
- Fix: Split the scene into smaller exports.
- Example: `A GLB larger than 4 GiB`

### E-EXPORT-003 — Export write failed

- Cause: The exporter could not write its destination.
- Fix: Choose a writable destination with enough free space.
- Example: `Cannot create world.glb`

## E-FIR

### E-FIR-001 — Room without required detector

- Cause: A room that needs a smoke detector (bedroom, corridor, living room, majlis, stair, store) or a heat detector (kitchen, laundry) has none, or has the wrong type (practice, VILLA-SPEC 5.8).
- Fix: Add a detector of the right type in the room.
- Example: `kitchen has no heat detector`

### E-FIR-002 — Detector coverage gap

- Cause: A point of a room is farther from the nearest detector than the practice radius (7.5 m smoke, 5.3 m heat).
- Fix: Add a detector near the uncovered part of the room.
- Example: `point 8.1 m from the nearest smoke detector in hall_g`

### E-FIR-003 — No manual call point at the entrance

- Cause: A manual call point is expected at the entrance, and a sounder on every floor with detectors (practice).
- Fix: Add a manual call point by the entrance and a sounder per floor.
- Example: `no call point in the foyer`

## E-GEOM

### E-GEOM-001 — Degenerate outline

- Cause: The outline encloses no area.
- Fix: Use noncollinear points.
- Example: `Three collinear points`

### E-GEOM-002 — Intersecting outline

- Cause: Non-adjacent outline edges cross or touch.
- Fix: Remove crossing or overlapping edges.
- Example: `A bow-tie polygon`

### E-GEOM-003 — Too few geometry points

- Cause: The solid needs more distinct points.
- Fix: Add distinct points or increase subdivisions.
- Example: `A sweep with one path point`

### E-GEOM-004 — Invalid geometry parameter

- Cause: The constructor needs a finite value in its supported range.
- Fix: Check the named field and use a finite value in range.
- Example: `height = 0`

### E-GEOM-010 — Invalid geometric measurement

- Cause: A requested measurement cannot be evaluated for the selected geometry.
- Fix: Choose a measurable node and valid geometric expression.
- Example: `area(unknown) == 2`

### E-GEOM-011 — Non-watertight geometry

- Cause: The selected mesh has an open, inconsistent or non-manifold boundary.
- Fix: Close the shell and correct winding or coincident edges.
- Example: `watertight(*)`

### E-GEOM-101 — Invalid architecture

- Cause: The parameters cannot describe the requested solid.
- Fix: Check the named dimensions, face selection and placement.
- Example: `columns = 2`

### E-GEOM-HEIGHT — Missing vegetation height

- Cause: Terrain coverage does not provide a height at the requested position.
- Fix: Extend terrain coverage or move the vegetation inside it.
- Example: `tree at [1000, 1000]`

### E-GEOM-VEG — Invalid vegetation geometry

- Cause: Vegetation input cannot be converted into finite geometry.
- Fix: Use finite positions and supported vegetation parameters.
- Example: `tree position = [nan, 0]`

## E-GPU

### E-GPU-001 — GPU adapter unavailable

- Cause: The headless renderer could not find a GPU adapter.
- Fix: Use vastu preview --backend cpu, or enable Metal, Vulkan or DX12 on the rendering host.
- Example: `vastu preview --backend gpu`

### E-GPU-002 — GPU rendering failed

- Cause: The adapter rejected a pipeline, limit or readback operation.
- Fix: Check the driver and adapter limits or use a smaller preview.
- Example: `preview exceeds adapter limits`

## E-IFC

### E-IFC-001 — Invalid IFC export input

- Cause: A building element cannot be written as IFC because a reference is missing, an id repeats or a dimension is not positive and finite.
- Fix: Correct the element named in the message, then export again.
- Example: `door wall = 'missing'`

### E-IFC-002 — IFC write failed

- Cause: The IFC file could not be written to its destination.
- Fix: Choose a writable path with enough free space.
- Example: `target/ifc-smoke/villa.ifc cannot be created`

## E-IMAGE

### E-IMAGE-001 — Image mismatch

- Cause: Difference exceeds the allowed limit.
- Fix: Inspect the camera and scene changes.
- Example: `Front view changed`

### E-IMAGE-002 — Image dimensions differ

- Cause: The reference and rendered images have different dimensions.
- Fix: Render at the reference dimensions.
- Example: `reference 800x600, render 1280x720`

### E-IMAGE-003 — Invalid reference image

- Cause: The image comparison could not use the supplied reference or render.
- Fix: Supply valid, nonzero PNG references and render outputs.
- Example: `reference.png is empty`

### E-IMAGE-004 — Image read failed

- Cause: An image could not be decoded for comparison.
- Fix: Replace the reference with a readable PNG.
- Example: `reference.png is not PNG`

## E-INTERNAL

### E-INTERNAL-001 — Internal error

- Cause: A compiler invariant failed.
- Fix: Report the input and compiler version.
- Example: `Invalid node index`

## E-IO

### E-IO — Example I/O error

- Cause: An example could not read or write a requested file.
- Fix: Choose a writable path and check permissions.
- Example: `output.obj cannot be written`

## E-MAT

### E-MAT-001 — Unknown material

- Cause: No material matches the requested key.
- Fix: Use a library key or declare a material with this ID.
- Example: `material = 'marbel'`

### E-MAT-002 — Invalid lighting

- Cause: A preset, date or solar coordinate cannot be resolved.
- Fix: Use a supported look preset or valid solar coordinates.
- Example: `preset = 'noon'`

### E-MAT-003 — Invalid sun setting

- Cause: A solar coordinate, date or time is invalid.
- Fix: Use finite coordinates within the supported solar range.
- Example: `sun.elevation = 100`

### E-MAT-004 — Material file error

- Cause: A material asset could not be read.
- Fix: Check the asset path and permissions.
- Example: `missing material texture`

### E-MAT-005 — Material image error

- Cause: A material image could not be encoded or written.
- Fix: Check write access and free space.
- Example: `tile.png cannot be saved`

### E-MAT-006 — Material tile too small

- Cause: A seam check needs an image at least 2x2 pixels.
- Fix: Supply a larger tile image.
- Example: `tile = 1x1`

### E-MAT-007 — Invalid material output path

- Cause: Material generation needs one nonempty output directory.
- Fix: Pass one nonempty output directory.
- Example: `vastu material --out ''`

### E-MAT-008 — Invalid material texture size

- Cause: Procedural textures require a supported side length.
- Fix: Choose a side length from 16 to 4096 pixels.
- Example: `size = 8`

## E-PNG

### E-PNG — Cannot write PNG

- Cause: PNG encoding or output failed.
- Fix: Check the destination and available disk space.
- Example: `preview.png cannot be written`

## E-PROJECT

### E-PROJECT-001 — Invalid project status

- Cause: The status must be preliminary, for-review or for-permit.
- Fix: Use preliminary, for-review or for-permit.
- Example: `status = 'draft'`

### E-PROJECT-002 — Construction issue not supported

- Cause: Issue for construction needs a licensed engineer's review and stamp, which is outside Vastu.
- Fix: Use for-permit at most. Have a licensed engineer issue the construction set.
- Example: `status = 'for-construction'`

### E-PROJECT-003 — Invalid date

- Cause: Project and revision dates are written YYYY-MM-DD and must be real calendar days.
- Fix: Write the date as YYYY-MM-DD, for example 2026-12-20.
- Example: `date = '20/12/2026'`

### E-PROJECT-004 — Duplicate or empty revision id

- Cause: Every [[revision]] needs a unique, non-empty id.
- Fix: Give each revision its own id such as A, B, C.
- Example: `Two revisions with id = 'A'`

### E-PROJECT-005 — Unknown project revision

- Cause: [project].revision must match the id of a [[revision]] when revisions are listed.
- Fix: Add a [[revision]] with that id or correct [project].revision.
- Example: `revision = 'C' with only A and B listed`

## E-RENDER

### E-RENDER-001 — Invalid render input

- Cause: The renderer rejected scene data or preview parameters.
- Fix: Correct the scene or preview parameters.
- Example: `preview with zero width`

## E-REPLAY

### E-REPLAY-001 — Invalid replay input

- Cause: Replay duration, camera or output arguments are invalid.
- Fix: Use a 10 to 20 second duration, an existing camera and an output.
- Example: `vastu replay --seconds 2`

### E-REPLAY-002 — Replay opening geometry

- Cause: Opening declarations do not match the replay cut events.
- Fix: Rebuild the world and check opening declarations.
- Example: `opening event has no cutter`

### E-REPLAY-003 — Invalid event log

- Cause: The replay event log is missing or malformed.
- Fix: Rebuild to regenerate events.jsonl.
- Example: `events.jsonl has invalid JSON`

## E-RULE

### E-RULE-001 — Invalid rule pack

- Cause: The rule pack is not valid TOML, has an unknown field, or misses a required field.
- Fix: Use the fields id, name, version, [values.<id>] and [[checks]] with status default, unverified or verified.
- Example: `status = 'checked'`

### E-RULE-002 — Invalid rule value

- Cause: A rule value is not finite, has an unknown unit or lacks a source.
- Fix: Use a finite number, a unit from m, cm, mm, m2, deg, %, ratio or count, and cite a source.
- Example: `unit = 'furlong'`

### E-RULE-003 — Invalid rule expression

- Cause: A check expression could not be parsed.
- Fix: Write comparisons such as width >= $door.main_width_min and combine them with and, or, not.
- Example: `expr = 'width >='`

### E-RULE-004 — Unknown rule reference

- Cause: A check names a rule value, property or function that does not exist for its selector.
- Fix: Define the value in the pack or use a property listed for the selector kind.
- Example: `expr = 'width >= $door.missing'`

### E-RULE-005 — Invalid rule selector

- Cause: A check's applies_to selector is not recognised.
- Fix: Use room, door, window, stair, wall, level or roof, optionally followed by a filter such as room:bedroom.
- Example: `applies_to = 'ceiling:*'`

### E-RULE-006 — Duplicate rule id

- Cause: Two checks in one pack share an id.
- Fix: Give each check a unique id.
- Example: `Two [[checks]] with id = 'stair.riser'`

### E-RULE-007 — Rule unit mismatch

- Cause: A check mixes values with different units or is not a true/false expression.
- Fix: Compare lengths with lengths and areas with areas; end the check with a comparison.
- Example: `width >= 2.4m2`

### E-RULE-008 — Invalid rule id

- Cause: Pack, value and check ids use lowercase letters, digits and underscores, with dots between segments.
- Fix: Use ids such as stair.riser_max.
- Example: `id = 'Stair Riser'`

## E-SCHEMA

### E-SCHEMA-001 — Invalid TOML

- Cause: The file could not be parsed.
- Fix: Check TOML syntax and value types.
- Example: `size = [1,`

### E-SCHEMA-002 — Unknown field

- Cause: The field is not defined here.
- Fix: Use the spelling shown by vastu schema.
- Example: `widht = 2`

### E-SCHEMA-003 — Unsupported units

- Cause: Lengths must be in metres.
- Fix: Convert lengths to metres and set units to 'm'.
- Example: `units = 'ft'`

### E-SCHEMA-004 — Invalid dimension

- Cause: A dimension is outside its valid range.
- Fix: Use positive finite lengths and tolerances.
- Example: `max_radius = 0`

### E-SCHEMA-005 — Invalid ID

- Cause: IDs must match [a-z0-9_]+.
- Fix: Use lowercase ASCII letters, digits and underscores.
- Example: `id = 'North Gate'`

### E-SCHEMA-006 — Duplicate ID

- Cause: Nodes share one namespace.
- Fix: Rename the later node and its references.
- Example: `Two nodes named dome`

### E-SCHEMA-007 — Unknown path

- Cause: A path reference cannot be resolved.
- Fix: Declare the path or correct its ID.
- Example: `along = ['missing']`

### E-SCHEMA-008 — Unknown structure

- Cause: The named structure is absent.
- Fix: Use an existing structure ID.
- Example: `children = ['missing']`

### E-SCHEMA-009 — Missing field

- Cause: A required parameter is absent.
- Fix: Supply the field shown by vastu schema.
- Example: `A box without size`

### E-SCHEMA-010 — Invalid value

- Cause: A value has the wrong type or variant.
- Fix: Choose a value allowed by vastu schema.
- Example: `kind = 'cube'`

### E-SCHEMA-011 — Conflicting options

- Cause: Exactly one alternative is required.
- Fix: Supply one of the listed alternatives.
- Example: `Both along and area`

### E-SCHEMA-012 — Unknown face

- Cause: An opening needs a face selector.
- Fix: Use all, cardinal, a compass side or angle(degrees).
- Example: `face = 'up'`

### E-SCHEMA-013 — Unknown camera

- Cause: An image check names a missing camera.
- Fix: Declare the camera or correct its ID.
- Example: `cameras = ['missing']`

### E-SCHEMA-014 — Too few points

- Cause: A path or polygon is incomplete.
- Fix: Use two points for a line or three for a polygon.
- Example: `points = [[0,0]]`

### E-SCHEMA-015 — Nonfinite number

- Cause: Scene numbers must be finite.
- Fix: Use a finite number.
- Example: `z0 = nan`

### E-SCHEMA-016 — Invalid argument

- Cause: The command or code is unknown.
- Fix: Check the code or run vastu --help.
- Example: `vastu explain X`

### E-SCHEMA-017 — Unsupported file format

- Cause: The file's top-level format number is not one this Vastu reads. Format 1 is current; a missing format means 1.
- Fix: If the file needs a newer format, update Vastu. Otherwise set format = 1 or remove the key.
- Example: `format = 2`

## E-SERVE

### E-SERVE-IO — Local viewer I/O failure

- Cause: The server or watcher could not access a local resource.
- Fix: Check local port availability and system resources.
- Example: `port is already in use`

### E-SERVE-THREAD — Local viewer worker stopped

- Cause: A server or watcher worker ended unexpectedly.
- Fix: Restart the local viewer and inspect the preceding error.
- Example: `viewer worker panicked`

## E-SHARE

### E-SHARE-SIZE — Share exceeds the size limit

- Cause: The complete HTML, including inlined assets, exceeds the requested byte limit.
- Fix: Choose lower quality, use fewer textures or raise --max-mb.
- Example: `share is larger than --max-mb`

## E-STRUCT

### E-STRUCT-001 — Structure cannot be designed

- Cause: The preliminary structural designer cannot lay out or check the structure.
- Fix: Add [site] soil data and slabs over the rooms, or author the members explicitly.
- Example: `[structural] auto = true with no slab over any room`

## E-SVC

### E-SVC-002 — Service network has a loop

- Cause: A supply, power or drainage network must be a tree from its source; this one closes a loop.
- Fix: Remove one segment of the loop or split the network into separate systems.
- Example: `segments s1, s4 and s7 form a ring`

### E-SVC-005 — Service run through structure

- Cause: A pipe, duct or cable run passes through a column or footing.
- Fix: Reroute around the member or coordinate a sleeve with the structural engineer.
- Example: `segment s3 crosses column c12_ground`

### E-SVC-006 — Service run outside the plot

- Cause: A run or node lies outside the plot boundary.
- Fix: Keep runs inside the plot or obtain the authority connection approval.
- Example: `segment s2 leaves the plot at x = 31.2`

## E-TERRAIN

### E-TERRAIN — Invalid terrain

- Cause: Terrain coordinates or dimensions cannot form a valid heightfield.
- Fix: Use finite coordinates inside the terrain coverage.
- Example: `point lies outside the heightfield`

### E-TERRAIN-001 — Invalid terrain

- Cause: The terrain grid, channel or pad cannot be built.
- Fix: Use whole grid steps, positive river dimensions and valid polygons.
- Example: `size=[10,10], resolution=3`

## E-VEG

### E-VEG-001 — Invalid scatter

- Cause: Vegetation could not be placed.
- Fix: Choose a supported species and check spacing and terrain coverage.
- Example: `species = 'oak'`

### E-VEG-OBJ-001 — Invalid vegetation export path

- Cause: The vegetation OBJ example needs one nonempty output path.
- Fix: Pass one nonempty OBJ output path.
- Example: `tree_gallery with no output path`

### E-VEG-OBJ-002 — Vegetation export failed

- Cause: The vegetation OBJ example could not write its output.
- Fix: Check the output directory, permissions and free space.
- Example: `trees.obj cannot be written`

## E-VIEW

### E-VIEW-DOM — Viewer DOM error

- Cause: The browser viewer could not update its page or event bindings.
- Fix: Open the generated viewer in a modern browser and reload it.
- Example: `viewer event target is missing`

### E-VIEW-GPU — Browser GPU error

- Cause: The browser renderer could not create or use a GPU device.
- Fix: Check browser GPU support or try a smaller scene.
- Example: `WebGPU device creation failed`

### E-VIEW-WEB — Browser viewer unavailable

- Cause: Embedded browser resources are missing or incompatible.
- Fix: Run crates/vastu-viewer/build-web.sh and rebuild the CLI.
- Example: `web/pkg/viewer.js is absent`

## E-VSCN

### E-VSCN-001 — Unsupported viewer data

- Cause: Scene or patch bytes could not be encoded or decoded.
- Fix: Regenerate data with a compatible Vastu viewer.
- Example: `viewer receives an unknown VSCN version`

### E-VSCN-002 — Invalid viewer scene

- Cause: The scene contains data or references the viewer cannot render.
- Fix: Correct the scene data or references.
- Example: `scene references a missing mesh`

### E-VSCN-003 — Unreadable viewer texture

- Cause: The viewer could not load or convert a texture.
- Fix: Supply a readable PNG or JPEG under the asset root.
- Example: `texture.png is corrupt`

## E-WATCH

### E-WATCH-IO — Cannot inspect watched path

- Cause: The watcher could not check a source path for changes.
- Fix: Check file permissions and parent directories.
- Example: `build.toml cannot be stat'ed`

### E-WATCH-PATH — Watch list is empty

- Cause: The watcher received no source paths.
- Fix: Provide a build file with --file.
- Example: `watch with no world file`

## E-WORKER

### E-WORKER-001 — No structure to document

- Cause: The building has no structure, so there is no bar bending schedule, pour card or setting-out sheet.
- Fix: Add [site] soil data and a [structural] table (auto = true for the preliminary designer), then run vastu worker again.
- Example: `vastu worker on a world without [site] and [structural]`

### E-WORKER-002 — Unsupported bar shape

- Cause: A bar set uses a shape code the bar bending schedule has no cut-length formula for.
- Fix: Use shape code 00, 11 or 51, or extend the schedule formulas.
- Example: `shape_code = '21' on a footing`

## W-BOOL

### W-BOOL-000 — Openings pending

- Cause: The current backend records openings without changing the mesh.
- Fix: Install a boolean backend to cut openings.
- Example: `openings = [{kind='rect', ...}]`

### W-BOOL-001 — Cutter removes nothing

- Cause: The cutter misses the wall.
- Fix: Move the cutter through the wall face.
- Example: `Opening outside a wall`

## W-BUILD

### W-BUILD-001 — Unapplied modifiers

- Cause: The selected backend cannot apply the requested modifiers.
- Fix: Remove unsupported decoration or model it as separate geometry.
- Example: `mirror=['x']`

## W-CACHE

### W-CACHE-001 — Unusable cache entry

- Cause: A cache entry failed validation or could not be saved.
- Fix: Rebuild with a writable cache directory.
- Example: `A truncated .bin file`

## W-ELE

### W-ELE-006 — Circuit device not connected

- Cause: A device of a circuit has no cable route to its board, or a power device sits on no circuit.
- Fix: Add the device to a circuit or add a shaft or riser the router can use.
- Example: `s_foyer_1 is on no circuit`

### W-ELE-009 — Demand outside the benchmark

- Cause: The diversified maximum demand per floor area is outside the 30 to 80 W/m2 domestic benchmark (DoE EL-117). It is a sanity warning only.
- Fix: Check the load schedule and diversity factors.
- Example: `12 W/m2`

### W-ELE-011 — Data run too long

- Cause: A Cat6 home run from the ELV rack exceeds 90 m (practice) or has no route.
- Fix: Add a secondary rack or move the rack.
- Example: `dp_master is 96 m from the rack`

## W-EXPORT

### W-EXPORT-001 — Texture skipped

- Cause: The exporter could not embed the specified texture.
- Fix: Supply a readable PNG or JPEG under the asset root.
- Example: `Missing brick.png`

## W-FILE

### W-FILE-001 — Old file name

- Cause: The world file is named world.toml, the old name. Vastu still reads it.
- Fix: Rename world.toml to build.toml.
- Example: `world.toml next to no build.toml`

### W-FILE-002 — Two world files

- Cause: Both build.toml and world.toml exist. Vastu uses build.toml and ignores world.toml.
- Fix: Delete or rename world.toml so only build.toml remains.
- Example: `build.toml and world.toml in one directory`

## W-FIR

### W-FIR-004 — Fire alarm loop not closed

- Cause: The detection circuit should be a Class A loop (out and back by a different route). The return shares segments with the outgoing route or is missing.
- Fix: Add a shaft or riser that gives a second route, or accept a tee and report it.
- Example: `return shares 40 percent of the outgoing route`

## W-FLOAT

### W-FLOAT-001 — Floating node

- Cause: The base misses the terrain.
- Fix: Align the base with ground level.
- Example: `Gap below a tower`

## W-GEOM

### W-GEOM-001 — Thin wall

- Cause: The wall may collapse during cutting.
- Fix: Increase wall thickness.
- Example: `1 µm wall`

## W-MAT

### W-MAT-001 — Material texture unavailable

- Cause: A material texture is missing and the factor fallback is used.
- Fix: Install the map under the library root to enable it.
- Example: `white_marble/basecolor.png missing`

## W-PROJECT

### W-PROJECT-001 — Project and world names differ

- Cause: [project].name and [world].name are both set and differ. Drawings and exports use [project].name.
- Fix: Remove [world].name or make the two names equal.
- Example: `project name 'Dar Al Yasmin', world name 'villa'`

## W-RENDER

### W-RENDER-CPU — CPU preview fallback

- Cause: Automatic backend selection uses the CPU when a GPU adapter is unavailable.
- Fix: Use --backend cpu to select software rendering explicitly. If rendering is slow, try --size 800x450.
- Example: `vastu preview --backend auto`

## W-REPLAY

### W-REPLAY-001 — Unknown event node

- Cause: The event log names a node absent from the current scene.
- Fix: Rebuild from the current world so the event log matches the scene.
- Example: `event node = old_tower`

### W-REPLAY-002 — Missing mesh milestone

- Cause: The replay has no mesh milestone for a visible node.
- Fix: Rebuild the full world to record milestones.
- Example: `node has no mesh event`

### W-REPLAY-003 — Missing cutter geometry

- Cause: A replay cut event has no corresponding cutter geometry.
- Fix: Restore opening declarations and rebuild the scene.
- Example: `cut event without cutter`

### W-REPLAY-004 — Scatter count mismatch

- Cause: Replay scatter events and placements have different counts.
- Fix: Rebuild the world to synchronize scatter events and placements.
- Example: `event count = 10, placement count = 9`

## W-SERVE

### W-SERVE-CLIENT — Viewer client disconnected

- Cause: A loopback viewer client disconnected while the server was sending an update.
- Fix: Reload the viewer if it does not reconnect automatically.
- Example: `browser tab closed during reload`

## W-STRUCT

### W-STRUCT-001 — Structural check exceeded

- Cause: A preliminary structural check is over its limit or a member is unsupported. Results are preliminary and need a licensed structural engineer.
- Fix: Enlarge or add the member, adjust the layout, or confirm the design with a licensed structural engineer.
- Example: `footing bearing 180 kPa > 150 kPa`

## W-SVC

### W-SVC-001 — Service terminal not connected

- Cause: A fixture, device or equipment item served by a service system has no route to the system's source. Services results are preliminary and need an MEP engineer's design.
- Fix: Add a shaft or riser the router can use, move the element, or route the run explicitly with nodes and segments.
- Example: `wc_maid has no drainage route to mh_sewer`

### W-SVC-003 — Open end in a service network

- Cause: A cap or a dangling junction ends a run without serving anything.
- Fix: Remove the dead leg or connect it to a terminal.
- Example: `node j12 has one segment and serves nothing`

### W-SVC-004 — Gravity run without enough fall

- Cause: A drainage, rainwater or condensate run does not fall towards its outlet at the rule pack's minimum gradient.
- Fix: Deepen the outlet, shorten the run, add a stack or chamber nearer the fixtures, or lower the run in a deeper void.
- Example: `segment s8 falls 1:150, needs 1:80`

### W-SVC-007 — Service tree without exactly one source

- Cause: Each connected part of a service system must hold exactly one source (one tree per heater, tank or board).
- Fix: Split the system or remove the extra source; connect parts with no source to one.
- Example: `hot_water part with wh_1 and wh_2 joined`

### W-SVC-008 — Ceiling void too shallow

- Cause: The space between the false ceiling and the beam soffits is too shallow for the services routed through it.
- Fix: Lower the ceiling, raise the beams or route the services elsewhere.
- Example: `ground floor void 0.04 m`

## W-TEXTURE

### W-TEXTURE — Texture fallback

- Cause: A texture could not be loaded and material factors are used.
- Fix: Supply a readable PNG or JPEG in the asset library.
- Example: `Missing brick.png`

## W-VIEW

### W-VIEW-OPEN — Could not open browser

- Cause: The system browser launcher was unavailable or failed.
- Fix: Open the reported URL manually.
- Example: `vastu view --open`

### W-VIEW-WEBGL — WebGPU fallback

- Cause: The browser renderer is retrying with WebGL2.
- Fix: Update the browser or use a device with WebGPU support.
- Example: `WebGPU initialization failed`

