---
status: accepted (built)
---

# The listen modes change what the plugin plays, not what it shows

An expander is only safe if its mono fold-down holds up, and the quickest check is to listen to it. So the plugin can play its result in Stereo, as Mono (the mid on both channels) or as Side (the side on both channels, to hear what was added). The meters always show the stereo result, so switching modes doesn't change what you're judging. Mono and Side are highlighted in the editor, so they aren't left on by accident.

## Considered Options

- **No listen modes, like most expanders:** checking mono would need a second plugin after this one.
- **Left and Right modes, like Open Stereo Scope:** less useful here, since the expander's point is the relation between the channels.

## Consequences

- The listen mode is saved with the project and is automatable. A session saved with Mono opens with Mono.
