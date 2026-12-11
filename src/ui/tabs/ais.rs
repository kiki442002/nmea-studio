use egui::{RichText, ScrollArea, Ui};

use crate::model::ais::{AisClass, NavStatus, TargetVessel};
use crate::model::route::Route;
use crate::protocols::nmea0183::{
    encode_ais_position_report, encode_ais_static_report, encode_arpa_ttm,
};
use crate::ui::app::NmeaStudioApp;
use crate::ui::port_selector::DevicePortSelector;
use crate::ui::theme::ThemePalette;

impl NmeaStudioApp {
    pub(crate) fn draw_ais_tab(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        self.draw_ais_header_bar(ui);

        ui.add_space(4.0);
        let serial_list = self.transport.available_serial_ports.clone();
        let ais_sfi = self.project.ais_config.iec_61162_450_sfi.clone();
        DevicePortSelector::draw(
            ui,
            "ais_arpa_dev",
            "AIS / ARPA",
            Some("AI"),
            Some(&ais_sfi),
            &mut self.project.ais_config.target_ports,
            &mut self.project.ports,
            &serial_list,
            &mut self.transport,
        );
        ui.add_space(6.0);

        let mut burst_target: Option<TargetVessel> = None;
        ui.columns(2, |cols| {
            cols[0].vertical(|ui| self.draw_ais_fleet_list(ui, &pal));
            cols[1].vertical(|ui| self.draw_ais_target_editor(ui, &mut burst_target));
        });

        if let Some(t) = burst_target {
            self.dispatch_ais_burst(&t);
        }
    }

    fn draw_ais_header_bar(&mut self, ui: &mut Ui) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.project.ais_config.enabled, "🚢 AIS / ARPA Simulator Active");
                ui.checkbox(&mut self.project.ais_config.emit_own_ship_vdo, "Emit Own Ship !AIVDO");
                ui.checkbox(&mut self.project.ais_config.emit_nmea0183_vdm, "Emit NMEA 0183 !AIVDM");
                ui.checkbox(
                    &mut self.project.ais_config.emit_nmea2000_pgns,
                    "Emit NMEA 2000 AIS PGNs (129038/129039)",
                );
                ui.label("NMEA 450 SFI:")
                    .on_hover_text("IEC 61162-450 Source Identification for AIS/ARPA (e.g. AI0001)");
                ui.add(
                    egui::TextEdit::singleline(&mut self.project.ais_config.iec_61162_450_sfi)
                        .desired_width(68.0),
                );
                if ui.button("➕ Spawn Random Target").clicked() {
                    self.spawn_random_ais_target();
                    self.selected_ais_idx = self.project.ais_targets.len() - 1;
                }
            });
        });
    }

    fn draw_ais_fleet_list(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        ui.heading("🚢 Target Fleet & CPA/TCPA Status");
        let mut remove_idx = None;
        ScrollArea::vertical()
            .id_salt("ais_fleet_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, tgt) in self.project.ais_targets.iter_mut().enumerate() {
                    let cpa = tgt.compute_cpa(&self.project.vessel);
                    let is_alarm = cpa.cpa_nm < 0.5 && cpa.tcpa_min > 0.0 && cpa.tcpa_min < 30.0;
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut tgt.enabled, "");
                            if ui
                                .selectable_label(
                                    self.selected_ais_idx == idx,
                                    RichText::new(format!("{} (MMSI {})", tgt.name, tgt.mmsi))
                                        .strong(),
                                )
                                .clicked()
                            {
                                self.selected_ais_idx = idx;
                            }
                            if ui.small_button("🗑").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        let cpa_col = if is_alarm { pal.danger } else { pal.text_secondary };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!(
                                    "{} | RNG {:.2} NM @ {:05.1}°T | CPA {:.2} NM / TCPA {:.1} min",
                                    tgt.ais_class.label(),
                                    cpa.range_nm,
                                    cpa.bearing_true_deg,
                                    cpa.cpa_nm,
                                    cpa.tcpa_min
                                ))
                                .small()
                                .monospace()
                                .color(cpa_col),
                            )
                            .truncate(),
                        );
                    });
                }
            });
        if let Some(i) = remove_idx {
            self.project.ais_targets.remove(i);
            self.selected_ais_idx = self
                .selected_ais_idx
                .min(self.project.ais_targets.len().saturating_sub(1));
        }
    }

    fn draw_ais_target_editor(&mut self, ui: &mut Ui, burst_target: &mut Option<TargetVessel>) {
        ui.heading("🎯 Selected Target Editor");
        if self.project.ais_targets.is_empty() {
            ui.label("No AIS / ARPA targets. Click 'Spawn Random Target' above.");
            return;
        }
        let idx = self.selected_ais_idx.min(self.project.ais_targets.len() - 1);
        self.selected_ais_idx = idx;
        let own_lat = self.project.vessel.latitude;
        let own_lon = self.project.vessel.longitude;

        ScrollArea::vertical()
            .id_salt("ais_target_editor_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(tgt) = self.project.ais_targets.get_mut(idx) {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        egui::Grid::new("ais_edit_grid")
                            .num_columns(2)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Vessel Name / Callsign:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut tgt.name).desired_width(120.0));
                                    ui.add(egui::TextEdit::singleline(&mut tgt.callsign).desired_width(70.0));
                                });
                                ui.end_row();

                                ui.label("MMSI / IMO:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut tgt.mmsi));
                                    ui.add(egui::DragValue::new(&mut tgt.imo).prefix("IMO "));
                                });
                                ui.end_row();

                                ui.label("Target Class:");
                                egui::ComboBox::from_id_salt("ais_class_cb")
                                    .selected_text(tgt.ais_class.label())
                                    .show_ui(ui, |ui| {
                                        for cls in [AisClass::ClassA, AisClass::ClassB, AisClass::ArpaOnly] {
                                            ui.selectable_value(&mut tgt.ais_class, cls, cls.label());
                                        }
                                    });
                                ui.end_row();

                                ui.label("Navigation Status:");
                                egui::ComboBox::from_id_salt("ais_nav_status_cb")
                                    .selected_text(tgt.nav_status.label())
                                    .show_ui(ui, |ui| {
                                        for ns in NavStatus::ALL {
                                            ui.selectable_value(&mut tgt.nav_status, ns, ns.label());
                                        }
                                    });
                                ui.end_row();

                                ui.label("Latitude / Longitude:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut tgt.latitude).speed(0.0005).fixed_decimals(5));
                                    ui.add(egui::DragValue::new(&mut tgt.longitude).speed(0.0005).fixed_decimals(5));
                                });
                                ui.end_row();

                                ui.label("SOG (knots):");
                                ui.add(egui::Slider::new(&mut tgt.sog_knots, 0.0..=40.0).suffix(" kn"));
                                ui.end_row();

                                ui.label("COG / Heading (°T):");
                                if ui.add(egui::Slider::new(&mut tgt.cog_deg, 0.0..=359.0).suffix("°")).changed() {
                                    tgt.heading_deg = tgt.cog_deg;
                                }
                                ui.end_row();

                                ui.label("Report Interval:");
                                ui.add(egui::Slider::new(&mut tgt.report_interval_sec, 0.5..=30.0).suffix(" s"));
                                ui.end_row();

                                ui.label("Radar $RATTM:");
                                ui.checkbox(&mut tgt.emit_arpa_ttm, "Emit $RATTM");
                                ui.end_row();
                            });

                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("🎯 Aim Toward Own Ship (CPA Test)").clicked() {
                                let (_dist, brg) = Route::distance_and_bearing_nm(
                                    tgt.latitude,
                                    tgt.longitude,
                                    own_lat,
                                    own_lon,
                                );
                                tgt.cog_deg = brg;
                                tgt.heading_deg = brg;
                            }
                            if ui.button("📡 Transmit AIS + ARPA Burst Now").clicked() {
                                *burst_target = Some(tgt.clone());
                            }
                        });
                    });
                }
            });
    }

    fn dispatch_ais_burst(&mut self, t: &TargetVessel) {
        let ais_ports = self.project.ais_config.target_ports.clone();
        let ais_sfi = self.project.ais_config.iec_61162_450_sfi.clone();
        let vdm = encode_ais_position_report(
            false,
            t.mmsi,
            t.nav_status.code(),
            t.rot_deg_per_min,
            t.sog_knots,
            t.latitude,
            t.longitude,
            t.cog_deg,
            t.heading_deg,
            t.ais_class == AisClass::ClassB,
        );
        self.dispatch_generated_line_with_sfi(
            &format!("AIS: {}", t.name),
            false,
            &ais_ports,
            false,
            vdm,
            Some(&ais_sfi),
        );
        for s in encode_ais_static_report(t) {
            self.dispatch_generated_line_with_sfi(
                &format!("AIS Static: {}", t.name),
                false,
                &ais_ports,
                false,
                s,
                Some(&ais_sfi),
            );
        }
        let ttm = encode_arpa_ttm(t, &self.project.vessel);
        self.dispatch_generated_line_with_sfi(
            &format!("ARPA: {}", t.name),
            false,
            &ais_ports,
            false,
            ttm,
            Some(&ais_sfi),
        );
    }
}
