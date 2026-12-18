# River village

Two lanes of cottages lead to a wooden jetty on the north bank of the river.
The eight homes share one prefab with recessed shutters, a door and a step.
Palm clusters frame the approach, with taller shade trees at the edge of the village.

Run these commands in this directory to build and preview both views.

```sh
vastu validate
vastu build
vastu check
vastu preview --all
```

Use `village` for the elevated view and `landing_view` for eye level.
Each roof is a triangular prism. The ridge rises by the cottage width times `pitch`.
Vary `rotation` on an instance to turn the entire cottage around its centre.
