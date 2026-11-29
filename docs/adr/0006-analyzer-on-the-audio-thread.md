---
status: accepted (built)
---

# The pre and post analyzer runs on the audio thread, only while the window is open

The curve is drawn over a live spectrum of the input (pre) and the output (post). It reuses Open Spectrum Analyzer's analyzer (`src/spectrum.rs`) and display maths (`src/display.rs`): about 170 ms of audio, Hann-windowed, measured 60 times a second and averaged over 250 ms, drawn with 1/6-octave smoothing and a 4.5 dB/oct tilt so pink noise looks flat. The audio thread hands the two spectra over with `try_lock`, skipping a frame rather than waiting for the editor.

## Considered Options

- **A ring buffer of samples with the FFT on the GUI thread:** keeps the audio thread lighter, but needs a lock-free buffer and ties the analysis to the frame rate. The analyzer's code was already written and tested for the audio thread.

## Consequences

- Measuring only happens while the editor is open and the analyzer isn't Off, so an EQ on every track costs nothing extra when nobody is looking.
- Every analyzer buffer is allocated in `activate()`. `assert_process_allocs` fails debug builds that allocate in `process`.
