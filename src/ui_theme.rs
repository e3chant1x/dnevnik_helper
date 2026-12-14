use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub name: &'static str,
    pub bg: Color32,
    pub panel: Color32,
    pub accent: Color32,
}

pub const PALETTES: &[ThemePalette] = &[
    ThemePalette { name: "MADNESS EMERALD", bg: Color32::from_rgb(13, 16, 23), panel: Color32::from_rgb(18, 22, 31), accent: Color32::from_rgb(27, 217, 106) },
    ThemePalette { name: "SCULK DEPTH",     bg: Color32::from_rgb(8, 16, 24),  panel: Color32::from_rgb(14, 28, 40), accent: Color32::from_rgb(50, 230, 245) },
    ThemePalette { name: "CYBER GRID",      bg: Color32::from_rgb(12, 10, 24), panel: Color32::from_rgb(22, 18, 42), accent: Color32::from_rgb(255, 42, 148) },
    ThemePalette { name: "AURORA NIGHT",    bg: Color32::from_rgb(10, 18, 26), panel: Color32::from_rgb(16, 30, 38), accent: Color32::from_rgb(52, 212, 146) },
    ThemePalette { name: "HYPER VELVET",    bg: Color32::from_rgb(10, 8, 16),  panel: Color32::from_rgb(24, 16, 34), accent: Color32::from_rgb(191, 64, 250) },
];

pub fn apply_madness_style(ctx: &egui::Context, pal: ThemePalette) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = pal.bg;
    style.visuals.window_fill = pal.panel;
    style.visuals.extreme_bg_color = Color32::from_rgb(10, 13, 19);

    for w in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(9);
    }

    style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(26, 31, 42);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(36, 44, 58);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(44, 54, 70);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 55);
    style.visuals.selection.stroke = Stroke::new(1.2_f32, pal.accent);
    ctx.set_style(style);
}

pub fn glass_card(ui: &mut egui::Ui, pal: ThemePalette, selected: bool, add_contents: impl FnOnce(&mut egui::Ui)) -> egui::Response {
    let fill = if selected {
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 26)
    } else {
        Color32::from_rgba_unmultiplied(pal.panel.r(), pal.panel.g(), pal.panel.b(), 235)
    };
    let stroke_col = if selected {
        pal.accent
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 20)
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(if selected { 1.5 } else { 1.0_f32 }, stroke_col))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, add_contents)
        .response
}

pub fn accent_button(ui: &mut egui::Ui, label: &str, ac: Color32, min_w: f32) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(13.5)
            .strong()
            .color(Color32::from_rgb(12, 16, 20)),
    )
    .fill(ac)
    .corner_radius(CornerRadius::same(10))
    .min_size(Vec2::new(min_w, 32.0));
    ui.add(btn)
}

pub fn nav_pill(ui: &mut egui::Ui, label: &str, active: bool, ac: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(175.0, 30.0), egui::Sense::click());
    if active {
        ui.painter().rect_filled(rect, 8.0, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 38));
        ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 155)), StrokeKind::Inside);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14));
    }
    let col = if active { ac } else { Color32::from_rgb(205, 215, 230) };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.5), col);
    resp.clicked()
}

pub fn subject_badge(ui: &mut egui::Ui, subject: &str, ac: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 8.0, Color32::from_rgb(30, 37, 50));
    ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 90)), StrokeKind::Inside);
    let ch = subject.chars().next().unwrap_or('?').to_uppercase().to_string();
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ch, egui::FontId::proportional(14.5), ac);
}
