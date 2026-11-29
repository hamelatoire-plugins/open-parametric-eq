---
status: accepted (built)
---

# Each band picks its own stereo placement

Every band has a placement: Stereo (both channels), Mid, Side, Left or Right. Mid and side are `(L + R) / 2` and `(L − R) / 2`, encoded before the band and decoded after it, so a band on Mid leaves the side untouched and the other way round. Because it's per band, one instance can tame the low end of the side and lift the presence of the mid at the same time.

## Considered Options

- **One mode for the whole plugin (stereo, mid-side, left or right):** simpler, but a mid-side job would then need two instances.
- **Two complete curves, one per side (as some EQs' M/S edit modes do):** the same power, but every band would need two sets of parameters, which doubles what hosts show for automation.

## Consequences

- The curve on the graph is the sum of every enabled band, whatever its placement. Bands that aren't Stereo carry a letter (M, S, L or R) beside their handle, so it's clear the curve doesn't apply to both channels.
- On a mono track every band acts on the one channel, except Side (mono has no side) and Right.
- Changing a band's placement resets that band's filter memory, which can click during playback. Placement isn't meant to be automated.
