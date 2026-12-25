use eframe::egui::{self, Color32, FontId, Rounding, Stroke, TextStyle, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReaderTheme {
    #[default]
    Light,
    Sepia,
    Dark,
}

impl ReaderTheme {
    pub const ALL: [ReaderTheme; 3] = [
        ReaderTheme::Light,
        ReaderTheme::Sepia,
        ReaderTheme::Dark,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ReaderTheme::Light => "Light",
            ReaderTheme::Sepia => "Sepia",
            ReaderTheme::Dark => "Dark",
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            ReaderTheme::Light => Palette {
                canvas: Color32::from_rgb(0xF5, 0xF5, 0xF7),
                surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                toolbar: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xE8),
                sidebar: Color32::from_rgb(0xFA, 0xFA, 0xFC),
                ink_primary: Color32::from_rgb(0x1D, 0x1D, 0x1F),
                ink_muted: Color32::from_rgb(0x6E, 0x6E, 0x73),
                accent: Color32::from_rgb(0x00, 0x71, 0xE3),
                accent_hover: Color32::from_rgb(0x00, 0x77, 0xED),
                border_subtle: Color32::from_rgb(0xE5, 0xE5, 0xEA),
                item_hover: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x0A),
                item_active: Color32::from_rgba_unmultiplied(0x00, 0x71, 0xE3, 0x1A),
                page_shadow: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x16),
                error_ink: Color32::from_rgb(0xC6, 0x28, 0x28),
                is_dark: false,
            },
            ReaderTheme::Sepia => Palette {
                canvas: Color32::from_rgb(0xF4, 0xEC, 0xDE),
                surface: Color32::from_rgb(0xFB, 0xF6, 0xEC),
                toolbar: Color32::from_rgba_unmultiplied(0xFB, 0xF6, 0xEC, 0xEB),
                sidebar: Color32::from_rgb(0xF1, 0xE7, 0xD6),
                ink_primary: Color32::from_rgb(0x3B, 0x2F, 0x2F),
                ink_muted: Color32::from_rgb(0x75, 0x65, 0x58),
                accent: Color32::from_rgb(0x9A, 0x5B, 0x13),
                accent_hover: Color32::from_rgb(0xB0, 0x68, 0x18),
                border_subtle: Color32::from_rgb(0xDE, 0xD2, 0xBE),
                item_hover: Color32::from_rgba_unmultiplied(0x3B, 0x2F, 0x2F, 0x0D),
                item_active: Color32::from_rgba_unmultiplied(0x9A, 0x5B, 0x13, 0x1E),
                page_shadow: Color32::from_rgba_unmultiplied(0x3B, 0x2F, 0x2F, 0x1A),
                error_ink: Color32::from_rgb(0xB3, 0x26, 0x1E),
                is_dark: false,
            },
            ReaderTheme::Dark => Palette {
                canvas: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                surface: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                toolbar: Color32::from_rgba_unmultiplied(0x1C, 0x1C, 0x1E, 0xE8),
                sidebar: Color32::from_rgb(0x24, 0x24, 0x26),
                ink_primary: Color32::from_rgb(0xF5, 0xF5, 0xF7),
                ink_muted: Color32::from_rgb(0x98, 0x98, 0x9D),
                accent: Color32::from_rgb(0x0A, 0x84, 0xFF),
                accent_hover: Color32::from_rgb(0x29, 0x94, 0xFF),
                border_subtle: Color32::from_rgb(0x3A, 0x3A, 0x3C),
                item_hover: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x12),
                item_active: Color32::from_rgba_unmultiplied(0x0A, 0x84, 0xFF, 0x2E),
                page_shadow: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x52),
                error_ink: Color32::from_rgb(0xFF, 0x69, 0x61),
                is_dark: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub toolbar: Color32,
    pub sidebar: Color32,
    pub ink_primary: Color32,
    pub ink_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub border_subtle: Color32,
    pub item_hover: Color32,
    pub item_active: Color32,
    pub page_shadow: Color32,
    pub error_ink: Color32,
    pub is_dark: bool,
}

pub const TOOLBAR_HEIGHT: f32 = 44.0;
pub const SIDEBAR_WIDTH: f32 = 220.0;
pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_CONTROL: f32 = 8.0;

pub fn apply_theme(ctx: &egui::Context, theme: ReaderTheme) {
    let p = theme.palette();

    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::proportional(24.0),
    );
    style.text_styles.insert(
        TextStyle::Body,
        FontId::proportional(13.5),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::proportional(13.0),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::proportional(11.5),
    );

    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.interact_size = Vec2::new(28.0, 28.0);
    style.spacing.window_margin = egui::Margin::same(0.0);

    let mut visuals = if p.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = p.canvas;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.surface;
    visuals.faint_bg_color = p.item_hover;
    visuals.window_rounding = Rounding::same(RADIUS_CONTROL);
    visuals.window_stroke = Stroke::new(1.0, p.border_subtle);

    visuals.selection.bg_fill = p.item_active;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.canvas;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.ink_primary);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.ink_primary);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.hovered.bg_fill = p.item_hover;
    visuals.widgets.hovered.weak_bg_fill = p.item_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.ink_primary);
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.rounding = Rounding::same(RADIUS_CONTROL);

    visuals.widgets.active.bg_fill = p.item_active;
    visuals.widgets.active.weak_bg_fill = p.item_active;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.rounding = Rounding::same(RADIUS_CONTROL);

    style.visuals = visuals;
    ctx.set_style(style);
}
