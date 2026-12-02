use nice_plug::prelude::*;
use nice_plug_egui::EguiEditorState;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub mod display;
mod editor;
pub mod eq;
pub mod filter;
pub mod presets;
pub mod spectrum;
pub mod user_presets;

use eq::{Equalizer, Placement, BANDS};
use filter::{BandSettings, FilterType, Slope};
use spectrum::SpectrumAnalyzer;

/// How often the parameters are read and the bands redesigned, in samples. The coefficients
/// still glide every sample in between (ADR 0003).
const CONTROL_BLOCK: usize = 16;
/// The analyzer's averaging time constant, in seconds.
const ANALYZER_AVERAGING: f32 = 0.25;

/// The latest spectra before and after the EQ, copied out of the audio thread for the editor.
#[derive(Default)]
pub struct SpectrumFrame {
    /// Averaged power per bin, where 1.0 is a full-scale sine. Sized when the plugin
    /// activates; only `..bins` is in use.
    pub pre: Vec<f32>,
    pub post: Vec<f32>,
    pub bins: usize,
    pub bin_hz: f32,
    pub generation: u64,
}

/// What the audio thread hands to the editor.
pub struct Shared {
    /// The audio thread only ever `try_lock`s this and skips a frame if the editor holds it.
    pub spectrum: Mutex<SpectrumFrame>,
    pub generation: AtomicU64,
    pub sample_rate: AtomicF32,
    /// The highest output sample since the editor last took it, as a gain.
    pub output_peak: AtomicF32,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandType {
    #[id = "bell"]
    #[name = "Bell"]
    Bell,
    #[id = "low_shelf"]
    #[name = "Low Shelf"]
    LowShelf,
    #[id = "high_shelf"]
    #[name = "High Shelf"]
    HighShelf,
    #[id = "low_cut"]
    #[name = "Low Cut"]
    LowCut,
    #[id = "high_cut"]
    #[name = "High Cut"]
    HighCut,
    #[id = "notch"]
    #[name = "Notch"]
    Notch,
    #[id = "band_pass"]
    #[name = "Band Pass"]
    BandPass,
}

impl BandType {
    pub fn filter(self) -> FilterType {
        match self {
            Self::Bell => FilterType::Bell,
            Self::LowShelf => FilterType::LowShelf,
            Self::HighShelf => FilterType::HighShelf,
            Self::LowCut => FilterType::LowCut,
            Self::HighCut => FilterType::HighCut,
            Self::Notch => FilterType::Notch,
            Self::BandPass => FilterType::BandPass,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandSlope {
    #[id = "6"]
    #[name = "6 dB/oct"]
    Db6,
    #[id = "12"]
    #[name = "12 dB/oct"]
    Db12,
    #[id = "24"]
    #[name = "24 dB/oct"]
    Db24,
    #[id = "48"]
    #[name = "48 dB/oct"]
    Db48,
}

impl BandSlope {
    pub fn slope(self) -> Slope {
        match self {
            Self::Db6 => Slope::Db6,
            Self::Db12 => Slope::Db12,
            Self::Db24 => Slope::Db24,
            Self::Db48 => Slope::Db48,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandPlacement {
    #[id = "stereo"]
    #[name = "Stereo"]
    Stereo,
    #[id = "mid"]
    #[name = "Mid"]
    Mid,
    #[id = "side"]
    #[name = "Side"]
    Side,
    #[id = "left"]
    #[name = "Left"]
    Left,
    #[id = "right"]
    #[name = "Right"]
    Right,
}

impl BandPlacement {
    pub fn placement(self) -> Placement {
        match self {
            Self::Stereo => Placement::Stereo,
            Self::Mid => Placement::Mid,
            Self::Side => Placement::Side,
            Self::Left => Placement::Left,
            Self::Right => Placement::Right,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalyzerMode {
    #[id = "off"]
    #[name = "Off"]
    Off,
    #[id = "post"]
    #[name = "Post"]
    Post,
    #[id = "pre_post"]
    #[name = "Pre + Post"]
    PrePost,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayRange {
    #[id = "6"]
    #[name = "±6 dB"]
    Db6,
    #[id = "12"]
    #[name = "±12 dB"]
    Db12,
    #[id = "24"]
    #[name = "±24 dB"]
    Db24,
}

impl DisplayRange {
    pub fn db(self) -> f32 {
        match self {
            Self::Db6 => 6.0,
            Self::Db12 => 12.0,
            Self::Db24 => 24.0,
        }
    }
}

/// One band's parameters. The derive appends the band's number to each ID: `freq_1` …
#[derive(Params)]
pub struct BandParams {
    #[id = "on"]
    pub enabled: BoolParam,
    #[id = "type"]
    pub kind: EnumParam<BandType>,
    #[id = "slope"]
    pub slope: EnumParam<BandSlope>,
    #[id = "freq"]
    pub freq: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "q"]
    pub q: FloatParam,
    #[id = "place"]
    pub placement: EnumParam<BandPlacement>,
}

pub const MIN_FREQ: f32 = 20.0;
pub const MAX_FREQ: f32 = 20_000.0;
pub const MAX_GAIN: f32 = 24.0;
pub const MIN_Q: f32 = 0.1;
pub const MAX_Q: f32 = 18.0;
/// The bands' starting frequencies and types, spread like a console EQ.
const DEFAULTS: [(f32, BandType, bool); BANDS] = [
    (30.0, BandType::LowCut, false),
    (100.0, BandType::LowShelf, true),
    (250.0, BandType::Bell, true),
    (600.0, BandType::Bell, true),
    (1500.0, BandType::Bell, true),
    (4000.0, BandType::Bell, true),
    (9000.0, BandType::HighShelf, true),
    (18_000.0, BandType::HighCut, false),
];

fn format_hz(hz: f32) -> String {
    if hz >= 1000.0 {
        format!("{:.2} kHz", hz / 1000.0)
    } else {
        format!("{hz:.1} Hz")
    }
}

fn parse_hz(text: &str) -> Option<f32> {
    let text = text.trim().to_lowercase();
    let (number, scale) = if let Some(k) = text.strip_suffix("khz").or_else(|| text.strip_suffix('k')) {
        (k, 1000.0)
    } else {
        (text.strip_suffix("hz").unwrap_or(&text), 1.0)
    };
    number.trim().parse::<f32>().ok().map(|v| v * scale)
}

impl BandParams {
    fn new(index: usize) -> Self {
        let (freq, kind, enabled) = DEFAULTS[index];
        let n = index + 1;
        Self {
            enabled: BoolParam::new(format!("Band {n} On"), enabled),
            kind: EnumParam::new(format!("Band {n} Type"), kind),
            slope: EnumParam::new(format!("Band {n} Slope"), BandSlope::Db12),
            freq: FloatParam::new(
                format!("Band {n} Frequency"),
                freq,
                FloatRange::Skewed {
                    min: MIN_FREQ,
                    max: MAX_FREQ,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_value_to_string(Arc::new(format_hz))
            .with_string_to_value(Arc::new(parse_hz)),
            gain: FloatParam::new(
                format!("Band {n} Gain"),
                0.0,
                FloatRange::Linear { min: -MAX_GAIN, max: MAX_GAIN },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.1)
            .with_unit(" dB"),
            q: FloatParam::new(
                format!("Band {n} Q"),
                std::f32::consts::FRAC_1_SQRT_2,
                FloatRange::Skewed {
                    min: MIN_Q,
                    max: MAX_Q,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_value_to_string(Arc::new(|q| format!("{q:.2}"))),
            placement: EnumParam::new(format!("Band {n} Placement"), BandPlacement::Stereo),
        }
    }

    /// The band's settings at their unsmoothed values, as the editor draws them.
    pub fn settings(&self) -> BandSettings {
        BandSettings {
            kind: self.kind.value().filter(),
            slope: self.slope.value().slope(),
            freq: self.freq.value(),
            gain_db: self.gain.value(),
            q: self.q.value(),
        }
    }

    /// The smoothed settings, `steps` samples on.
    fn smoothed_settings(&self, steps: u32) -> BandSettings {
        BandSettings {
            kind: self.kind.value().filter(),
            slope: self.slope.value().slope(),
            freq: self.freq.smoothed.next_step(steps),
            gain_db: self.gain.smoothed.next_step(steps),
            q: self.q.smoothed.next_step(steps),
        }
    }
}

#[derive(Params)]
pub struct EqParams {
    #[nested(array, group = "Band")]
    pub bands: [BandParams; BANDS],

    #[id = "output"]
    pub output: FloatParam,

    /// What the analyzer behind the curve shows.
    #[id = "analyzer"]
    pub analyzer: EnumParam<AnalyzerMode>,

    /// How many dB the graph spans above and below 0.
    #[id = "range"]
    pub range: EnumParam<DisplayRange>,

    /// Whether the editor shows the advanced view (ADR 0012). Saved with the session, but
    /// not a parameter, so hosts don't offer it for automation.
    #[persist = "advanced_view"]
    pub advanced_view: Arc<AtomicBool>,

    /// The user preset last loaded or saved, so the menu still shows it after the editor or
    /// the project is reopened (ADR 0016).
    #[persist = "user-preset"]
    pub user_preset: Arc<RwLock<String>>,
}

impl Default for EqParams {
    fn default() -> Self {
        Self {
            bands: std::array::from_fn(BandParams::new),
            output: FloatParam::new(
                "Output",
                0.0,
                FloatRange::Linear { min: -24.0, max: 24.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.1)
            .with_unit(" dB"),
            analyzer: EnumParam::new("Analyzer", AnalyzerMode::PrePost).non_automatable(),
            range: EnumParam::new("Display Range", DisplayRange::Db12).non_automatable(),
            advanced_view: Arc::new(AtomicBool::new(false)),
            user_preset: Arc::new(RwLock::new(String::new())),
        }
    }
}

impl EqParams {
    /// The controls only the advanced view shows that are away from their defaults and
    /// shaping the sound, so the simple view can say so. A band's slope only counts while
    /// the band is on and its type has a slope, and its placement only while it's on. The
    /// analyzer and the graph range don't change the sound, so they never count. Each control
    /// comes once, with the bands it's changed on: "Placement (bands 1, 7)".
    pub fn hidden_changes(&self) -> Vec<String> {
        fn changed<P: Param>(param: &P) -> bool {
            param.unmodulated_normalized_value() != param.default_normalized_value()
        }
        let on = || self.bands.iter().enumerate().filter(|(_, band)| band.enabled.value());
        let slope = on().filter(|(_, b)| b.kind.value().filter().has_slope() && changed(&b.slope));
        let placement = on().filter(|(_, b)| changed(&b.placement));
        [("Slope", slope.map(|(i, _)| i + 1).collect::<Vec<_>>()), ("Placement", placement.map(|(i, _)| i + 1).collect())]
            .into_iter()
            .filter(|(_, bands)| !bands.is_empty())
            .map(|(name, bands)| {
                let list: Vec<String> = bands.iter().map(usize::to_string).collect();
                let plural = if bands.len() > 1 { "s" } else { "" };
                format!("{name} (band{plural} {})", list.join(", "))
            })
            .collect()
    }
}

pub struct EqPlugin {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    editor_state: Arc<EguiEditorState>,

    /// Created in `activate()`, once the sample rate is known.
    eq: Option<Equalizer>,
    pre: Option<SpectrumAnalyzer>,
    post: Option<SpectrumAnalyzer>,
    output_peak: f32,
}

impl Default for EqPlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(EqParams::default()),
            shared: Arc::new(Shared {
                spectrum: Mutex::new(SpectrumFrame::default()),
                generation: AtomicU64::new(0),
                sample_rate: AtomicF32::new(48_000.0),
                output_peak: AtomicF32::new(0.0),
            }),
            editor_state: editor::default_state(),
            eq: None,
            pre: None,
            post: None,
            output_peak: 0.0,
        }
    }
}

impl EqPlugin {
    /// Points every band at its smoothed parameters, `steps` samples on.
    fn update_bands(&mut self, steps: u32) {
        let Some(eq) = self.eq.as_mut() else {
            return;
        };
        for (i, band) in self.params.bands.iter().enumerate() {
            eq.set_band(
                i,
                band.smoothed_settings(steps),
                band.enabled.value(),
                band.placement.value().placement(),
            );
        }
    }

    fn publish(&mut self) {
        let (Some(pre), Some(post)) = (self.pre.as_ref(), self.post.as_ref()) else {
            return;
        };
        let peak = self.shared.output_peak.load(Ordering::Relaxed);
        if self.output_peak > peak {
            self.shared.output_peak.store(self.output_peak, Ordering::Relaxed);
        }
        self.output_peak = 0.0;
        // Never wait for the editor here: it's fine to skip a frame.
        if let Ok(mut frame) = self.shared.spectrum.try_lock() {
            let bins = post.bins();
            if frame.post.len() >= bins && frame.pre.len() >= bins {
                frame.pre[..bins].copy_from_slice(pre.averaged());
                frame.post[..bins].copy_from_slice(post.averaged());
                frame.bins = bins;
                frame.bin_hz = post.bin_hz();
                frame.generation = self.shared.generation.fetch_add(1, Ordering::Relaxed) + 1;
            }
        }
    }
}

impl Plugin for EqPlugin {
    const NAME: &'static str = "Open Parametric EQ";
    const VENDOR: &'static str = "hamelatoire";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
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
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        let sample_rate = buffer_config.sample_rate;
        self.shared.sample_rate.store(sample_rate, Ordering::Relaxed);
        self.eq = Some(Equalizer::new(sample_rate));
        let pre = SpectrumAnalyzer::new(sample_rate);
        {
            let mut frame = self.shared.spectrum.lock().unwrap_or_else(|e| e.into_inner());
            frame.pre = vec![spectrum::POWER_FLOOR; pre.max_bins()];
            frame.post = frame.pre.clone();
            frame.bins = 0;
            frame.bin_hz = pre.bin_hz();
        }
        self.pre = Some(pre);
        self.post = Some(SpectrumAnalyzer::new(sample_rate));
        // Jump straight to the saved settings rather than gliding there from flat.
        self.update_bands(0);
        true
    }

    fn reset(&mut self) {
        if let Some(eq) = self.eq.as_mut() {
            eq.reset();
        }
        for analyzer in [self.pre.as_mut(), self.post.as_mut()].into_iter().flatten() {
            analyzer.reset();
        }
        self.output_peak = 0.0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let analyze = self.editor_state.is_open() && self.params.analyzer.value() != AnalyzerMode::Off;
        let mut since_update = CONTROL_BLOCK;

        for mut samples in buffer.iter_samples() {
            if since_update >= CONTROL_BLOCK {
                self.update_bands(CONTROL_BLOCK as u32);
                since_update = 0;
            }
            since_update += 1;
            let gain = util::db_to_gain_fast(self.params.output.smoothed.next());

            let stereo = samples.len() > 1;
            let left = samples.get_mut(0).map_or(0.0, |s| *s);
            let right = if stereo { samples.get_mut(1).map_or(left, |s| *s) } else { left };
            let Some(eq) = self.eq.as_mut() else {
                continue;
            };
            let (out_l, out_r) = eq.process(left, right);
            let (out_l, out_r) = (out_l * gain, out_r * gain);
            if let Some(s) = samples.get_mut(0) {
                *s = out_l;
            }
            if stereo {
                if let Some(s) = samples.get_mut(1) {
                    *s = out_r;
                }
            }

            if analyze {
                self.output_peak = self.output_peak.max(out_l.abs()).max(out_r.abs());
                let pre_measured = self
                    .pre
                    .as_mut()
                    .is_some_and(|a| a.push(0.5 * (left + right), ANALYZER_AVERAGING));
                let _ = self.post.as_mut().map(|a| a.push(0.5 * (out_l + out_r), ANALYZER_AVERAGING));
                if pre_measured {
                    self.publish();
                }
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for EqPlugin {
    const CLAP_ID: &'static str = "com.hamelatoire.parametric-eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("An eight-band parametric equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Filter,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}

impl Vst3Plugin for EqPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"HamelatoirePeqz_";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nice_export_clap!(EqPlugin);
nice_export_vst3!(EqPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_parse_with_or_without_units() {
        assert_eq!(parse_hz("440"), Some(440.0));
        assert_eq!(parse_hz("2.5k"), Some(2500.0));
        assert_eq!(parse_hz(" 1.2 kHz"), Some(1200.0));
        assert_eq!(parse_hz("80 Hz"), Some(80.0));
        assert_eq!(format_hz(1500.0), "1.50 kHz");
    }

    /// Sets a parameter the way a host does.
    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    #[test]
    fn simple_view_flags_hidden_controls_that_shape_the_sound() {
        let params = EqParams::default();
        assert!(params.hidden_changes().is_empty());
        // Band 1 is off by default, so its slope and placement do nothing yet.
        set_plain(&params.bands[0].slope, BandSlope::Db24);
        set_plain(&params.bands[0].placement, BandPlacement::Side);
        assert!(params.hidden_changes().is_empty());
        set_plain(&params.bands[0].enabled, true);
        // A bell has no slope, so only band 3's placement counts.
        set_plain(&params.bands[2].slope, BandSlope::Db48);
        set_plain(&params.bands[2].placement, BandPlacement::Mid);
        assert_eq!(params.hidden_changes(), ["Slope (band 1)", "Placement (bands 1, 3)"]);
        // Controls the simple view shows don't count, nor do the display settings.
        set_plain(&params.bands[3].gain, 6.0);
        set_plain(&params.bands[3].kind, BandType::Notch);
        set_plain(&params.output, -3.0);
        set_plain(&params.analyzer, AnalyzerMode::Off);
        set_plain(&params.range, DisplayRange::Db24);
        assert_eq!(params.hidden_changes().len(), 2);
    }

    #[test]
    fn the_view_is_saved_with_the_session() {
        let params = EqParams::default();
        params.advanced_view.store(true, Ordering::Relaxed);
        let saved = params.serialize_fields();
        let loaded = EqParams::default();
        assert!(!loaded.advanced_view.load(Ordering::Relaxed));
        loaded.deserialize_fields(&saved);
        assert!(loaded.advanced_view.load(Ordering::Relaxed));
    }

    #[test]
    fn band_parameter_ids_are_numbered() {
        let params = EqParams::default();
        let ids: Vec<String> = params.param_map().into_iter().map(|(id, _, _)| id).collect();
        for n in 1..=BANDS {
            for name in ["on", "type", "slope", "freq", "gain", "q", "place"] {
                assert!(ids.contains(&format!("{name}_{n}")), "{name}_{n} missing from {ids:?}");
            }
        }
    }
}
