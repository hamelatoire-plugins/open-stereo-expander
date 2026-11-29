---
status: accepted (built)
---

# The width comes from a delayed band of the mid, added to the side

The expander builds a new side signal out of the mid and adds it to the input's own side:

```
M = (L+R)/2, S = (L-R)/2
new = delay(lowpass(highpass(M)))
L' = M + S·width + new·depth
R' = M - S·width - new·depth
```

Adding a delayed copy to one channel and subtracting it from the other gives the two channels complementary comb filters (Lauridsen's pseudo-stereo): where the left is lifted the right is cut, so the ear hears the sound spread out. It works on a mono source, which has no side to widen, and the mid `(L'+R')/2` is exactly the input's mid, so **the mono fold-down never changes**, whatever the settings. A test checks this sample by sample.

- **High pass and Low pass** (two-pole TPT state-variable filters, Butterworth at no Resonance, up to Q 6) pick the band that's widened. Keeping the bass out keeps the low end centred, and keeping the top out avoids a phasey shimmer.
- **Delay** (0.5 to 30 ms) sets the comb's spacing: short delays sound like a wide filter, longer ones like a spread of room.
- **Delay depth** sweeps the delay up to ±50% of its setting at 0.37 Hz, so the combs move and the result sounds less static. It's slow enough not to be heard as vibrato.
- **Depth** sets the new side's level: at 100% a sine in the middle of the band adds a side as loud as the mid.
- **Width** scales the input's own side from 0% (mono) to 200%, the classic mid/side width control, so the plugin can also narrow.

The filters' cutoffs are recomputed every 16 samples while a knob turns, and the delay is read with linear interpolation, so turning Delay glides rather than clicks.

## Considered Options

- **A Haas delay on one channel:** wide, but it shifts the image to one side and its mono fold-down is a comb filter.
- **Decorrelating all-pass filters:** smoother on transients, but they also colour the mono sum unless they go in the side only, and they're much harder to steer with a few knobs.
- **Only a mid/side width control:** can't do anything to a mono source. It's kept as the Width knob.

## Consequences

- A comb filter is a comb filter: at high depth and with the Side listen mode, the added side sounds hollow on its own. That's expected, and the mono fold-down is unaffected.
- A mono track is played on both sides before it's widened, so the plugin also accepts a mono input with a stereo output.
