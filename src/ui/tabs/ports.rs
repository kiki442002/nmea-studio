use egui::{RichText, ScrollArea, Ui};

use crate::protocols::iec61162_450;
use crate::transport::{IecMulticastGroup, PortConfig, PortDirection, PortKind, PortStats};
use crate::ui::app::NmeaStudioApp;
use crate::ui::theme::ThemePalette;

impl NmeaStudioApp {
    pub(crate) fn draw_ports_tab(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        let mut chosen_port_kind = self.draw_ports_selector_bar(ui);
        ui.separator();

        if self.project.ports.is_empty() {
            Self::draw_empty_ports_prompt(ui, &mut chosen_port_kind);
            if let Some(k) = chosen_port_kind {
                self.add_port_of_kind(k);
            }
            return;
        }
        if let Some(k) = chosen_port_kind {
            self.add_port_of_kind(k);
        }

        let idx = self.selected_port_idx.min(self.project.ports.len() - 1);
        self.selected_port_idx = idx;

        let mut changed = false;
        let mut delete_current = false;
        let serial_list = self.transport.available_serial_ports.clone();

        ScrollArea::vertical()
            .id_salt("ports_tab_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if let Some(p) = self.project.ports.get_mut(idx) {
                    let st = self.transport.stats.get(&p.id).cloned().unwrap_or_default();
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        changed |= Self::draw_port_status_header(ui, &pal, p, &st, &mut delete_current);
                        ui.add_space(6.0);
                        changed |= Self::draw_port_config_grid(ui, &pal, p, &serial_list);
                    });
                }
            });

        if delete_current && idx < self.project.ports.len() {
            self.project.ports.remove(idx);
            self.selected_port_idx = 0;
            changed = true;
        }
        if changed {
            self.transport.sync_ports(&self.project.ports);
        }
    }

    fn draw_ports_selector_bar(&mut self, ui: &mut Ui) -> Option<PortKind> {
        let mut chosen_port_kind = None;
        ui.horizontal_wrapped(|ui| {
            for (idx, p) in self.project.ports.iter().enumerate() {
                if ui
                    .selectable_label(self.selected_port_idx == idx, format!("🔌 {}", p.name))
                    .clicked()
                {
                    self.selected_port_idx = idx;
                }
            }
            ui.menu_button("➕ Add Communication Port", |ui| {
                for k in PortKind::ALL {
                    if ui.button(k.label()).clicked() {
                        chosen_port_kind = Some(k);
                        ui.close_menu();
                    }
                }
            });
            if ui.button("🔄 Refresh Serial Ports").clicked() {
                self.transport.refresh_serial_ports();
            }
            if (!self.project.instruments.is_empty() || self.project.ais_config.enabled)
                && ui
                    .button("📡 Auto-Route All Sensors to NMEA 450")
                    .on_hover_text(
                        "Automatically create & bind standard IEC 61162-450 UDP Multicast ports (UdPbC\\0 + TAG) for all configured sensors",
                    )
                    .clicked()
            {
                self.auto_route_all_devices_to_iec450();
            }
        });
        chosen_port_kind
    }

    fn draw_empty_ports_prompt(ui: &mut Ui, chosen_port_kind: &mut Option<PortKind>) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("🔌 Add a Communication Port");
            ui.label("Select a transport protocol below to add a port to your project:");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for k in PortKind::ALL {
                    if ui.button(k.label()).clicked() {
                        *chosen_port_kind = Some(k);
                    }
                }
            });
        });
    }

    fn draw_port_status_header(
        ui: &mut Ui,
        pal: &ThemePalette,
        p: &mut PortConfig,
        st: &PortStats,
        delete_current: &mut bool,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            changed |= ui
                .checkbox(&mut p.enabled, RichText::new("Port Active").strong())
                .changed();
            if ui.small_button("🗑 Delete Port").clicked() {
                *delete_current = true;
            }
            ui.separator();
            let status_col = if st.is_open { pal.positive } else { pal.warning };
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "Status: {}  |  TX: {} pkts ({} B)  |  RX: {} pkts ({} B)",
                        st.status_message, st.tx_packets, st.tx_bytes, st.rx_packets, st.rx_bytes
                    ))
                    .monospace()
                    .strong()
                    .color(status_col),
                )
                .truncate(),
            );
        });
        changed
    }

    fn draw_port_config_grid(
        ui: &mut Ui,
        pal: &ThemePalette,
        p: &mut PortConfig,
        serial_list: &[String],
    ) -> bool {
        let mut changed = false;
        egui::Grid::new("port_cfg_grid")
            .num_columns(2)
            .spacing([14.0, 8.0])
            .show(ui, |ui| {
                ui.label("Port Name:");
                changed |= ui.text_edit_singleline(&mut p.name).changed();
                ui.end_row();

                ui.label("Transport Type:");
                egui::ComboBox::from_id_salt("port_kind_cb")
                    .selected_text(p.kind.label())
                    .show_ui(ui, |ui| {
                        for k in PortKind::ALL {
                            if ui.selectable_value(&mut p.kind, k, k.label()).changed() {
                                if k == PortKind::UdpMulticast {
                                    p.iec_61162_450 = true;
                                }
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("Direction:");
                egui::ComboBox::from_id_salt("port_dir_cb")
                    .selected_text(p.direction.label())
                    .show_ui(ui, |ui| {
                        for d in [
                            PortDirection::Bidirectional,
                            PortDirection::TxOnly,
                            PortDirection::RxOnly,
                        ] {
                            changed |= ui.selectable_value(&mut p.direction, d, d.label()).changed();
                        }
                    });
                ui.end_row();

                ui.label("Protocols Routed:");
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut p.pass_nmea0183, "NMEA 0183 ($GP..., !AIVDM)");
                    ui.checkbox(
                        &mut p.pass_nmea2000,
                        "NMEA 2000 (Yacht Devices RAW / $PCDIN / Actisense)",
                    );
                });
                ui.end_row();

                changed |= Self::draw_port_kind_specific_rows(ui, p, serial_list);
                if p.kind.is_udp() {
                    changed |= Self::draw_port_iec450_rows(ui, pal, p);
                }
            });
        changed
    }

    fn draw_port_kind_specific_rows(
        ui: &mut Ui,
        p: &mut PortConfig,
        serial_list: &[String],
    ) -> bool {
        let mut changed = false;
        match p.kind {
            PortKind::UdpUnicast | PortKind::UdpBroadcast => {
                ui.label("Destination IP / Host:");
                changed |= ui.text_edit_singleline(&mut p.remote_host).changed();
                ui.end_row();

                ui.label("Destination UDP Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.remote_port).range(1..=65535))
                    .changed();
                ui.end_row();

                ui.label("Local Bind IP & Port (for RX):");
                ui.horizontal(|ui| {
                    changed |= ui.text_edit_singleline(&mut p.local_bind_host).changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.local_bind_port).range(0..=65535))
                        .changed();
                });
                ui.end_row();
            }
            PortKind::UdpMulticast => {
                ui.label("IEC 61162-450 Standard Group:");
                egui::ComboBox::from_id_salt("port_tab_iec_mcast_cb")
                    .selected_text(format!("{}:{}", p.multicast_group, p.multicast_port))
                    .show_ui(ui, |ui| {
                        for grp in IecMulticastGroup::ALL {
                            let is_sel =
                                p.multicast_group == grp.ip() && p.multicast_port == grp.port();
                            if ui.selectable_label(is_sel, grp.label()).clicked() {
                                p.multicast_group = grp.ip().to_string();
                                p.multicast_port = grp.port();
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                ui.label("Multicast Group IP (224.0.0.0 - 239.255.255.255):");
                ui.horizontal(|ui| {
                    changed |= ui.text_edit_singleline(&mut p.multicast_group).changed();
                    if ui.small_button("224.0.0.1").clicked() {
                        p.multicast_group = "224.0.0.1".to_string();
                        changed = true;
                    }
                });
                ui.end_row();

                ui.label("Multicast UDP Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.multicast_port).range(1..=65535))
                    .changed();
                ui.end_row();

                ui.label("Local Interface IP:");
                changed |= ui.text_edit_singleline(&mut p.multicast_interface).changed();
                ui.end_row();

                ui.label("Multicast Options:");
                ui.horizontal(|ui| {
                    ui.label("TTL:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.multicast_ttl).range(1..=128))
                        .changed();
                    changed |= ui
                        .checkbox(&mut p.multicast_loopback, "Enable Loopback")
                        .changed();
                });
                ui.end_row();
            }
            PortKind::Serial => {
                ui.label("Serial Device (COM / /dev/tty...):");
                ui.horizontal(|ui| {
                    changed |= ui.text_edit_singleline(&mut p.serial_port_name).changed();
                    egui::ComboBox::from_id_salt("detected_serial_cb")
                        .selected_text("Detected Ports")
                        .show_ui(ui, |ui| {
                            if serial_list.is_empty() {
                                ui.label("No hardware serial ports detected");
                            }
                            for sp in serial_list {
                                changed |= ui
                                    .selectable_value(&mut p.serial_port_name, sp.clone(), sp)
                                    .changed();
                            }
                        });
                });
                ui.end_row();

                ui.label("Baud Rate (bps):");
                ui.horizontal_wrapped(|ui| {
                    for baud in [4800u32, 9600, 19200, 38400, 57600, 115200, 230400] {
                        changed |= ui
                            .selectable_value(&mut p.baud_rate, baud, baud.to_string())
                            .changed();
                    }
                });
                ui.end_row();

                ui.label("Framing (Data / Parity / Stop):");
                ui.horizontal_wrapped(|ui| {
                    changed |= ui.selectable_value(&mut p.data_bits, 8, "8 Data").changed();
                    changed |= ui.selectable_value(&mut p.data_bits, 7, "7 Data").changed();
                    changed |= ui.checkbox(&mut p.parity_none, "No Parity (N)").changed();
                    changed |= ui.selectable_value(&mut p.stop_bits, 1, "1 Stop").changed();
                    changed |= ui.selectable_value(&mut p.stop_bits, 2, "2 Stop").changed();
                });
                ui.end_row();
            }
            PortKind::TcpServer => {
                ui.label("Listen Bind Address & Port:");
                ui.horizontal(|ui| {
                    changed |= ui.text_edit_singleline(&mut p.local_bind_host).changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.local_bind_port).range(1..=65535))
                        .changed();
                });
                ui.end_row();
            }
            PortKind::TcpClient => {
                ui.label("Remote Server Host & Port:");
                ui.horizontal(|ui| {
                    changed |= ui.text_edit_singleline(&mut p.remote_host).changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut p.remote_port).range(1..=65535))
                        .changed();
                });
                ui.end_row();
            }
        }
        changed
    }

    fn draw_port_iec450_rows(ui: &mut Ui, pal: &ThemePalette, p: &mut PortConfig) -> bool {
        let mut changed = false;
        ui.label("IEC 61162-450 (NMEA 450) Framing:");
        ui.horizontal_wrapped(|ui| {
            changed |= ui
                .checkbox(
                    &mut p.iec_61162_450,
                    "Encapsulate with UdPbC\\0 + TAG Block (\\s:SFI*CS\\)",
                )
                .changed();
        });
        ui.end_row();

        if p.iec_61162_450 {
            ui.label("IEC 61162-450 Source ID (SFI):");
            ui.horizontal_wrapped(|ui| {
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut p.iec_61162_450_source_id)
                            .desired_width(90.0),
                    )
                    .changed();
                if ui
                    .small_button("AUTO")
                    .on_hover_text(
                        "Automatically use each sensor's SFI (or derive <Talker>0001 per sentence)",
                    )
                    .clicked()
                {
                    p.iec_61162_450_source_id = "AUTO".to_string();
                    changed = true;
                }
                for sfi in ["GP0001", "HE0001", "AI0001", "WI0001", "SD0001", "II0001"] {
                    if ui.small_button(sfi).clicked() {
                        p.iec_61162_450_source_id = sfi.to_string();
                        changed = true;
                    }
                }
                changed |= ui
                    .checkbox(
                        &mut p.iec_61162_450_include_timestamp,
                        "Include UNIX Timestamp (c:)",
                    )
                    .changed();
            });
            ui.end_row();

            ui.label("Wire Header Preview:");
            let preview = iec61162_450::encode_display(
                "$GPGGA,123519.00,...*5E",
                &p.iec_61162_450_source_id,
                p.iec_61162_450_include_timestamp,
            );
            ui.label(RichText::new(preview).monospace().color(pal.nmea0183_teal));
            ui.end_row();
        }
        changed
    }
}
