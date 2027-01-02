use super::*;
use crate::{KeyringAction, WorkKind, backend, preferences, tr};
use egui::{Align2, Pos2, Rect, Shape, Stroke, pos2, vec2};

fn rack_print(ui: &mut Ui, rect: Rect) {
    let painter = ui.painter_at(rect);
    let ink = Color32::from_rgb(47, 36, 26);
    let shadow = Color32::from_rgb(92, 58, 37);
    let copper = Color32::from_rgb(232, 116, 61);
    let lit = Color32::from_rgb(255, 179, 114);
    let hairline = Color32::from_rgb(219, 111, 59);
    painter.rect_filled(rect, 18, Color32::from_rgb(255,133,77));

    let inset = (rect.width() * 0.072).clamp(18.0, 44.0);
    let logo_rect = Rect::from_min_size(rect.left_top() + vec2(inset, inset), vec2(52.0, 52.0));
    let texture = logo_texture(ui);
    painter.image(texture.id(), logo_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.43);
    let scale = (rect.width() / 382.0).min(rect.height() / 510.0);
    let project = |x: f32, y: f32, z: f32| center + vec2(x - y, (x + y) * 0.48 - z) * scale;
    let line = |a: Pos2, b: Pos2, width: f32, color| {
        painter.line_segment([a, b], Stroke::new(width * scale, color));
    };
    let face = |points: [Pos2; 4], fill| {
        painter.add(Shape::convex_polygon(
            points.to_vec(),
            fill,
            Stroke::new(1.4 * scale, ink),
        ));
    };

    // Ground-plane grid and registration marks use the same vanishing axes as the racks.
    for n in -4..=4 {
        let offset = n as f32 * 28.0;
        line(
            project(offset, -112.0, -64.0),
            project(offset, 112.0, -64.0),
            0.6,
            hairline,
        );
        line(
            project(-112.0, offset, -64.0),
            project(112.0, offset, -64.0),
            0.6,
            hairline,
        );
    }
    let side = 64.0;
    for (x, y) in [(-side, -side), (-side, side), (side, -side), (side, side)] {
        for z in (-62..75).step_by(7) {
            line(
                project(x, y, z as f32),
                project(x, y, z as f32 + 2.0),
                1.0,
                shadow,
            );
        }
    }

    for z in [-40.0_f32, 6.0, 52.0] {
        let p = |x, y, h: f32| project(x, y, z + h);
        let thickness = 14.0;
        let (back, right, front, left) = (
            p(-side, -side, 0.0),
            p(side, -side, 0.0),
            p(side, side, 0.0),
            p(-side, side, 0.0),
        );
        face(
            [
                left,
                front,
                p(side, side, -thickness),
                p(-side, side, -thickness),
            ],
            ink,
        );
        face(
            [
                front,
                right,
                p(side, -side, -thickness),
                p(side, side, -thickness),
            ],
            shadow,
        );
        face([back, right, front, left], lit);
        // Inset vent panel, drive bays and activity LEDs on each chassis.
        face(
            [
                p(-43.0, -40.0, 0.0),
                p(27.0, -40.0, 0.0),
                p(27.0, 34.0, 0.0),
                p(-43.0, 34.0, 0.0),
            ],
            copper,
        );
        for x in (-36..26).step_by(7) {
            line(p(x as f32, -33.0, 0.0), p(x as f32, 27.0, 0.0), 1.4, ink);
        }
        for x in [-51.0, -23.0, 5.0] {
            line(p(x, side, -6.0), p(x + 20.0, side, -6.0), 2.0, lit);
        }
        for y in (-48..50).step_by(9) {
            line(
                p(side, y as f32, -4.0),
                p(side, y as f32, -10.0),
                1.4,
                copper,
            );
        }
        painter.circle_filled(p(52.0, side, -7.0), 1.7 * scale, lit);
        for x in [-53.0, 53.0] {
            for y in [-52.0, 52.0] {
                painter.circle_filled(p(x, y, 0.0), 1.5 * scale, ink);
            }
        }
    }
    let right = rect.right() - inset;
    let top = rect.top() + inset + 9.0;
    painter.line_segment(
        [pos2(right - 7.0, top), pos2(right + 7.0, top)],
        Stroke::new(1.0_f32, ink),
    );
    painter.line_segment(
        [pos2(right, top - 7.0), pos2(right, top + 7.0)],
        Stroke::new(1.0_f32, ink),
    );

    let font_size = (rect.width() * 0.132)
        .clamp(40.0, 76.0)
        .min(rect.height() * 0.12);
    let wordmark = display("Proxmox\nDesktop", font_size)
        .color(ink)
        .line_height(Some(font_size * 0.96));
    let galley = egui::WidgetText::from(wordmark).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        rect.width() - inset * 2.0,
        egui::FontSelection::Default,
    );
    let bounds =
        Align2::LEFT_BOTTOM.anchor_size(rect.left_bottom() + vec2(inset, -inset), galley.size());
    painter.galley(bounds.min, galley, ink);
}


impl Desktop {
    pub(crate) fn connection(&mut self, ui: &mut Ui) {
        egui::Frame::new().inner_margin(18).show(ui, |ui| {
            let width = ui.available_width();
            let height = ui.available_height();
            let wide = width >= 800.0 && height >= 450.0;
            let poster_width = if wide { width * 0.45 } else { 0.0 };
            let form_area = width - poster_width;
            let form_width = (form_area - if wide { 42.0 } else { 0.0 }).clamp(1.0, 460.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if wide {
                    let (rect, _) = ui.allocate_exact_size(vec2(poster_width, height), egui::Sense::hover());
                    rack_print(ui, rect);
                }
                ui.add_space(((form_area - form_width) * 0.5).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(form_width);
                    egui::ScrollArea::vertical().id_salt("connection_form_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let expected_height = if self.certificate_review.is_some() { 680.0 } else { 620.0 };
                            ui.add_space(((height - expected_height) * 0.5).max(0.0));
                            egui::Frame::new()
                                .fill(dark_card())
                                .stroke(egui::Stroke::new(1.0_f32, dark_border()))
                                .corner_radius(14)
                                .inner_margin(egui::Margin::symmetric(24, 22))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing = vec2(9.0, 7.0);
                                    if !wide {
                                        ui.vertical_centered(|ui| {
                                            logo(ui, 52.0);
                                            ui.label(display("Proxmox Desktop", 25.0));
                                        });
                                        ui.add_space(10.0);
                                    }
                                    if self.certificate_review.is_some() {
                                        self.certificate_form(ui);
                                    } else if self.second_factor.is_some() {
                                        ui.label(display(tr("Two-factor authentication"), 24.0));
                                        muted(ui, tr("Enter the code from your authenticator app."));
                                        ui.add_space(10.0);
                                        self.totp_form(ui);
                                    } else {
                                        ui.label(display(tr("Connect to a server"), 24.0));
                                        muted(ui, tr("Sign in with your Proxmox VE credentials."));
                                        ui.add_space(10.0);
                                        self.connection_form(ui);
                                    }
                                    if self.work.is_some() || self.notice.is_some() { self.feedback(ui); }
                                    ui.add_space(10.0);
                                    ui.separator();
                                    ui.horizontal_wrapped(|ui| {
                                        muted(ui, tr("Try a demo"));
                                        ui.add_enabled_ui(self.work.is_none(), |ui| {
                                            for (label, standalone) in [("Cluster", false), (tr("Standalone server"), true)] {
                                                if ui.button(label).clicked() { self.enter_demo(standalone); }
                                            }
                                        });
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.button(tr("Settings")).clicked() { self.open_auxiliary(crate::Auxiliary::Settings); }
                                        self.server_menu(ui);
                                    });
                                });
                            ui.add_space(8.0);
                            ui.vertical_centered(|ui| {
                                ui.weak(format!("Proxmox Desktop · v{}", env!("CARGO_PKG_VERSION")));
                            });
                        });
                });
            });
        });
    }

    fn certificate_form(&mut self, ui: &mut Ui) {
        let Some(review) = self.certificate_review.as_ref() else { return; };
        let changed = review.previous.is_some();
        ui.label(display(tr(if changed { "Server certificate changed" } else { "Verify server certificate" }), 29.0));
        ui.label(RichText::new(&review.origin).strong());
        ui.add_space(6.0);
        ui.colored_label(amber(), tr(if changed {
            "The certificate no longer matches the saved fingerprint. Verify the replacement before reconnecting."
        } else {
            "This server uses a certificate that your computer does not trust."
        }));
        if let Some(previous) = &review.previous {
            ui.small(tr("Previously trusted SHA-256"));
            ui.add(egui::Label::new(RichText::new(previous).monospace().size(12.0)).wrap().selectable(true));
        }
        ui.small(tr("Presented SHA-256 fingerprint"));
        ui.add(egui::Label::new(RichText::new(&review.fingerprint).monospace().size(12.0)).wrap().selectable(true));
        if ui.button(tr("Copy fingerprint")).clicked() { ui.ctx().copy_text(review.fingerprint.clone()); }
        muted(ui, tr("Compare the fingerprint with the certificate shown in your Proxmox node or its local console. Do not approve an unexpected change."));
        ui.checkbox(&mut self.certificate_verified, tr("I verified the fingerprint independently"));
        let accept = ui.add_enabled(self.certificate_verified && self.work.is_none(), primary(tr("Trust and connect")).min_size(vec2(ui.available_width(),40.0))).clicked();
        let cancel = ui.button(tr("Cancel")).clicked();
        if cancel {
            self.certificate_review = None;
            self.certificate_verified = false;
        } else if accept {
            let review = self.certificate_review.take().unwrap();
            self.certificate_verified = false;
            if !preferences::trust_certificate(&review.origin, review.previous.as_deref(), &review.fingerprint) {
                self.notify("Could not save the trusted certificate. Reconnect and verify it again.", true);
                return;
            }
            self.start_work(ui.ctx(), WorkKind::Connect, "Connecting and loading inventory…", move || {
                backend::connect(review.origin, review.credentials)
            });
        }
    }

    fn totp_form(&mut self, ui: &mut Ui) {
        let mut enter = false;
        ui.add_enabled_ui(self.work.is_none(), |ui| {
            let code = field(ui, crate::language::tr("Authenticator code"), &mut self.otp, "000000", true);
            enter = code.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        });
        self.otp.retain(|character| character.is_ascii_digit());
        self.otp.truncate(6);
        let ready = self.work.is_none() && self.otp.len() == 6;
        if ui.add_enabled(ready, primary(crate::language::tr("Verify code")).min_size(vec2(ui.available_width(), 40.0))).clicked()
            || (ready && enter)
        {
            self.submit_otp(ui.ctx());
        }
        if ui.add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("Cancel"))).clicked() {
            self.cancel_otp();
        }
    }

    fn connection_form(&mut self, ui: &mut Ui) {
        let mut enter = false;
        let old_identity = (self.base.clone(), self.identity.clone(), self.token_auth);
        ui.add_enabled_ui(self.work.is_none(), |ui| {
            egui::Frame::new()
                .fill(dark_card())
                .corner_radius(9)
                .inner_margin(3)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let half = (ui.available_width() - 3.0) * 0.5;
                        for (label, token) in [(crate::language::tr("Password"), false), (crate::language::tr("API token"), true)] {
                            let selected = token == self.token_auth;
                            let label =
                                RichText::new(label).color(if selected { ivory() } else { muted_ink() });
                            let button = egui::Button::selectable(selected, label)
                                .fill(if selected {
                                    dark_border()
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(7);
                            if ui.add_sized([half, 33.0], button).clicked() {
                                self.token_auth = token;
                            }
                        }
                    });
                });
            ui.add_space(7.0);
            field(
                ui,
                crate::language::tr("Server URL"),
                &mut self.base,
                "https://pve.example:8006",
                false,
            );
            let (identity_label, identity_hint, secret_label) = if self.token_auth {
                (crate::language::tr("Token ID"), "user@realm!token", crate::language::tr("Token secret"))
            } else {
                (crate::language::tr("Username"), "user@realm", crate::language::tr("Password"))
            };
            field(ui, identity_label, &mut self.identity, identity_hint, false);
            if old_identity.0 != self.base || old_identity.1 != self.identity || old_identity.2 != self.token_auth {
                self.secret.clear();
            }
            let secret = field(ui, secret_label, &mut self.secret, "", true);
            enter = secret.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let keyring_ready = self.credential_id().is_some();
            ui.horizontal_wrapped(|ui| {
                for (label, action, enabled) in [
                    (crate::language::tr("Load saved"), KeyringAction::Load, keyring_ready),
                    (crate::language::tr("Save to keyring"), KeyringAction::Save, keyring_ready && !self.secret.is_empty()),
                    (crate::language::tr("Forget"), KeyringAction::Forget, keyring_ready),
                ] {
                    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                        self.keyring_action(ui.ctx(), action);
                    }
                }
            });
        });
        ui.add_space(6.0);
        let ready = self.work.is_none()
            && !self.base.trim().is_empty()
            && !self.identity.trim().is_empty()
            && !self.secret.is_empty();
        let connect = ui.scope(|ui| {
            ui.visuals_mut().disabled_alpha = 0.73;
            ui.add_enabled(
                ready,
                primary(crate::language::tr("Connect to server"))
                    .right_text(RichText::new("→").size(20.0).color(charcoal()))
                    .min_size(vec2(ui.available_width(), 40.0)),
            )
        });
        if connect.inner.clicked() || (ready && enter) {
            self.connect(ui.ctx());
        }
    }
}
