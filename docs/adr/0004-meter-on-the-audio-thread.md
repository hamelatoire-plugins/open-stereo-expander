---
status: accepted (built)
---

# The meters run on the audio thread, only while the window is open

The peaks of the input's and the output's left and right, and the width (side energy over mid energy, over 300 ms) before and after, are measured on the audio thread by `StereoMeter`, as the other plugins measure. Their results reach the editor through atomics at the end of each `process` call. Peaks are kept as the highest since the editor last took them, so a short peak between two frames is never missed. The output is measured after the output gain and before the listen mode ([ADR 0005](0005-listen-modes-change-the-output.md)).

Measuring only matters while someone can see it, so it only happens while the window is open. The processing itself always runs.

It stays real-time safe because the delay line and the meters are allocated when the sample rate is set, and nice-plug's `assert_process_allocs` fails debug builds that allocate during `process`.

## Consequences

- Nothing added to the per-sample path may allocate, lock or block. Test with a debug build after touching `process` or `expander.rs`.
- The meters start from silence each time the window opens.
