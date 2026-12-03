---
status: accepted (built)
---

# User presets are JSON files in a per-user folder, handled by a module every plugin copies

Users can save the current settings as a preset of their own, load it later from the same menu as the factory presets ([ADR 0011](0011-factory-presets-in-the-editor.md)), and delete it. All of it is in `src/user_presets.rs`, which has nothing specific to Open Stereo Expander: the plugin passes in its name, its CLAP ID, the parameters a preset leaves alone (`presets::KEPT`) and its factory presets. Every Hamelatoire plugin copies that file unchanged, since the plugins share no crate. The design is the one from open-lofi's ADR 0016 (`docs/adr/0016-user-presets.md` in the open-lofi repository), and the two copies of the module must stay identical.

## Where the files go

One file per preset, `<name>.json`, in:

| System  | Folder                                                    |
| ------- | --------------------------------------------------------- |
| Windows | `Documents\Hamelatoire\Open Stereo Expander\Presets`      |
| Linux   | `~/Documents/Hamelatoire/Open Stereo Expander/Presets` (the XDG documents folder, else `~/.local/share`) |
| macOS   | `~/Library/Audio/Presets/Hamelatoire/Open Stereo Expander/Presets` |

The folder is named after `Plugin::NAME`. The editor's Folder button opens it in the file manager. Files are plain JSON, so they can be copied, shared or put under version control.

## The file

```json
{
  "format": 1,
  "plugin": "com.hamelatoire.stereo-expander",
  "name": "My Spread",
  "values": { "depth": 0.6, "high-pass": 180.0, "low-pass": 12000.0, "resonance": 0.0, "delay": 10.0, "delay-depth": 0.3, "width": 1.2, "output": 1.0, "listen": 0.0 }
}
```

- `values` has every parameter, by its `#[id]`, as a **plain** value: the units the knob shows, switches as 0 or 1, choices by their index. The factory presets use the same form, so a preset stays meaningful if a parameter's range changes.
- The file name is the preset's name in the menu, so renaming a file renames the preset. `name` only brings back characters a file name can't hold.
- `plugin` is the CLAP ID, so a file dropped in another plugin's folder is skipped.

## Compatibility

- **Unknown IDs are ignored** (a newer version's parameters, or a removed one). **Missing IDs go back to their default**, so loading a preset always gives the same sound.
- Unknown fields are ignored. `format` goes up only for a change older versions can't read, and they skip such files.
- A file that isn't valid JSON, has a value of the wrong type, has a newer `format` or another plugin's ID is skipped; the menu counts the skipped files. Nothing panics on a bad file.

## Behaviour

- Loading goes through the host (`GuiContext`), one gesture per parameter, like a factory preset, so it's undoable and automatable. The `KEPT` globals (output and listen) are saved in the file but left where they are on loading, the same rule as the factory presets.
- The menu shows the selected user preset's name while every parameter matches it, then the factory preset that matches, then "Custom".
- The selected user preset's name is a `#[persist]` field (`user-preset`), so it survives closing the editor and reloading the project. It's only written from the GUI thread and by the host's state loading, never read by `process`. This is the one new saved field; it's a string, so the factory presets stay parameter-free.
- Save asks for a name and asks before replacing an existing file. The file is written to a temporary file and renamed, so a failed write never leaves half a preset. Delete asks first and removes the file.
- All file access is on the GUI thread. The audio thread never touches it.

## Consequences

- The mono fold-down and the output gain are not changed by loading a user preset, for the same reason as the factory presets (ADR 0003, ADR 0011).
- Changing `Plugin::NAME` moves the presets folder; don't, or move the files.
- A fix to `user_presets.rs` has to be copied to every plugin.
- Plugin behaviour is unchanged for sessions saved without the `user-preset` field: it loads as an empty name.
