# Courtyard caravanserai

**World** Courtyard caravanserai · **Checks** 15/15 · **Build** 0.242 s · **Triangles** 84,286

## Built

A square walled caravanserai with inward-facing rooms. Seven arched bays run along each of the north, east and west sides. Two three-bay wings flank the monumental south gateway. A circular stone well occupies the centre and palms line the outside approach. The scene uses the golden-hour preset.

## Measured

- The court measures 36 × 36 m. The five arcade façades reach 4.6 m and the gateway cornice reaches 10.1 m, matching the design.
- The first and last east room partitions measured at XY centres (21.05, 12.50) and (21.05, −12.50) m. Their separation is 25 m along the east arcade. Opposing partitions align across 42.10 m and the south partitions use a 4.30 m pitch.
- The central well measures 3.44 m across, with its rim at Z = 1.22 m and its water at Z = 0.45 m. The planted approach has six palm instances. The 300,000-triangle ceiling passed.

## Assumed

This is a fictional caravanserai. The court dimensions, room counts and gateway scale establish a simple courtyard plan. The well is a shallow model of the visible masonry and water. Terrain and the planted approach extend beyond the enclosure.

## Files

[World](world.toml) and [check report](check.json). The build wrote `.vastu/out/world.glb`. Preview produced zero PNGs.

## Iterations

1. The initial build and check passed 12/12. Measuring the rotated wings found misplaced room partitions despite the passing checks.
2. Replaced linear arrays on the rotated partitions with explicit prefab-local positions and added three spacing and alignment checks. Build and check passed 15/15. Measurements confirmed the fixed positions.

## Friction

- Iteration 1, rotated repetition. `vastu measure east_division` and `vastu measure east_division_a5` reported XY centres (21.05, 12.50) and (46.05, 12.50) m. The copies advanced along world X, taking some beyond the east enclosure at X = 24 m. `vastu measure south_east_division_a1` also put the second partition at X = 17.45 m instead of X = 8.85 m. The opening arrays stayed in their façade planes.
- Iterations 1 and 2, `vastu preview --all --size 1600x900` returned `images: []` for camera `courtyard` with the diagnostic below.

  ```text
  E-GPU-001 at adapter discovery: no adapter available. Enable Metal, Vulkan or DX12.
  ```

## Open questions

Inspect arch reveals, interiors and the sunset composition on a GPU host.
