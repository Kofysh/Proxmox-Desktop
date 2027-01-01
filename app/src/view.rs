mod inventory;
mod workspace;

use eframe::egui::{self, Color32, RichText, Ui};

use crate::{
    Confirmation, Desktop, Page, Status,
    backend::{Guest, Kind, Membership, Power},
};

static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn light() -> bool { LIGHT.load(std::sync::atomic::Ordering::Relaxed) }
pub fn sync_theme(ctx: &egui::Context, mode: u8) {
    let use_light = mode == 1 || (mode == 2 && ctx.system_theme() == Some(egui::Theme::Light));
    if LIGHT.swap(use_light,std::sync::atomic::Ordering::Relaxed) != use_light {
        theme(ctx);
        ctx.request_repaint();
    }
}
fn charcoal() -> Color32 { if light() { Color32::from_rgb(245,247,250) } else { Color32::from_rgb(17, 24, 39) } }
fn rail() -> Color32 { if light() { Color32::from_rgb(232,237,244) } else { Color32::from_rgb(12, 18, 29) } }
fn dark_card() -> Color32 { if light() { Color32::from_rgb(255,255,255) } else { Color32::from_rgb(25, 35, 51) } }
fn dark_border() -> Color32 { if light() { Color32::from_rgb(209,217,229) } else { Color32::from_rgb(50, 64, 85) } }
fn ivory() -> Color32 { if light() { Color32::from_rgb(21,32,49) } else { Color32::from_rgb(236, 241, 249) } }
fn muted_ink() -> Color32 { if light() { Color32::from_rgb(83, 98, 119) } else { Color32::from_rgb(164, 181, 203) } }
fn coral() -> Color32 { if light() { Color32::from_rgb(194,71,21) } else { Color32::from_rgb(255, 133, 77) } }
fn emerald() -> Color32 { if light() { Color32::from_rgb(34,121,82) } else { Color32::from_rgb(173, 201, 156) } }
fn amber() -> Color32 { if light() { Color32::from_rgb(157,96,10) } else { Color32::from_rgb(235, 189, 117) } }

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

    let mut visuals = if light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.override_text_color = Some(ivory());
    visuals.weak_text_color = Some(muted_ink());
    visuals.panel_fill = charcoal();
    visuals.window_fill = dark_card();
    visuals.window_stroke = egui::Stroke::new(1.0_f32, dark_border());
    visuals.window_corner_radius = 12.into();
    visuals.extreme_bg_color = rail();
    visuals.faint_bg_color = dark_card();
    visuals.hyperlink_color = coral();
    visuals.selection.bg_fill = if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(89, 53, 35) };
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, coral());
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, dark_border());
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ivory());
    for (widget, fill, edge) in [
        (&mut visuals.widgets.inactive, dark_card(), dark_border()),
        (
            &mut visuals.widgets.hovered,
            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(37, 49, 67) },
            muted_ink(),
        ),
        (
            &mut visuals.widgets.active,
            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(65, 49, 37) },
            coral(),
        ),
        (
            &mut visuals.widgets.open,
            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(65, 49, 37) },
            coral(),
        ),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = egui::Stroke::new(1.0_f32, edge);
        widget.fg_stroke = egui::Stroke::new(1.0_f32, ivory());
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
        .fill(dark_card())
        .stroke(egui::Stroke::new(1.0_f32, dark_border()))
        .corner_radius(11)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(display(text, 34.0).extra_letter_spacing(-0.9));
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(10.5)
            .extra_letter_spacing(1.35)
            .color(muted_ink()),
    );
}

fn muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(muted_ink()));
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
        brand_mark(ui.painter(), rect.min, coral());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = -3.0;
            ui.label(display("Proxmox", 23.0).extra_letter_spacing(-0.8));
            ui.label(RichText::new("D E S K T O P").size(9.0).color(muted_ink()));
        });
    });
}

fn state_color(status: &str) -> Color32 {
    match status.to_ascii_lowercase().as_str() {
        "online" | "running" | "quorate" | "ok" => emerald(),
        "offline" | "unknown" | "no quorum" | "error" => amber(),
        _ => muted_ink(),
    }
}

fn state(ui: &mut Ui, status: &str) {
    let color = state_color(status);
    let fill = if color == emerald() {
        if light() { Color32::from_rgb(218, 244, 230) } else { Color32::from_rgb(36, 61, 48) }
    } else if color == amber() {
        if light() { Color32::from_rgb(255, 239, 209) } else { Color32::from_rgb(75, 58, 38) }
    } else {
        if light() { Color32::from_rgb(230, 235, 243) } else { Color32::from_rgb(41, 52, 70) }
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
    egui::Button::new(RichText::new(label).color(charcoal()).strong())
        .fill(coral())
        .stroke(egui::Stroke::new(1.0_f32, coral()))
        .corner_radius(7)
}

#[path = "connection.rs"]
mod connection;

impl Desktop {
    fn feedback(&self, ui: &mut Ui) {
        if let Some(work) = &self.work {
            ui.spinner();
            muted(ui, crate::language::tr(work.label));
        } else if let Some(notice) = &self.notice {
            ui.label(RichText::new(crate::language::tr(notice.message)).color(if notice.error {
                coral()
            } else {
                emerald()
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
            ui.heading(if crate::preferences::fr() { format!("{} la machine ?", confirmation.power.label()) } else { format!("{} guest?", confirmation.power.label()) });
            ui.label(format!(
                "{} {} · {} on {}",
                confirmation.key.kind.label(),
                confirmation.key.id,
                confirmation.title,
                confirmation.node
            ));
            ui.horizontal(|ui| {
                let cancel_button = ui.button(crate::language::tr("Cancel"));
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
