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
fn charcoal() -> Color32 { if light() { Color32::from_rgb(246,247,249) } else { Color32::from_rgb(21, 25, 32) } }
fn rail() -> Color32 { if light() { Color32::from_rgb(237,239,243) } else { Color32::from_rgb(15, 19, 25) } }
fn dark_card() -> Color32 { if light() { Color32::from_rgb(255,255,255) } else { Color32::from_rgb(29, 35, 44) } }
fn dark_border() -> Color32 { if light() { Color32::from_rgb(215,220,227) } else { Color32::from_rgb(48, 55, 65) } }
fn ivory() -> Color32 { if light() { Color32::from_rgb(25,31,40) } else { Color32::from_rgb(237, 240, 244) } }
fn muted_ink() -> Color32 { if light() { Color32::from_rgb(85, 95, 109) } else { Color32::from_rgb(162, 173, 187) } }
fn coral() -> Color32 { if light() { Color32::from_rgb(194,71,21) } else { Color32::from_rgb(255, 128, 77) } }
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
    let body = egui::FontData::from_static(include_bytes!("../fonts/InterVariable.ttf"));
    let heading = egui::FontData::from_static(include_bytes!("../fonts/Inter-SemiBold.ttf"));
    fonts.font_data.insert("Inter".into(), body.into());
    fonts.font_data.insert("Inter Semibold".into(), heading.into());
    let body_fonts = fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap();
    body_fonts.insert(0, "Inter".into());
    let mut display_fonts = body_fonts.clone();
    display_fonts.insert(0, "Inter Semibold".into());
    fonts.families.insert(egui::FontFamily::Name("display".into()), display_fonts);
    ctx.set_fonts(fonts);

    let mut visuals = if light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.override_text_color = Some(ivory());
    visuals.weak_text_color = Some(muted_ink());
    visuals.panel_fill = charcoal();
    visuals.window_fill = dark_card();
    visuals.window_stroke = egui::Stroke::new(1.0_f32, dark_border());
    visuals.window_corner_radius = 12.into();
    visuals.menu_corner_radius = 10.into();
    visuals.collapsing_header_frame = true;
    visuals.button_frame = true;
    visuals.text_edit_bg_color = Some(rail());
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
            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(37, 44, 54) },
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
        widget.corner_radius = 9.into();
        widget.expansion = 0.0;
    }
    ctx.set_visuals(visuals);
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.combo_width = 180.0;
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.interact_size.y = 36.0;
        style.spacing.button_padding = egui::vec2(13.0, 8.0);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.5));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, display_font(21.0));
    });
}

pub(crate) fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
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
    ui.label(display(text, 30.0).extra_letter_spacing(-0.65));
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(10.5)
            .extra_letter_spacing(0.65)
            .color(muted_ink()),
    );
}

fn muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(muted_ink()));
}

fn logo_texture(ui: &Ui) -> egui::TextureHandle {
    let id = egui::Id::new("proxmox_desktop_brand");
    let cached = ui.ctx().data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
    cached.unwrap_or_else(|| {
        let icon = crate::app_icon();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize], &icon.rgba,
        );
        let texture = ui.ctx().load_texture("proxmox-desktop-logo", image, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    })
}

fn logo(ui: &mut Ui, size: f32) {
    let texture = logo_texture(ui);
    ui.image((texture.id(), egui::vec2(size, size)));
}

fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 11.0;
        logo(ui, 38.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = -2.0;
            ui.label(display("Proxmox Desktop", 17.0));
            ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11.0).color(muted_ink()));
        });
    });
}

fn status_label(status: &str) -> &str {
    match status {
        "running" => crate::tr("Running"),
        "stopped" => crate::tr("Stopped"),
        "online" => crate::tr("Online"),
        "offline" => crate::tr("Offline"),
        "unknown" => crate::tr("Unknown"),
        _ => status,
    }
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
                ui.label(RichText::new(status_label(status)).size(12.0).color(color));
            });
        });
}

pub(crate) fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) -> egui::Response {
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

pub(crate) fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).color(charcoal()).strong())
        .fill(coral())
        .stroke(egui::Stroke::new(1.0_f32, coral()))
        .corner_radius(9)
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

/// A full-width navigation action with a left-aligned text label.
pub(crate) fn navigation_action(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 33.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), selected, label));
    let color = if selected { coral() } else if response.hovered() { ivory() } else { muted_ink() };
    if selected || response.hovered() {
        ui.painter().rect_filled(rect, 6, if selected { ui.visuals().selection.bg_fill } else { dark_card() });
    }
    ui.painter().text(rect.left_center() + egui::vec2(13.0, 0.0), egui::Align2::LEFT_CENTER,
        label, egui::FontId::proportional(13.5), color);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Shared heading for full-page tools inside the main workspace.
pub(crate) fn auxiliary_header(ui: &mut Ui, heading: &str) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 112.0).max(40.0);
        ui.allocate_ui_with_layout(egui::vec2(width,40.0),egui::Layout::left_to_right(egui::Align::Center),|ui| {
            ui.add(egui::Label::new(display(heading,29.0)).truncate());
        });
        back = ui.add_sized([102.0, 36.0], egui::Button::new(format!("‹  {}", crate::tr("Back")))).clicked();
    });
    ui.separator();
    ui.add_space(12.0);
    back
}

pub(crate) fn dropdown(
    ui: &mut Ui, id: impl std::hash::Hash, label: impl Into<egui::WidgetText>,
    width: f32, contents: impl FnOnce(&mut Ui),
) {
    let width = width.min(ui.available_width()).max(40.0);
    egui::ComboBox::from_id_salt(id).selected_text(label).width(width).height(340.0)
        .show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            contents(ui);
        });
}

pub(crate) fn choice(ui: &mut Ui, selected: bool, label: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add(egui::Button::selectable(selected, label).frame(true))
}

pub(crate) fn menu_choice(ui: &mut Ui, selected: bool, label: impl Into<egui::WidgetText>) -> bool {
    ui.add_sized([ui.available_width().max(40.0), 34.0],
        egui::Button::selectable(selected, label).frame(true)).clicked()
}

pub(crate) fn setting_row(ui: &mut Ui, label: &str, width: f32, control: impl FnOnce(&mut Ui)) {
    if ui.available_width() < width + 140.0 {
        ui.label(label);
        control(ui);
    } else {
        ui.horizontal(|ui| {
            let label_width = (ui.available_width() - width - ui.spacing().item_spacing.x).max(40.0);
            ui.allocate_ui_with_layout(egui::vec2(label_width,36.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(label).wrap());
            });
            ui.allocate_ui_with_layout(egui::vec2(width,36.0),egui::Layout::right_to_left(egui::Align::Center),control);
        });
    }
}

pub(crate) fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let mut changed = false;
    setting_row(ui, label, 48.0, |ui| {
        let mut response = ui.add_sized([46.0,26.0], egui::Button::new("").frame(false));
        if response.clicked() { *value = !*value; response.mark_changed(); changed = true; }
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label));
        let rect = response.rect.shrink(2.0);
        let fill = if *value { coral() } else { rail() };
        let edge = if response.has_focus() || response.hovered() { coral() } else { dark_border() };
        ui.painter().rect_filled(rect, 20, fill);
        ui.painter().rect_stroke(rect, 20, egui::Stroke::new(1.0_f32,edge), egui::StrokeKind::Inside);
        let x = if *value { rect.right() - 11.0 } else { rect.left() + 11.0 };
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), 7.0, if *value { Color32::WHITE } else { muted_ink() });
    });
    changed
}
