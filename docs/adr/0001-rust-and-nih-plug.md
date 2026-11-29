---
status: accepted (built); the framework is superseded by ADR 0010
---

# Rust and nih-plug for the plugin

The stereo expander ships as VST3 and CLAP plugins for Windows, macOS and Linux. We chose Rust with [nih-plug](https://github.com/robbert-vdh/nih-plug) and an egui editor, the same stack as Open Guitar Tuner, Open Loudness Meter, Open Spectrum Analyzer and Open Stereo Scope, so the projects share their build, release and installer setup. nih-plug builds both formats and a standalone app from one crate, and its parameter smoothers keep the knobs free of zipper noise.

## Considered Options

- **JUCE (C++):** the industry standard, with AU and AAX and the fewest host surprises, but C++ and a heavy framework for two filters and a delay line.

## Consequences

- No native AU or AAX. The Audio Unit is the CLAP wrapped by clap-wrapper ([ADR 0009](0009-audio-unit-through-clap-wrapper.md)).
- nih-plug isn't on crates.io, so it's pinned to a git commit in `Cargo.toml`, the same commit as the other plugins.
- The licence follows from nih-plug's VST3 bindings ([ADR 0002](0002-gpl-licence.md)).
