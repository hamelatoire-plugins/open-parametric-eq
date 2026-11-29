//! The filters: a trapezoidal (TPT) state-variable filter whose outputs are mixed into each EQ
//! shape, and the design of each band type as up to four of these stages in series.
//!
//! A stage computes a low-pass `v2` and a band-pass `v1` of its input `v0`, and outputs
//! `m0·v0 + m1·v1 + m2·v2`. In the analog prototype, normalised so the cutoff is 1, that is
//!
//! ```text
//!         m0·s² + (m0·k + m1)·s + (m0 + m2)
//! H(s) = ─────────────────────────────────
//!                  s² + k·s + 1
//! ```
//!
//! and the trapezoidal integrators make the digital filter the bilinear transform of it,
//! prewarped so the cutoff lands exactly. Every shape in RBJ's Audio EQ Cookbook is one choice
//! of `k` and `m`, so the digital response is the cookbook's, while the structure stays stable
//! when its coefficients move every sample (ADR 0003).

use std::f64::consts::PI;

/// The most stages a band uses: a 48 dB/oct cut is four second-order sections.
pub const MAX_STAGES: usize = 4;
/// The highest cutoff, as a fraction of the sample rate, so `tan` stays finite.
const MAX_CUTOFF: f64 = 0.49;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterType {
    Bell,
    LowShelf,
    HighShelf,
    LowCut,
    HighCut,
    Notch,
    BandPass,
}

impl FilterType {
    /// Whether the band's gain does anything for this type.
    pub fn has_gain(self) -> bool {
        matches!(self, Self::Bell | Self::LowShelf | Self::HighShelf)
    }

    /// Whether the band's slope does anything for this type.
    pub fn has_slope(self) -> bool {
        matches!(self, Self::LowCut | Self::HighCut)
    }
}

/// The steepness of a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    Db6,
    Db12,
    Db24,
    Db48,
}

impl Slope {
    /// The filter's order: 1, 2, 4 or 8.
    pub fn order(self) -> usize {
        match self {
            Self::Db6 => 1,
            Self::Db12 => 2,
            Self::Db24 => 4,
            Self::Db48 => 8,
        }
    }
}

/// What one band is set to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandSettings {
    pub kind: FilterType,
    pub slope: Slope,
    /// In Hz.
    pub freq: f32,
    /// In dB. Only bells and shelves use it.
    pub gain_db: f32,
    pub q: f32,
}

/// One stage's coefficients: the cutoff as `g = tan(π·f/fs)`, the damping `k = 1/Q` and the
/// output mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefs {
    pub g: f32,
    pub k: f32,
    pub m0: f32,
    pub m1: f32,
    pub m2: f32,
}

impl Coefs {
    /// A stage that outputs its input, at a given cutoff and damping so a band that turns off
    /// only has to move its mix.
    pub fn passthrough(g: f32, k: f32) -> Self {
        Self { g, k, m0: 1.0, m1: 0.0, m2: 0.0 }
    }

    pub fn is_passthrough(&self) -> bool {
        self.m0 == 1.0 && self.m1 == 0.0 && self.m2 == 0.0
    }

    /// The stage's response at `w = tan(π·f/fs)`, which is where the bilinear transform puts
    /// frequency `f`, as a complex number (re, im).
    pub fn response_at_w(&self, w: f64) -> (f64, f64) {
        let s = w / self.g as f64;
        let (k, m0, m1, m2) = (self.k as f64, self.m0 as f64, self.m1 as f64, self.m2 as f64);
        // (jΩ)² = -Ω², so both polynomials split into real and imaginary parts.
        let (num_re, num_im) = (m0 + m2 - m0 * s * s, (m0 * k + m1) * s);
        let (den_re, den_im) = (1.0 - s * s, k * s);
        let den = den_re * den_re + den_im * den_im;
        (
            (num_re * den_re + num_im * den_im) / den,
            (num_im * den_re - num_re * den_im) / den,
        )
    }
}

/// The prewarped cutoff for `freq`.
pub fn warp(freq: f32, sample_rate: f32) -> f64 {
    let f = (freq as f64 / sample_rate as f64).clamp(1e-6, MAX_CUTOFF);
    (PI * f).tan()
}

/// The Q of each second-order section of a Butterworth filter of `order` (even), from the
/// lowest to the highest.
fn butterworth_qs(order: usize, out: &mut [f64; MAX_STAGES]) -> usize {
    let pairs = order / 2;
    for (i, q) in out.iter_mut().take(pairs).enumerate() {
        let theta = (2 * i + 1) as f64 * PI / (2 * order) as f64;
        *q = 1.0 / (2.0 * theta.cos());
    }
    pairs
}

/// The stages for a band. Stages it doesn't need are passthrough.
pub fn design(settings: &BandSettings, sample_rate: f32) -> [Coefs; MAX_STAGES] {
    let g0 = warp(settings.freq, sample_rate);
    let q = (settings.q as f64).max(0.01);
    let k = 1.0 / q;
    let a = 10f64.powf(settings.gain_db as f64 / 40.0);
    let mut stages = [Coefs::passthrough(g0 as f32, k as f32); MAX_STAGES];
    let stage = |g: f64, k: f64, m0: f64, m1: f64, m2: f64| Coefs {
        g: g as f32,
        k: k as f32,
        m0: m0 as f32,
        m1: m1 as f32,
        m2: m2 as f32,
    };

    match settings.kind {
        // (s² + s·A/Q + 1) / (s² + s/(A·Q) + 1)
        FilterType::Bell => {
            let k = 1.0 / (q * a);
            stages[0] = stage(g0, k, 1.0, k * (a * a - 1.0), 0.0);
        }
        // A·(s² + s·√A/Q + A) / (A·s² + s·√A/Q + 1)
        FilterType::LowShelf => {
            stages[0] = stage(g0 / a.sqrt(), k, 1.0, k * (a - 1.0), a * a - 1.0);
        }
        // A·(A·s² + s·√A/Q + 1) / (s² + s·√A/Q + A)
        FilterType::HighShelf => {
            stages[0] = stage(g0 * a.sqrt(), k, a * a, k * (1.0 - a) * a, 1.0 - a * a);
        }
        // (s² + 1) / (s² + s/Q + 1)
        FilterType::Notch => stages[0] = stage(g0, k, 1.0, -k, 0.0),
        // (s/Q) / (s² + s/Q + 1), 0 dB at the centre.
        FilterType::BandPass => stages[0] = stage(g0, k, 0.0, k, 0.0),
        FilterType::LowCut | FilterType::HighCut => {
            let high_pass = settings.kind == FilterType::LowCut;
            match settings.slope {
                // A first-order filter is s/(s + 1) or 1/(s + 1). With k = 2 the denominator is
                // (s + 1)², so multiply the numerator by (s + 1) too.
                Slope::Db6 => {
                    stages[0] = if high_pass {
                        stage(g0, 2.0, 1.0, -1.0, -1.0)
                    } else {
                        stage(g0, 2.0, 0.0, 1.0, 1.0)
                    };
                }
                slope => {
                    let mut qs = [std::f64::consts::FRAC_1_SQRT_2; MAX_STAGES];
                    let n = butterworth_qs(slope.order(), &mut qs);
                    // Q sets the resonance of the sharpest section: at Q = 0.707 the cut is a
                    // plain Butterworth.
                    qs[n - 1] *= q / std::f64::consts::FRAC_1_SQRT_2;
                    for (s, &q) in stages.iter_mut().zip(&qs[..n]) {
                        let k = 1.0 / q;
                        *s = if high_pass {
                            stage(g0, k, 1.0, -k, -1.0)
                        } else {
                            stage(g0, k, 0.0, 0.0, 1.0)
                        };
                    }
                }
            }
        }
    }
    stages
}

/// The gain in dB of a chain of stages at `freq`.
pub fn response_db(stages: &[Coefs], freq: f32, sample_rate: f32) -> f32 {
    response_db_at_w(stages, warp(freq, sample_rate))
}

/// The gain in dB of a chain of stages at the prewarped frequency `w`.
pub fn response_db_at_w(stages: &[Coefs], w: f64) -> f32 {
    let mut power = 1.0;
    for stage in stages {
        if !stage.is_passthrough() {
            let (re, im) = stage.response_at_w(w);
            power *= re * re + im * im;
        }
    }
    (10.0 * power.max(1e-30).log10()) as f32
}

/// The precomputed per-sample factors of a stage.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tick {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

impl Tick {
    pub fn new(c: &Coefs) -> Self {
        let a1 = 1.0 / (1.0 + c.g * (c.g + c.k));
        let a2 = c.g * a1;
        Self { a1, a2, a3: c.g * a2, m0: c.m0, m1: c.m1, m2: c.m2 }
    }
}

/// One channel's state for one stage: the two integrators.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    ic1: f32,
    ic2: f32,
}

impl Svf {
    #[inline]
    pub fn process(&mut self, t: &Tick, v0: f32) -> f32 {
        let v3 = v0 - self.ic2;
        let v1 = t.a1 * self.ic1 + t.a2 * v3;
        let v2 = self.ic2 + t.a2 * self.ic1 + t.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        t.m0 * v0 + t.m1 * v1 + t.m2 * v2
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Flushes values too small to hear, so a decaying filter never runs on denormals.
    #[inline]
    pub fn flush(&mut self) {
        if self.ic1.abs() < 1e-20 {
            self.ic1 = 0.0;
        }
        if self.ic2.abs() < 1e-20 {
            self.ic2 = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    /// A complex number as (re, im), for the textbook formulas.
    type C = (f64, f64);

    fn mul(a: C, b: C) -> C {
        (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
    }

    fn div(a: C, b: C) -> C {
        let d = b.0 * b.0 + b.1 * b.1;
        ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
    }

    /// A polynomial in s = jΩ with real coefficients, highest power first.
    fn poly(coefs: &[f64], omega: f64) -> C {
        let s = (0.0, omega);
        coefs.iter().fold((0.0, 0.0), |acc, &c| {
            let p = mul(acc, s);
            (p.0 + c, p.1)
        })
    }

    fn db(c: C) -> f64 {
        10.0 * (c.0 * c.0 + c.1 * c.1).max(1e-30).log10()
    }

    /// The analytic magnitude in dB, written out from the analog prototypes (RBJ's cookbook
    /// for the second-order shapes, Butterworth for the steeper cuts) at the frequency the
    /// bilinear transform maps `freq` to. Independent of `design()`.
    fn analytic_db(s: &BandSettings, freq: f32) -> f64 {
        let omega = warp(freq, SR) / warp(s.freq, SR);
        let a = 10f64.powf(s.gain_db as f64 / 40.0);
        let q = s.q as f64;
        let ratio = |num: &[f64], den: &[f64]| db(div(poly(num, omega), poly(den, omega)));
        match s.kind {
            FilterType::Bell => ratio(&[1.0, a / q, 1.0], &[1.0, 1.0 / (a * q), 1.0]),
            FilterType::LowShelf => {
                let b = a.sqrt() / q;
                20.0 * a.log10() + ratio(&[1.0, b, a], &[a, b, 1.0])
            }
            FilterType::HighShelf => {
                let b = a.sqrt() / q;
                20.0 * a.log10() + ratio(&[a, b, 1.0], &[1.0, b, a])
            }
            FilterType::Notch => ratio(&[1.0, 0.0, 1.0], &[1.0, 1.0 / q, 1.0]),
            FilterType::BandPass => ratio(&[1.0 / q, 0.0], &[1.0, 1.0 / q, 1.0]),
            FilterType::LowCut | FilterType::HighCut => {
                let high = s.kind == FilterType::LowCut;
                let order = s.slope.order();
                if order == 1 {
                    return if high {
                        ratio(&[1.0, 0.0], &[1.0, 1.0])
                    } else {
                        ratio(&[1.0], &[1.0, 1.0])
                    };
                }
                // Butterworth poles, with the sharpest pair's Q scaled by Q/√½.
                let pairs = order / 2;
                let mut total = 0.0;
                for i in 0..pairs {
                    let theta = (2 * i + 1) as f64 * PI / (2 * order) as f64;
                    let mut pair_q = 1.0 / (2.0 * theta.cos());
                    if i == pairs - 1 {
                        pair_q *= q * std::f64::consts::SQRT_2;
                    }
                    let num: &[f64] = if high { &[1.0, 0.0, 0.0] } else { &[1.0] };
                    total += ratio(num, &[1.0, 1.0 / pair_q, 1.0]);
                }
                total
            }
        }
    }

    /// Every type at a spread of settings.
    fn cases() -> Vec<BandSettings> {
        use FilterType::*;
        let mut cases = Vec::new();
        for &(freq, q) in &[(100.0, 0.707), (1000.0, 2.0), (6000.0, 0.4), (15_000.0, 6.0)] {
            for &gain_db in &[-18.0, -6.0, 3.0, 12.0] {
                for kind in [Bell, LowShelf, HighShelf] {
                    cases.push(BandSettings { kind, slope: Slope::Db12, freq, gain_db, q });
                }
            }
            for kind in [Notch, BandPass] {
                cases.push(BandSettings { kind, slope: Slope::Db12, freq, gain_db: 0.0, q });
            }
            for kind in [LowCut, HighCut] {
                for slope in [Slope::Db6, Slope::Db12, Slope::Db24, Slope::Db48] {
                    cases.push(BandSettings { kind, slope, freq, gain_db: 0.0, q });
                }
            }
        }
        cases
    }

    fn probe_freqs() -> Vec<f32> {
        (0..60).map(|i| 20.0 * 1000f32.powf(i as f32 / 59.0)).collect()
    }

    #[test]
    fn designed_response_matches_the_analytic_magnitude() {
        for s in cases() {
            let stages = design(&s, SR);
            for freq in probe_freqs() {
                let got = response_db(&stages, freq, SR) as f64;
                let want = analytic_db(&s, freq);
                // Deep in a cut's stopband, f32 coefficients and the -300 dB floor limit it.
                if want < -100.0 {
                    assert!(got < -90.0, "{s:?} at {freq} Hz: designed {got:.4} dB, analytic {want:.4} dB");
                    continue;
                }
                let tol = 0.01;
                assert!(
                    (got - want).abs() < tol,
                    "{s:?} at {freq} Hz: designed {got:.4} dB, analytic {want:.4} dB"
                );
            }
        }
    }

    /// Runs an impulse through the stages and returns the response at `freq` in dB, from the
    /// discrete-time Fourier transform of the impulse response.
    fn measured_db(freq: f32, impulse: &[f32]) -> f64 {
        let w = 2.0 * PI * freq as f64 / SR as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &h) in impulse.iter().enumerate() {
            let phase = w * n as f64;
            re += h as f64 * phase.cos();
            im -= h as f64 * phase.sin();
        }
        db((re, im))
    }

    fn impulse_response(stages: &[Coefs; MAX_STAGES], len: usize) -> Vec<f32> {
        let ticks: Vec<Tick> = stages.iter().map(Tick::new).collect();
        let mut svfs = [Svf::default(); MAX_STAGES];
        (0..len)
            .map(|n| {
                let mut x = if n == 0 { 1.0 } else { 0.0 };
                for (svf, tick) in svfs.iter_mut().zip(&ticks) {
                    x = svf.process(tick, x);
                }
                x
            })
            .collect()
    }

    #[test]
    fn processed_audio_matches_the_analytic_magnitude() {
        for s in cases() {
            // Keep the impulse response short enough to decay inside the window.
            let stages = design(&s, SR);
            let impulse = impulse_response(&stages, 1 << 15);
            let tail: f32 = impulse[impulse.len() - 64..].iter().map(|x| x.abs()).sum();
            assert!(tail < 1e-6, "{s:?} hasn't decayed: {tail}");
            for freq in probe_freqs() {
                let want = analytic_db(&s, freq);
                if want < -60.0 {
                    continue;
                }
                let got = measured_db(freq, &impulse);
                assert!(
                    (got - want).abs() < 0.02,
                    "{s:?} at {freq} Hz: measured {got:.4} dB, analytic {want:.4} dB"
                );
            }
        }
    }

    #[test]
    fn landmarks() {
        let at = |s: BandSettings, f: f32| response_db(&design(&s, SR), f, SR);
        let base = BandSettings { kind: FilterType::Bell, slope: Slope::Db12, freq: 1000.0, gain_db: 9.0, q: 1.0 };
        // A bell reaches its gain at its frequency.
        assert!((at(base, 1000.0) - 9.0).abs() < 1e-3);
        // Shelves are at half their gain at their frequency and reach it far away.
        let low = BandSettings { kind: FilterType::LowShelf, gain_db: -12.0, q: 0.707, ..base };
        assert!((at(low, 1000.0) + 6.0).abs() < 1e-3);
        assert!((at(low, 20.0) + 12.0).abs() < 0.05);
        assert!(at(low, 18_000.0).abs() < 0.05);
        let high = BandSettings { kind: FilterType::HighShelf, ..low };
        assert!((at(high, 1000.0) + 6.0).abs() < 1e-3);
        // Butterworth cuts are 3 dB down at their frequency, and fall at 6 dB/oct per order.
        for slope in [Slope::Db6, Slope::Db12, Slope::Db24, Slope::Db48] {
            let cut = BandSettings { kind: FilterType::LowCut, slope, q: std::f32::consts::FRAC_1_SQRT_2, ..base };
            assert!((at(cut, 1000.0) + 3.01).abs() < 0.01, "{slope:?}");
            let per_octave = at(cut, 62.5) - at(cut, 31.25);
            let want = 6.02 * slope.order() as f32;
            assert!((per_octave - want).abs() < 0.1, "{slope:?}: {per_octave} dB/oct");
        }
        // A notch is silent at its frequency; a band-pass passes it at 0 dB.
        let notch = BandSettings { kind: FilterType::Notch, ..base };
        assert!(at(notch, 1000.0) < -100.0);
        let band_pass = BandSettings { kind: FilterType::BandPass, ..base };
        assert!(at(band_pass, 1000.0).abs() < 1e-3);
    }

    #[test]
    fn flat_settings_are_flat() {
        for kind in [FilterType::Bell, FilterType::LowShelf, FilterType::HighShelf] {
            let s = BandSettings { kind, slope: Slope::Db12, freq: 500.0, gain_db: 0.0, q: 3.0 };
            for freq in probe_freqs() {
                assert!(response_db(&design(&s, SR), freq, SR).abs() < 1e-4);
            }
        }
    }
}
