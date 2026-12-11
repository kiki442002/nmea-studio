use egui::{RichText, ScrollArea, Ui};

use crate::model::instruments::{InstrumentTemplate, ProtocolMode};
use crate::transport::PortKind;
use crate::ui::app::{NmeaStudioApp, WorkspaceTab};
use crate::ui::theme::ThemePalette;

impl NmeaStudioApp {
    pub(crate) fn draw_left_explorer(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);

        ScrollArea::vertical()
            .id_salt("left_explorer_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.add_space(4.0);
                self.draw_explorer_own_vessel_card(ui, &pal);
                ui.add_space(6.0);
                self.draw_explorer_instruments_tree(ui, &pal);
                ui.add_space(6.0);
                self.draw_explorer_ports_tree(ui, &pal);
                ui.add_space(6.0);
                self.draw_explorer_ais_tree(ui, &pal);
            });
    }

    fn draw_explorer_own_vessel_card(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_max_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.strong("🚢 Own Vessel");
                if ui.small_button("Helm").clicked() {
                    self.active_tab = WorkspaceTab::HelmAndSensors;
                }
                if ui.small_button("Chart").clicked() {
                    self.active_tab = WorkspaceTab::ChartAndRadar;
                }
            });
            let v = &self.project.vessel;
            ui.add(
                egui::Label::new(
                    RichText::new(format!("{} (MMSI {})", v.vessel_name, v.mmsi))
                        .small()
                        .strong()
                        .color(pal.accent),
                )
                .truncate(),
            );
            for line in [
                format!("Lat: {:+09.5}°  Lon: {:+010.5}°", v.latitude, v.longitude),
                format!("SOG: {:4.1} kn   COG: {:05.1}°T", v.sog_knots, v.cog_deg),
                format!(
                    "HDG: {:05.1}°T   DBT: {:4.1} m",
                    v.heading_true_deg, v.depth_below_transducer_m
                ),
            ] {
                ui.add(egui::Label::new(RichText::new(line).monospace().size(11.0)).truncate());
            }
        });
    }

    fn draw_explorer_instruments_tree(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::CollapsingHeader::new(RichText::new("📡 Simulated Instruments").strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                let mut clicked_idx = None;
                let ports = &self.project.ports;

                for (idx, inst) in self.project.instruments.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut inst.enabled, "");
                        let badge = match inst.protocol_mode {
                            ProtocolMode::Nmea0183Only => "[0183]",
                            ProtocolMode::Nmea2000Only => "[N2K]",
                            ProtocolMode::Dual0183And2000 => "[DUAL]",
                        };
                        let is_sel = self.selected_instrument_idx == idx
                            && self.active_tab == WorkspaceTab::InstrumentsAndPgns;
                        if ui
                            .selectable_label(
                                is_sel,
                                format!("{} {} {}", inst.icon(), inst.name, badge),
                            )
                            .clicked()
                        {
                            clicked_idx = Some(idx);
                        }
                    });
                    if !inst.target_ports.is_empty() {
                        let port_names: Vec<String> = inst
                            .target_ports
                            .iter()
                            .filter_map(|pid| {
                                ports
                                    .iter()
                                    .find(|p| &p.id == pid)
                                    .map(|p| p.summary_endpoint())
                            })
                            .collect();
                        if !port_names.is_empty() {
                            ui.indent(&inst.id, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(port_names.join(", "))
                                            .small()
                                            .color(pal.text_muted),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                    }
                }

                if let Some(i) = clicked_idx {
                    self.selected_instrument_idx = i;
                    self.active_tab = WorkspaceTab::InstrumentsAndPgns;
                }

                let mut chosen_tmpl = None;
                let mut chosen_ais = None;
                ui.menu_button("➕ Add Device / Instrument", |ui| {
                    for &tmpl in InstrumentTemplate::ALL {
                        if ui.button(tmpl.label()).clicked() {
                            chosen_tmpl = Some(tmpl);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui
                        .button("🚢 AIS Transponder & Target (!AIVDM / !AIVDO)")
                        .clicked()
                    {
                        chosen_ais = Some(false);
                        ui.close_menu();
                    }
                    if ui.button("📡 ARPA Radar Target ($RATTM)").clicked() {
                        chosen_ais = Some(true);
                        ui.close_menu();
                    }
                });
                if let Some(tmpl) = chosen_tmpl {
                    self.add_instrument_from_template(tmpl);
                }
                if let Some(arpa_only) = chosen_ais {
                    self.add_ais_or_arpa_device(arpa_only);
                }
            });
    }

    fn draw_explorer_ports_tree(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::CollapsingHeader::new(RichText::new("🔌 Communication Ports").strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                let mut ports_changed = false;
                let mut clicked_port = None;

                for (idx, p) in self.project.ports.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut p.enabled, "").changed() {
                            ports_changed = true;
                        }
                        let is_open = self
                            .transport
                            .stats
                            .get(&p.id)
                            .map(|s| s.is_open)
                            .unwrap_or(false);
                        let dot_col = if p.enabled && is_open {
                            pal.positive
                        } else if p.enabled {
                            pal.warning
                        } else {
                            pal.text_muted
                        };
                        ui.label(RichText::new("◎").color(dot_col).strong());
                        let is_sel = self.selected_port_idx == idx
                            && self.active_tab == WorkspaceTab::PortsAndNetwork;
                        if ui.selectable_label(is_sel, &p.name).clicked() {
                            clicked_port = Some(idx);
                        }
                    });
                    ui.indent(&p.id, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(p.summary_endpoint())
                                    .small()
                                    .color(pal.text_muted),
                            )
                            .truncate(),
                        );
                    });
                }

                if ports_changed {
                    self.transport.sync_ports(&self.project.ports);
                }
                if let Some(i) = clicked_port {
                    self.selected_port_idx = i;
                    self.active_tab = WorkspaceTab::PortsAndNetwork;
                }

                let mut chosen_port_kind = None;
                ui.menu_button("➕ Add Port", |ui| {
                    for k in PortKind::ALL {
                        if ui.button(k.label()).clicked() {
                            chosen_port_kind = Some(k);
                            ui.close_menu();
                        }
                    }
                });
                if let Some(k) = chosen_port_kind {
                    self.add_port_of_kind(k);
                }
            });
    }

    fn draw_explorer_ais_tree(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::CollapsingHeader::new(RichText::new("🚢 AIS & ARPA Fleet").strong())
            .default_open(true)
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.checkbox(
                    &mut self.project.ais_config.enabled,
                    "Enable AIS / ARPA Engine",
                );
                let mut clicked_ais = None;
                for (idx, tgt) in self.project.ais_targets.iter_mut().enumerate() {
                    let cpa = tgt.compute_cpa(&self.project.vessel);
                    let is_alarm = cpa.cpa_nm < 0.5 && cpa.tcpa_min > 0.0 && cpa.tcpa_min < 30.0;
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut tgt.enabled, "");
                        let is_sel = self.selected_ais_idx == idx
                            && self.active_tab == WorkspaceTab::AisAndArpa;
                        let label_text = if is_alarm {
                            RichText::new(format!("⚠ {} ({:.1}NM)", tgt.name, cpa.range_nm))
                                .color(pal.danger)
                        } else {
                            RichText::new(format!("{} ({:.1}NM)", tgt.name, cpa.range_nm))
                        };
                        if ui.selectable_label(is_sel, label_text).clicked() {
                            clicked_ais = Some(idx);
                        }
                    });
                }
                if let Some(i) = clicked_ais {
                    self.selected_ais_idx = i;
                    self.active_tab = WorkspaceTab::AisAndArpa;
                }
                if ui.small_button("➕ Spawn Random AIS Vessel").clicked() {
                    self.spawn_random_ais_target();
                    self.selected_ais_idx = self.project.ais_targets.len() - 1;
                    self.active_tab = WorkspaceTab::AisAndArpa;
                }
            });
    }
}
