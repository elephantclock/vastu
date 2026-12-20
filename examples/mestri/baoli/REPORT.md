# Four-level baoli

**World** Four-level baoli · **Checks** 10/10 · **Build** 0.879 s · **Triangles** 14,260

## Built

A Mughal-style square stepwell in sandstone at midday. Four tiers of stairs rise outward on all four sides, with landings connected by solid corners. Five pointed arches open into each of the east and west galleries. The cameras cover the whole court and the view down from the rim.

## Measured

- The pool is 8 × 8 m, matching the design. Its floor is at −4 m and the water surface is at −3.82 m.
- The south flights finish at −3, −2, −1 and 0 m, matching the four landing elevations. Each measured 1 m of rise over a 1.5 m run. The generated west copy of the outer flight also finishes at 0 m.
- Each gallery façade spans 19.6 m and reaches Z = 4.4 m, matching its design dimensions. The 300,000-triangle ceiling passed.

## Assumed

This is a fictional baoli. The pool width, 24 m rim opening and 4 m descent are design dimensions. Each metre of descent is divided into four 0.25 m risers, with a 0.5 m level landing after each 1.5 m flight.

## Files

[World](build.toml) and [check report](check.json). The build wrote `.vastu/out/world.glb`. Preview produced zero PNGs.

## Iterations

1. The initial build and check passed 10/10. Continued with preview and node measurements. A separate scratch probe tested what would happen if a flat terrain sheet were added over the opening.

## Friction

- Iteration 1, terrain. The terrain schema has no opening or exclusion polygon. The scratch build with flat 180 × 180 m terrain at Z = 0 returned `ok: true` and its check still passed 10/10. `vastu measure terrain` reported a continuous 32,400 m² surface at ground level, above the pool at −3.82 m. The delivered scene surrounds the opening with solid apron sections.
- Iteration 1, repeated IDs. `vastu measure level_four_flight` returned one south-side node. The west copy was independently measurable as `level_four_flight_a3`, identified in `.vastu/out/scene.json`. The check addresses both IDs explicitly.
- Iteration 1, `vastu preview --all --size 1600x900` returned `images: []` for camera `overview` with the diagnostic below.

  ```text
  E-GPU-001 at adapter discovery: no adapter available. Enable Metal, Vulkan or DX12.
  ```

## Open questions

Inspect the rim framing and gallery lighting on a GPU host. The check report verifies dimensions, solid parts and budget. The connected stair route remains a visual review item.
