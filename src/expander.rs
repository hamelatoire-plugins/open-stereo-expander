//! What runs on the audio thread: the expander itself, its filters and delay, the listen modes
//! and the meters. Everything allocates in `new()`, so the per-sample paths are safe on the
//! audio thread.

use nice_plug::prelude::Enum;
use std::f32::consts::{PI, TAU};

/// Energy below this counts as silence, so the width never divides by zero.
const ENERGY_FLOOR: f32 = 1e-10;
/// The longest delay the Delay parameter reaches, in milliseconds.
pub const MAX_DELAY_MS: f32 = 30.0;
/// At full Delay depth, the delay sweeps this far either side of its setting, as a fraction.
pub const MOD_RANGE: f32 = 0.5;
/// How fast the delay sweeps, in hertz. Slow, so it decorrelates without audible vibrato.
pub const MOD_RATE_HZ: f32 = 0.37;
/// The Q at no resonance (a Butterworth response) and at full resonance.
pub const MIN_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
pub const MAX_Q: f32 = 6.0;

/// Mid and side of a stereo pair, scaled so a mono signal's mid equals each channel.
pub fn mid_side(left: f32, right: f32) -> (f32, f32) {
    (0.5 * (left + right), 0.5 * (left - right))
}

/// The Q for a Resonance from 0 to 1, rising evenly in octaves of bandwidth.
pub fn resonance_to_q(resonance: f32) -> f32 {
    MIN_Q * (MAX_Q / MIN_Q).powf(resonance.clamp(0.0, 1.0))
}

/// A two-pole state-variable filter in its topology-preserving form (Zavalishin, Simper), so
/// its cutoff can move every few samples without clicks.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    g: f32,
    k: f32,
    a1: f32,
    ic1: f32,
    ic2: f32,
}

/// What a [`Svf::tick`] returns.
pub struct SvfOut {
    pub low: f32,
    pub high: f32,
}

impl Svf {
    pub fn new(sample_rate: f32, cutoff: f32, q: f32) -> Self {
        let mut f = Self::default();
        f.set(sample_rate, cutoff, q);
        f
    }

    pub fn set(&mut self, sample_rate: f32, cutoff: f32, q: f32) {
        // Keep the cutoff below Nyquist, where tan() blows up.
        let cutoff = cutoff.clamp(1.0, 0.49 * sample_rate);
        self.g = (PI * cutoff / sample_rate).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    pub fn reset(&mut self) {
        self.ic1 = 0.0;
        self.ic2 = 0.0;
    }

    pub fn tick(&mut self, x: f32) -> SvfOut {
        let v1 = self.a1 * (self.ic1 + self.g * (x - self.ic2));
        let v2 = self.ic2 + self.g * v1;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        SvfOut { low: v2, high: x - self.k * v1 - v2 }
    }
}

/// The magnitude of the band the expander widens, at `freq`: a two-pole high-pass at `high_pass`
/// times a two-pole low-pass at `low_pass`, both with quality `q`. For drawing.
pub fn band_gain(freq: f32, high_pass: f32, low_pass: f32, q: f32) -> f32 {
    let two_pole = |x: f32| 1.0 / ((1.0 - x * x).powi(2) + (x / q).powi(2)).sqrt();
    let h = high_pass / freq;
    let l = freq / low_pass;
    two_pole(h) * two_pole(l)
}

/// A delay line read with linear interpolation, long enough for the longest swept delay.
pub struct DelayLine {
    buffer: Vec<f32>,
    write: usize,
}

impl DelayLine {
    pub fn new(max_samples: usize) -> Self {
        Self { buffer: vec![0.0; max_samples + 2], write: 0 }
    }

    pub fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write = 0;
    }

    /// Writes `x` and returns what was written `delay` samples ago.
    pub fn tick(&mut self, x: f32, delay: f32) -> f32 {
        let len = self.buffer.len();
        self.buffer[self.write] = x;
        let delay = delay.clamp(0.0, (len - 2) as f32);
        let whole = delay.floor();
        let frac = delay - whole;
        let a = self.buffer[(self.write + len - whole as usize) % len];
        let b = self.buffer[(self.write + len - whole as usize - 1) % len];
        self.write = (self.write + 1) % len;
        a + (b - a) * frac
    }
}

/// The settings the expander reads for one sample, already smoothed.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// How loud the new side is, from 0 to 1: 1 makes it as loud as the band it comes from.
    pub depth: f32,
    /// How much of the input's own side is kept, from 0 (mono) through 1 to 2.
    pub width: f32,
    /// The delay of the new side, in milliseconds.
    pub delay_ms: f32,
    /// How far the delay sweeps, from 0 to 1.
    pub delay_depth: f32,
}

/// Builds a side signal out of the mid, and adds it to the input's own side. The mid is
/// band-limited, delayed and added to the left and taken from the right, so the two channels get
/// complementary comb filters and sound wider, while their sum, the mid, is untouched: the
/// result folds down to mono exactly as the input does.
pub struct Expander {
    sample_rate: f32,
    high_pass: Svf,
    low_pass: Svf,
    delay: DelayLine,
    lfo_phase: f32,
}

impl Expander {
    pub fn new(sample_rate: f32) -> Self {
        let max_ms = MAX_DELAY_MS * (1.0 + MOD_RANGE);
        Self {
            sample_rate,
            high_pass: Svf::new(sample_rate, 100.0, MIN_Q),
            low_pass: Svf::new(sample_rate, 8000.0, MIN_Q),
            delay: DelayLine::new((max_ms / 1000.0 * sample_rate).ceil() as usize + 1),
            lfo_phase: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.high_pass.reset();
        self.low_pass.reset();
        self.delay.reset();
        self.lfo_phase = 0.0;
    }

    /// Moves the band. Cheap enough to call every few samples while a knob turns.
    pub fn set_band(&mut self, high_pass: f32, low_pass: f32, q: f32) {
        self.high_pass.set(self.sample_rate, high_pass, q);
        self.low_pass.set(self.sample_rate, low_pass, q);
    }

    pub fn process(&mut self, left: f32, right: f32, s: Settings) -> (f32, f32) {
        let (mid, side) = mid_side(left, right);
        let band = self.low_pass.tick(self.high_pass.tick(mid).high).low;

        let sweep = 1.0 + MOD_RANGE * s.delay_depth * (TAU * self.lfo_phase).sin();
        self.lfo_phase += MOD_RATE_HZ / self.sample_rate;
        if self.lfo_phase >= 1.0 {
            self.lfo_phase -= 1.0;
        }
        let delay = s.delay_ms / 1000.0 * self.sample_rate * sweep;
        let new_side = self.delay.tick(band, delay);

        let side = side * s.width + new_side * s.depth;
        (mid + side, mid - side)
    }
}

/// What the plugin sends to its output. The meters always show the stereo result.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    #[id = "stereo"]
    #[name = "Stereo"]
    Stereo,
    #[id = "mono"]
    #[name = "Mono"]
    Mono,
    #[id = "side"]
    #[name = "Side"]
    Side,
}

impl Listen {
    pub fn apply(self, left: f32, right: f32) -> (f32, f32) {
        let (mid, side) = mid_side(left, right);
        match self {
            Listen::Stereo => (left, right),
            Listen::Mono => (mid, mid),
            Listen::Side => (side, side),
        }
    }
}

/// Peaks of left and right, and the width (side energy over mid energy) over a running mean.
pub struct StereoMeter {
    keep: f32,
    mm: f32,
    ss: f32,
    peaks: [f32; 2],
}

impl StereoMeter {
    /// `seconds` is the integration time of the width.
    pub fn new(sample_rate: f32, seconds: f32) -> Self {
        Self { keep: (-1.0 / (sample_rate * seconds)).exp(), mm: 0.0, ss: 0.0, peaks: [0.0; 2] }
    }

    pub fn reset(&mut self) {
        self.mm = 0.0;
        self.ss = 0.0;
        self.peaks = [0.0; 2];
    }

    pub fn push(&mut self, left: f32, right: f32) {
        let (mid, side) = mid_side(left, right);
        let k = self.keep;
        self.mm = k * self.mm + (1.0 - k) * mid * mid;
        self.ss = k * self.ss + (1.0 - k) * side * side;
        self.peaks[0] = self.peaks[0].max(left.abs());
        self.peaks[1] = self.peaks[1].max(right.abs());
    }

    /// The peaks of L and R since the last call, as gains, and starts over.
    pub fn take_peaks(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.peaks)
    }

    /// 0 for mono, 1 when the side is as loud as the mid, above 1 when it's louder.
    pub fn width(&self) -> f32 {
        if self.mm + self.ss < ENERGY_FLOOR {
            return 0.0;
        }
        (self.ss / self.mm.max(ENERGY_FLOOR)).min(100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, i: usize) -> f32 {
        (TAU * freq * i as f32 / SR).sin()
    }

    /// The RMS of `signal` over its second half, after the filters settle.
    fn rms(signal: &[f32]) -> f32 {
        let tail = &signal[signal.len() / 2..];
        (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
    }

    fn settings(depth: f32) -> Settings {
        Settings { depth, width: 1.0, delay_ms: 8.0, delay_depth: 0.5 }
    }

    /// Runs one second of a mono sine through a fresh expander, and returns its output.
    fn expand(freq: f32, s: Settings) -> Vec<(f32, f32)> {
        let mut e = Expander::new(SR);
        e.set_band(200.0, 5000.0, MIN_Q);
        (0..SR as usize).map(|i| e.process(sine(freq, i), sine(freq, i), s)).collect()
    }

    #[test]
    fn the_mono_sum_is_untouched_at_any_setting() {
        let mut e = Expander::new(SR);
        e.set_band(80.0, 12_000.0, resonance_to_q(1.0));
        let s = Settings { depth: 1.0, width: 2.0, delay_ms: 23.0, delay_depth: 1.0 };
        let mut seed = 7u32;
        for i in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let (l, r) = (sine(440.0, i), seed as f32 / u32::MAX as f32 - 0.5);
            let (out_l, out_r) = e.process(l, r, s);
            assert!(((out_l + out_r) - (l + r)).abs() < 1e-5, "sample {i}");
        }
    }

    #[test]
    fn no_depth_and_full_width_pass_the_input_through() {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 1.0, delay_ms: 10.0, delay_depth: 1.0 };
        for i in 0..1000 {
            let (l, r) = (sine(300.0, i), 0.3 * sine(1000.0, i));
            let (out_l, out_r) = e.process(l, r, s);
            assert!((out_l - l).abs() < 1e-6 && (out_r - r).abs() < 1e-6);
        }
    }

    #[test]
    fn no_width_and_no_depth_make_it_mono() {
        let mut e = Expander::new(SR);
        let s = Settings { depth: 0.0, width: 0.0, delay_ms: 10.0, delay_depth: 0.0 };
        let (l, r) = e.process(0.8, 0.2, s);
        assert_eq!((l, r), (0.5, 0.5));
    }

    #[test]
    fn a_mono_tone_in_the_band_comes_out_wide() {
        let out = expand(1000.0, settings(1.0));
        let mut meter = StereoMeter::new(SR, 0.3);
        out.iter().for_each(|&(l, r)| meter.push(l, r));
        assert!(meter.width() > 0.2, "width {}", meter.width());
        let left: Vec<f32> = out.iter().map(|o| o.0).collect();
        let right: Vec<f32> = out.iter().map(|o| o.1).collect();
        // The comb filters lift one channel and cut the other.
        assert!((rms(&left) - rms(&right)).abs() > 0.05);
    }

    #[test]
    fn a_mono_tone_outside_the_band_stays_mono() {
        for freq in [25.0, 20_000.0] {
            let out = expand(freq, settings(1.0));
            let side: Vec<f32> = out.iter().map(|&(l, r)| mid_side(l, r).1).collect();
            assert!(rms(&side) < 0.05, "{freq} Hz side {}", rms(&side));
        }
    }

    #[test]
    fn depth_scales_the_new_side() {
        let side = |depth| {
            let out = expand(1000.0, Settings { delay_depth: 0.0, ..settings(depth) });
            rms(&out.iter().map(|&(l, r)| mid_side(l, r).1).collect::<Vec<_>>())
        };
        let (half, full) = (side(0.5), side(1.0));
        assert!((full / half - 2.0).abs() < 0.01, "{half} {full}");
        // A sine in the middle of the band comes out at about its own level.
        assert!((full - 1.0 / 2f32.sqrt()).abs() < 0.05, "{full}");
    }

    #[test]
    fn the_delay_line_delays_by_whole_and_fractional_samples() {
        let mut d = DelayLine::new(16);
        let out: Vec<f32> = (0..8).map(|i| d.tick(i as f32, 3.0)).collect();
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 4.0]);
        let mut d = DelayLine::new(16);
        let out: Vec<f32> = (0..6).map(|i| d.tick(i as f32, 2.5)).collect();
        assert!((out[5] - 2.5).abs() < 1e-6, "{out:?}");
    }

    #[test]
    fn the_filters_pass_their_own_side() {
        let run = |freq: f32, high: bool| {
            let mut f = Svf::new(SR, 1000.0, MIN_Q);
            let out: Vec<f32> = (0..SR as usize)
                .map(|i| {
                    let o = f.tick(sine(freq, i));
                    if high { o.high } else { o.low }
                })
                .collect();
            rms(&out) * 2f32.sqrt()
        };
        assert!(run(100.0, false) > 0.98 && run(10_000.0, false) < 0.02);
        assert!(run(10_000.0, true) > 0.98 && run(100.0, true) < 0.02);
        // Butterworth: 3 dB down at the cutoff.
        assert!((run(1000.0, false) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.01);
    }

    #[test]
    fn band_gain_matches_the_filters() {
        assert!((band_gain(1000.0, 100.0, 10_000.0, MIN_Q) - 1.0).abs() < 0.02);
        assert!((band_gain(100.0, 100.0, 1e6, MIN_Q) - MIN_Q).abs() < 1e-3);
        assert!(band_gain(20.0, 200.0, 5000.0, MIN_Q) < 0.02);
    }

    #[test]
    fn resonance_runs_from_butterworth_to_max_q() {
        assert!((resonance_to_q(0.0) - MIN_Q).abs() < 1e-6);
        assert!((resonance_to_q(1.0) - MAX_Q).abs() < 1e-4);
    }

    #[test]
    fn listen_modes() {
        assert_eq!(Listen::Stereo.apply(0.8, 0.2), (0.8, 0.2));
        assert_eq!(Listen::Mono.apply(0.8, 0.2), (0.5, 0.5));
        let (s, s2) = Listen::Side.apply(0.8, 0.2);
        assert!((s - 0.3).abs() < 1e-6 && s == s2);
    }

    #[test]
    fn the_width_meter_reads_mono_as_zero_and_one_channel_as_full() {
        let mut m = StereoMeter::new(SR, 0.3);
        (0..SR as usize).for_each(|i| m.push(sine(440.0, i), sine(440.0, i)));
        assert!(m.width() < 1e-3);
        let mut m = StereoMeter::new(SR, 0.3);
        (0..SR as usize).for_each(|i| m.push(sine(440.0, i), 0.0));
        assert!((m.width() - 1.0).abs() < 1e-3);
        assert_eq!(StereoMeter::new(SR, 0.3).width(), 0.0);
        let mut m = StereoMeter::new(SR, 0.3);
        m.push(0.5, -0.25);
        assert_eq!(m.take_peaks(), [0.5, 0.25]);
        assert_eq!(m.take_peaks(), [0.0, 0.0]);
    }
}
