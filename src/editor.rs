use crate::display::{self, Smoother};
use crate::eq::BANDS;
use crate::filter::{design, response_db_at_w, warp};
use crate::presets::{current, KEPT, PRESETS};
use crate::user_presets::{Factory, PresetMenu};
use crate::{
    AnalyzerMode, BandParams, BandPlacement, BandSlope, BandType, EqParams, EqPlugin, Shared,
    MAX_FREQ, MAX_GAIN, MIN_FREQ,
};
use egui::{
    self, Align2, Color32, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, UiBuilder,
    Vec2,
};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(38, 46, 57);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const ACCENT: Color32 = Color32::from_rgb(72, 176, 235);
const CURVE: Color32 = Color32::from_rgb(255, 214, 120);
const PRE: Color32 = Color32::from_rgb(110, 120, 135);
/// The simple view's warning about hidden settings.
const WARNING: Color32 = Color32::from_rgb(240, 130, 70);

/// One colour per band.
const BAND_COLORS: [Color32; BANDS] = [
    Color32::from_rgb(236, 94, 94),
    Color32::from_rgb(240, 150, 70),
    Color32::from_rgb(230, 205, 80),
    Color32::from_rgb(120, 205, 100),
    Color32::from_rgb(70, 200, 180),
    Color32::from_rgb(80, 160, 240),
    Color32::from_rgb(150, 120, 240),
    Color32::from_rgb(225, 105, 200),
];

/// The analyzer's scale: 0 dBFS at the top of the graph, this at the bottom.
const SPECTRUM_FLOOR_DB: f32 = -96.0;
/// The analyzer's tilt, so pink noise looks flat.
const SPECTRUM_SLOPE: f32 = 4.5;
const SPECTRUM_SMOOTHING: f32 = 1.0 / 6.0;
const NODE_RADIUS: f32 = 9.0;
/// The band strip's height in each view. The simple view's strip has three fewer rows, so
/// the graph gets the height it gives up.
const STRIP_HEIGHT: f32 = 168.0;
const SIMPLE_STRIP_HEIGHT: f32 = 116.0;

/// The window's size when it first opens.
const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1040.0, 620.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(940.0, 520.0);

pub type Editor = EguiEditor<EqEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<EqParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new()
            .with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        EqEditor {
            presets: PresetMenu::new(EqPlugin::NAME, EqPlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            state: State::default(),
        },
    )
}

/// What the display remembers between frames.
#[derive(Default)]
struct State {
    smoother: Smoother,
    pre: Vec<f32>,
    post: Vec<f32>,
    bin_hz: f32,
    generation: u64,

    /// One frequency per pixel column, its prewarped value, and the curves there in dB.
    freqs: Vec<f32>,
    warped: Vec<f64>,
    warped_rate: f32,
    bands: [Vec<f32>; BANDS],
    total: Vec<f32>,
    pre_curve: Vec<f32>,
    post_curve: Vec<f32>,

    selected: Option<usize>,
    dragging: Option<usize>,
    /// Shown in dB, falling slowly.
    output_db: f32,
}

impl State {
    fn take_frame(&mut self, shared: &Shared) {
        let Ok(frame) = shared.spectrum.lock() else {
            return;
        };
        if frame.generation == self.generation || frame.bins == 0 {
            return;
        }
        self.generation = frame.generation;
        self.bin_hz = frame.bin_hz;
        self.pre.clear();
        self.pre.extend_from_slice(&frame.pre[..frame.bins]);
        self.post.clear();
        self.post.extend_from_slice(&frame.post[..frame.bins]);
    }
}

pub struct EqEditor {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    state: State,
    /// The preset menu, with the user presets (ADR 0016).
    presets: PresetMenu,
}

impl NiceEguiApp for EqEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
        self.state.dragging = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.as_ref() else {
            return;
        };
        let setter = &gui.param_setter();
        let (params, shared, state, presets) = (&*self.params, &*self.shared, &mut self.state, &mut self.presets);
        let advanced = params.advanced_view.load(Ordering::Relaxed);
        let strip_height = if advanced { STRIP_HEIGHT } else { SIMPLE_STRIP_HEIGHT };

        // The analyzer moves all the time, so draw every frame.
        ui.ctx().request_repaint();
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        state.take_frame(shared);
        let peak = util::gain_to_db(shared.output_peak.swap(0.0, Ordering::Relaxed)).max(-80.0);
        state.output_db = peak.max(state.output_db - 24.0 * dt);

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    top_bar(ui, gui, setter, params, state, presets);
                    ui.add_space(8.0);
                    let full = ui.available_rect_before_wrap();
                    let graph_rect = Rect::from_min_max(
                        full.min,
                        Pos2::new(full.right(), full.bottom() - strip_height - 8.0),
                    );
                    let strip_rect =
                        Rect::from_min_max(Pos2::new(full.left(), graph_rect.bottom() + 8.0), full.max);
                    graph(ui, graph_rect, setter, params, shared, state);
                    band_strip(ui, strip_rect, setter, params, state, advanced);
                    if !advanced {
                        hidden_warning(ui, plot_area(graph_rect), params);
                    }
                    ui.allocate_rect(full, Sense::hover());
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn combo<E: Enum + PartialEq + Copy + 'static>(
    ui: &mut egui::Ui,
    setter: &ParamSetter,
    param: &EnumParam<E>,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
) {
    let current = param.value();
    egui::ComboBox::from_id_salt(egui::Id::unique(id))
        .selected_text(E::variants()[current.to_index()])
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (i, name) in E::variants().iter().enumerate() {
                let option = E::from_index(i);
                if ui.selectable_label(option == current, *name).clicked() {
                    set(setter, param, option);
                }
            }
        });
}

fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    setter: &ParamSetter,
    params: &EqParams,
    state: &mut State,
    presets: &mut PresetMenu,
) {
    let advanced = params.advanced_view.load(Ordering::Relaxed);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("OPEN PARAMETRIC EQ")
                .size(17.0)
                .strong()
                .color(Color32::from_gray(225)),
        );
        ui.add_space(12.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The curve, each band's type, frequency, gain and Q, and the output. The hidden controls keep working as set"),
            ("ADVANCED", true, "Every control: also each band's slope and stereo placement, and the analyzer and graph range"),
        ] {
            if ui.add_sized([74.0, 22.0], egui::Button::selectable(advanced == value, text)).on_hover_text(hover).clicked() {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.add_space(12.0);
        ui.label(RichText::new("Preset").color(LABEL));
        let selected = current(params);
        let factory: Vec<Factory> = PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected_index = selected.and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected_index).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (meter, _) = ui.allocate_exact_size(Vec2::new(70.0, 22.0), Sense::hover());
            let text = if state.output_db <= -79.9 {
                "-inf".to_owned()
            } else {
                format!("{:.1}", state.output_db)
            };
            let color = if state.output_db > -0.1 { Color32::from_rgb(255, 90, 80) } else { LABEL };
            ui.painter().rect_filled(meter, 4.0, PANEL);
            ui.painter().text(meter.center(), Align2::CENTER_CENTER, text, FontId::monospace(13.0), color);
            let (field, _) = ui.allocate_exact_size(Vec2::new(150.0, 24.0), Sense::hover());
            drag_field(ui, setter, &params.output, "Output", field, ACCENT);
        });
    });
    // The display settings only change what's drawn, so they wait in the advanced view, on a
    // row of their own: the header has no room left for them.
    if advanced {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Analyzer").color(LABEL));
            combo(ui, setter, &params.analyzer, "analyzer", 95.0);
            ui.add_space(12.0);
            ui.label(RichText::new("Range").color(LABEL));
            combo(ui, setter, &params.range, "range", 70.0);
        });
    }
}

/// In the simple view, names the hidden controls that are shaping the sound, in the graph's
/// top-left corner. Clicking it opens the advanced view.
fn hidden_warning(ui: &mut egui::Ui, plot: Rect, params: &EqParams) {
    let hidden = params.hidden_changes();
    if hidden.is_empty() {
        return;
    }
    let area = Rect::from_min_size(plot.min + Vec2::new(8.0, 6.0), Vec2::new(plot.width() - 220.0, 18.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(area));
    let ui = &mut child;
    let text = format!("Also set in Advanced: {}", hidden.join(", "));
    let label = egui::Label::new(RichText::new(text).size(11.0).color(WARNING)).truncate().sense(Sense::click());
    if ui
        .add(label)
        .on_hover_text("These controls are hidden here but still shape the sound. Click to show them")
        .clicked()
    {
        params.advanced_view.store(true, Ordering::Relaxed);
    }
}

/// A value you drag up or right to raise (hold Shift for fine steps) and double-click to
/// reset.
fn drag_field(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, rect: Rect, color: Color32) {
    let id = egui::Id::unique(("field", param.name()));
    let response = ui.interact(rect, id, Sense::click_and_drag());
    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        ui.data_mut(|d| d.insert_temp(id, param.unmodulated_normalized_value()));
    } else if response.dragged() {
        let fine = ui.input(|i| i.modifiers.shift);
        let d = response.drag_delta();
        let delta = (d.x - d.y) / if fine { 1500.0 } else { 300.0 };
        let normalized = ui.data_mut(|data| {
            let value = data.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    let painter = ui.painter();
    let hovered = response.hovered() || response.dragged();
    painter.rect_filled(rect, 4.0, if hovered { Color32::from_gray(48) } else { Color32::from_gray(36) });
    let fill = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - 2.0),
        Pos2::new(rect.left() + rect.width() * param.unmodulated_normalized_value(), rect.bottom()),
    );
    painter.rect_filled(fill, 1.0, color.gamma_multiply(0.8));
    painter.text(
        Pos2::new(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.0),
        LABEL,
    );
    painter.text(
        Pos2::new(rect.right() - 6.0, rect.center().y),
        Align2::RIGHT_CENTER,
        param.to_string(),
        FontId::proportional(13.0),
        Color32::from_gray(225),
    );
}

fn plot_area(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + Vec2::new(44.0, 8.0), rect.max - Vec2::new(40.0, 22.0))
}

fn x_of(plot: Rect, freq: f32) -> f32 {
    plot.left() + display::position_of(freq) * plot.width()
}

fn freq_of(plot: Rect, x: f32) -> f32 {
    display::freq_at(((x - plot.left()) / plot.width()).clamp(0.0, 1.0)).clamp(MIN_FREQ, MAX_FREQ)
}

/// The EQ's scale: `range` dB at the top, -`range` at the bottom.
fn y_of(plot: Rect, db: f32, range: f32) -> f32 {
    let t = (0.5 - db / (2.0 * range)).clamp(-0.02, 1.02);
    plot.top() + t * plot.height()
}

fn db_of(plot: Rect, y: f32, range: f32) -> f32 {
    (0.5 - (y - plot.top()) / plot.height()) * 2.0 * range
}

fn spectrum_y(plot: Rect, db: f32) -> f32 {
    let t = (db / SPECTRUM_FLOOR_DB).clamp(0.0, 1.0);
    plot.top() + t * plot.height()
}

/// Where a band's handle sits: at its gain for bells and shelves, otherwise on the 0 dB line.
fn node_pos(plot: Rect, band: &BandParams, range: f32) -> Pos2 {
    let kind = band.kind.value().filter();
    let db = if kind.has_gain() { band.gain.value() } else { 0.0 };
    Pos2::new(x_of(plot, band.freq.value()), y_of(plot, db, range))
}

fn grid(painter: &egui::Painter, rect: Rect, plot: Rect, range: f32) {
    for decade in [10.0, 100.0, 1000.0, 10_000.0] {
        for m in 1..10 {
            let freq = decade * m as f32;
            if !(display::MIN_HZ..=display::MAX_HZ).contains(&freq) {
                continue;
            }
            let x = x_of(plot, freq);
            let major = m == 1;
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(1.0_f32, if major { GRID.gamma_multiply(1.6) } else { GRID }),
            );
            if matches!(m, 1 | 2 | 5) {
                let text = if freq >= 1000.0 { format!("{}k", freq / 1000.0) } else { format!("{freq}") };
                painter.text(
                    Pos2::new(x, rect.bottom() - 4.0),
                    Align2::CENTER_BOTTOM,
                    text,
                    FontId::proportional(12.0),
                    LABEL,
                );
            }
        }
    }
    let step = match range as i32 {
        6 => 2,
        12 => 3,
        _ => 6,
    };
    let mut db = -(range as i32);
    while db <= range as i32 {
        let y = y_of(plot, db as f32, range);
        let stroke = if db == 0 { Stroke::new(1.0_f32, GRID.gamma_multiply(2.0)) } else { Stroke::new(1.0_f32, GRID) };
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], stroke);
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{db:+}"),
            FontId::proportional(12.0),
            LABEL,
        );
        db += step;
    }
    // The analyzer's own scale, on the right.
    for db in [-12.0, -24.0, -48.0, -72.0] {
        painter.text(
            Pos2::new(plot.right() + 6.0, spectrum_y(plot, db)),
            Align2::LEFT_CENTER,
            format!("{db}"),
            FontId::proportional(11.0),
            LABEL.gamma_multiply(0.7),
        );
    }
}

/// A filled area under `points`, fading toward the bottom.
fn fill_under(painter: &egui::Painter, points: &[Pos2], bottom: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in points {
        mesh.colored_vertex(*p, color);
        mesh.colored_vertex(Pos2::new(p.x, bottom), color.gamma_multiply(0.15));
    }
    for i in 0..points.len() as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));
}

/// A filled area between `points` and the horizontal line at `zero`.
fn fill_to(painter: &egui::Painter, points: &[Pos2], zero: f32, color: Color32) {
    if points.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for p in points {
        mesh.colored_vertex(*p, color);
        mesh.colored_vertex(Pos2::new(p.x, zero), color);
    }
    for i in 0..points.len() as u32 - 1 {
        let (a, b) = (2 * i, 2 * i + 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn update_curves(state: &mut State, params: &EqParams, sample_rate: f32, columns: usize) {
    if state.freqs.len() != columns || state.warped_rate != sample_rate {
        state.freqs = (0..columns).map(|i| display::freq_at(i as f32 / (columns - 1) as f32)).collect();
        state.warped = state.freqs.iter().map(|&f| warp(f, sample_rate)).collect();
        state.warped_rate = sample_rate;
    }
    state.total.clear();
    state.total.resize(columns, 0.0);
    for (band, curve) in params.bands.iter().zip(&mut state.bands) {
        curve.clear();
        let stages = design(&band.settings(), sample_rate);
        curve.extend(state.warped.iter().map(|&w| response_db_at_w(&stages, w)));
        if band.enabled.value() {
            for (total, db) in state.total.iter_mut().zip(curve.iter()) {
                *total += db;
            }
        }
    }
}

fn graph(
    ui: &mut egui::Ui,
    rect: Rect,
    setter: &ParamSetter,
    params: &EqParams,
    shared: &Shared,
    state: &mut State,
) {
    let plot = plot_area(rect);
    let response = ui.interact(plot, egui::Id::unique("graph"), Sense::click_and_drag());
    let range = params.range.value().db();
    let pointer = ui.ctx().pointer_latest_pos();

    // Which band the pointer is over, nearest first.
    let hovered = pointer.and_then(|p| {
        params
            .bands
            .iter()
            .enumerate()
            .map(|(i, band)| (i, node_pos(plot, band, range).distance(p)))
            .filter(|&(_, d)| d <= NODE_RADIUS + 4.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    });

    if response.drag_started() {
        if let Some(i) = hovered {
            state.dragging = Some(i);
            state.selected = Some(i);
            let band = &params.bands[i];
            setter.begin_set_parameter(&band.freq);
            setter.begin_set_parameter(&band.gain);
        }
    }
    if let (Some(i), Some(p)) = (state.dragging, pointer) {
        let band = &params.bands[i];
        if response.dragged() {
            setter.set_parameter(&band.freq, freq_of(plot, p.x));
            if band.kind.value().filter().has_gain() {
                let db = db_of(plot, p.y, range).clamp(-MAX_GAIN, MAX_GAIN);
                setter.set_parameter(&band.gain, (db * 10.0).round() / 10.0);
            }
        }
    }
    if response.drag_stopped() {
        if let Some(i) = state.dragging.take() {
            let band = &params.bands[i];
            setter.end_set_parameter(&band.freq);
            setter.end_set_parameter(&band.gain);
        }
    }
    if response.clicked() {
        state.selected = hovered;
    }
    if response.double_clicked() {
        match hovered {
            // Double-click a handle to switch its band on or off.
            Some(i) => {
                let band = &params.bands[i];
                set(setter, &band.enabled, !band.enabled.value());
            }
            // Double-click elsewhere to add a bell there, from the first band that's off.
            None => {
                if let (Some(i), Some(p)) = (params.bands.iter().position(|b| !b.enabled.value()), pointer) {
                    let band = &params.bands[i];
                    set(setter, &band.kind, BandType::Bell);
                    set(setter, &band.freq, freq_of(plot, p.x));
                    set(setter, &band.gain, db_of(plot, p.y, range).clamp(-MAX_GAIN, MAX_GAIN));
                    set(setter, &band.enabled, true);
                    state.selected = Some(i);
                }
            }
        }
    }
    // Scroll over a handle, or anywhere while a band is selected, to change its Q.
    let scroll = ui.input(|i| i.smooth_scroll_delta().y);
    if scroll != 0.0 && response.hovered() {
        if let Some(i) = hovered.or(state.selected) {
            let q = &params.bands[i].q;
            let normalized = (q.unmodulated_normalized_value() + scroll / 600.0).clamp(0.0, 1.0);
            setter.begin_set_parameter(q);
            setter.set_parameter_normalized(q, normalized);
            setter.end_set_parameter(q);
        }
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, PANEL);
    painter.rect_filled(plot, 0.0, GRAPH);
    grid(&painter, rect, plot, range);
    let painter = ui.painter_at(plot);

    let columns = plot.width().max(2.0) as usize;
    let x_at = |i: usize| plot.left() + i as f32 / (columns - 1) as f32 * plot.width();
    let sample_rate = shared.sample_rate.load(Ordering::Relaxed);
    update_curves(state, params, sample_rate, columns);

    // The analyzer, behind the curves.
    let mode = params.analyzer.value();
    if mode != AnalyzerMode::Off && !state.post.is_empty() {
        if mode == AnalyzerMode::PrePost {
            state.smoother.curve(&state.pre, state.bin_hz, &state.freqs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, &mut state.pre_curve);
            let points: Vec<Pos2> = state.pre_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
            fill_under(&painter, &points, plot.bottom(), PRE.gamma_multiply(0.35));
        }
        state.smoother.curve(&state.post, state.bin_hz, &state.freqs, SPECTRUM_SMOOTHING, SPECTRUM_SLOPE, &mut state.post_curve);
        let points: Vec<Pos2> = state.post_curve.iter().enumerate().map(|(i, &db)| Pos2::new(x_at(i), spectrum_y(plot, db))).collect();
        fill_under(&painter, &points, plot.bottom(), ACCENT.gamma_multiply(0.22));
        painter.add(Shape::line(points, Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.7))));
    }

    // The highlighted band's own curve, filled to 0 dB.
    let zero = y_of(plot, 0.0, range);
    let focus = state.dragging.or(hovered).or(state.selected);
    for (i, band) in params.bands.iter().enumerate() {
        if !band.enabled.value() {
            continue;
        }
        let points: Vec<Pos2> = state.bands[i].iter().enumerate().map(|(c, &db)| Pos2::new(x_at(c), y_of(plot, db, range))).collect();
        let color = BAND_COLORS[i];
        if focus == Some(i) {
            fill_to(&painter, &points, zero, color.gamma_multiply(0.18));
            painter.add(Shape::line(points, Stroke::new(1.5_f32, color)));
        } else {
            painter.add(Shape::line(points, Stroke::new(1.0_f32, color.gamma_multiply(0.35))));
        }
    }

    // The sum of all bands.
    let points: Vec<Pos2> = state.total.iter().enumerate().map(|(c, &db)| Pos2::new(x_at(c), y_of(plot, db, range))).collect();
    painter.add(Shape::line(points, Stroke::new(2.5_f32, CURVE)));

    // The handles.
    for (i, band) in params.bands.iter().enumerate() {
        let pos = node_pos(plot, band, range);
        let color = BAND_COLORS[i];
        let on = band.enabled.value();
        let hot = focus == Some(i);
        let radius = if hot { NODE_RADIUS + 2.0 } else { NODE_RADIUS };
        if on {
            painter.circle_filled(pos, radius, color.gamma_multiply(if hot { 1.0 } else { 0.85 }));
        } else {
            painter.circle_filled(pos, radius, GRAPH);
            painter.circle_stroke(pos, radius, Stroke::new(1.5_f32, color.gamma_multiply(0.5)));
        }
        if hot {
            painter.circle_stroke(pos, radius + 2.0, Stroke::new(1.5_f32, Color32::WHITE));
        }
        let text_color = if on { Color32::from_gray(15) } else { color.gamma_multiply(0.7) };
        painter.text(pos, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(12.0), text_color);
        let tag = match band.placement.value() {
            BandPlacement::Stereo => None,
            BandPlacement::Mid => Some("M"),
            BandPlacement::Side => Some("S"),
            BandPlacement::Left => Some("L"),
            BandPlacement::Right => Some("R"),
        };
        if let Some(tag) = tag {
            painter.text(pos + Vec2::new(radius + 2.0, -radius), Align2::LEFT_BOTTOM, tag, FontId::proportional(11.0), color);
        }
    }

    // What the focused band is set to.
    if let Some(i) = state.dragging.or(hovered) {
        let band = &params.bands[i];
        let pos = node_pos(plot, band, range);
        let kind = band.kind.value();
        let mut text = format!("{}  {}", BandType::variants()[kind.to_index()], band.freq);
        if kind.filter().has_gain() {
            text += &format!("  {}", band.gain);
        }
        if kind.filter().has_slope() {
            text += &format!("  {}", BandSlope::variants()[band.slope.value().to_index()]);
        }
        text += &format!("  Q {}", band.q);
        let below = pos.y < plot.top() + 40.0;
        let anchor = Pos2::new(pos.x.clamp(plot.left() + 120.0, plot.right() - 120.0), pos.y + if below { 18.0 } else { -18.0 });
        let galley_rect = painter.text(
            anchor,
            if below { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM },
            text.clone(),
            FontId::monospace(12.0),
            Color32::WHITE,
        );
        painter.rect_filled(galley_rect.expand(4.0), 4.0, Color32::from_black_alpha(190));
        painter.text(
            anchor,
            if below { Align2::CENTER_TOP } else { Align2::CENTER_BOTTOM },
            text,
            FontId::monospace(12.0),
            Color32::WHITE,
        );
    } else if let Some(p) = pointer.filter(|p| plot.contains(*p)) {
        let freq = freq_of(plot, p.x);
        let hz = if freq >= 1000.0 { format!("{:.2} kHz", freq / 1000.0) } else { format!("{freq:.0} Hz") };
        painter.text(
            Pos2::new(plot.right() - 8.0, plot.top() + 6.0),
            Align2::RIGHT_TOP,
            format!("{hz}  {}", display::note_name(freq)),
            FontId::monospace(12.0),
            LABEL,
        );
    }
}

/// One column per band. The simple view has the number and type on the first row, then
/// frequency, gain and Q. The advanced view puts the placement beside the number and gives
/// the type and slope a row each.
fn band_strip(ui: &mut egui::Ui, rect: Rect, setter: &ParamSetter, params: &EqParams, state: &mut State, advanced: bool) {
    ui.painter().rect_filled(rect, 6.0, PANEL);
    let cell = rect.width() / BANDS as f32;
    for (i, band) in params.bands.iter().enumerate() {
        let column = Rect::from_min_size(
            Pos2::new(rect.left() + cell * i as f32 + 5.0, rect.top() + 6.0),
            Vec2::new(cell - 10.0, rect.height() - 12.0),
        );
        let color = BAND_COLORS[i];
        let selected = state.selected == Some(i);
        if selected {
            ui.painter().rect_stroke(column.expand(2.0), 5.0, Stroke::new(1.0_f32, color.gamma_multiply(0.6)), egui::StrokeKind::Outside);
        }
        let on = band.enabled.value();
        let row = 22.0;
        let gap = 4.0;
        let at = |n: usize| Rect::from_min_size(Pos2::new(column.left(), column.top() + n as f32 * (row + gap)), Vec2::new(column.width(), row));

        // The band's number, which switches it on and off.
        let head = at(0);
        let toggle = Rect::from_min_size(head.min, Vec2::new(28.0, row));
        let response = ui.interact(toggle, egui::Id::unique(("toggle", i)), Sense::click());
        if response.clicked() {
            set(setter, &band.enabled, !on);
            state.selected = Some(i);
        }
        let painter = ui.painter();
        painter.rect_filled(toggle, 4.0, if on { color } else { Color32::from_gray(40) });
        painter.text(
            toggle.center(),
            Align2::CENTER_CENTER,
            format!("{}", i + 1),
            FontId::proportional(13.0),
            if on { Color32::from_gray(15) } else { color },
        );

        let combo_width = column.width() - 34.0;
        let beside = Rect::from_min_size(head.min + Vec2::new(34.0, 0.0), Vec2::new(combo_width, row));
        let tint = if on { color } else { Color32::from_gray(90) };
        if !advanced {
            ui.scope_builder(UiBuilder::new().max_rect(beside), |ui| {
                combo(ui, setter, &band.kind, ("type", i), combo_width - 8.0);
            });
            values(ui, setter, band, tint, [at(1), at(2), at(3)]);
            continue;
        }

        // The number and placement share the first row, the type and slope get a row each.
        ui.scope_builder(UiBuilder::new().max_rect(beside), |ui| {
            combo(ui, setter, &band.placement, ("place", i), combo_width - 8.0);
        });
        ui.scope_builder(UiBuilder::new().max_rect(at(1)), |ui| {
            combo(ui, setter, &band.kind, ("type", i), column.width() - 8.0);
        });
        ui.scope_builder(UiBuilder::new().max_rect(at(2)), |ui| {
            if band.kind.value().filter().has_slope() {
                combo(ui, setter, &band.slope, ("slope", i), column.width() - 8.0);
            } else {
                ui.add_enabled_ui(false, |ui| {
                    egui::ComboBox::from_id_salt(egui::Id::unique(("slope-off", i)))
                        .selected_text("—")
                        .width(column.width() - 8.0)
                        .show_ui(ui, |_| {});
                });
            }
        });
        values(ui, setter, band, tint, [at(3), at(4), at(5)]);
    }
}

/// A band's frequency, gain (blank for types without one) and Q.
fn values(ui: &mut egui::Ui, setter: &ParamSetter, band: &BandParams, tint: Color32, rows: [Rect; 3]) {
    drag_field(ui, setter, &band.freq, "Freq", rows[0], tint);
    if band.kind.value().filter().has_gain() {
        drag_field(ui, setter, &band.gain, "Gain", rows[1], tint);
    } else {
        ui.painter().rect_filled(rows[1], 4.0, Color32::from_gray(30));
    }
    drag_field(ui, setter, &band.q, "Q", rows[2], tint);
}
