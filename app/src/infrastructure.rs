use super::*;
use crate::backend::Snapshot;

fn host_art(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(90.0, 82.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let origin = rect.center() - egui::vec2(0.0, 9.0);
    let point = |x, y| origin + egui::vec2(x, y);
    let plate = |dy: f32| {
        let top = [
            point(-31.0, dy),
            point(-4.0, dy - 13.0),
            point(31.0, dy),
            point(4.0, dy + 13.0),
        ];
        let depth = egui::vec2(0.0, 6.0);
        let edge = egui::Stroke::new(1.0_f32, Color32::from_rgb(124, 109, 87));
        painter.add(egui::Shape::convex_polygon(
            top.to_vec(),
            Color32::from_rgb(63, 59, 49),
            edge,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![top[0], top[3], top[3] + depth, top[0] + depth],
            charcoal(),
            edge,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![top[3], top[2], top[2] + depth, top[3] + depth],
            dark_card(),
            edge,
        ));
        painter.line_segment(
            [point(-25.0, dy + 5.0), point(-20.0, dy + 7.0)],
            (1.8, coral()),
        );
    };
    for dy in [17.0, 6.0, -5.0] {
        plate(dy);
    }
}

fn task_mark(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(42.0, 42.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 12, Color32::from_rgb(55, 44, 34));
    let p = |x, y| rect.center() + egui::vec2(x, y);
    painter.add(egui::Shape::line(
        vec![
            p(-12.0, 1.0),
            p(-6.0, 1.0),
            p(-2.0, -8.0),
            p(2.0, 8.0),
            p(6.0, -1.0),
            p(12.0, -1.0),
        ],
        (1.8, coral()),
    ));
}

fn host_count_label(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
}

fn membership_plot(ui: &mut Ui, hosts: &[(String, String)]) {
    if hosts.is_empty() {
        muted(ui, crate::language::tr("No members are visible."));
        return;
    }
    let columns = ((ui.available_width() / 104.0) as usize)
        .clamp(2, 8)
        .min(hosts.len());
    let overflow = hosts.len() > columns;
    let visible = if overflow { columns - 1 } else { columns };
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 68.0), egui::Sense::hover());
    let step = rect.width() / columns as f32;
    let x_at = |idx: usize| rect.left() + step * (idx as f32 + 0.5);
    let painter = ui.painter_at(rect);
    for row in 0..5 {
        for col in 0..(rect.width() as usize / 16) {
            let offset = egui::vec2(8.0 + col as f32 * 16.0, 4.0 + row as f32 * 16.0);
            painter.circle_filled(rect.min + offset, 0.7, dark_border());
        }
    }
    let link = egui::Stroke::new(1.0_f32, Color32::from_rgb(98, 92, 77));
    let mid = rect.center().y;
    painter.line_segment([rect.center_top(), rect.center()], link);
    painter.line_segment(
        [egui::pos2(x_at(0), mid), egui::pos2(x_at(columns - 1), mid)],
        link,
    );
    painter.circle_filled(rect.center_top() + egui::vec2(0.0, 3.0), 3.0, coral());
    for (i, (_, status)) in hosts.iter().take(columns).enumerate() {
        let x = x_at(i);
        let end = egui::pos2(x, rect.bottom() - 11.0);
        painter.line_segment([egui::pos2(x, mid), end], link);
        if i < visible {
            let shell = egui::Rect::from_center_size(end, egui::vec2(30.0, 18.0));
            painter.rect_filled(shell, 4, charcoal());
            painter.rect_stroke(shell, 4, link, egui::StrokeKind::Inside);
            painter.line_segment(
                [end + egui::vec2(-10.0, -3.0), end + egui::vec2(-2.0, -3.0)],
                link,
            );
            painter.line_segment(
                [end + egui::vec2(-10.0, 2.0), end + egui::vec2(-2.0, 2.0)],
                link,
            );
            painter.circle_filled(end + egui::vec2(8.0, 1.0), 1.8, state_color(status));
        } else {
            painter.circle_filled(end, 3.0, muted_ink());
        }
    }
    ui.columns(columns, |cells| {
        for (idx, cell) in cells.iter_mut().enumerate() {
            cell.vertical_centered(|ui| {
                if let Some((host, _)) = hosts.get(idx).filter(|_| idx < visible) {
                    ui.add(egui::Label::new(RichText::new(host).size(12.0).monospace()).truncate())
                        .on_hover_text(host);
                } else {
                    muted(ui, format!("+{} more", hosts.len() - visible));
                }
            });
        }
    });
}

fn host_guests(ui: &mut Ui, guests: &[&Guest], expanded: bool) -> Option<crate::GuestKey> {
    let mut selected = None;
    let label = host_count_label(guests.len(), crate::language::tr("guest"), crate::language::tr("guests"));
    egui::CollapsingHeader::new(label)
        .id_salt("guests")
        .default_open(expanded)
        .show(ui, |ui| {
            let wide = ui.available_width() >= 540.0;
            if wide {
                ui.columns(4, |cols| {
                    for (col, title) in cols.iter_mut().zip(["ID", "Name", "Status", "Actions"]) {
                        col.label(RichText::new(crate::language::tr(title)).color(muted_ink()).strong());
                    }
                });
                ui.separator();
            }
            for (idx, guest) in guests.iter().enumerate() {
                ui.push_id((guest.key.kind.label(), guest.key.id), |ui| {
                    let frame = egui::Frame::NONE
                        .fill(if idx % 2 == 0 { charcoal() } else { dark_card() })
                        .corner_radius(5)
                        .inner_margin(egui::Margin::symmetric(8, 3));
                    frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if wide {
                            ui.columns(4, |cols| {
                                cols[0].label(RichText::new(format!("{} {}", guest.key.kind.label(), guest.key.id)).monospace().size(12.0));
                                cols[1].add(egui::Label::new(guest.title()).truncate()).on_hover_text(guest.title());
                                state(&mut cols[2], &guest.status);
                                if cols[3].button(crate::language::tr("Details")).clicked() {
                                    selected = Some(guest.key.clone());
                                }
                            });
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("{} {}", guest.key.kind.label(), guest.key.id)).monospace());
                                ui.label(guest.title());
                                state(ui, &guest.status);
                                if ui.button(crate::language::tr("Details")).clicked() { selected = Some(guest.key.clone()); }
                            });
                        }
                    });
                });
            }
        });
    selected
}

impl Desktop {
    pub(super) fn hosts(&mut self, ui: &mut Ui) {
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        let mut selected = None;
        let mut terminal = None;
        egui::ScrollArea::vertical()
            .id_salt("infrastructure_hosts")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let standalone = matches!(snapshot.membership, Membership::Standalone);
                let by_host = guests_by_host(snapshot);
                ui.horizontal_wrapped(|ui| {
                    match &snapshot.membership {
                        Membership::Standalone => {
                            ui.heading(crate::language::tr("Standalone server"));
                        }
                        Membership::Cluster { name, .. } => {
                            ui.heading(name);
                        }
                        Membership::Unknown => muted(ui, crate::language::tr("Cluster membership is unknown.")),
                    }
                    let online = snapshot
                        .hosts
                        .iter()
                        .filter(|(_, s)| s.eq_ignore_ascii_case("online"))
                        .count();
                    muted(ui, format!("{online} of {} online", snapshot.hosts.len()));
                });
                ui.add_space(6.0);
                let online = snapshot.hosts.iter().filter(|(_, s)| s.eq_ignore_ascii_case("online")).count();
                let vms = snapshot.guests.iter().filter(|g| g.key.kind == Kind::Vm).count();
                let metrics = [
                    (crate::language::tr("Online hosts"), format!("{online} / {}", snapshot.hosts.len())),
                    (crate::language::tr("Virtual machines"), vms.to_string()),
                    (crate::language::tr("Containers"), (snapshot.guests.len() - vms).to_string()),
                ];
                if ui.available_width() >= 540.0 {
                    ui.columns(3, |cols| {
                        for (col, (label, value)) in cols.iter_mut().zip(metrics.iter()) {
                            card(col, |ui| { muted(ui, *label); ui.label(display(value.as_str(), 26.0)); });
                        }
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for (label, value) in &metrics { ui.label(format!("{label}: {value}")); }
                    });
                }
                ui.add_space(8.0);
                if snapshot.hosts.is_empty() {
                    card(ui, |ui| muted(ui, crate::language::tr("No hosts are visible.")));
                }
                for (host, status) in &snapshot.hosts {
                    ui.push_id(host, |ui| {
                        card(ui, |ui| {
                            let guests =
                                by_host.get(host.as_str()).map(Vec::as_slice).unwrap_or(&[]);
                            let vms = guests.iter().filter(|g| g.key.kind == Kind::Vm).count();
                            ui.horizontal(|ui| {
                                host_art(ui);
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(display(host, 27.0));
                                        state(ui, status);
                                    });
                                    muted(
                                        ui,
                                        format!(
                                            "{}   ·   {}",
                                            host_count_label(vms, "VM", "VMs"),
                                            host_count_label(
                                                guests.len() - vms,
                                                "container",
                                                "containers"
                                            )
                                        ),
                                    );
                                });
                            });
                            if self.session.is_some() {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(!crate::preferences::readonly() && self.work.is_none() && status == "online", egui::Button::new(crate::language::tr("Host terminal"))).clicked() {
                                        terminal = Some(host.clone());
                                    }
                                });
                            }
                            if !guests.is_empty() {
                                ui.separator();
                                if let Some(key) =
                                    host_guests(ui, guests, standalone)
                                {
                                    selected = Some(key);
                                }
                            }
                        })
                    });
                }
            });
        if let Some(node) = terminal && let Some(session) = self.session.clone() {
            self.start_work(ui.ctx(), crate::WorkKind::Console, "Opening terminal…", move || session.terminal(&node));
        }
        if let Some(key) = selected {
            self.search.clear();
            self.kind = None;
            self.status = Status::Any;
            self.sort = crate::Sort::Name;
            self.selected = Some(key);
            self.page = Page::Inventory;
        }
    }

    pub(super) fn cluster(&self, ui: &mut Ui) {
        let snapshot = self.inventory.as_ref().expect("connected workspace");
        let Membership::Cluster { name, quorate } = &snapshot.membership else {
            return;
        };
        egui::ScrollArea::vertical()
            .id_salt("infrastructure_cluster")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(5.0);
                        ui.label(display(name, 29.0));
                        ui.label(
                            RichText::new(if *quorate { crate::language::tr("Quorate") } else { crate::language::tr("No quorum") })
                                .size(13.0)
                                .color(if *quorate { emerald() } else { amber() }),
                        );
                    });
                    membership_plot(ui, &snapshot.hosts);
                    ui.add_space(6.0);
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.heading(crate::language::tr("Members"));
                    muted(ui, host_count_label(snapshot.hosts.len(), "host", "hosts"));
                });
                if snapshot.hosts.is_empty() {
                    return;
                }
                let by_host = guests_by_host(snapshot);
                card(ui, |ui| {
                    for (i, (host, status)) in snapshot.hosts.iter().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(host).size(16.0).strong());
                            state(ui, status);
                            muted(
                                ui,
                                host_count_label(
                                    by_host.get(host.as_str()).map_or(0, Vec::len),
                                    "guest",
                                    "guests",
                                ),
                            );
                        });
                    }
                });
            });
    }

    pub(super) fn activity(&self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("session_activity")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.activity.is_empty() {
                    card(ui, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(30.0);
                            task_mark(ui);
                            ui.add_space(8.0);
                            ui.heading(crate::language::tr("No tasks yet"));
                            muted(ui, crate::language::tr("Power actions you submit will appear here."));
                            ui.add_space(30.0);
                        });
                    });
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.heading(crate::language::tr("Task history"));
                    muted(ui, host_count_label(self.activity.len(), "task", "tasks"));
                });
                card(ui, |ui| {
                    for (i, task) in self.activity.iter().rev().enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        ui.horizontal_wrapped(|ui| {
                            if task.pending() && task.status.eq_ignore_ascii_case("stopped") {
                                ui.label(RichText::new(crate::language::tr("Awaiting result")).color(amber()));
                            } else if task.pending() {
                                state(ui, &task.status);
                            } else {
                                state(ui, task.exit_status.as_ref().unwrap_or(&task.status));
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    task.operation.as_deref().unwrap_or(task.action.power.label()),
                                    task.action.title
                                ))
                                .strong()
                                .size(16.0),
                            );
                        });
                        muted(
                            ui,
                            format!(
                                "{} {}   ·   {}   ·   {}",
                                task.action.key.kind.label(),
                                task.action.key.id,
                                task.action.node,
                                task.status
                            ),
                        );
                        if task.refresh_failed {
                            ui.label(RichText::new(crate::language::tr("Status refresh failed")).color(amber()));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&task.upid)
                                    .size(11.5)
                                    .monospace()
                                    .color(muted_ink()),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    }
                });
            });
    }
}

fn guests_by_host(snapshot: &Snapshot) -> std::collections::HashMap<&str, Vec<&Guest>> {
    let mut result = std::collections::HashMap::new();
    for guest in &snapshot.guests {
        result
            .entry(guest.node.as_str())
            .or_insert_with(Vec::new)
            .push(guest);
    }
    result
}
