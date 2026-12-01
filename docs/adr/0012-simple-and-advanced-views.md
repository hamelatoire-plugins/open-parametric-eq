---
status: accepted (built)
---

# Simple and advanced views

The window has two views, picked with SIMPLE and ADVANCED at the top. This follows Open Compressor's ADR 0012, but an EQ's main control is its curve, not a row of knobs, so the curve stays the same in both views and only the band strip and the display settings change.

- **Simple** (the default) has the header (preset menu, output gain and its peak readout) and the full interactive curve. Dragging, scrolling for Q, double-clicking to switch a band or add a bell all still work. Under the curve, each band has a strip with its on/off number and type on one row, then frequency, gain and Q. The strip is three rows shorter than the advanced one, so the curve gets the height.
- **Advanced** adds each band's stereo placement (stereo, mid, side, left, right) beside its number, gives the type a row of its own with the slope under it, and puts a second header row with the analyzer mode and the graph range.

| Control | Simple | Advanced |
| --- | --- | --- |
| Curve with draggable bands | ✓ | ✓ |
| Preset menu, output gain, peak readout | ✓ | ✓ |
| Band on/off, type, frequency, gain, Q | ✓ | ✓ |
| Band slope (cuts) | | ✓ |
| Band stereo placement | | ✓ |
| Analyzer mode, graph range | | ✓ |

The type stays in the simple view. Turning a band into a low cut or a shelf is ordinary EQ work, and the simple view would otherwise show a frequency and Q with no clue what shape they set. The slope only refines a cut, and mid/side and left/right placement are a specialist tool. The analyzer and the graph range only change what's drawn.

The view only changes what's drawn. Every parameter stays the same in both views: hidden ones keep their values, keep shaping the sound, and stay automatable. Switching views never changes the audio. The curve's handles still show a band's M, S, L or R tag in the simple view.

When a control the simple view hides is shaping the sound, the simple view says so in orange in the curve's top-left corner ("Also set in Advanced: Slope (bands 1, 8), Placement (band 7)"). Clicking that line opens the advanced view. `EqParams::hidden_changes` decides what counts: a band's slope only while the band is on and its type has a slope, and its placement only while it's on. The analyzer and the graph range never count, since they don't change the sound.

The view is saved with the session in a `#[persist = "advanced_view"]` field, not a parameter, so hosts don't list it among the automatable parameters. Both views use the same window size, which stays the user's to change.

## Considered Options

- **A simple view with only the selected band's controls:** one band at a time hides how the others are set, and picking a band to edit is an extra step on a plugin whose eight bands fit side by side.
- **Type in the advanced view only:** the presets and the default bands use cuts and shelves, and a simple view that can't show or change them would leave the curve unexplained.
- **The warning in the header:** with the preset menu and the output there, it only had room for a few words before it was cut off.
- **Hide the advanced controls behind a panel that grows the window**, **reset the hidden controls when switching to simple** and **a parameter for the view:** turned down for the same reasons as in Open Compressor. Hosts handle self-resizing unevenly, switching views would change the sound, and a view makes no sense as automation.

## Consequences

- `advanced_view` is a saved identity like the parameter IDs: renaming it resets every saved session to the simple view.
- Sessions saved before this change open in the simple view. The warning names any slope or placement they use.
- A new control has to be put in one view or the other. If it goes in the advanced view only and changes the sound, add it to `hidden_changes`.
- `simple_view_flags_hidden_controls_that_shape_the_sound` and `the_view_is_saved_with_the_session` cover the warning and the saving. How the views look still needs checking in a host or the standalone.
