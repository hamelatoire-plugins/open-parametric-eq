---
status: accepted (built)
---

# Factory presets set every band and go through the host

A parametric EQ starts flat, and a blank eight-band curve gives a newcomer nothing to start from. The header has a preset menu with eight starting points (clean-up, vocal, kick, bass, acoustic guitar, telephone, mix-bus air and a mid/side low-end one), defined in `src/presets.rs`. EQ moves depend on the source, so each one is moderate and its description, shown on hover, says what to adjust.

- **A preset sets every parameter except the kept ones.** It lists the values it changes, and every parameter it leaves out goes back to its default, so a preset always lands on the same curve whatever was loaded before. `KEPT` holds the ones it never touches: the output gain and the analyzer and display range settings.
- **It goes through the host.** The editor sets each parameter with a begin/set/end gesture through the `GuiContext`, the same path as a knob move, so the host can undo it and record it as automation, and no audio-thread code changes.
- **The menu shows "Custom" once a knob moves.** It shows a preset's name only while every non-kept parameter still matches it; there is no stored "current preset".

## Considered Options

- **Host presets (VST3 program lists, CLAP preset discovery):** every host shows them differently and some not at all. A menu in the editor works the same everywhere, and the user's own presets stay in the host's preset system.
- **Presets that only set the bands they use:** what they sound like would depend on what came before.

## Consequences

- Presets name parameters by their saved IDs, so a renamed ID breaks a preset as well as saved sessions. The tests check that every preset names real parameters with values in range, that each preset is recognised after it's applied, and that none of them produces anything but finite audio.
- A new global parameter that a preset shouldn't reset goes in `KEPT`.
- The menu also lists the user's own presets, saved as files (ADR 0014).
- To fit the menu in the header, the analyzer and range settings became dropdowns instead of rows of buttons, and the window's minimum width went from 860 to 940.
