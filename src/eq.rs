//! The equalizer: eight bands in series, each on both channels, the mid, the side or one
//! channel, with coefficients that glide every sample toward what the parameters ask for.

use crate::filter::{design, BandSettings, Coefs, Svf, Tick, MAX_STAGES};

pub const BANDS: usize = 8;
/// The time constant of the coefficient glide, in seconds. Long enough that a jump in a
/// parameter is a sweep rather than a click, short enough that automation follows closely.
pub const GLIDE_SECONDS: f32 = 0.004;
/// A coefficient this close to its target, relative to it, has arrived. Much closer and an f32
/// glide stalls short of the target, as each step rounds away.
const SETTLED: f32 = 1e-4;

/// Which part of the stereo signal a band shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Stereo,
    Mid,
    Side,
    Left,
    Right,
}

/// One stage's coefficients now and where they're headed.
#[derive(Clone, Copy, Debug)]
struct Stage {
    now: Coefs,
    target: Coefs,
    tick: Tick,
    moving: bool,
}

impl Stage {
    fn new(c: Coefs) -> Self {
        Self { now: c, target: c, tick: Tick::new(&c), moving: false }
    }

    fn glide(&mut self, alpha: f32) {
        let step = |now: &mut f32, target: f32| -> bool {
            let d = target - *now;
            if d.abs() <= SETTLED * target.abs().max(1e-3) {
                *now = target;
                false
            } else {
                *now += alpha * d;
                true
            }
        };
        let (n, t) = (&mut self.now, &self.target);
        let mut moving = step(&mut n.g, t.g);
        moving |= step(&mut n.k, t.k);
        moving |= step(&mut n.m0, t.m0);
        moving |= step(&mut n.m1, t.m1);
        moving |= step(&mut n.m2, t.m2);
        self.moving = moving;
        self.tick = Tick::new(&self.now);
    }

    /// Passthrough and not about to change, so it can be skipped.
    fn idle(&self) -> bool {
        !self.moving && self.now.is_passthrough()
    }
}

struct Band {
    stages: [Stage; MAX_STAGES],
    /// Per channel (left or mid, then right or side), per stage.
    svf: [[Svf; MAX_STAGES]; 2],
    placement: Placement,
}

impl Band {
    fn new() -> Self {
        Self {
            stages: [Stage::new(Coefs::passthrough(0.1, 1.0)); MAX_STAGES],
            svf: [[Svf::default(); MAX_STAGES]; 2],
            placement: Placement::Stereo,
        }
    }

    #[inline]
    fn run(&mut self, channel: usize, mut x: f32) -> f32 {
        for (svf, stage) in self.svf[channel].iter_mut().zip(&self.stages) {
            if !stage.idle() {
                x = svf.process(&stage.tick, x);
            }
        }
        x
    }

    #[inline]
    fn process(&mut self, left: f32, right: f32, alpha: f32) -> (f32, f32) {
        let mut any = false;
        for (i, stage) in self.stages.iter_mut().enumerate() {
            if stage.moving {
                stage.glide(alpha);
            }
            if stage.idle() {
                // Start from silence when it comes back, rather than from stale state.
                self.svf[0][i].reset();
                self.svf[1][i].reset();
            } else {
                any = true;
            }
        }
        if !any {
            return (left, right);
        }
        let out = match self.placement {
            Placement::Stereo => (self.run(0, left), self.run(1, right)),
            Placement::Left => (self.run(0, left), right),
            Placement::Right => (left, self.run(1, right)),
            Placement::Mid | Placement::Side => {
                let (mid, side) = (0.5 * (left + right), 0.5 * (left - right));
                let (mid, side) = if self.placement == Placement::Mid {
                    (self.run(0, mid), side)
                } else {
                    (mid, self.run(1, side))
                };
                (mid + side, mid - side)
            }
        };
        for svf in self.svf.iter_mut().flatten() {
            svf.flush();
        }
        out
    }
}

/// Eight bands in series.
pub struct Equalizer {
    sample_rate: f32,
    alpha: f32,
    bands: [Band; BANDS],
    /// What each band was last set to, so unchanged bands aren't redesigned.
    last: [Option<(BandSettings, bool)>; BANDS],
}

impl Equalizer {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            alpha: 1.0 - (-1.0 / (GLIDE_SECONDS * sample_rate)).exp(),
            bands: std::array::from_fn(|_| Band::new()),
            last: [None; BANDS],
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Clears the filters' memory and jumps every band to its target.
    pub fn reset(&mut self) {
        for band in &mut self.bands {
            for stage in &mut band.stages {
                *stage = Stage::new(stage.target);
            }
            for svf in band.svf.iter_mut().flatten() {
                svf.reset();
            }
        }
    }

    /// Points a band at new settings. It glides there over the next few milliseconds, unless
    /// this is the first time it's set, when it jumps.
    pub fn set_band(&mut self, index: usize, settings: BandSettings, enabled: bool, placement: Placement) {
        let band = &mut self.bands[index];
        if band.placement != placement {
            band.placement = placement;
            for svf in band.svf.iter_mut().flatten() {
                svf.reset();
            }
        }
        let first = self.last[index].is_none();
        if self.last[index] == Some((settings, enabled)) {
            return;
        }
        self.last[index] = Some((settings, enabled));
        let mut targets = design(&settings, self.sample_rate);
        if !enabled {
            for t in &mut targets {
                *t = Coefs::passthrough(t.g, t.k);
            }
        }
        for (stage, target) in band.stages.iter_mut().zip(targets) {
            if first {
                *stage = Stage::new(target);
            } else if stage.idle() {
                // Nothing audible yet: start from the new cutoff and only fade the mix in.
                stage.now = Coefs::passthrough(target.g, target.k);
                stage.target = target;
                stage.moving = stage.now != target;
                stage.tick = Tick::new(&stage.now);
            } else {
                stage.target = target;
                stage.moving = stage.now != target;
            }
        }
    }

    #[inline]
    pub fn process(&mut self, mut left: f32, mut right: f32) -> (f32, f32) {
        for band in &mut self.bands {
            (left, right) = band.process(left, right, self.alpha);
        }
        (left, right)
    }

    /// Whether any band is still gliding.
    pub fn is_moving(&self) -> bool {
        self.bands.iter().flat_map(|b| &b.stages).any(|s| s.moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::{response_db, FilterType, Slope};
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    fn bell(freq: f32, gain_db: f32) -> BandSettings {
        BandSettings { kind: FilterType::Bell, slope: Slope::Db12, freq, gain_db, q: 1.0 }
    }

    fn flat_eq() -> Equalizer {
        let mut eq = Equalizer::new(SR);
        for i in 0..BANDS {
            eq.set_band(i, bell(1000.0, 0.0), false, Placement::Stereo);
        }
        eq
    }

    /// The gain in dB of a sine at `freq` through the EQ, on each channel, from the RMS of the
    /// second half second.
    fn sine_gain(eq: &mut Equalizer, freq: f32, left_amp: f32, right_amp: f32) -> (f32, f32) {
        let n = SR as usize;
        let (mut sum_in, mut sum_l, mut sum_r) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..n {
            let x = (TAU * freq * i as f32 / SR).sin();
            let (l, r) = eq.process(left_amp * x, right_amp * x);
            if i >= n / 2 {
                sum_in += (x * x) as f64;
                sum_l += (l * l) as f64;
                sum_r += (r * r) as f64;
            }
        }
        let db = |sum: f64, amp: f32| (10.0 * (sum / (sum_in * (amp * amp) as f64)).log10()) as f32;
        (db(sum_l, left_amp), db(sum_r, right_amp))
    }

    #[test]
    fn disabled_bands_pass_audio_through_bit_for_bit() {
        let mut eq = flat_eq();
        for i in 0..1000 {
            let x = (i as f32 * 0.37).sin();
            assert_eq!(eq.process(x, -x), (x, -x));
        }
    }

    #[test]
    fn bands_add_up_in_series() {
        let mut eq = flat_eq();
        let a = bell(1000.0, 6.0);
        let b = BandSettings { kind: FilterType::HighShelf, freq: 4000.0, gain_db: -4.0, ..a };
        eq.set_band(2, a, true, Placement::Stereo);
        eq.set_band(5, b, true, Placement::Stereo);
        for freq in [200.0, 1000.0, 3000.0, 9000.0] {
            let want = response_db(&design(&a, SR), freq, SR) + response_db(&design(&b, SR), freq, SR);
            let (l, r) = sine_gain(&mut eq, freq, 0.5, 0.5);
            assert!((l - want).abs() < 0.05 && (r - want).abs() < 0.05, "{freq} Hz: {l} {r}, want {want}");
        }
    }

    #[test]
    fn placement_picks_the_part_of_the_signal() {
        let boost = bell(1000.0, 12.0);
        let run = |placement, left, right| {
            let mut eq = flat_eq();
            eq.set_band(0, boost, true, placement);
            sine_gain(&mut eq, 1000.0, left, right)
        };
        let close = |(l, r): (f32, f32), want: (f32, f32)| (l - want.0).abs() < 0.05 && (r - want.1).abs() < 0.05;
        assert!(close(run(Placement::Stereo, 0.25, 0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Left, 0.25, 0.25), (12.0, 0.0)));
        assert!(close(run(Placement::Right, 0.25, 0.25), (0.0, 12.0)));
        // A mono signal is all mid and no side.
        assert!(close(run(Placement::Mid, 0.25, 0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Side, 0.25, 0.25), (0.0, 0.0)));
        // An out-of-phase signal is all side.
        assert!(close(run(Placement::Side, 0.25, -0.25), (12.0, 12.0)));
        assert!(close(run(Placement::Mid, 0.25, -0.25), (0.0, 0.0)));
    }

    /// The biggest jump between neighbouring output samples while a band changes under a sine.
    fn largest_step(change: impl Fn(&mut Equalizer)) -> f32 {
        let mut eq = flat_eq();
        eq.set_band(0, bell(200.0, 0.0), true, Placement::Stereo);
        let freq = 440.0;
        let mut last = 0.0;
        let mut largest = 0.0f32;
        for i in 0..(SR as usize / 2) {
            if i == SR as usize / 4 {
                change(&mut eq);
            }
            let x = 0.25 * (TAU * freq * i as f32 / SR).sin();
            let (y, _) = eq.process(x, x);
            if i > 1000 {
                largest = largest.max((y - last).abs());
            }
            last = y;
        }
        largest
    }

    #[test]
    fn a_sudden_change_glides_instead_of_clicking() {
        // A sine at 440 Hz and 0.25 changes by at most 0.0144 per sample; with 18 dB of boost
        // at most 0.115. A click would jump far more.
        let jumps = [
            |eq: &mut Equalizer| eq.set_band(0, bell(440.0, 18.0), true, Placement::Stereo),
            |eq: &mut Equalizer| eq.set_band(0, bell(200.0, 18.0), true, Placement::Stereo),
            |eq: &mut Equalizer| eq.set_band(0, bell(200.0, 0.0), false, Placement::Stereo),
        ];
        let bound = 0.25 * TAU * 440.0 / SR * 8.0;
        for (i, jump) in jumps.iter().enumerate() {
            let step = largest_step(jump);
            assert!(step < bound * 1.05, "jump {i}: step {step}, bound {bound}");
        }
    }

    #[test]
    fn it_settles_on_the_new_response() {
        let mut eq = flat_eq();
        eq.set_band(0, bell(300.0, -9.0), true, Placement::Stereo);
        eq.set_band(0, bell(2000.0, 9.0), true, Placement::Stereo);
        let (l, _) = sine_gain(&mut eq, 2000.0, 0.1, 0.1);
        assert!((l - 9.0).abs() < 0.05, "{l}");
        assert!(!eq.is_moving());
    }
}
