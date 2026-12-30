use crate::model::ArtifactKind;
use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Obsidian,
    Catppuccin,
    Paper,
}

impl ThemeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Obsidian => "Obsidian",
            Self::Catppuccin => "Mocha",
            Self::Paper => "Paper",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Obsidian => Self::Catppuccin,
            Self::Catppuccin => Self::Paper,
            Self::Paper => Self::Obsidian,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_canvas: Color32,
    pub bg_surface: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub bg_selected: Color32,
    pub bg_input: Color32,
    pub border_hairline: Color32,
    pub border_strong: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    pub accent: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub info: Color32,
    pub purple: Color32,
    pub cyan: Color32,
    pub pink: Color32,
}

impl Palette {
    pub fn from_theme(kind: ThemeKind) -> Self {
        match kind {
            // Crisp neutral zinc/carbon dark theme (Linear / Zed inspired)
            ThemeKind::Obsidian => Self {
                dark: true,
                bg_canvas: Color32::from_rgb(10, 10, 12),
                bg_surface: Color32::from_rgb(17, 17, 20),
                bg_elevated: Color32::from_rgb(24, 24, 28),
                bg_hover: Color32::from_rgb(26, 26, 31),
                bg_selected: Color32::from_rgb(24, 20, 18),
                bg_input: Color32::from_rgb(13, 13, 16),
                border_hairline: Color32::from_rgb(36, 36, 42),
                border_strong: Color32::from_rgb(56, 56, 66),

                text_primary: Color32::from_rgb(244, 244, 245),
                text_secondary: Color32::from_rgb(161, 161, 170),
                text_muted: Color32::from_rgb(113, 113, 122),

                accent: Color32::from_rgb(234, 88, 12),
                accent_soft: Color32::from_rgb(54, 27, 15),
                danger: Color32::from_rgb(225, 29, 72),
                danger_soft: Color32::from_rgb(56, 18, 28),
                success: Color32::from_rgb(16, 185, 129),
                warning: Color32::from_rgb(217, 119, 6),
                info: Color32::from_rgb(59, 130, 246),
                purple: Color32::from_rgb(168, 85, 247),
                cyan: Color32::from_rgb(6, 182, 212),
                pink: Color32::from_rgb(236, 72, 153),
            },
            // Catppuccin Mocha
            ThemeKind::Catppuccin => Self {
                dark: true,
                bg_canvas: Color32::from_rgb(24, 24, 37),
                bg_surface: Color32::from_rgb(30, 30, 46),
                bg_elevated: Color32::from_rgb(39, 39, 58),
                bg_hover: Color32::from_rgb(45, 45, 68),
                bg_selected: Color32::from_rgb(49, 39, 48),
                bg_input: Color32::from_rgb(21, 21, 33),
                border_hairline: Color32::from_rgb(56, 58, 82),
                border_strong: Color32::from_rgb(80, 84, 115),

                text_primary: Color32::from_rgb(205, 214, 244),
                text_secondary: Color32::from_rgb(166, 173, 200),
                text_muted: Color32::from_rgb(127, 132, 156),

                accent: Color32::from_rgb(250, 179, 135),
                accent_soft: Color32::from_rgb(66, 48, 46),
                danger: Color32::from_rgb(243, 139, 168),
                danger_soft: Color32::from_rgb(69, 38, 52),
                success: Color32::from_rgb(166, 227, 161),
                warning: Color32::from_rgb(249, 226, 175),
                info: Color32::from_rgb(137, 180, 250),
                purple: Color32::from_rgb(203, 166, 247),
                cyan: Color32::from_rgb(137, 220, 235),
                pink: Color32::from_rgb(245, 194, 231),
            },
            // Clean Daylight Studio Light theme
            ThemeKind::Paper => Self {
                dark: false,
                bg_canvas: Color32::from_rgb(244, 245, 247),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_elevated: Color32::from_rgb(248, 250, 252),
                bg_hover: Color32::from_rgb(241, 245, 249),
                bg_selected: Color32::from_rgb(255, 247, 237),
                bg_input: Color32::from_rgb(255, 255, 255),
                border_hairline: Color32::from_rgb(226, 232, 240),
                border_strong: Color32::from_rgb(203, 213, 225),

                text_primary: Color32::from_rgb(15, 23, 42),
                text_secondary: Color32::from_rgb(71, 85, 105),
                text_muted: Color32::from_rgb(100, 116, 139),

                accent: Color32::from_rgb(194, 65, 12),
                accent_soft: Color32::from_rgb(255, 237, 213),
                danger: Color32::from_rgb(220, 38, 38),
                danger_soft: Color32::from_rgb(254, 226, 226),
                success: Color32::from_rgb(5, 150, 105),
                warning: Color32::from_rgb(180, 83, 9),
                info: Color32::from_rgb(37, 99, 235),
                purple: Color32::from_rgb(124, 58, 237),
                cyan: Color32::from_rgb(8, 145, 178),
                pink: Color32::from_rgb(219, 39, 119),
            },
        }
    }

    pub fn kind_color(&self, kind: ArtifactKind) -> Color32 {
        match kind {
            ArtifactKind::TargetDebug => self.accent,
            ArtifactKind::TargetRelease => self.warning,
            ArtifactKind::TargetOther => self.info,
            ArtifactKind::Fuzz => self.purple,
            ArtifactKind::CargoCache => self.cyan,
            ArtifactKind::RustupTemp => self.pink,
            ArtifactKind::TempFile => self.text_secondary,
        }
    }

    pub fn on_accent(&self) -> Color32 {
        if self.dark && self.accent.r() > 230 && self.accent.g() > 150 {
            // Light pastel accent (Catppuccin peach) needs dark ink
            Color32::from_rgb(17, 17, 27)
        } else {
            Color32::WHITE
        }
    }

    pub fn on_danger(&self) -> Color32 {
        if self.dark && self.danger.r() > 230 && self.danger.g() > 120 {
            Color32::from_rgb(17, 17, 27)
        } else {
            Color32::WHITE
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind) {
    let p = Palette::from_theme(kind);
    let mut visuals = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = p.bg_canvas;
    visuals.window_fill = p.bg_surface;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_elevated;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border_strong);

    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_hairline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);

    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);

    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.on_accent());
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.combo_height = 220.0;
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(18.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
    ctx.set_style(style);
}
