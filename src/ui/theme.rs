use egui::{Color32, Ui, Vec2};

/// Adaptive color palette that provides ultra-high contrast in both Dark (Night) and Light (Day) modes.
pub struct ThemePalette {
    pub dark: bool,
    pub accent: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub positive: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub ais_cyan: Color32,
    pub nmea0183_teal: Color32,
    pub card_fill: Color32,
}

impl ThemePalette {
    pub fn from_ui(ui: &Ui) -> Self {
        Self::for_dark(ui.visuals().dark_mode)
    }

    pub fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                accent: Color32::from_rgb(80, 225, 255),
                text_primary: Color32::from_rgb(255, 255, 255),
                text_secondary: Color32::from_rgb(235, 245, 255),
                text_muted: Color32::from_rgb(200, 220, 245),
                positive: Color32::from_rgb(45, 255, 130),
                warning: Color32::from_rgb(255, 215, 40),
                danger: Color32::from_rgb(255, 75, 75),
                ais_cyan: Color32::from_rgb(70, 245, 255),
                nmea0183_teal: Color32::from_rgb(100, 255, 205),
                card_fill: Color32::from_rgb(12, 18, 28),
            }
        } else {
            Self {
                dark: false,
                accent: Color32::from_rgb(0, 72, 145),
                text_primary: Color32::from_rgb(0, 0, 0),
                text_secondary: Color32::from_rgb(10, 15, 28),
                text_muted: Color32::from_rgb(25, 35, 52),
                positive: Color32::from_rgb(0, 105, 35),
                warning: Color32::from_rgb(150, 55, 0),
                danger: Color32::from_rgb(180, 0, 10),
                ais_cyan: Color32::from_rgb(0, 88, 118),
                nmea0183_teal: Color32::from_rgb(0, 96, 80),
                card_fill: Color32::from_rgb(255, 255, 255),
            }
        }
    }
}

/// Manages global egui themes (Night/Day) and UI density (Desktop vs Touch Mode).
pub struct StudioTheme;

impl StudioTheme {
    pub fn configure(ctx: &egui::Context) {
        ctx.set_theme(egui::ThemePreference::System);
        ctx.set_visuals_of(egui::Theme::Dark, Self::build_dark_visuals());
        ctx.set_visuals_of(egui::Theme::Light, Self::build_light_visuals());
    }

    pub fn apply_density(ctx: &egui::Context, touch_mode: bool) {
        ctx.all_styles_mut(|style| {
            if touch_mode {
                Self::apply_touch_spacing(&mut style.spacing);
                Self::apply_touch_fonts(&mut style.text_styles);
            } else {
                let defaults = egui::Style::default();
                style.spacing = defaults.spacing;
                style.text_styles = defaults.text_styles;
            }
        });
    }

    fn apply_touch_spacing(spacing: &mut egui::Spacing) {
        spacing.interact_size = Vec2::new(56.0, 42.0);
        spacing.button_padding = Vec2::new(14.0, 9.0);
        spacing.item_spacing = Vec2::new(10.0, 10.0);
        spacing.menu_margin = egui::Margin::same(10);
        spacing.slider_width = 220.0;
        spacing.slider_rail_height = 14.0;
        spacing.combo_width = 210.0;
        spacing.combo_height = 340.0;
        spacing.icon_width = 24.0;
        spacing.icon_width_inner = 14.0;
        spacing.icon_spacing = 8.0;
        spacing.scroll.bar_width = 16.0;
        spacing.scroll.handle_min_length = 36.0;
        spacing.scroll.floating = false;
    }

    fn apply_touch_fonts(
        text_styles: &mut std::collections::BTreeMap<egui::TextStyle, egui::FontId>,
    ) {
        text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(13.0));
        text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
        text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(16.0));
        text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(21.0));
        text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(14.5));
    }

    fn build_dark_visuals() -> egui::Visuals {
        let mut dark = egui::Visuals::dark();
        dark.override_text_color = Some(Color32::from_rgb(255, 255, 255));
        dark.window_fill = Color32::from_rgb(6, 9, 15);
        dark.panel_fill = Color32::from_rgb(8, 12, 20);
        dark.faint_bg_color = Color32::from_rgb(16, 24, 38);
        dark.extreme_bg_color = Color32::from_rgb(2, 4, 8);
        dark.widgets.noninteractive.bg_fill = Color32::from_rgb(14, 20, 32);
        dark.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.2, Color32::from_rgb(65, 90, 125));
        dark.widgets.noninteractive.fg_stroke =
            egui::Stroke::new(1.2, Color32::from_rgb(255, 255, 255));
        dark.widgets.inactive.bg_fill = Color32::from_rgb(24, 36, 54);
        dark.widgets.inactive.bg_stroke = egui::Stroke::new(1.2, Color32::from_rgb(90, 125, 170));
        dark.widgets.inactive.fg_stroke = egui::Stroke::new(1.3, Color32::from_rgb(255, 255, 255));
        dark.widgets.hovered.bg_fill = Color32::from_rgb(38, 60, 92);
        dark.widgets.hovered.bg_stroke = egui::Stroke::new(1.5, Color32::from_rgb(130, 200, 255));
        dark.widgets.hovered.fg_stroke = egui::Stroke::new(1.5, Color32::from_rgb(255, 255, 255));
        dark.widgets.active.bg_fill = Color32::from_rgb(0, 110, 195);
        dark.widgets.active.bg_stroke = egui::Stroke::new(1.8, Color32::from_rgb(160, 230, 255));
        dark.widgets.active.fg_stroke = egui::Stroke::new(1.6, Color32::from_rgb(255, 255, 255));
        dark.selection.bg_fill = Color32::from_rgb(0, 105, 190);
        dark.selection.stroke = egui::Stroke::new(1.5, Color32::from_rgb(255, 255, 255));
        dark
    }

    fn build_light_visuals() -> egui::Visuals {
        let mut light = egui::Visuals::light();
        light.override_text_color = Some(Color32::from_rgb(0, 0, 0));
        light.window_fill = Color32::from_rgb(255, 255, 255);
        light.panel_fill = Color32::from_rgb(245, 248, 252);
        light.faint_bg_color = Color32::from_rgb(226, 234, 244);
        light.extreme_bg_color = Color32::from_rgb(255, 255, 255);
        light.widgets.noninteractive.bg_fill = Color32::from_rgb(255, 255, 255);
        light.widgets.noninteractive.bg_stroke =
            egui::Stroke::new(1.2, Color32::from_rgb(100, 116, 139));
        light.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.3, Color32::from_rgb(0, 0, 0));
        light.widgets.inactive.bg_fill = Color32::from_rgb(226, 234, 244);
        light.widgets.inactive.bg_stroke = egui::Stroke::new(1.3, Color32::from_rgb(71, 85, 105));
        light.widgets.inactive.fg_stroke = egui::Stroke::new(1.4, Color32::from_rgb(0, 0, 0));
        light.widgets.hovered.bg_fill = Color32::from_rgb(195, 215, 240);
        light.widgets.hovered.bg_stroke = egui::Stroke::new(1.6, Color32::from_rgb(0, 75, 145));
        light.widgets.hovered.fg_stroke = egui::Stroke::new(1.6, Color32::from_rgb(0, 0, 0));
        light.widgets.active.bg_fill = Color32::from_rgb(155, 205, 250);
        light.widgets.active.bg_stroke = egui::Stroke::new(1.8, Color32::from_rgb(0, 60, 125));
        light.widgets.active.fg_stroke = egui::Stroke::new(1.6, Color32::from_rgb(0, 0, 0));
        light.selection.bg_fill = Color32::from_rgb(165, 212, 255);
        light.selection.stroke = egui::Stroke::new(1.8, Color32::from_rgb(0, 50, 115));
        light
    }
}

pub fn configure_studio_theme(ctx: &egui::Context) {
    StudioTheme::configure(ctx);
}

pub fn apply_ui_density(ctx: &egui::Context, touch_mode: bool) {
    StudioTheme::apply_density(ctx, touch_mode);
}
