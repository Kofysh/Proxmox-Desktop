use eframe::egui::{self, Color32, RichText, Ui};

use crate::{
    Confirmation, Desktop, Page, Status,
    backend::{Guest, Kind, Membership, Power},
};

const CHARCOAL: Color32 = Color32::from_rgb(30, 27, 25);
const DARK_CARD: Color32 = Color32::from_rgb(42, 37, 34);
const DARK_BORDER: Color32 = Color32::from_rgb(86, 75, 67);
const IVORY: Color32 = Color32::from_rgb(246, 242, 234);
const PAPER: Color32 = Color32::from_rgb(255, 252, 246);
const INK: Color32 = Color32::from_rgb(41, 33, 28);
const BORDER: Color32 = Color32::from_rgb(222, 211, 198);
const MUTED: Color32 = Color32::from_rgb(107, 91, 79);
const DARK_MUTED: Color32 = Color32::from_rgb(191, 174, 160);
const CORAL: Color32 = Color32::from_rgb(242, 126, 89);
const RUST: Color32 = Color32::from_rgb(161, 55, 27);
const PEACH: Color32 = Color32::from_rgb(252, 230, 216);
const EMERALD: Color32 = Color32::from_rgb(20, 109, 75);
const AMBER: Color32 = Color32::from_rgb(137, 79, 17);

fn palette(dark: bool) -> egui::Visuals {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let (text, muted, border, card, panel, input, hover, selected, accent) = if dark {
        (
            IVORY,
            DARK_MUTED,
            DARK_BORDER,
            DARK_CARD,
            CHARCOAL,
            Color32::from_rgb(34, 29, 26),
            Color32::from_rgb(63, 50, 42),
            Color32::from_rgb(81, 48, 36),
            CORAL,
        )
    } else {
        (
            INK,
            MUTED,
            BORDER,
            PAPER,
            IVORY,
            Color32::from_rgb(249, 245, 238),
            Color32::from_rgb(240, 232, 220),
            PEACH,
            RUST,
        )
    };
    visuals.override_text_color = Some(text);
    visuals.weak_text_color = Some(muted);
    visuals.panel_fill = panel;
    visuals.window_fill = card;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, border);
    visuals.extreme_bg_color = input;
    visuals.faint_bg_color = hover;
    visuals.hyperlink_color = accent;
    visuals.selection.bg_fill = selected;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border);
    for (widget, fill, edge, foreground) in [
        (&mut visuals.widgets.inactive, card, border, text),
        (&mut visuals.widgets.hovered, hover, accent, text),
        (&mut visuals.widgets.active, selected, accent, text),
        (&mut visuals.widgets.open, selected, accent, text),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = egui::Stroke::new(1.0_f32, edge);
        widget.fg_stroke = egui::Stroke::new(1.0_f32, foreground);
        widget.corner_radius = 7.into();
        widget.expansion = 0.0;
    }
    visuals
}

pub fn theme(ctx: &egui::Context) {
    ctx.set_visuals(palette(true));
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.button_padding = egui::vec2(12.0, 5.0);
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(19.0));
    });
}

fn card(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().window_stroke)
        .corner_radius(11)
        .inner_margin(15)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(30.0).strong());
}

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .strong()
            .color(ui.visuals().weak_text_color()),
    );
}

fn muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(ui.visuals().weak_text_color()));
}

fn brand(ui: &mut Ui) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 9, CORAL);
        let center = rect.center();
        for (start, end) in [((-7.0, -7.0), (7.0, 7.0)), ((7.0, -7.0), (-7.0, 7.0))] {
            ui.painter().line_segment(
                [
                    center + egui::vec2(start.0, start.1),
                    center + egui::vec2(end.0, end.1),
                ],
                egui::Stroke::new(3.0_f32, CHARCOAL),
            );
        }
        ui.label(RichText::new("Proxmox Desktop").size(16.0).strong());
    });
}

fn state_color(status: &str) -> Color32 {
    match status.to_ascii_lowercase().as_str() {
        "online" | "running" | "quorate" | "ok" => EMERALD,
        "offline" | "unknown" | "no quorum" => AMBER,
        _ => MUTED,
    }
}

fn state(ui: &mut Ui, status: &str) {
    let color = state_color(status);
    let fill = if color == EMERALD {
        Color32::from_rgb(224, 241, 229)
    } else if color == AMBER {
        Color32::from_rgb(250, 233, 202)
    } else {
        Color32::from_rgb(238, 230, 219)
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, color);
                ui.label(RichText::new(status).size(11.0).color(color).strong());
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
        .stroke(egui::Stroke::new(1.0_f32, RUST))
        .corner_radius(7)
}

impl Desktop {
    pub fn connection(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let width = (ui.available_width() - 24.0).clamp(1.0, 438.0);
            let spacing = (ui.available_width() - width) / 2.0;
            let top = ((ui.available_height() - 550.0) * 0.4).clamp(16.0, 90.0);
            ui.horizontal_top(|ui| {
                ui.add_space(spacing);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.add_space(top);
                    brand(ui);
                    ui.add_space(18.0);
                    title(ui, "Connect to Proxmox VE");
                    muted(ui, "Sign in to manage your nodes and guests.");
                    ui.add_space(12.0);
                    card(ui, |ui| {
                        let mut enter = false;
                        ui.add_enabled_ui(self.work.is_none(), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.selectable_value(&mut self.token_auth, false, "Password");
                                ui.selectable_value(&mut self.token_auth, true, "API token");
                            });
                            field(
                                ui,
                                "Server URL",
                                &mut self.base,
                                "https://pve.example:8006",
                                false,
                            );
                            let (identity_label, identity_hint, secret_label) = if self.token_auth {
                                ("Token ID", "user@realm!token", "Token secret")
                            } else {
                                ("Username", "user@realm", "Password")
                            };
                            field(ui, identity_label, &mut self.identity, identity_hint, false);
                            let secret = field(ui, secret_label, &mut self.secret, "", true);
                            enter = secret.lost_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        });
                        let ready = self.work.is_none()
                            && !self.base.trim().is_empty()
                            && !self.identity.trim().is_empty()
                            && !self.secret.is_empty();
                        if ui
                            .add_enabled(
                                ready,
                                primary("Connect").min_size(egui::vec2(ui.available_width(), 38.0)),
                            )
                            .clicked()
                            || (ready && enter)
                        {
                            self.connect(ui.ctx());
                        }
                        self.feedback(ui);
                    });
                    ui.add_space(12.0);
                    caption(ui, "EXPLORE A DEMO");
                    ui.add_enabled_ui(self.work.is_none(), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Cluster demo").clicked() {
                                self.enter_demo(false);
                            }
                            if ui.button("Standalone demo").clicked() {
                                self.enter_demo(true);
                            }
                        });
                    });
                });
            });
        });
    }

    pub fn workspace(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 740.0;
        let navigation_frame = egui::Frame::new().fill(CHARCOAL).inner_margin(12);
        if wide {
            egui::Panel::left("navigation")
                .exact_size(184.0)
                .frame(navigation_frame)
                .show_inside(ui, |ui| self.navigation(ui, true));
        } else {
            egui::Panel::top("compact_navigation")
                .frame(navigation_frame)
                .show_inside(ui, |ui| self.navigation(ui, false));
        }
        if self.inventory.is_none() {
            return;
        }
        ui.scope(|ui| {
            ui.visuals_mut().clone_from(&palette(false));
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(IVORY)
                        .inner_margin(if wide { 24 } else { 12 }),
                )
                .show_inside(ui, |ui| {
                    let (heading, refresh) = match self.page {
                        Page::Inventory => ("Guest inventory", "Refresh inventory"),
                        Page::Hosts => ("Hosts", "Refresh inventory"),
                        Page::Cluster => ("Cluster", "Refresh inventory"),
                        Page::Activity => ("Activity", "Refresh tasks"),
                    };
                    ui.horizontal_wrapped(|ui| {
                        caption(ui, "PROXMOX VE");
                        if self.demo {
                            muted(ui, "Demo session");
                        } else if let Some(session) = &self.session {
                            muted(ui, session.display_name());
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        title(ui, heading);
                        if ui
                            .add_enabled(self.work.is_none(), egui::Button::new(refresh))
                            .clicked()
                        {
                            if self.page == Page::Activity {
                                self.refresh_activity(ui.ctx());
                            } else {
                                self.refresh(ui.ctx());
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| self.feedback(ui));
                    ui.add_space(4.0);
                    match self.page {
                        Page::Inventory => self.inventory_view(ui),
                        Page::Hosts => self.hosts(ui),
                        Page::Cluster => self.cluster(ui),
                        Page::Activity => self.activity(ui),
                    }
                });
        });
    }

    fn navigation(&mut self, ui: &mut Ui, wide: bool) {
        let clustered = self
            .inventory
            .as_ref()
            .is_some_and(|inventory| matches!(inventory.membership, Membership::Cluster { .. }));
        brand(ui);
        ui.add_space(if wide { 20.0 } else { 2.0 });
        let links = |ui: &mut Ui, app: &mut Self| {
            for (page, label) in [
                (Page::Inventory, "Inventory"),
                (Page::Hosts, "Hosts"),
                (Page::Cluster, "Cluster"),
                (Page::Activity, "Activity"),
            ] {
                if page == Page::Cluster && !clustered {
                    continue;
                }
                let current = app.page == page;
                let label = RichText::new(label)
                    .color(if current { CHARCOAL } else { IVORY })
                    .strong();
                let mut button = if wide {
                    egui::Button::selectable(current, (label, egui::Atom::grow()))
                        .min_size(egui::vec2(ui.available_width(), 36.0))
                } else {
                    egui::Button::selectable(current, label)
                };
                if current {
                    button = button.fill(CORAL).stroke(egui::Stroke::new(1.0_f32, CORAL));
                }
                if ui.add(button).clicked() {
                    app.page = page;
                }
            }
        };
        let disconnect = |ui: &mut Ui, app: &mut Self| {
            if ui
                .add_enabled(
                    app.work.is_none(),
                    egui::Button::new(if app.demo { "Exit demo" } else { "Disconnect" }),
                )
                .clicked()
            {
                app.disconnect();
            }
        };
        if wide {
            egui::ScrollArea::vertical().show(ui, |ui| {
                caption(ui, "WORKSPACE");
                links(ui, self);
                ui.add_space(14.0);
                ui.separator();
                disconnect(ui, self);
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                links(ui, self);
                disconnect(ui, self);
            });
        }
    }

    fn feedback(&self, ui: &mut Ui) {
        if let Some(work) = &self.work {
            ui.spinner();
            muted(ui, work.label);
        } else if let Some(notice) = &self.notice {
            ui.label(RichText::new(notice.message).color(
                match (ui.visuals().dark_mode, notice.error) {
                    (true, true) => CORAL,
                    (true, false) => Color32::from_rgb(119, 218, 170),
                    (false, true) => RUST,
                    (false, false) => EMERALD,
                },
            ));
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

    fn inventory_content(&mut self, ui: &mut Ui, split: bool) {
        self.summary(ui);
        ui.add_space(4.0);
        card(ui, |ui| {
            field(
                ui,
                "Search guests",
                &mut self.search,
                "Name, ID, host, or status",
                false,
            );
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.kind, None, "All guests");
                ui.selectable_value(&mut self.kind, Some(Kind::Vm), "VMs");
                ui.selectable_value(&mut self.kind, Some(Kind::Container), "LXC");
                egui::ComboBox::from_id_salt("guest_status")
                    .selected_text(self.status.label())
                    .show_ui(ui, |ui| {
                        for status in [Status::Any, Status::Running, Status::Stopped] {
                            ui.selectable_value(&mut self.status, status, status.label());
                        }
                    });
            });
        });
        ui.add_space(4.0);
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        let search = self.search.trim().to_lowercase();
        let guests: Vec<_> = snapshot
            .guests
            .iter()
            .filter(|guest| {
                self.kind.is_none_or(|kind| kind == guest.key.kind)
                    && (self.status == Status::Any
                        || guest.status.eq_ignore_ascii_case(self.status.label()))
                    && (search.is_empty()
                        || guest.title().to_lowercase().contains(&search)
                        || guest.node.to_lowercase().contains(&search)
                        || guest.status.to_lowercase().contains(&search)
                        || guest.key.id.to_string().contains(&search))
            })
            .collect();
        if self
            .selected
            .as_ref()
            .is_some_and(|key| !guests.iter().any(|guest| &guest.key == key))
        {
            self.selected = None;
        }
        let list_heading = |ui: &mut Ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Resources");
                muted(
                    ui,
                    format!("{} of {} guests", guests.len(), snapshot.guests.len()),
                );
            });
        };
        let mut console = None;
        let mut confirmation = None;
        let next_selection = if split {
            let mut selection = None;
            ui.columns(2, |columns| {
                list_heading(&mut columns[0]);
                egui::ScrollArea::vertical()
                    .id_salt("guest_rows")
                    .show(&mut columns[0], |ui| {
                        selection = self.guest_rows(ui, &guests);
                    });
                egui::ScrollArea::vertical()
                    .id_salt("guest_detail")
                    .show(&mut columns[1], |ui| {
                        self.guest_detail(
                            ui,
                            &guests,
                            selection.as_ref(),
                            &mut console,
                            &mut confirmation,
                        );
                    });
            });
            selection
        } else {
            let detail_anchor = ui.next_widget_position();
            if self.selected.is_some() {
                self.guest_detail(ui, &guests, None, &mut console, &mut confirmation);
            }
            list_heading(ui);
            let selection = self.guest_rows(ui, &guests);
            if selection.is_some() {
                ui.scroll_to_rect(
                    egui::Rect::from_min_size(detail_anchor, egui::Vec2::ZERO),
                    Some(egui::Align::Min),
                );
            }
            selection
        };
        if let Some(key) = next_selection {
            self.selected = Some(key);
        }
        if let Some((node, key)) = console {
            self.console(ui.ctx(), node, key);
        }
        if confirmation.is_some() {
            self.confirmation = confirmation;
            self.focus_confirmation = true;
        }
    }

    fn summary(&self, ui: &mut Ui) {
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        let online = snapshot
            .hosts
            .iter()
            .filter(|(_, status)| status.eq_ignore_ascii_case("online"))
            .count();
        let mut vms = (0, 0);
        let mut containers = (0, 0);
        for guest in &snapshot.guests {
            let count = match guest.key.kind {
                Kind::Vm => &mut vms,
                Kind::Container => &mut containers,
            };
            count.0 += 1;
            count.1 += usize::from(guest.status.eq_ignore_ascii_case("running"));
        }
        let metrics = [
            ("Nodes", snapshot.hosts.len(), format!("{online} online")),
            ("Virtual machines", vms.0, format!("{} running", vms.1)),
            (
                "LXC containers",
                containers.0,
                format!("{} running", containers.1),
            ),
        ];
        let width = ui.available_width();
        if width >= 390.0 {
            ui.columns(3, |columns| {
                for (column, (label, count, status)) in columns.iter_mut().zip(metrics) {
                    card(column, |ui| {
                        caption(ui, label);
                        ui.label(RichText::new(count.to_string()).size(29.0).strong());
                        ui.label(RichText::new(status).size(12.0).color(EMERALD));
                    });
                }
            });
        } else {
            card(ui, |ui| {
                for (label, count, status) in metrics {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{count} {label}")).strong());
                        ui.label(RichText::new(status).size(12.0).color(EMERALD));
                    });
                }
            });
        }
    }

    fn guest_rows(&self, ui: &mut Ui, guests: &[&Guest]) -> Option<crate::GuestKey> {
        if guests.is_empty() {
            muted(ui, "No guests match the current filters.");
        }
        let mut selected = None;
        for guest in guests {
            let current = self.selected.as_ref() == Some(&guest.key);
            let mut label = egui::text::LayoutJob::default();
            label.append(
                guest.title(),
                0.0,
                egui::TextFormat::simple(egui::FontId::proportional(15.0), INK),
            );
            label.append(
                &format!(
                    "\n{} {}   ·   {}   ·   ",
                    guest.key.kind.label(),
                    guest.key.id,
                    guest.node
                ),
                0.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), MUTED),
            );
            label.append(
                &guest.status,
                0.0,
                egui::TextFormat::simple(
                    egui::FontId::proportional(12.0),
                    state_color(&guest.status),
                ),
            );
            let mut button = egui::Button::selectable(current, (label, egui::Atom::grow()))
                .frame_when_inactive(true)
                .corner_radius(7)
                .min_size(egui::vec2(ui.available_width(), 46.0));
            if current {
                button = button.fill(PEACH).stroke(egui::Stroke::new(1.0_f32, RUST));
            }
            if ui.add(button).clicked() {
                selected = Some(guest.key.clone());
            }
        }
        selected
    }

    fn guest_detail(
        &self,
        ui: &mut Ui,
        guests: &[&Guest],
        selection: Option<&crate::GuestKey>,
        console: &mut Option<(String, crate::GuestKey)>,
        confirmation: &mut Option<Confirmation>,
    ) {
        let selected = selection.or(self.selected.as_ref());
        let Some(guest) = guests.iter().find(|guest| Some(&guest.key) == selected) else {
            card(ui, |ui| {
                ui.heading("Guest details");
                muted(
                    ui,
                    "Select a resource to inspect its status or open its console.",
                );
            });
            return;
        };
        card(ui, |ui| {
            caption(ui, "GUEST DETAILS");
            ui.heading(guest.title());
            state(ui, &guest.status);
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                caption(ui, "RESOURCE");
                ui.label(
                    RichText::new(format!("{} {}", guest.key.kind.label(), guest.key.id))
                        .monospace(),
                );
            });
            ui.horizontal_wrapped(|ui| {
                caption(ui, "NODE");
                ui.label(&guest.node);
            });
            ui.separator();
            let pending = self.activity.iter().any(|task| {
                task.action.key == guest.key
                    && task.exit_status.is_none()
                    && !task.status.eq_ignore_ascii_case("stopped")
            });
            if pending {
                muted(
                    ui,
                    "Power task pending. Refresh tasks in Activity for its status.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.work.is_none(), primary("Open console"))
                    .clicked()
                {
                    *console = Some((guest.node.clone(), guest.key.clone()));
                }
                for power in [Power::Start, Power::Shutdown, Power::Reboot] {
                    if ui
                        .add_enabled(
                            self.work.is_none() && !pending && power.available(&guest.status),
                            egui::Button::new(power.label()),
                        )
                        .clicked()
                    {
                        *confirmation = Some(Confirmation {
                            key: guest.key.clone(),
                            title: guest.title().into(),
                            node: guest.node.clone(),
                            power,
                        });
                    }
                }
            });
        });
    }

    fn hosts(&self, ui: &mut Ui) {
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        muted(
            ui,
            match &snapshot.membership {
                Membership::Standalone => "Standalone server".into(),
                Membership::Cluster { name, .. } => format!("Cluster: {name}"),
                Membership::Unknown => "Cluster membership could not be determined.".into(),
            },
        );
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.summary(ui);
            ui.add_space(4.0);
            if snapshot.hosts.is_empty() {
                muted(ui, "No hosts are visible.");
            }
            for (host, status) in &snapshot.hosts {
                card(ui, |ui| {
                    ui.heading(host);
                    state(ui, status);
                    let count = snapshot
                        .guests
                        .iter()
                        .filter(|guest| guest.node == *host)
                        .count();
                    muted(ui, format!("{count} guests"));
                });
            }
        });
    }

    fn cluster(&self, ui: &mut Ui) {
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        if let Membership::Cluster { name, quorate } = &snapshot.membership {
            egui::ScrollArea::vertical().show(ui, |ui| {
                card(ui, |ui| {
                    ui.heading(name);
                    state(ui, if *quorate { "Quorate" } else { "No quorum" });
                    muted(ui, format!("{} visible hosts", snapshot.hosts.len()));
                });
                for (host, status) in &snapshot.hosts {
                    card(ui, |ui| {
                        ui.heading(host);
                        state(ui, status);
                    });
                }
            });
        }
    }

    fn activity(&self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.activity.is_empty() {
                muted(ui, "Submitted power actions will appear here.");
            }
            for task in self.activity.iter().rev() {
                card(ui, |ui| {
                    ui.heading(format!(
                        "{} · {}",
                        task.action.power.label(),
                        task.action.title
                    ));
                    muted(
                        ui,
                        format!(
                            "{} {}  ·  {}",
                            task.action.key.kind.label(),
                            task.action.key.id,
                            task.action.node
                        ),
                    );
                    ui.horizontal_wrapped(|ui| {
                        state(ui, &task.status);
                        if let Some(exit) = &task.exit_status {
                            ui.label(format!("Exit status: {exit}"));
                        }
                        if task.refresh_failed {
                            ui.label(RichText::new("Status refresh failed").color(AMBER));
                        }
                    });
                    ui.add(
                        egui::Label::new(RichText::new(&task.upid).monospace().color(MUTED))
                            .wrap()
                            .selectable(true),
                    );
                });
            }
        });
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
