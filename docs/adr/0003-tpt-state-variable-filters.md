---
status: accepted (built)
---

# Trapezoidal state-variable filters, with coefficients that glide every sample

Each band is up to four second-order sections. Each section is a state-variable filter integrated with the trapezoidal rule (the topology-preserving transform, after Andrew Simper's write-ups), whose low-pass and band-pass outputs are mixed with the input into the band's shape. With the cutoff prewarped, its response is exactly the bilinear transform of the analog prototype, which is what RBJ's Audio EQ Cookbook biquads are too: the bell, shelves, notch, band-pass and cuts have the cookbook's magnitude response, and the tests check every type against the analytic formula.

What the structure buys over a direct-form biquad is behaviour while the coefficients change. Its states are integrator outputs rather than past samples, so it stays stable for any positive cutoff and damping, and moving the coefficients doesn't kick it into transients or blow-ups. So:

- The plugin reads the (smoothed) parameters every 16 samples and redesigns only the bands that changed.
- Each section's coefficients (`g`, `k` and the three output mix factors) then glide toward the new design with a 4 ms one-pole on every sample, so automation, dragging a handle and switching a band on or off sweep instead of zippering or clicking. Any blend of two valid coefficient sets is itself a valid, stable filter.
- A band that is off has passthrough mix factors and is skipped once it settles, so disabled bands cost nothing and pass audio bit for bit.

## Considered Options

- **Direct-form biquads (DF1/DF2T) with the cookbook formulas:** the most common choice, and the same magnitude response, but interpolating their coefficients can pass through unstable or loud intermediate filters, and switching coefficients abruptly clicks. Fixing that needs crossfading two filters, which doubles the cost.
- **Recomputing the coefficients every sample from smoothed parameters:** exact, but eight `tan` calls per sample per instance while anything moves, for no audible gain over gliding the coefficients.
- **Linear-phase (FFT) filtering:** no phase shift, but latency, pre-ringing and much more CPU. A stock-style EQ is minimum phase.

## Consequences

- The digital response is the bilinear transform's: near Nyquist a bell is narrower than its analog prototype, as with every cookbook EQ. Oversampling would fix that and is left out for now.
- Changing a band's type or slope is a change of mix factors and damping, so it glides like any other change. Changing its placement ([ADR 0005](0005-per-band-stereo-placement.md)) resets the band's filter memory instead, because the signal it filters changes.
- A coefficient counts as settled within 1e-4 of its target (relative). Much tighter and an f32 glide stalls before arriving, as each step rounds away.
