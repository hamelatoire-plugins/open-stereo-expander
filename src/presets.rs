//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units. Any parameter a preset leaves
//! out goes back to its default, so applying a preset always lands on the same sound. The editor
//! applies them through the host like any other knob move, so they're undoable and automatable,
//! and it shows a preset's name for as long as every parameter still matches it.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub const PRESETS: [Preset; 12] = [
    Preset {
        name: "Gentle Spread",
        description: "A light touch of width that's hard to notice until it's off",
        values: &[
            ("depth", 0.25), ("high-pass", 200.0), ("low-pass", 10_000.0), ("resonance", 0.0),
            ("delay", 6.0), ("delay-depth", 0.1), ("width", 1.0),
        ],
    },
    Preset {
        name: "Wide Pads",
        description: "A deep, slowly moving spread for pads and sustained synths",
        values: &[
            ("depth", 0.8), ("high-pass", 150.0), ("low-pass", 14_000.0), ("resonance", 0.0),
            ("delay", 18.0), ("delay-depth", 0.6), ("width", 1.3),
        ],
    },
    Preset {
        name: "Mono-Safe Lift",
        description: "Widens only above 600 Hz, so the low end stays centred and solid",
        values: &[
            ("depth", 0.5), ("high-pass", 600.0), ("low-pass", 16_000.0), ("resonance", 0.0),
            ("delay", 8.0), ("delay-depth", 0.2), ("width", 1.0),
        ],
    },
    Preset {
        name: "Haas Spread",
        description: "A long, still delay on the added side, for a wide precedence-style image",
        values: &[
            ("depth", 0.9), ("high-pass", 100.0), ("low-pass", 18_000.0), ("resonance", 0.0),
            ("delay", 22.0), ("delay-depth", 0.0), ("width", 1.0),
        ],
    },
    Preset {
        name: "Mono to Stereo",
        description: "Turns a mono source into a broad, steady stereo image",
        values: &[
            ("depth", 0.75), ("high-pass", 100.0), ("low-pass", 16_000.0), ("resonance", 0.0),
            ("delay", 12.0), ("delay-depth", 0.25), ("width", 1.0),
        ],
    },
    Preset {
        name: "Vocal Air",
        description: "Spreads only the top of a voice, leaving its body in the centre",
        values: &[
            ("depth", 0.4), ("high-pass", 2_000.0), ("low-pass", 20_000.0), ("resonance", 0.2),
            ("delay", 4.0), ("delay-depth", 0.15), ("width", 1.0),
        ],
    },
    Preset {
        name: "Guitar Double",
        description: "A double-tracked feel for a single guitar or keys part",
        values: &[
            ("depth", 0.7), ("high-pass", 120.0), ("low-pass", 9_000.0), ("resonance", 0.0),
            ("delay", 14.0), ("delay-depth", 0.35), ("width", 1.1),
        ],
    },
    Preset {
        name: "Resonant Shimmer",
        description: "A ringing midrange band that sweeps gently across the stereo field",
        values: &[
            ("depth", 0.6), ("high-pass", 800.0), ("low-pass", 6_000.0), ("resonance", 0.6),
            ("delay", 10.0), ("delay-depth", 0.5), ("width", 1.0),
        ],
    },
    Preset {
        name: "Ambient Drift",
        description: "Everything wide and moving: the longest sweeping delay and an opened-up side",
        values: &[
            ("depth", 1.0), ("high-pass", 200.0), ("low-pass", 12_000.0), ("resonance", 0.1),
            ("delay", 28.0), ("delay-depth", 1.0), ("width", 1.5),
        ],
    },
    Preset {
        name: "Extra Wide",
        description: "As wide as it goes while staying mono-compatible, for effects and returns",
        values: &[
            ("depth", 0.9), ("high-pass", 150.0), ("low-pass", 16_000.0), ("resonance", 0.0),
            ("delay", 16.0), ("delay-depth", 0.4), ("width", 1.8),
        ],
    },
    Preset {
        name: "Tight Centre",
        description: "Pulls an over-wide mix in a little and adds back some top-end width",
        values: &[
            ("depth", 0.3), ("high-pass", 1_200.0), ("low-pass", 16_000.0), ("resonance", 0.0),
            ("delay", 7.0), ("delay-depth", 0.0), ("width", 0.8),
        ],
    },
    Preset {
        name: "Narrow",
        description: "Adds nothing and halves the input's own side, to tame a wide source",
        values: &[
            ("depth", 0.0), ("width", 0.5),
        ],
    },
];

/// The parameters a preset doesn't set itself: the output gain and what's being listened to,
/// which stay where the user put them.
pub const KEPT: [&str; 2] = ["output", "listen"];

impl Preset {
    /// The normalized value this preset gives the parameter, or `None` for one it keeps.
    ///
    /// # Safety
    ///
    /// `param` must point into parameters that are still alive.
    pub unsafe fn target(&self, id: &str, param: ParamPtr) -> Option<f32> {
        if KEPT.contains(&id) {
            return None;
        }
        unsafe {
            Some(match self.values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => param.preview_normalized(plain),
                None => param.default_normalized_value(),
            })
        }
    }

    /// Whether every parameter matches this preset.
    pub fn matches(&self, params: &dyn Params) -> bool {
        params.param_map().into_iter().all(|(id, ptr, _)| unsafe {
            self.target(&id, ptr).is_none_or(|t| (ptr.unmodulated_normalized_value() - t).abs() < 1e-4)
        })
    }

    /// Sets every parameter through the host, as one gesture per parameter.
    pub fn apply(&self, params: &dyn Params, gui: &GuiContext) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = self.target(&id, ptr) {
                    gui.raw_begin_set_parameter(ptr);
                    gui.raw_set_parameter_normalized(ptr, t);
                    gui.raw_end_set_parameter(ptr);
                }
            }
        }
    }
}

/// The preset the parameters match, if any.
pub fn current(params: &dyn Params) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.matches(params))
}
