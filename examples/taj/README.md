# Taj Mahal acceptance world

The mausoleum faces south over the char-bagh. The dome and reflecting pool
define the garden axis at X = 0. All dimensions are in metres. The world
uses seed 42 and the golden_hour lighting preset.

Build the CLI from the repository root, then work from this directory.

```sh
cargo build --release -p vastu-cli
cd examples/taj
../../target/release/vastu build --jobs 8 --profile --json
../../target/release/vastu check --json
../../target/release/vastu measure minaret_ne --json
../../target/release/vastu measure minaret_nw minaret_ne --json
../../target/release/vastu preview --camera front --size 1600x900 --json
../../target/release/vastu preview --all --json
../../target/release/vastu export --out taj.glb --json
```

The build writes `.vastu/out/world.glb`, `scene.json` and `events.jsonl`.
Run the same build again to see all nodes served from `.vastu/cache`.
Preview generates the used procedural maps under `.vastu/library/generated`.
The three images are `.vastu/preview/front.png`, `aerial.png` and
`garden.png`. Use `--out` to choose another directory. A missing GPU adapter
returns `E-GPU-001`.

## Viewer and offline sharing

```sh
../../target/release/vastu view --open
../../target/release/vastu watch
../../target/release/vastu share --out taj.html --max-mb 60
```

These commands require the viewer and server crates. This checkout returns
`E-CLI-020` for all three. The GLB export works independently.

## What the checks prove

| Assertions in world.toml | Expected result |
| --- | --- |
| 1 | The northeast tower measures 39.4152 m from its base to the tip of its scaled cap, including the 32 m shaft. |
| 2–3 | The onion dome reaches 64 m above the level pad. Its gold finial reaches 73 m. |
| 4–5 | Cutting the 84 recessed arches leaves the plinth 95.5 m wide and 95.5 m deep. |
| 6–7 | The left and right minaret centres are 86 m apart in each row. |
| 8–11 | All four centres lie 60.811183 m from the dome axis in plan. |
| 12–15 | Each pair is equidistant from the basin. Together with the dome distances and row widths, this fixes the pairs symmetrically across the garden axis. |
| 16 | Every architectural solid is watertight, including individual portal blocks, balconies and merlons. The terrain, river surface and scatter meshes are outside this solid check. |
| 17 | The whole scene, including every tree instance, draws at most 3,000,000 triangles. |

The garden file uses a 1.6 km terrain grid at 4 m spacing, with a flat pad,
a carved river, two cypress avenues and four seeded broadleaf plots.
The main portals have stepped reveals and half-dome hoods. The smaller side
and corner alcoves use pointed recesses.

To exercise the failure report, run
`../../target/release/vastu check --assert 'top(dome) == 70' --json`.
The command exits with status 4 and reports the measured height and source.
Repeat `--assert` to add expressions or world-relative text files with one
expression per line. A node measurement includes its architectural children.
Point arguments use `[x,y,z]`. Distance assertions use horizontal centres,
while two-argument `measure` reports both horizontal and 3D distances.
