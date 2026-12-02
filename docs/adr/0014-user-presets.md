---
status: accepted (built)
---

# User presets are JSON files in a per-user folder, handled by a module every plugin copies

Users can save the current settings as a preset of their own, load it later from the same menu as the factory presets ([ADR 0011](0011-factory-presets.md)), and delete it. The menu is the one from Open Lo-fi, and the code is the same: `src/user_presets.rs` is copied unchanged from that plugin, which has the full reasoning in its [ADR 0016](https://github.com/hamelatoire-plugins/open-lofi/blob/main/docs/adr/0016-user-presets.md). The plugin passes in its name, its CLAP ID, the parameters a preset leaves alone (`presets::KEPT`) and its factory presets. Every Hamelatoire plugin copies that file, since the plugins share no crate.

## Where the files go

One file per preset, `<name>.json`, in:

| System  | Folder                                                    |
| ------- | --------------------------------------------------------- |
| Windows | `Documents\Hamelatoire\Open Parametric EQ\Presets`        |
| Linux   | `~/Documents/Hamelatoire/Open Parametric EQ/Presets` (the XDG documents folder, else `~/.local/share`) |
| macOS   | `~/Library/Audio/Presets/Hamelatoire/Open Parametric EQ/Presets` |

The editor's Folder button opens the folder in the file manager.

## The file

```json
{
  "format": 1,
  "plugin": "com.hamelatoire.parametric-eq",
  "name": "My Tone",
  "values": { "on_1": 1.0, "freq_1": 80.0, "gain_3": -2.0, "output": 0.0 }
}
```

- `values` has every parameter, by its `#[id]`, in plain units (the units the knob shows, switches as 0 or 1, choices by their index), the same form as the factory presets.
- The file name is the preset's name in the menu. `name` only restores characters a file name can't hold.
- `plugin` is the CLAP ID, so a file in the wrong plugin's folder is skipped.

## Compatibility and behaviour

- Unknown IDs are ignored; missing IDs go back to their default. A file that isn't valid JSON, has a wrong value type, a newer `format` or another plugin's ID is skipped, and the menu counts the skipped files.
- Loading goes through the host (`GuiContext`), one gesture per parameter, so it's undoable and automatable. The `KEPT` globals (output, analyzer, range) are saved but left where they are on loading, as with the factory presets.
- The menu shows the selected user preset's name while every parameter matches it, then the factory preset that matches, then "Custom".
- The selected user preset's name is saved with the session as `#[persist = "user-preset"]`, so it survives closing the editor and reopening the project.
- All file access is on the GUI thread. The audio thread never touches it.

## Considered Options

- **The host's own preset system:** differs per host and format, doesn't move between hosts, and CLAP preset discovery isn't provided by nice-plug (ADR 0011).
- **Normalized values:** a range change would silently turn every saved preset into a different sound.
- **A shared crate:** the plugins are separate repositories; a copied file with its tests keeps each one building on its own.

## Consequences

- A fix to `src/user_presets.rs` has to be copied to every plugin.
- Changing `Plugin::NAME` moves the presets folder; don't, or move the files.
- Parameter IDs and `user-preset` are saved in people's files, so they're permanent like the other IDs.
