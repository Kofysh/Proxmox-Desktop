use super::*;

fn nav_icon(ui: &Ui, page: Page, center: egui::Pos2, color: Color32) {
    let pen = egui::Stroke::new(1.5_f32, color);
    let point = |x, y| center + egui::vec2(x, y);
    let line = |a, b, c, d| ui.painter().line_segment([point(a, b), point(c, d)], pen);
    let frame = |x, y, w, h| {
        ui.painter().rect_stroke(
            egui::Rect::from_min_size(point(x, y), egui::vec2(w, h)),
            1.5,
            pen,
            egui::StrokeKind::Inside,
        )
    };
    match page {
        Page::Administration => {
            for y in [-6., 0., 6.] {
                line(-8., y, 8., y);
                let x = if y == 0. { -4. } else { 4. };
                ui.painter().circle_filled(point(x,y),2.6,color);
            }
        }
        Page::Inventory => {
            for y in [-7., 1.] {
                for x in [-7., 1.] {
                    frame(x, y, 6., 6.);
                }
            }
        }
        Page::Hosts => {
            for y in [-7., 1.] {
                frame(-8., y, 16., 6.);
                line(-5., y + 3., -3., y + 3.);
            }
        }
        Page::Cluster => {
            line(0., -3., 0., 1.);
            line(-5., 1., 5., 1.);
            for x in [-5., 5.] {
                line(x, 1., x, 4.);
                frame(x - 2.5, 4., 5., 4.);
            }
            frame(-3., -8., 6., 5.);
        }
        Page::Activity => {
            ui.painter().add(egui::Shape::line(
                vec![
                    point(-8., 1.),
                    point(-4., 1.),
                    point(-1., -6.),
                    point(2., 6.),
                    point(5., -1.),
                    point(8., -1.),
                ],
                pen,
            ));
        }
    }
}

impl Desktop {
    pub fn workspace(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let wide = ui.available_width() >= 780.0;
        let navigation_frame = egui::Frame::new().fill(rail()).inner_margin(if wide {
            egui::Margin::symmetric(14, 12)
        } else {
            egui::Margin::symmetric(12, 5)
        });
        if wide {
            egui::Panel::left("navigation")
                .exact_size(252.0)
                .frame(navigation_frame)
                .show_inside(ui, |ui| self.navigation(ui, true));
        } else {
            egui::Panel::top("compact_navigation")
                .frame(navigation_frame)
                .show_inside(ui, |ui| self.navigation(ui, false));
        }
        let Some(snapshot) = &self.inventory else {
            return;
        };
        let context = match &snapshot.membership {
            Membership::Cluster { name, .. } => name.as_str(),
            _ if snapshot.hosts.len() == 1 => snapshot.hosts[0].0.as_str(),
            _ => "Proxmox VE",
        }
        .to_owned();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(charcoal()).inner_margin(if wide {
                egui::Margin::symmetric(24, 16)
            } else {
                egui::Margin::symmetric(12, 8)
            }))
            .show_inside(ui, |ui| {
                if self.auxiliary_active() {
                    self.leave_console();
                    if self.settings_open { self.preferences(ui); }
                    else if self.finder { self.finder_ui(ui); }
                    else if self.pbs_open { self.backup_server(ui); }
                    else { self.management_ui(ui); }
                    return;
                }
                #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
                {
                    if self.confirmation.is_some() { self.consoles.leave(); }
                    if self.consoles.show(ui, frame) { return; }
                }
                let heading = match self.page {
                    Page::Administration => "Administration",
                    Page::Inventory => crate::language::tr("Inventory"),
                    Page::Hosts => crate::language::tr("Hosts"),
                    Page::Cluster => "Cluster",
                    Page::Activity => crate::language::tr("Activity"),
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::language::tr("Workspace")).color(muted_ink()).size(12.0));
                    ui.label(RichText::new("/").color(muted_ink()).size(12.0));
                    ui.add(egui::Label::new(RichText::new(context).size(12.0)).truncate());
                });
                let create = matches!(self.page, Page::Inventory | Page::Hosts | Page::Administration);
                let actions = |ui: &mut Ui, app: &mut Self| {
                    if ui.add_enabled(app.work.is_none(), egui::Button::new(crate::tr("↻   Refresh"))).clicked() {
                        if app.page == Page::Activity { app.refresh_activity(ui.ctx()); }
                        else { app.refresh(ui.ctx()); }
                    }
                    if create {
                        if ui.add_enabled(app.work.is_none(), egui::Button::new(crate::tr("Create container"))).clicked() {
                            app.admin.create_guest(Kind::Container);
                            app.page = Page::Administration;
                        }
                        if ui.add_enabled(app.work.is_none(), primary(crate::tr("Create VM"))).clicked() {
                            app.admin.create_guest(Kind::Vm);
                            app.page = Page::Administration;
                        }
                    }
                };
                if ui.available_width() >= 710.0 {
                    ui.horizontal(|ui| {
                        title(ui, heading);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| actions(ui, self));
                    });
                } else {
                    title(ui, heading);
                    ui.horizontal_wrapped(|ui| actions(ui, self));
                }
                if self.session.is_some() || crate::preferences::readonly() {
                    ui.horizontal_wrapped(|ui| {
                        if crate::preferences::readonly() {
                            ui.colored_label(amber(), crate::language::tr("Read only"));
                        }
                        if self.session.is_none() { return; }
                        let mut live = !self.live_paused;
                        if ui.checkbox(&mut live, crate::language::tr("Live updates")).changed() {
                            self.live_paused = !live;
                        }
                        if !self.inventory_fresh(std::time::Instant::now()) {
                            ui.label(RichText::new(crate::language::tr("Inventory out of date")).color(amber()))
                                .on_hover_text(self.inventory_error.unwrap_or(
                                    "Refresh the inventory before issuing power commands.",
                                ));
                            if self.page == Page::Activity
                                && ui
                                    .add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("Refresh inventory")))
                                    .clicked()
                            {
                                self.refresh(ui.ctx());
                            }
                        } else {
                            muted(ui, crate::language::tr("Inventory up to date"));
                        }
                    });
                }
                if self.work.is_some() || self.notice.is_some() {
                    ui.horizontal_wrapped(|ui| self.feedback(ui));
                }
                ui.add_space(if wide { 5.0 } else { 2.0 });
                ui.separator();
                ui.add_space(if wide { 10.0 } else { 4.0 });
                match self.page {
                    Page::Administration => self.administration(ui),
                    Page::Inventory => self.inventory_view(ui),
                    Page::Hosts => self.hosts(ui),
                    Page::Cluster => self.cluster(ui),
                    Page::Activity => self.activity(ui),
                }
            });
    }

    fn navigation(&mut self, ui: &mut Ui, wide: bool) {
        let clustered = self
            .inventory
            .as_ref()
            .is_some_and(|snapshot| matches!(snapshot.membership, Membership::Cluster { .. }));
        let links = |ui: &mut Ui, app: &mut Self| {
            for (page, label) in [
                (Page::Inventory, crate::language::tr("Inventory")),
                (Page::Administration, "Administration"),
                (Page::Hosts, crate::language::tr("Hosts")),
                (Page::Cluster, "Cluster"),
                (Page::Activity, crate::language::tr("Activity")),
            ] {
                if page == Page::Cluster && !clustered {
                    continue;
                }
                if wide && page == Page::Activity { ui.add_space(8.0); caption(ui, crate::language::tr("Monitoring")); }
                let active = app.page == page && !app.auxiliary_active();
                #[cfg(all(feature = "embedded-console", any(windows, target_os = "linux")))]
                let active = active && !app.consoles.is_active();
                if !wide {
                    if ui.selectable_label(active, label).clicked() {
                        app.navigate(page);
                    }
                    continue;
                }
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 35.0),
                    egui::Sense::click(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        ui.is_enabled(),
                        active,
                        label,
                    )
                });
                let color = if active {
                    coral()
                } else if response.hovered() {
                    ivory()
                } else {
                    muted_ink()
                };
                if active || response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(
                        rect,
                        7,
                        if active {
                            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(51, 36, 29) }
                        } else {
                            dark_card()
                        },
                    );
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        7,
                        egui::Stroke::new(1_f32, coral()),
                        egui::StrokeKind::Inside,
                    );
                }
                let origin = rect.left_center();
                nav_icon(ui, page, origin + egui::vec2(17., 0.), color);
                ui.painter().text(
                    origin + egui::vec2(36., 0.),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(14.0),
                    color,
                );
                if active {
                    let indicator = egui::Rect::from_center_size(rect.left_center() + egui::vec2(2.0, 0.0), egui::vec2(3.0, 22.0));
                    ui.painter().rect_filled(indicator, 2, coral());
                }
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.navigate(page);
                }
            }
        };
        let disconnect = |ui: &mut Ui, app: &mut Self| {
            if ui
                .add_enabled(
                    app.work.as_ref().is_none_or(|work| work.kind.automatic()),
                    egui::Button::new(if app.demo { crate::language::tr("Exit demo") } else { crate::language::tr("Disconnect") })
                        .min_size(egui::vec2(if wide { ui.available_width() } else { 0.0 }, 30.0)),
                )
                .clicked()
            {
                app.disconnect();
            }
        };
        if wide {
            egui::Panel::bottom("navigation_footer")
                .exact_size(132.0)
                .frame(egui::Frame::NONE)
                .show_inside(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 5.0;
                    ui.separator();
                    let session = if self.demo {
                        crate::language::tr("Demo session")
                    } else {
                        self.session.as_ref().map_or(crate::language::tr("Connected"), |s| s.display_name())
                    };
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 3., if self.demo { coral() } else { emerald() });
                        ui.add(egui::Label::new(RichText::new(session).size(12.0)).truncate()).on_hover_text(session);
                    });
                    if navigation_action(ui, crate::tr("Settings"), self.settings_open) {
                        self.open_auxiliary(crate::Auxiliary::Settings);
                    }
                    disconnect(ui, self);
                });
            if self.inventory.is_none() { return; }
            brand(ui);
            ui.add_space(8.0);
            egui::Frame::new().fill(dark_card()).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let name = self.workspace_label();
                ui.add(egui::Label::new(RichText::new(&name).size(12.0).strong()).truncate()).on_hover_text(name);
                if self.session.is_some() || !self.parked.is_empty() {
                    self.server_list(ui);
                }
            });
            if self.inventory.is_none() { return; }
            ui.separator();
            ui.add_space(6.0);
            egui::ScrollArea::vertical().id_salt("navigation_scroll").auto_shrink([false, false]).show(ui, |ui| {
                self.search_button(ui);
                ui.add_space(10.0);
                caption(ui, crate::language::tr("Infrastructure"));
                links(ui, self);
                ui.add_space(8.0);
                if ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.quick_list(ui)).inner { self.navigate(Page::Administration); }
                ui.add_space(8.0);
                caption(ui, crate::language::tr("Tools"));
                self.management_actions(ui);
                self.host_terminal_menu(ui);
                if !self.auxiliary_active() && self.page == Page::Administration && let Some(snapshot) = &self.inventory {
                    ui.add_space(8.0);
                    caption(ui, crate::language::tr("Resources"));
                    ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.tree(ui,snapshot));
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                links(ui, self);
                self.server_menu(ui);
                if ui.button(crate::language::tr("Search")).clicked() { self.open_auxiliary(crate::Auxiliary::Search); }
                if ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.quick_menu(ui)).inner { self.navigate(Page::Administration); }
                crate::view::dropdown(ui,"tools",crate::language::tr("Tools"),140.0, |ui| {
                    ui.set_min_width(210.0);
                    self.management_actions(ui);
                    self.host_terminal_menu(ui);
                });
                if !self.auxiliary_active() && self.page == Page::Administration && let Some(snapshot) = &self.inventory {
                    crate::view::dropdown(ui,"resources",crate::language::tr("Resources"),170.0, |ui| {
                        ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.tree(ui,snapshot));
                    });
                }
                if ui.button(crate::language::tr("Settings")).clicked() { self.open_auxiliary(crate::Auxiliary::Settings); }
                disconnect(ui, self);
            });
        }
    }

    fn host_terminal_menu(&mut self, ui: &mut Ui) {
        let (Some(session), Some(snapshot)) = (self.session.clone(), self.inventory.as_ref()) else { return; };
        let mut terminal = None;
        crate::view::dropdown(ui,"host_terminal",crate::language::tr("Host terminal"),220.0, |ui| {
            for (name, status) in &snapshot.hosts {
                if ui.add_enabled(!crate::preferences::readonly() && status == "online" && self.work.is_none(), egui::Button::new(name.as_str())).clicked() {
                    terminal = Some(name.clone());
                    ui.close();
                }
            }
        });
        if let Some(node) = terminal {
            self.start_work(ui.ctx(), crate::WorkKind::Console, "Opening terminal…", move || session.terminal(&node));
        }
    }
}
