use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};

mod editor;
pub mod expander;
pub mod presets;
pub mod user_presets;

use expander::{resonance_to_q, Expander, Listen, Settings, StereoMeter, MAX_DELAY_MS};

/// How long the width meters average over, in seconds.
const METER_SECONDS: f32 = 0.3;
/// How many samples the filters keep a cutoff before following a turning knob.
const BAND_UPDATE_SAMPLES: u32 = 16;

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The highest absolute sample of the input's and the output's L and R since the editor last
    /// took them, as gains.
    pub peaks_in: [AtomicF32; 2],
    pub peaks_out: [AtomicF32; 2],
    /// Side energy over mid energy, of the input and of the output.
    pub width_in: AtomicF32,
    pub width_out: AtomicF32,
}

pub struct ExpanderPlugin {
    params: Arc<ExpanderParams>,
    editor_state: Arc<EguiEditorState>,
    shared: Arc<Shared>,
    /// Created in `activate()`, once the sample rate is known.
    expander: Option<Expander>,
    meter_in: Option<StereoMeter>,
    meter_out: Option<StereoMeter>,
    /// A mono input is played on both sides before it's widened.
    mono_input: bool,
    band_countdown: u32,
}

#[derive(Params)]
pub struct ExpanderParams {
    /// How loud the side built from the mid is, from 0 to 1.
    #[id = "depth"]
    pub depth: FloatParam,

    /// The band of the mid that the new side is built from.
    #[id = "high-pass"]
    pub high_pass: FloatParam,
    #[id = "low-pass"]
    pub low_pass: FloatParam,

    /// How much the band's edges ring, from 0 (Butterworth) to 1.
    #[id = "resonance"]
    pub resonance: FloatParam,

    /// The new side's delay, in milliseconds.
    #[id = "delay"]
    pub delay: FloatParam,

    /// How far the delay sweeps, from 0 to 1.
    #[id = "delay-depth"]
    pub delay_depth: FloatParam,

    /// How much of the input's own side is kept, from 0 to 2.
    #[id = "width"]
    pub width: FloatParam,

    #[id = "output"]
    pub output: FloatParam,

    /// What leaves the plugin: the result in stereo, its mono fold-down or its side.
    #[id = "listen"]
    pub listen: EnumParam<Listen>,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

fn percent(name: &str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_smoother(SmoothingStyle::Linear(30.0))
        .with_unit("%")
        .with_value_to_string(formatters::v2s_f32_percentage(1))
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn frequency(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed { min, max, factor: FloatRange::skew_factor(-2.0) },
    )
    .with_smoother(SmoothingStyle::Logarithmic(30.0))
    .with_value_to_string(formatters::v2s_f32_hz_then_khz(1))
    .with_string_to_value(formatters::s2v_f32_hz_then_khz())
}

impl Default for ExpanderParams {
    fn default() -> Self {
        Self {
            depth: percent("Depth", 0.5, 1.0),
            high_pass: frequency("High Pass", 150.0, 20.0, 2000.0),
            low_pass: frequency("Low Pass", 8000.0, 1000.0, 20_000.0),
            resonance: percent("Resonance", 0.0, 1.0),
            delay: FloatParam::new(
                "Delay",
                8.0,
                FloatRange::Skewed { min: 0.5, max: MAX_DELAY_MS, factor: FloatRange::skew_factor(-1.0) },
            )
            .with_smoother(SmoothingStyle::Linear(100.0))
            .with_step_size(0.1)
            .with_unit(" ms"),
            delay_depth: percent("Delay Depth", 0.0, 1.0),
            width: percent("Width", 1.0, 2.0),
            output: FloatParam::new(
                "Output",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-24.0),
                    max: util::db_to_gain(24.0),
                    factor: FloatRange::gain_skew_factor(-24.0, 24.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
            listen: EnumParam::new("Listen", Listen::Stereo),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl Default for ExpanderPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(ExpanderParams::default()),
            editor_state: editor::default_state(),
            shared: Arc::new(Shared {
                peaks_in: Default::default(),
                peaks_out: Default::default(),
                width_in: AtomicF32::new(0.0),
                width_out: AtomicF32::new(0.0),
            }),
            expander: None,
            meter_in: None,
            meter_out: None,
            mono_input: false,
            band_countdown: 0,
        }
    }
}

/// Raises each shared peak to the meter's, so the editor never misses one between frames.
fn publish_peaks(shared: &[AtomicF32; 2], meter: &mut StereoMeter) {
    for (shared, peak) in shared.iter().zip(meter.take_peaks()) {
        if peak > shared.load(Ordering::Relaxed) {
            shared.store(peak, Ordering::Relaxed);
        }
    }
}

impl Plugin for ExpanderPlugin {
    const NAME: &'static str = "Open Stereo Expander";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Stereo, or a mono track turned stereo.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = editor::Editor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.editor_state.clone(), self.params.clone(), self.shared.clone())
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        self.expander = Some(Expander::new(sample_rate));
        self.meter_in = Some(StereoMeter::new(sample_rate, METER_SECONDS));
        self.meter_out = Some(StereoMeter::new(sample_rate, METER_SECONDS));
        self.mono_input = audio_io_layout.main_input_channels.map(NonZeroU32::get) == Some(1);
        self.band_countdown = 0;
        true
    }

    fn reset(&mut self) {
        if let Some(expander) = self.expander.as_mut() {
            expander.reset();
        }
        for meter in [self.meter_in.as_mut(), self.meter_out.as_mut()].into_iter().flatten() {
            meter.reset();
        }
        self.band_countdown = 0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let (Some(expander), Some(meter_in), Some(meter_out)) =
            (self.expander.as_mut(), self.meter_in.as_mut(), self.meter_out.as_mut())
        else {
            return ProcessStatus::Normal;
        };
        // Measuring only matters while someone can see the result.
        let measure = self.editor_state.is_open();
        let listen = self.params.listen.value();
        let p = &self.params;

        for mut samples in buffer.iter_samples() {
            let high_pass = p.high_pass.smoothed.next();
            let low_pass = p.low_pass.smoothed.next();
            let resonance = p.resonance.smoothed.next();
            if self.band_countdown == 0 {
                expander.set_band(high_pass, low_pass, resonance_to_q(resonance));
                self.band_countdown = BAND_UPDATE_SAMPLES;
            }
            self.band_countdown -= 1;
            let settings = Settings {
                depth: p.depth.smoothed.next(),
                width: p.width.smoothed.next(),
                delay_ms: p.delay.smoothed.next(),
                delay_depth: p.delay_depth.smoothed.next(),
            };
            let gain = p.output.smoothed.next();

            let Some(l) = samples.get_mut(0).copied() else {
                continue;
            };
            let r = if self.mono_input { l } else { samples.get_mut(1).copied().unwrap_or(l) };
            let (out_l, out_r) = expander.process(l, r, settings);
            if measure {
                meter_in.push(l, r);
                meter_out.push(out_l * gain, out_r * gain);
            }
            let (out_l, out_r) = listen.apply(out_l, out_r);
            for (channel, out) in [(0, out_l), (1, out_r)] {
                if let Some(sample) = samples.get_mut(channel) {
                    *sample = out * gain;
                }
            }
        }

        if measure {
            publish_peaks(&self.shared.peaks_in, meter_in);
            publish_peaks(&self.shared.peaks_out, meter_out);
            self.shared.width_in.store(meter_in.width(), Ordering::Relaxed);
            self.shared.width_out.store(meter_out.width(), Ordering::Relaxed);
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for ExpanderPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.stereo-expander";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Widens a band of the mid into the side, without changing the mono fold-down");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for ExpanderPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoireStrEx";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Spatial];
}

nice_export_clap!(ExpanderPlugin);
nice_export_vst3!(ExpanderPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{current, PRESETS};

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn apply(params: &ExpanderParams, preset: &presets::Preset) {
        for (id, ptr, _) in params.param_map() {
            // SAFETY: `params` outlives the loop.
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = ExpanderParams::default();
        let map = params.param_map();
        let names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(names.len(), unique.len());
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                let (_, ptr, _) = map
                    .iter()
                    .find(|(i, _, _)| i == id)
                    .unwrap_or_else(|| panic!("{}: no parameter {id}", preset.name));
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!(
                    (back - plain).abs() <= plain.abs() * 1e-3 + 1e-3,
                    "{}: {id} = {plain} comes back as {back}",
                    preset.name
                );
            }
        }
    }

    #[test]
    fn an_applied_preset_is_recognised_until_a_knob_moves() {
        let params = ExpanderParams::default();
        assert!(current(&params).is_none());
        for preset in &PRESETS {
            apply(&params, preset);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
            // The output and listen mode don't count.
            set_plain(&params.output, util::db_to_gain(-6.0));
            set_plain(&params.listen, Listen::Mono);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.depth, 0.33);
        assert!(current(&params).is_none());
    }

    #[test]
    fn every_preset_keeps_the_mono_sum_and_stays_finite() {
        const SR: f32 = 48_000.0;
        for preset in &PRESETS {
            let params = ExpanderParams::default();
            apply(&params, preset);
            let mut e = Expander::new(SR);
            e.set_band(
                params.high_pass.value(),
                params.low_pass.value(),
                resonance_to_q(params.resonance.value()),
            );
            let s = Settings {
                depth: params.depth.value(),
                width: params.width.value(),
                delay_ms: params.delay.value(),
                delay_depth: params.delay_depth.value(),
            };
            let mut seed = 1u32;
            let mut side = 0.0f32;
            for i in 0..SR as usize {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                let tone = (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin();
                let (l, r) = (0.5 * tone + noise, 0.5 * tone - 0.3 * noise);
                let (ol, or) = e.process(l, r, s);
                assert!(ol.is_finite() && or.is_finite(), "{}", preset.name);
                assert!(((ol + or) - (l + r)).abs() < 1e-4, "{}: mono sum moved at {i}", preset.name);
                side += (ol - or).abs();
            }
            assert!(side > 0.0, "{}", preset.name);
        }
    }
}
