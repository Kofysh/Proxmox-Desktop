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
        let navigation_frame = egui::Frame::new().fill(RAIL).inner_margin(if wide {
            egui::Margin::symmetric(15, 25)
        } else {
            egui::Margin::symmetric(12, 5)
        });
        if wide {
            egui::Panel::left("navigation")
                .exact_size(181.0)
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
            .frame(egui::Frame::new().fill(CHARCOAL).inner_margin(if wide {
                egui::Margin::symmetric(25, 20)
            } else {
                egui::Margin::symmetric(12, 8)
            }))
            .show_inside(ui, |ui| {
                let heading = match self.page {
                    Page::Inventory => "Inventory",
                    Page::Hosts => "Hosts",
                    Page::Cluster => "Cluster",
                    Page::Activity => "Activity",
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Workspace").color(MUTED).size(12.0));
                    ui.label(RichText::new("/").color(MUTED).size(12.0));
                    ui.add(egui::Label::new(RichText::new(context).size(12.0)).truncate());
                });
                ui.horizontal(|ui| {
                    title(ui, heading);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(self.work.is_none(), egui::Button::new("↻   Refresh"))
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
                if self.work.is_some() || self.notice.is_some() {
                    ui.horizontal_wrapped(|ui| self.feedback(ui));
                }
                ui.add_space(if wide { 9.0 } else { 2.0 });
                match self.page {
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
                (Page::Inventory, "Inventory"),
                (Page::Hosts, "Hosts"),
                (Page::Cluster, "Cluster"),
                (Page::Activity, "Activity"),
            ] {
                if page == Page::Cluster && !clustered {
                    continue;
                }
                let active = app.page == page;
                if !wide {
                    if ui.selectable_label(active, label).clicked() {
                        app.page = page;
                    }
                    continue;
                }
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 39.0),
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
                    CORAL
                } else if response.hovered() {
                    IVORY
                } else {
                    MUTED
                };
                if active || response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(
                        rect,
                        7,
                        if active {
                            Color32::from_rgb(53, 39, 29)
                        } else {
                            DARK_CARD
                        },
                    );
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        7,
                        egui::Stroke::new(1_f32, CORAL),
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
                        CORAL,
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
                    app.work.is_none(),
                    egui::Button::new(if app.demo { "Exit demo" } else { "Disconnect" })
                        .frame(false),
                )
                .clicked()
            {
                app.disconnect();
            }
        };
        if wide {
            brand(ui);
            ui.add_space(31.0);
            caption(ui, "WORKSPACE");
            links(ui, self);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                disconnect(ui, self);
                let session = if self.demo {
                    "Demo session"
                } else {
                    self.session
                        .as_ref()
                        .map_or("Connected", |s| s.display_name())
                };
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 8.), egui::Sense::hover());
                    ui.painter().circle_filled(
                        r.center(),
                        3.,
                        if self.demo { CORAL } else { EMERALD },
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
                disconnect(ui, self);
            });
        }
    }
}
