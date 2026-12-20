# Lahori Gate approach

**World** Lahori Gate approach · **Checks** 9/9 · **Build** 0.932 s · **Triangles** 296,198

## Built

A simplified west-facing red sandstone gatehouse with a pointed through-portal, niches and two octagonal towers topped by open chhatris. A pair of smaller chhatris sits on the gatehouse roof. Crenellated walls extend north and south. A paved route and two rows of broadleaf trees approach from the west.

## Measured

- The gatehouse shell measures 18 m across the façade, 14 m deep and 19.5 m tall. The cornice reaches 20 m, matching the design.
- Each shaft is 9.5 m across and 21 m high. `vastu measure turret turret_my` returned the intended 22 m centre spacing. The main chhatri and finial reach 28.23 m.
- The rampart reaches 22 m including merlons. The paved approach is 88 × 7 m and the planted rows contain 12 tree instances. The 300,000-triangle ceiling passed with 3,802 triangles to spare.

## Assumed

- **Estimated historic portal scale.** The historical account gives 41 ft high and 24 ft wide, about 12.5 × 7.3 m. The model uses a 7 m opening width and an 8.25 m springline. The springline is a design estimate and the built clear height remains unverified. [Carr Stephen, The Archaeology and Monumental Remains of Delhi, p. 219](https://upload.wikimedia.org/wikipedia/commons/4/45/The_Archeology_And_Monumental_Remains_%28IA_TheArcheologyAndMonumentalRemains%29.pdf#page=233).
- **Estimated massing.** The 22 m modeled rampart uses the roughly 23 m fort wall height cited in the UNESCO evaluation as a scale reference. The 18 × 14 × 20 m gatehouse, 9.5 × 21 m shafts and 22 m turret spacing are schematic estimates. The historical listing places the gate on the west wall and describes half-octagonal turrets with open pavilions. [ICOMOS evaluation, Red Fort Complex](https://whc.unesco.org/archive/2007/whc07-31com-inf8b1e.pdf#page=149) · [Lahori Gate and Barbican, monument listing](https://ignca.gov.in/Asi_data/87960.pdf#page=229).
- The simplified scene uses full octagon solids partially absorbed into the gate massing. The straight planted approach is a design choice. The historical approach bends through Aurangzeb’s later barbican. [INTACH Delhi Chapter, Red Fort](https://artsandculture.google.com/story/DAVRBY9EVwsA8A?hl=en).

## Files

[World](build.toml) and [check report](check.json). The build wrote `.vastu/out/world.glb`. Preview produced zero PNGs.

## Iterations

1. Build and check both returned `E-SCHEMA-011` for combining `[look].preset` with `[look].sun`.
2. Used the explicit 255° azimuth and 15° elevation in `[look].sun` with the golden-hour world look. Build and check passed 9/9. Continued with preview and measurement.

## Friction

- Before iteration 1, `vastu schema` showed `tower` with `base_radius`, `top_radius`, `height`, `balconies` and `cap`; it offered no facet count. Used `octagon_hall` shafts and separately placed kiosks.
- Iteration 1, the look schema exposed both fields but their mutual exclusion surfaced during build and check as `choose a preset, sun, or both sun angles`. The diagnostic pointed to the look table and offered an empty patch.
- Iteration 2, `vastu check --assert 'size_y(passage) == 7'` returned `E-ASSERT-002: unknown node passage, check the id or glob`. The portal is a named cutter and measurement exposes the resulting gatehouse mesh. The final checks cover the host dimensions.
- Iteration 2, `vastu measure avenue_trees` reported 256,416 triangles and `watertight: false`, while `watertight(*)` passed the solid-parts check. Vegetation consumes roughly 87% of the scene’s triangles. The check does not list the parts omitted from its watertightness result.
- Iteration 2, `vastu preview --all --size 1600x900` returned `images: []` for camera `approach` with the diagnostic below.

  ```text
  E-GPU-001 at adapter discovery: no adapter available. Enable Metal, Vulkan or DX12.
  ```

## Open questions

Inspect the gate passage, chhatri silhouettes and alignment against the historic photographs on a GPU host. A measured survey would be needed to replace the estimated massing.
