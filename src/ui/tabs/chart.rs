use egui::{ScrollArea, Ui};
use egui_extras::{Size, StripBuilder};

use crate::model::route::Waypoint;
use crate::model::vessel::SteeringMode;
use crate::ui::app::NmeaStudioApp;

impl NmeaStudioApp {
    pub(crate) fn draw_chart_and_radar_tab(&mut self, ui: &mut Ui) {
        StripBuilder::new(ui)
            .size(Size::remainder().at_least(180.0))
            .size(Size::initial(295.0).at_least(210.0))
            .horizontal(|mut strip| {
                strip.cell(|ui| {
                    ui.set_clip_rect(ui.max_rect());
                    self.plotter.draw(
                        ui,
                        &mut self.project.vessel,
                        &mut self.project.route,
                        &mut self.project.ais_targets,
                    );
                });
                strip.cell(|ui| {
                    ui.set_clip_rect(ui.max_rect());
                    self.draw_route_waypoints_panel(ui);
                });
            });
    }

    fn draw_route_waypoints_panel(&mut self, ui: &mut Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            ui.heading("📍 Active Route & Waypoints");
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.project.route.active, "Route Active");
                ui.checkbox(&mut self.project.route.loop_route, "Loop Route");
            });
            ui.horizontal(|ui| {
                ui.label("Route Name:");
                ui.text_edit_singleline(&mut self.project.route.name);
            });
            if ui.button("☸ Engage Autopilot on Route").clicked() {
                self.project.route.active = true;
                self.project.vessel.steering_mode = SteeringMode::FollowRoute;
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("➕ Add Waypoint").clicked() {
                    let n = self.project.route.waypoints.len() + 1;
                    self.project.route.waypoints.push(Waypoint {
                        id: format!("WP{}", n),
                        name: format!("WPT-{:02}", n),
                        latitude: self.project.vessel.latitude - 0.01 * (n as f64),
                        longitude: self.project.vessel.longitude - 0.02 * (n as f64),
                        arrival_radius_nm: 0.10,
                    });
                }
                if ui.button("Next Leg").clicked() && self.project.route.waypoints.len() >= 2 {
                    self.project.route.active_leg_to_idx = (self.project.route.active_leg_to_idx + 1)
                        .clamp(1, self.project.route.waypoints.len() - 1);
                }
            });

            ui.add_space(4.0);
            self.draw_waypoints_list(ui);
        });
    }

    fn draw_waypoints_list(&mut self, ui: &mut Ui) {
        let touch = self.touch_mode;
        ScrollArea::vertical()
            .id_salt("route_wpts_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut remove_idx = None;
                let mut activate_idx = None;

                for (idx, wp) in self.project.route.waypoints.iter_mut().enumerate() {
                    let is_dest =
                        self.project.route.active && self.project.route.active_leg_to_idx == idx;
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong(format!("#{}", idx + 1));
                            ui.add(egui::TextEdit::singleline(&mut wp.name).desired_width(110.0));
                            if idx >= 1 {
                                let btn_txt = if is_dest { "Active" } else { "Go To" };
                                let clicked = if touch {
                                    ui.button(btn_txt).clicked()
                                } else {
                                    ui.small_button(btn_txt).clicked()
                                };
                                if clicked {
                                    activate_idx = Some(idx);
                                }
                            }
                            let del_clicked = if touch {
                                ui.button("🗑").clicked()
                            } else {
                                ui.small_button("🗑").clicked()
                            };
                            if del_clicked {
                                remove_idx = Some(idx);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut wp.latitude)
                                    .speed(0.0005)
                                    .prefix("Lat: ")
                                    .fixed_decimals(5),
                            );
                            ui.add(
                                egui::DragValue::new(&mut wp.longitude)
                                    .speed(0.0005)
                                    .prefix("Lon: ")
                                    .fixed_decimals(5),
                            );
                        });
                    });
                }

                if let Some(i) = activate_idx {
                    self.project.route.active_leg_to_idx = i;
                    self.project.route.active = true;
                }
                if let Some(i) = remove_idx {
                    self.project.route.waypoints.remove(i);
                    if self.project.route.active_leg_to_idx >= self.project.route.waypoints.len()
                        && !self.project.route.waypoints.is_empty()
                    {
                        self.project.route.active_leg_to_idx =
                            (self.project.route.waypoints.len() - 1).max(1);
                    }
                }
            });
    }
}
