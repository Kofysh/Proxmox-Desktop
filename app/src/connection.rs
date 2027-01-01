use super::*;
use crate::{KeyringAction, WorkKind, backend, preferences, tr};
use egui::{vec2, Stroke};

impl Desktop {
    pub(crate) fn connection(&mut self, ui: &mut Ui) {
        egui::Frame::new().inner_margin(18).show(ui, |ui| {
            let width = ui.available_width();
            let height = ui.available_height();
            let form_width = width.min(460.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((width - form_width) * 0.5).max(0.0));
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
                                    ui.vertical_centered(|ui| {
                                        logo(ui, 66.0);
                                        ui.label(display("Proxmox Desktop", 25.0));
                                    });
                                    ui.add_space(12.0);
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
                                        if ui.button(tr("Settings")).clicked() { self.settings_open = true; }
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
