use super::*;
use crate::machine_query;

impl Desktop {
    pub(super) fn inventory_content(&mut self, ui: &mut Ui, split: bool) {
        self.summary(ui);
        ui.add_space(8.0);
        let search_width = if ui.available_width() > 650.0 {
            (ui.available_width() - 320.0).min(340.0)
        } else {
            ui.available_width() - 26.0
        };
        ui.horizontal_wrapped(|ui| {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .desired_width(search_width)
                    .margin(egui::Margin::symmetric(11, 9))
                    .hint_text(crate::language::tr("Search by name, ID, host, server or tag")),
            );
            search.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, crate::language::tr("Search guests"))
            });
            ui.selectable_value(&mut self.kind, None, crate::language::tr("All"));
            ui.selectable_value(&mut self.kind, Some(Kind::Vm), "VMs");
            ui.selectable_value(&mut self.kind, Some(Kind::Container), "LXC");
            egui::ComboBox::from_id_salt("guest_status")
                .width(100.0)
                .selected_text(self.status.label())
                .show_ui(ui, |ui| {
                    for status in [Status::Any, Status::Running, Status::Stopped] {
                        ui.selectable_value(&mut self.status, status, status.label());
                    }
                });
            egui::ComboBox::from_id_salt("guest_sort")
                .width(108.0)
                .selected_text(self.sort.label())
                .show_ui(ui, |ui| {
                    for sort in crate::Sort::all() {
                        ui.selectable_value(&mut self.sort, sort, sort.label());
                    }
                });
        });
        ui.add_space(7.0);
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        let status_filter = match self.status {
            Status::Any => machine_query::StatusFilter::Any,
            Status::Running => machine_query::StatusFilter::Running,
            Status::Stopped => machine_query::StatusFilter::Stopped,
        };
        let guests = machine_query::apply(
            &snapshot.guests,
            &self.search,
            machine_query::TypeFilter::from_kind(self.kind),
            status_filter,
            self.sort,
        );
        if self
            .selected
            .as_ref()
            .is_some_and(|key| !guests.iter().any(|guest| &guest.key == key))
        {
            self.selected = None;
        }
        let list_heading = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                ui.label(display(crate::language::tr("Guests"), 20.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} / {}", guests.len(), snapshot.guests.len()))
                            .monospace()
                            .size(12.0)
                            .color(muted_ink()),
                    )
                    .on_hover_text(crate::language::tr("Visible guests / total guests"));
                });
            });
        };
        let mut console = None;
        let mut confirmation = None;
        let mut configuration = None;
        let mut guest_tools = None;
        let next_selection = if split {
            let mut selection = None;
            let detail_width = (ui.available_width() * 0.36).clamp(228.0, 365.0);
            let list_width = ui.available_width() - detail_width - ui.spacing().item_spacing.x;
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(list_width);
                    list_heading(ui);
                    egui::ScrollArea::vertical()
                        .id_salt("guest_rows")
                        .auto_shrink([false, false])
                        .show(ui, |ui| selection = self.guest_rows(ui, &guests));
                });
                ui.vertical(|ui| {
                    ui.set_width(detail_width);
                    egui::ScrollArea::vertical()
                        .id_salt("guest_detail")
                        .show(ui, |ui| {
                            self.guest_detail(
                                ui,
                                &guests,
                                selection.as_ref(),
                                &mut console,
                                &mut confirmation,
                                &mut configuration,
                                &mut guest_tools,
                            );
                        });
                });
            });
            selection
        } else {
            let list_anchor = ui.next_widget_position();
            list_heading(ui);
            let selection = self.guest_rows(ui, &guests);
            if selection.is_some() || self.selected.is_some() {
                ui.add_space(6.0);
                let detail_anchor = ui.next_widget_position();
                self.guest_detail(
                    ui,
                    &guests,
                    selection.as_ref(),
                    &mut console,
                    &mut confirmation,
                    &mut configuration,
                    &mut guest_tools,
                );
                if ui.button(crate::language::tr("Back to guests")).clicked() {
                    ui.scroll_to_rect(
                        egui::Rect::from_min_size(list_anchor, egui::Vec2::ZERO),
                        Some(egui::Align::Min),
                    );
                } else if selection.is_some() {
                    ui.scroll_to_rect(
                        egui::Rect::from_min_size(detail_anchor, egui::Vec2::ZERO),
                        Some(egui::Align::Min),
                    );
                }
            }
            selection
        };
        if let Some(key) = next_selection {
            self.selected = Some(key);
        }
        if let Some((node, key)) = console {
            self.console(ui.ctx(), node, key);
        }
        if let Some((node, key)) = configuration {
            self.admin.guest(&node, &key);
            self.page = Page::Administration;
        }
        if let Some(key) = guest_tools {
            self.selected = Some(key);
            self.open_guest_operations();
        }
        if confirmation.is_some() {
            self.confirmation = confirmation;
            self.focus_confirmation = true;
        }
    }

    pub(super) fn summary(&self, ui: &mut Ui) {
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
            (crate::language::tr("Hosts"), snapshot.hosts.len(), online, "online", emerald()),
            (crate::language::tr("Virtual machines"), vms.0, vms.1, "running", coral()),
            (
                crate::language::tr("LXC containers"),
                containers.0,
                containers.1,
                "running",
                SAND,
            ),
        ];
        if ui.available_width() >= 425.0 {
            ui.columns(3, |columns| {
                for (column, (name, total, active, unit, color)) in columns.iter_mut().zip(metrics)
                {
                    metric_card(column, name, total, active, unit, color);
                }
            });
        } else {
            card(ui, |ui| {
                for (name, total, active, unit, color) in metrics {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(total.to_string())
                                .size(18.0)
                                .strong()
                                .color(color),
                        );
                        ui.label(name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{active} {unit}")).color(muted_ink()));
                        });
                    });
                }
            });
        }
    }

    fn guest_rows(&self, ui: &mut Ui, guests: &[&Guest]) -> Option<crate::GuestKey> {
        if guests.is_empty() {
            ui.add_space(10.0);
            muted(ui, crate::language::tr("No guests match the current filters."));
        }
        let mut selected = None;
        for guest in guests {
            let current = self.selected.as_ref() == Some(&guest.key);
            let (row, response) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    true,
                    current,
                    format!(
                        "{}, {} {}, {}, {}",
                        guest.title(),
                        guest.key.kind.label(),
                        guest.key.id,
                        guest.node,
                        guest.status
                    ),
                )
            });
            if response.clicked() {
                selected = Some(guest.key.clone());
            }
            if !ui.is_rect_visible(row) {
                continue;
            }
            let painter = ui.painter_at(row);
            let highlight = if light() { Color32::from_rgb(255, 231, 211) } else { Color32::from_rgb(54, 43, 38) };
            let fill = if current {
                highlight
            } else if response.hovered() {
                dark_card()
            } else {
                charcoal()
            };
            painter.rect_filled(row, 7, fill);
            if current {
                let bar = egui::Rect::from_center_size(
                    egui::pos2(row.left() + 2.0, row.center().y),
                    egui::vec2(2.5, 24.0),
                );
                painter.rect_filled(bar, 1, coral());
            }
            if response.has_focus() {
                painter.rect_stroke(
                    row,
                    6,
                    egui::Stroke::new(1.0_f32, coral()),
                    egui::StrokeKind::Inside,
                );
            }
            let icon_pos = egui::pos2(row.left() + 26.0, row.center().y);
            let ink = kind_color(guest.key.kind);
            painter.rect_filled(
                egui::Rect::from_center_size(icon_pos, egui::vec2(30.0, 30.0)),
                7,
                if current {
                    if light() { Color32::from_rgb(255, 218, 183) } else { highlight.gamma_multiply(1.24) }
                } else {
                    dark_card()
                },
            );
            guest_icon(&painter, icon_pos, guest.key.kind, ink);
            let status_ink = state_color(&guest.status);
            let status = painter.layout_no_wrap(
                guest.status.clone(),
                egui::FontId::proportional(12.0),
                status_ink,
            );
            let status_x = row.right() - 11.0 - status.size().x;
            painter.circle_filled(egui::pos2(status_x - 8.0, row.center().y), 2.5, status_ink);
            painter.galley(
                egui::pos2(status_x, row.center().y - status.size().y / 2.0),
                status,
                status_ink,
            );
            let text_x = row.left() + 51.0;
            let name_area = egui::Rect::from_min_max(
                egui::pos2(text_x, row.top()),
                egui::pos2((status_x - 17.0).max(text_x), row.bottom()),
            );
            let text = painter.with_clip_rect(name_area);
            let name_rect = text.text(
                egui::pos2(text_x, row.center().y - 1.0),
                egui::Align2::LEFT_BOTTOM,
                guest.title(),
                egui::FontId::proportional(15.0),
                ivory(),
            );
            let host_rect = text.text(
                egui::pos2(text_x, row.center().y + 1.0),
                egui::Align2::LEFT_TOP,
                format!(
                    "{} {}  ·  {}",
                    guest.key.kind.label(),
                    guest.key.id,
                    guest.node
                ),
                egui::FontId::monospace(11.0),
                muted_ink(),
            );
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if name_rect.right().max(host_rect.right()) > name_area.right() {
                response.on_hover_text(format!("{} · {}", guest.title(), guest.node));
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
        configuration: &mut Option<(String, crate::GuestKey)>,
        guest_tools: &mut Option<crate::GuestKey>,
    ) {
        let selected = selection.or(self.selected.as_ref());
        let Some(guest) = guests.iter().find(|guest| Some(&guest.key) == selected) else {
            card(ui, |ui| {
                ui.heading(crate::language::tr("Guest details"));
                muted(
                    ui,
                    crate::language::tr("Select a resource to inspect its status or open its console."),
                );
            });
            return;
        };
        card(ui, |ui| {
            guest_illustration(ui, guest.key.kind);
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{} / {}", guest.key.kind.label(), guest.key.id))
                        .monospace()
                        .size(11.0)
                        .color(muted_ink()),
                );
                state(ui, &guest.status);
            });
            ui.label(display(guest.title(), 23.0));
            muted(ui, format!("{} {}", if crate::preferences::fr() { "Hôte  ·" } else { "Host  ·" }, guest.node));
            if !guest.server.is_empty() {
                muted(ui, format!("{} {}", if crate::preferences::fr() { "Serveur  ·" } else { "Server  ·" }, guest.server));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("CPU {:.1}%", guest.cpu_percent()))
                        .monospace()
                        .size(12.0)
                        .color(muted_ink()),
                );
                ui.label(
                    RichText::new(format!("RAM {:.1}%", guest.mem_percent()))
                        .monospace()
                        .size(12.0)
                        .color(muted_ink()),
                );
                ui.label(
                    RichText::new(format!("{} {}", if crate::preferences::fr() { "Durée" } else { "Up" }, guest.uptime_label()))
                        .monospace()
                        .size(12.0)
                        .color(muted_ink()),
                );
            });
            let tags: Vec<_> = guest.tags().collect();
            if !tags.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for tag in tags {
                        ui.label(
                            RichText::new(tag)
                                .size(12.0)
                                .color(kind_color(Kind::Container)),
                        );
                    }
                });
            }
            ui.separator();
            let pending = self.activity.iter().any(|task| {
                task.action.key == guest.key && task.pending()
            });
            if pending {
                muted(
                    ui,
                    crate::language::tr("Power task pending. See Activity for its status."),
                );
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.work.is_none(),
                        primary(if cfg!(all(feature = "embedded-console", any(windows, target_os = "linux"))) { crate::language::tr("Open console") } else { crate::language::tr("Open console  ↗") }).min_size(egui::vec2(ui.available_width(), 35.0)),
                    )
                    .clicked()
                {
                    *console = Some((guest.node.clone(), guest.key.clone()));
                }
                if ui.add_enabled(self.work.is_none(), egui::Button::new(crate::language::tr("Configuration"))).clicked() {
                    *configuration = Some((guest.node.clone(), guest.key.clone()));
                }
                if ui.add_enabled(self.session.is_some(), egui::Button::new(crate::language::tr("Guest operations"))).clicked() {
                    *guest_tools = Some(guest.key.clone());
                }
                ui.separator();
                for power in [Power::Start, Power::Shutdown, Power::Reboot] {
                    if ui
                        .add_enabled(
                            self.power_allowed(
                                &guest.key,
                                &guest.node,
                                power,
                                std::time::Instant::now(),
                            ),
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
}

const SAND: Color32 = Color32::from_rgb(215, 188, 146);

fn kind_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Vm => coral(),
        Kind::Container => if light() { Color32::from_rgb(146, 104, 49) } else { SAND },
    }
}

fn metric_card(ui: &mut Ui, name: &str, total: usize, active: usize, unit: &str, color: Color32) {
    card(ui, |ui| {
        ui.label(RichText::new(name).size(13.0).color(muted_ink()));
        ui.horizontal_wrapped(|ui| {
            ui.label(display(total.to_string(), 35.0).color(ivory()));
            ui.label(
                RichText::new(format!("{active} {unit}"))
                    .size(12.0)
                    .color(color),
            );
        });
        let (rail, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
        let painter = ui.painter_at(rail);
        painter.rect_filled(rail, 1, dark_border());
        if total > 0 {
            let mut fill = rail;
            fill.max.x = rail.left() + rail.width() * active as f32 / total as f32;
            painter.rect_filled(fill, 1, color);
        }
        // Divisions show individual resources when there is room for each one.
        if total > 1 && total as f32 * 5.0 <= rail.width() {
            for i in 1..total {
                let x = rail.left() + i as f32 * rail.width() / total as f32;
                painter.vline(x, rail.y_range(), egui::Stroke::new(2.0_f32, dark_card()));
            }
        }
    });
}

fn guest_icon(painter: &egui::Painter, center: egui::Pos2, kind: Kind, ink: Color32) {
    let pen = egui::Stroke::new(1.3_f32, ink);
    let p = |x, y| center + egui::vec2(x, y);
    match kind {
        Kind::Vm => {
            painter.rect_stroke(
                egui::Rect::from_min_max(p(-7.0, -6.0), p(7.0, 3.0)),
                2,
                pen,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(0.0, 3.0), p(0.0, 6.0)], pen);
            painter.line_segment([p(-4.0, 6.0), p(4.0, 6.0)], pen);
        }
        Kind::Container => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(0.0, -8.0),
                    p(7.0, -4.0),
                    p(7.0, 4.0),
                    p(0.0, 8.0),
                    p(-7.0, 4.0),
                    p(-7.0, -4.0),
                ],
                pen,
            ));
            painter.line_segment([p(-7.0, -4.0), p(0.0, 0.0)], pen);
            painter.line_segment([p(7.0, -4.0), p(0.0, 0.0)], pen);
            painter.line_segment([p(0.0, 0.0), p(0.0, 8.0)], pen);
        }
    }
}

fn guest_illustration(ui: &mut Ui, kind: Kind) {
    let (area, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 85.0), egui::Sense::hover());
    let painter = ui.painter_at(area);
    let dark = Color32::from_rgb(32, 30, 25);
    let ink = kind_color(kind);
    painter.rect_filled(area, 6, dark);
    let center = area.center() + egui::vec2(0.0, 17.0);
    let project = |x: f32, y: f32, z: f32| center + egui::vec2(x - y, (x + y) * 0.39 - z);
    let grid = egui::Stroke::new(0.7_f32, Color32::from_rgb(59, 53, 43));
    for index in -14..=14 {
        let i = index as f32 * 12.0;
        painter.line_segment([project(i, -220.0, 0.0), project(i, 220.0, 0.0)], grid);
        painter.line_segment([project(-220.0, i, 0.0), project(220.0, i, 0.0)], grid);
    }
    let stroke = egui::Stroke::new(1.1_f32, ink);
    let face = |points: Vec<egui::Pos2>, shade: f32| {
        let fill = dark.lerp_to_gamma(ink, shade);
        painter.add(egui::Shape::convex_polygon(points, fill, stroke));
    };
    let chassis = |base: f32, height: f32, length: f32, depth: f32| {
        let z = base + height;
        face(
            vec![
                project(-length, depth, base),
                project(length, depth, base),
                project(length, depth, z),
                project(-length, depth, z),
            ],
            0.12,
        );
        face(
            vec![
                project(length, depth, base),
                project(length, -depth, base),
                project(length, -depth, z),
                project(length, depth, z),
            ],
            0.07,
        );
        face(
            vec![
                project(-length, -depth, z),
                project(length, -depth, z),
                project(length, depth, z),
                project(-length, depth, z),
            ],
            0.23,
        );
    };
    match kind {
        Kind::Vm => {
            for base in [0.0, 11.0, 22.0] {
                chassis(base, 7.0, 31.0, 19.0);
                painter.line_segment(
                    [
                        project(-24.0, 19.0, base + 3.5),
                        project(-18.0, 19.0, base + 3.5),
                    ],
                    stroke,
                );
                painter.circle_filled(project(24.0, 19.0, base + 3.5), 1.5, ink);
            }
        }
        Kind::Container => {
            chassis(0.0, 26.0, 33.0, 16.0);
            for x in [-26.0, -18.0, -10.0, -2.0, 6.0, 14.0, 22.0, 28.0] {
                painter.line_segment([project(x, 16.0, 3.0), project(x, 16.0, 23.0)], stroke);
            }
            for y in [-9.0, 0.0, 9.0] {
                painter.line_segment([project(33.0, y, 3.0), project(33.0, y, 23.0)], stroke);
            }
        }
    }
}
