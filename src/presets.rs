//! The factory presets (ADR 0011).
//!
//! A preset is a list of parameter values by ID, in plain units: switches 0 or 1, choices by
//! their index, frequencies in Hz and gains in dB. Each band's IDs end in its number, `freq_1`
//! … `freq_8`. Any parameter a preset leaves out goes back to its default, so a band it doesn't
//! mention is the default band with 0 dB of gain, and applying a preset always lands on the
//! same curve. The editor applies them through the host like any other knob move, so they're
//! undoable and automatable, and it shows a preset's name for as long as every parameter still
//! matches it.
//!
//! The choice indices, in the order the enums list them:
//! - type: 0 bell, 1 low shelf, 2 high shelf, 3 low cut, 4 high cut, 5 notch, 6 band-pass
//! - slope: 0 6 dB/oct, 1 12, 2 24, 3 48
//! - place: 0 stereo, 1 mid, 2 side, 3 left, 4 right
//!
//! Band 1 is a low cut and band 8 a high cut by default, both off.

use nice_plug::context::gui::GuiContext;
use nice_plug::prelude::*;

pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub const PRESETS: [Preset; 8] = [
    Preset {
        name: "Clean Up",
        description: "A first pass for most tracks: cuts rumble below 80 Hz and a little low-mid mud. \
                      Gentle starting point; tune the frequencies to the source",
        values: &[
            ("on_1", 1.0), ("freq_1", 80.0), ("slope_1", 2.0),
            ("freq_3", 280.0), ("gain_3", -2.0), ("q_3", 1.0),
        ],
    },
    Preset {
        name: "Vocal Presence",
        description: "Clears the low end and boxiness, then lifts presence and air for a voice that sits \
                      forward. Moderate moves; sweep the bells to suit the singer",
        values: &[
            ("on_1", 1.0), ("freq_1", 90.0), ("slope_1", 1.0),
            ("freq_3", 300.0), ("gain_3", -2.5), ("q_3", 1.2),
            ("freq_5", 800.0), ("gain_5", -1.0), ("q_5", 1.5),
            ("freq_6", 3_000.0), ("gain_6", 2.5), ("q_6", 1.0),
            ("freq_7", 10_000.0), ("gain_7", 2.0),
        ],
    },
    Preset {
        name: "Kick Punch",
        description: "More low thump, less cardboard around 350 Hz and a little beater click. \
                      Find the kick's own fundamental and move the low bell onto it",
        values: &[
            ("on_1", 1.0), ("freq_1", 30.0), ("slope_1", 2.0),
            ("type_2", 0.0), ("freq_2", 60.0), ("gain_2", 3.0), ("q_2", 1.4),
            ("freq_3", 350.0), ("gain_3", -3.0), ("q_3", 1.5),
            ("freq_6", 4_000.0), ("gain_6", 2.5), ("q_6", 1.2),
        ],
    },
    Preset {
        name: "Bass Clarity",
        description: "Tightens the sub, trims the muddy 250 Hz region and brings up the growl so the bass \
                      reads on small speakers. Adjust to the instrument and the mix",
        values: &[
            ("on_1", 1.0), ("freq_1", 35.0), ("slope_1", 2.0),
            ("gain_2", 1.5),
            ("freq_3", 250.0), ("gain_3", -2.0), ("q_3", 1.0),
            ("freq_5", 800.0), ("gain_5", 2.0), ("q_5", 1.2),
            ("on_8", 1.0), ("freq_8", 8_000.0),
        ],
    },
    Preset {
        name: "Acoustic Sparkle",
        description: "Takes boom out of an acoustic guitar and adds shimmer on top. A starting point: \
                      how much body to cut depends on the instrument and the mic",
        values: &[
            ("on_1", 1.0), ("freq_1", 100.0), ("slope_1", 1.0),
            ("freq_3", 200.0), ("gain_3", -2.0), ("q_3", 1.0),
            ("freq_6", 5_000.0), ("gain_6", 1.5), ("q_6", 0.8),
            ("freq_7", 12_000.0), ("gain_7", 3.0),
        ],
    },
    Preset {
        name: "Telephone",
        description: "A narrow band from 400 Hz to 3.2 kHz with a nasal mid bump, for a phone or \
                      small-speaker effect. Raise the output if it gets too quiet",
        values: &[
            ("on_1", 1.0), ("freq_1", 400.0), ("slope_1", 2.0),
            ("freq_5", 1_500.0), ("gain_5", 4.0), ("q_5", 1.0),
            ("on_8", 1.0), ("freq_8", 3_200.0), ("slope_8", 2.0),
        ],
    },
    Preset {
        name: "Master Air",
        description: "Subtle mix-bus polish: a gentle sub cut, a touch less low-mid and a soft high-shelf \
                      lift. Small moves on purpose; listen before adding more",
        values: &[
            ("on_1", 1.0), ("freq_1", 25.0), ("slope_1", 1.0),
            ("freq_3", 300.0), ("gain_3", -0.8), ("q_3", 0.8),
            ("freq_7", 12_000.0), ("gain_7", 1.5),
        ],
    },
    Preset {
        name: "Mono Lows, Wide Top",
        description: "Mid/side: removes the side signal below 120 Hz so the low end stays centred, and \
                      lifts the side's highs for width. Check the mix in mono afterwards",
        values: &[
            ("on_1", 1.0), ("freq_1", 120.0), ("slope_1", 1.0), ("place_1", 2.0),
            ("freq_7", 8_000.0), ("gain_7", 2.0), ("place_7", 2.0),
        ],
    },
];

/// The parameters a preset doesn't set itself: the output gain and the display settings, which
/// stay where the user put them.
pub const KEPT: [&str; 3] = ["output", "analyzer", "range"];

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eq::{Equalizer, BANDS};
    use crate::EqParams;

    fn set_plain<P: Param>(param: &P, value: P::Plain) {
        // SAFETY: the parameter outlives the call, and nothing else reads it meanwhile.
        unsafe { param.as_ptr()._internal_set_normalized_value(param.preview_normalized(value)) };
    }

    fn load(params: &EqParams, preset: &Preset) {
        for (id, ptr, _) in params.param_map() {
            unsafe {
                if let Some(t) = preset.target(&id, ptr) {
                    ptr._internal_set_normalized_value(t);
                }
            }
        }
    }

    #[test]
    fn nan_free_through_every_preset() {
        for preset in &PRESETS {
            let params = EqParams::default();
            load(&params, preset);
            let mut eq = Equalizer::new(48_000.0);
            for (i, band) in params.bands.iter().enumerate().take(BANDS) {
                eq.set_band(i, band.settings(), band.enabled.value(), band.placement.value().placement());
            }
            let mut heard = false;
            for n in 0..48_000 {
                let t = n as f32 / 48_000.0;
                let l = 0.5 * (std::f32::consts::TAU * 110.0 * t).sin() + 0.3 * (std::f32::consts::TAU * 2_500.0 * t).sin();
                let r = 0.5 * (std::f32::consts::TAU * 1_000.0 * t).sin() + 0.2 * (std::f32::consts::TAU * 70.0 * t).sin();
                let (a, b) = eq.process(l, r);
                assert!(a.is_finite() && b.is_finite() && a.abs() < 10.0 && b.abs() < 10.0, "{}", preset.name);
                heard |= a != 0.0 || b != 0.0;
            }
            assert!(heard, "{} is silent", preset.name);
        }
    }

    #[test]
    fn presets_name_real_parameters_in_range() {
        let params = EqParams::default();
        let map = params.param_map();
        let mut names: Vec<_> = PRESETS.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESETS.len(), "preset names must be unique");
        for preset in &PRESETS {
            for &(id, plain) in preset.values {
                assert!(!KEPT.contains(&id), "{}: sets kept parameter {id}", preset.name);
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
        let params = EqParams::default();
        assert!(current(&params).is_none());
        for preset in &PRESETS {
            load(&params, preset);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
            // The global controls don't count.
            set_plain(&params.output, -3.0);
            assert_eq!(current(&params).map(|p| p.name), Some(preset.name));
        }
        set_plain(&params.bands[3].gain, 5.0);
        assert!(current(&params).is_none());
    }
}
