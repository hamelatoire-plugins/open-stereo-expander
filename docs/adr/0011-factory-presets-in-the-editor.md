---
status: accepted (built)
---

# Factory presets are applied by the editor through the host

The editor has a preset menu with twelve factory presets, from a subtle spread to an extra-wide image: Gentle Spread, Wide Pads, Mono-Safe Lift, Haas Spread, Mono to Stereo, Vocal Air, Guitar Double, Resonant Shimmer, Ambient Drift, Extra Wide, Tight Centre and Narrow. A preset is a list of parameter IDs and plain values in `src/presets.rs`; any parameter it leaves out goes back to its default, so applying a preset always gives the same sound. The output gain and the listen mode are left where they are, so a preset can be auditioned at the user's level and while checking the mono fold-down or the side.

Applying a preset sets each parameter through the host like a knob move, so it's undoable and recorded by automation. The factory presets add no parameter and nothing to the session: the menu shows a preset's name for as long as every parameter matches it, and "Custom" once something moves. The user presets beside them (ADR 0013) save one string, the name of the last one loaded or saved.

This follows open-lofi's presets, so the plugins in the family behave the same way.

## Considered Options

- **A preset parameter the host can automate:** switching it would have to set every other parameter from the audio thread, which hosts don't expect, and its saved value could disagree with the knobs.
- **The host's own preset system:** it differs per format and host, and CLAP presets need a preset-discovery factory nice-plug doesn't provide.

## Consequences

- Adding a preset is a new entry in `PRESETS`. Tests check that every value names a real parameter and fits its range, that an applied preset is recognised, and that every preset leaves the mono sum untouched (ADR 0003).
- The presets only use generic names. Don't name them after products or brands.
