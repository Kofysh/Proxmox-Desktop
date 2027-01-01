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
    pub fn workspace(&mut self, ui: &mut Ui) {
        let wide = ui.available_width() >= 780.0;
        let navigation_frame = egui::Frame::new().fill(rail()).inner_margin(if wide {
            egui::Margin::symmetric(14, 18)
        } else {
            egui::Margin::symmetric(12, 5)
        });
        if wide {
            egui::Panel::left("navigation")
                .exact_size(if self.page == Page::Administration { 246.0 } else { 218.0 })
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
                ui.horizontal(|ui| {
                    title(ui, heading);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("↻   Refresh")))
                            .clicked()
                        {
                            if self.page == Page::Activity {
                                self.refresh_activity(ui.ctx());
                            } else {
                                self.refresh(ui.ctx());
                            }
                        }
                    });
                });
                if self.session.is_some() {
                    ui.horizontal_wrapped(|ui| {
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
                ui.add_space(if wide { 9.0 } else { 2.0 });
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
                let active = app.page == page;
                if !wide {
                    if ui.selectable_label(active, label).clicked() {
                        app.page = page;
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
                            if light() { Color32::from_rgb(255,224,201) } else { Color32::from_rgb(53, 39, 29) }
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
                    ui.painter().circle_filled(
                        rect.right_center() - egui::vec2(12., 0.),
                        2.5,
                        coral(),
                    );
                }
                if response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    app.page = page;
                }
            }
        };
        let disconnect = |ui: &mut Ui, app: &mut Self| {
            if ui
                .add_enabled(
                    app.work.as_ref().is_none_or(|work| work.kind.automatic()),
                    egui::Button::new(if app.demo { crate::language::tr("Exit demo") } else { crate::language::tr("Disconnect") })
                        .frame(false),
                )
                .clicked()
            {
                app.disconnect();
            }
        };
        if wide {
            brand(ui);
            ui.add_space(20.0);
            caption(ui, crate::language::tr("Infrastructure"));
            links(ui, self);
            ui.add_space(6.0);
            if ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.quick_menu(ui)).inner { self.page = Page::Administration; }
            if self.page == Page::Administration && let Some(snapshot) = &self.inventory {
                ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.tree(ui,snapshot));
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                disconnect(ui, self);
                let session = if self.demo {
                    crate::language::tr("Demo session")
                } else {
                    self.session
                        .as_ref()
                        .map_or(crate::language::tr("Connected"), |s| s.display_name())
                };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(
                        r.center(),
                        3.,
                        if self.demo { coral() } else { emerald() },
                    );
                    ui.add(egui::Label::new(RichText::new(session).size(13.)).truncate())
                        .on_hover_text(session);
                });
                ui.separator();
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                links(ui, self);
                if ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.quick_menu(ui)).inner { self.page = Page::Administration; }
                if self.page == Page::Administration && let Some(snapshot) = &self.inventory {
                    ui.menu_button(crate::language::tr("Resources"), |ui| {
                        ui.add_enabled_ui(self.work.is_none(), |ui| self.admin.tree(ui,snapshot));
                    });
                }
                disconnect(ui, self);
            });
        }
    }
}
