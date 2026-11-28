mod inventory;
mod workspace;

use eframe::egui::{self, Color32, RichText, Ui};

use crate::{
    Confirmation, Desktop, Page, Status,
    backend::{Guest, Kind, Membership, Power},
};

const CHARCOAL: Color32 = Color32::from_rgb(23, 24, 21);
const RAIL: Color32 = Color32::from_rgb(17, 18, 16);
const DARK_CARD: Color32 = Color32::from_rgb(32, 33, 30);
const DARK_BORDER: Color32 = Color32::from_rgb(57, 58, 53);
const IVORY: Color32 = Color32::from_rgb(242, 240, 232);
const MUTED: Color32 = Color32::from_rgb(171, 169, 157);
const CORAL: Color32 = Color32::from_rgb(255, 133, 77);
const EMERALD: Color32 = Color32::from_rgb(173, 201, 156);
const AMBER: Color32 = Color32::from_rgb(235, 189, 117);

fn display_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("display".into()))
}

fn display(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(display_font(size))
}

pub fn theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let body = egui::FontData::from_static(include_bytes!("../fonts/DM-Sans.ttf"));
    let heading = egui::FontData::from_static(include_bytes!("../fonts/Bricolage-Grotesque.ttf"));
    fonts.font_data.insert("DM Sans".into(), body.into());
    fonts.font_data.insert("Bricolage".into(), heading.into());
    let body_fonts = fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap();
    body_fonts.insert(0, "DM Sans".into());
    let mut display_fonts = body_fonts.clone();
    display_fonts.insert(0, "Bricolage".into());
    fonts
        .families
        .insert(egui::FontFamily::Name("display".into()), display_fonts);
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(IVORY);
    visuals.weak_text_color = Some(MUTED);
    visuals.panel_fill = CHARCOAL;
    visuals.window_fill = DARK_CARD;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, DARK_BORDER);
    visuals.window_corner_radius = 12.into();
    visuals.extreme_bg_color = RAIL;
    visuals.faint_bg_color = DARK_CARD;
    visuals.hyperlink_color = CORAL;
    visuals.selection.bg_fill = Color32::from_rgb(89, 53, 35);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, CORAL);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, DARK_BORDER);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, IVORY);
    for (widget, fill, edge) in [
        (&mut visuals.widgets.inactive, DARK_CARD, DARK_BORDER),
        (
            &mut visuals.widgets.hovered,
            Color32::from_rgb(50, 49, 42),
            MUTED,
        ),
        (
            &mut visuals.widgets.active,
            Color32::from_rgb(65, 49, 37),
            CORAL,
        ),
        (
            &mut visuals.widgets.open,
            Color32::from_rgb(65, 49, 37),
            CORAL,
        ),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = egui::Stroke::new(1.0_f32, edge);
        widget.fg_stroke = egui::Stroke::new(1.0_f32, IVORY);
        widget.corner_radius = 7.into();
        widget.expansion = 0.0;
    }
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(9.0, 8.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, display_font(21.0));
    });
}

fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(DARK_CARD)
        .stroke(egui::Stroke::new(1.0_f32, DARK_BORDER))
        .corner_radius(11)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(display(text, 39.0).extra_letter_spacing(-1.3));
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(10.5)
            .extra_letter_spacing(1.35)
            .color(MUTED),
    );
}

fn muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(MUTED));
}

fn brand_mark(painter: &egui::Painter, origin: egui::Pos2, color: Color32) {
    let mark = |coords: &[(f32, f32)]| {
        let pts = coords
            .iter()
            .map(|&(x, y)| origin + egui::vec2(x, y))
            .collect();
        painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
    };
    mark(&[(0., 6.), (10., 6.), (30., 30.), (20., 30.)]);
    mark(&[(19., 6.), (29., 6.), (18., 19.), (13., 13.)]);
    mark(&[(10., 19.), (15., 25.), (11., 30.), (1., 30.)]);
}

fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 9.0;
        let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, 36.0), egui::Sense::hover());
        brand_mark(ui.painter(), rect.min, CORAL);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = -3.0;
            ui.label(display("Proxmox", 23.0).extra_letter_spacing(-0.8));
            ui.label(RichText::new("D E S K T O P").size(9.0).color(MUTED));
        });
    });
}

fn state_color(status: &str) -> Color32 {
    match status.to_ascii_lowercase().as_str() {
        "online" | "running" | "quorate" | "ok" => EMERALD,
        "offline" | "unknown" | "no quorum" | "error" => AMBER,
        _ => MUTED,
    }
}

fn state(ui: &mut Ui, status: &str) {
    let color = state_color(status);
    let fill = if color == EMERALD {
        Color32::from_rgb(44, 57, 42)
    } else if color == AMBER {
        Color32::from_rgb(62, 49, 34)
    } else {
        Color32::from_rgb(49, 49, 44)
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(20)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.spacing_mut().interact_size.y = 0.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.5, color);
                ui.label(RichText::new(status).size(12.0).color(color));
            });
        });
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) -> egui::Response {
    let label = ui.label(RichText::new(label).size(13.0).strong());
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(ui.visuals().weak_text_color()))
            .password(secret)
            .margin(egui::Margin::symmetric(11, 9))
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id)
}

fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(CHARCOAL).strong())
        .fill(CORAL)
        .stroke(egui::Stroke::new(1.0_f32, CORAL))
        .corner_radius(7)
}

#[path = "connection.rs"]
mod connection;

impl Desktop {
    fn feedback(&self, ui: &mut Ui) {
        if let Some(work) = &self.work {
            ui.spinner();
            muted(ui, work.label);
        } else if let Some(notice) = &self.notice {
            ui.label(RichText::new(notice.message).color(if notice.error {
                CORAL
            } else {
                EMERALD
            }));
        }
    }

    fn inventory_view(&mut self, ui: &mut Ui) {
        let split = ui.available_width() >= 660.0 && ui.available_height() >= 390.0;
        if split {
            self.inventory_content(ui, true);
        } else {
            egui::ScrollArea::vertical()
                .id_salt("compact_guest_inventory")
                .auto_shrink([false, false])
                .show(ui, |ui| self.inventory_content(ui, false));
        }
    }

    pub fn power_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirmation) = &self.confirmation else {
            return;
        };
        let focus_cancel = std::mem::take(&mut self.focus_confirmation);
        let mut submit = false;
        let mut cancel = false;
        let dialog = egui::Modal::new(egui::Id::new("confirm_power")).show(ctx, |ui| {
            ui.set_max_width((ctx.content_rect().width() - 48.0).clamp(1.0, 320.0));
            ui.heading(format!("{} guest?", confirmation.power.label()));
            ui.label(format!(
                "{} {} · {} on {}",
                confirmation.key.kind.label(),
                confirmation.key.id,
                confirmation.title,
                confirmation.node
            ));
            ui.horizontal(|ui| {
                let cancel_button = ui.button("Cancel");
                if focus_cancel {
                    cancel_button.request_focus();
                }
                cancel = cancel_button.clicked();
                submit = ui.add(primary(confirmation.power.label())).clicked();
            });
        });
        if cancel || dialog.should_close() {
            self.confirmation = None;
        } else if submit && let Some(confirmation) = self.confirmation.take() {
            self.confirm_power(ctx, confirmation);
        } else {
            return;
        }
        ctx.request_repaint();
    }
}

#[path = "infrastructure.rs"]
mod infrastructure;
