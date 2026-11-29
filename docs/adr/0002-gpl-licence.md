---
status: accepted (built)
---

# GPL-3.0-or-later licence

The family is GPL-3.0-or-later, and this plugin follows it. nice-plug's own VST3 bindings are MIT/Apache-2.0, so the GPL is a choice rather than something the framework forces: it keeps the EQ, and any improvement to it, free for everyone.

## Consequences

- Every new dependency needs a GPL-compatible licence.
- The analyzer code taken from Open Spectrum Analyzer (`src/spectrum.rs`, `src/display.rs`) is under the same licence, so code can move between the two freely.
