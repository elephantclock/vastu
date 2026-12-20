# Villa starter

A small, complete G+1 house on a 20 by 20 m plot: 11 rooms, a dog-leg stair, a flat roof with
a parapet, a bathroom and kitchen with fixtures, and a minimal set of services (cold water,
drainage, power with three circuits, a fire alarm loop). It is meant to be read top to bottom:
every table in `build.toml` has a short comment saying what it is for.

Run these commands in this directory.

```sh
vastu validate
vastu build
vastu check --strict-rules
vastu preview --all
vastu drawings
vastu boq
vastu worker
vastu export --format ifc
```

When `validate` reports an error, `vastu explain <code>` says how to fix it.
For every field, read `vastu schema`. The full builder guide for agents is
`agents/mestri/BUILDINGS-GUIDE.md` in the Vastu repository. The big example is `examples/villa`.

Try moving the main door along `ext_g_1` (change `offset`), adding a window to the store, or
changing the roof `parapet_height`, then run `vastu check --strict-rules` again.

Everything here is preliminary: not for construction, it needs review and stamp by a licensed
engineer. The rule packs are advisory and unverified; no code compliance is claimed.
