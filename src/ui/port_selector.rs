use egui::{RichText, Ui};

use crate::protocols::iec61162_450;
use crate::transport::{
    IecMulticastGroup, PortConfig, PortDirection, PortKind, TransportManager,
};
use crate::ui::theme::ThemePalette;

/// Renders the per-device Output Port selector, automatic IEC 61162-450 proposal bar,
/// and inline port configuration editor.
pub struct DevicePortSelector;

impl DevicePortSelector {
    pub fn create_port_of_kind(ports_len: usize, kind: PortKind, prefix: Option<&str>) -> PortConfig {
        let n = ports_len + 1;
        let mut p = PortConfig::default_ports()[0].clone();
        p.id = format!("port-custom-{}", n);
        p.kind = kind;
        p.enabled = true;
        let kind_short = match kind {
            PortKind::UdpUnicast => "UDP Unicast",
            PortKind::UdpMulticast => "UDP Multicast",
            PortKind::UdpBroadcast => "UDP Broadcast",
            PortKind::Serial => "Serial Port",
            PortKind::TcpServer => "TCP Server",
            PortKind::TcpClient => "TCP Client",
        };
        if kind == PortKind::UdpMulticast {
            let iec_grp = IecMulticastGroup::for_device_name(prefix.unwrap_or(""));
            p.direction = PortDirection::TxOnly;
            p.multicast_group = iec_grp.ip().to_string();
            p.multicast_port = iec_grp.port();
            p.remote_host = iec_grp.ip().to_string();
            p.remote_port = iec_grp.port();
            p.local_bind_port = iec_grp.port();
            p.iec_61162_450 = true;
            p.iec_61162_450_source_id = "AUTO".to_string();
            p.iec_61162_450_include_timestamp = false;
            p.name = match prefix {
                Some(pref) => format!("{} - IEC 61162-450 ({})", pref, iec_grp.code()),
                None => format!("{} #{} ({})", kind_short, n, iec_grp.code()),
            };
        } else {
            p.iec_61162_450 = false;
            p.iec_61162_450_source_id = "AUTO".to_string();
            p.iec_61162_450_include_timestamp = false;
            p.name = match prefix {
                Some(pref) => format!("{} - {}", pref, kind_short),
                None => format!("{} #{}", kind_short, n),
            };
            if kind == PortKind::Serial {
                p.serial_port_name = if cfg!(target_os = "windows") {
                    format!("COM{}", n + 2)
                } else if cfg!(target_os = "macos") {
                    "/dev/cu.usbserial-0001".to_string()
                } else {
                    format!("/dev/ttyUSB{}", n - 1)
                };
                p.baud_rate = 4800;
            } else {
                p.remote_port = 10110 + (n as u16) - 1;
                p.local_bind_port = 10210 + (n as u16) - 1;
            }
        }
        p
    }

    pub fn assign_device_to_iec450(
        device_name: &str,
        talker_id: Option<&str>,
        target_ports: &mut Vec<String>,
        ports: &mut Vec<PortConfig>,
    ) -> IecMulticastGroup {
        let iec_grp = IecMulticastGroup::for_device(device_name, talker_id);

        if let Some(existing) = ports.iter_mut().find(|p| {
            p.kind == PortKind::UdpMulticast
                && p.multicast_group == iec_grp.ip()
                && p.multicast_port == iec_grp.port()
        }) {
            existing.enabled = true;
            existing.iec_61162_450 = true;
            if !existing.direction.can_tx() {
                existing.direction = PortDirection::Bidirectional;
            }
            existing.iec_61162_450_source_id = "AUTO".to_string();
            target_ports.clear();
            target_ports.push(existing.id.clone());
        } else {
            let mut p =
                Self::create_port_of_kind(ports.len(), PortKind::UdpMulticast, Some(device_name));
            p.id = format!(
                "port-iec450-{}-{}",
                iec_grp.code().to_ascii_lowercase(),
                ports.len() + 1
            );
            p.name = format!(
                "IEC 61162-450 {} ({}:{})",
                iec_grp.code(),
                iec_grp.ip(),
                iec_grp.port()
            );
            p.direction = PortDirection::TxOnly;
            p.multicast_group = iec_grp.ip().to_string();
            p.multicast_port = iec_grp.port();
            p.remote_host = iec_grp.ip().to_string();
            p.remote_port = iec_grp.port();
            p.local_bind_port = iec_grp.port();
            p.iec_61162_450 = true;
            p.iec_61162_450_source_id = "AUTO".to_string();
            target_ports.clear();
            target_ports.push(p.id.clone());
            ports.push(p);
        }

        iec_grp
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        ui: &mut Ui,
        id_salt: &str,
        device_name: &str,
        talker_id: Option<&str>,
        sensor_sfi: Option<&str>,
        target_ports: &mut Vec<String>,
        ports: &mut Vec<PortConfig>,
        serial_list: &[String],
        transport: &mut TransportManager,
    ) {
        let pal = ThemePalette::from_ui(ui);
        let mut sync_needed = false;

        let rec_grp = IecMulticastGroup::for_device(device_name, talker_id);
        let rec_sfi = sensor_sfi
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().to_ascii_uppercase())
            .or_else(|| talker_id.map(iec61162_450::default_sfi_for_talker))
            .unwrap_or_else(|| rec_grp.default_sfi().to_string());
        let sample_sentence = format!(
            "${}...",
            talker_id
                .filter(|t| t.len() >= 2)
                .unwrap_or(&rec_sfi[..2])
                .to_ascii_uppercase()
        );

        egui::Frame::group(ui.style()).show(ui, |ui| {
            if Self::draw_iec450_proposal_bar(ui, &pal, rec_grp, &rec_sfi, target_ports, ports) {
                Self::assign_device_to_iec450(device_name, talker_id, target_ports, ports);
                sync_needed = true;
            }
            ui.separator();

            if let Some(kind) =
                Self::draw_port_combo_and_quick_add(ui, &pal, id_salt, rec_grp, target_ports, ports)
            {
                let mut p = Self::create_port_of_kind(ports.len(), kind, Some(device_name));
                if kind == PortKind::UdpMulticast {
                    p.multicast_group = rec_grp.ip().to_string();
                    p.multicast_port = rec_grp.port();
                    p.remote_host = rec_grp.ip().to_string();
                    p.remote_port = rec_grp.port();
                    p.local_bind_port = rec_grp.port();
                    p.iec_61162_450 = true;
                    p.iec_61162_450_source_id = "AUTO".to_string();
                }
                target_ports.clear();
                target_ports.push(p.id.clone());
                ports.push(p);
                sync_needed = true;
            }

            let active_port_idx = if target_ports.len() == 1 {
                ports.iter().position(|p| p.id == target_ports[0])
            } else if target_ports.is_empty() && ports.len() == 1 {
                Some(0)
            } else {
                None
            };

            if let Some(p_idx) = active_port_idx {
                if let Some(p) = ports.get_mut(p_idx) {
                    if Self::draw_inline_port_editor(
                        ui,
                        &pal,
                        id_salt,
                        rec_grp,
                        &rec_sfi,
                        &sample_sentence,
                        p,
                        serial_list,
                    ) {
                        sync_needed = true;
                    }
                }
            }
        });

        if sync_needed {
            transport.sync_ports(ports);
        }
    }

    fn draw_iec450_proposal_bar(
        ui: &mut Ui,
        pal: &ThemePalette,
        rec_grp: IecMulticastGroup,
        rec_sfi: &str,
        target_ports: &[String],
        ports: &[PortConfig],
    ) -> bool {
        let matched_active = ports.iter().any(|p| {
            let is_routed = target_ports.contains(&p.id)
                || (target_ports.is_empty() && p.enabled && p.direction.can_tx());
            is_routed
                && p.enabled
                && p.direction.can_tx()
                && p.kind == PortKind::UdpMulticast
                && p.multicast_group == rec_grp.ip()
                && p.multicast_port == rec_grp.port()
                && p.iec_61162_450
        });
        let existing_mcast = ports.iter().any(|p| {
            p.kind == PortKind::UdpMulticast
                && p.multicast_group == rec_grp.ip()
                && p.multicast_port == rec_grp.port()
        });

        let mut apply = false;
        ui.horizontal_wrapped(|ui| {
            if matched_active {
                ui.label(
                    RichText::new(format!(
                        "✅ IEC 61162-450 Active: {} ({}:{}) • UdPbC\\0 + \\s:{}*",
                        rec_grp.code(),
                        rec_grp.ip(),
                        rec_grp.port(),
                        rec_sfi
                    ))
                    .small()
                    .strong()
                    .color(pal.positive),
                );
            } else {
                ui.label(
                    RichText::new(format!(
                        "📡 NMEA 450 Recommended: {} — {}:{} (SFI: {})",
                        rec_grp.code(),
                        rec_grp.ip(),
                        rec_grp.port(),
                        rec_sfi
                    ))
                    .small()
                    .strong()
                    .color(pal.accent),
                );
                let btn_label = if existing_mcast {
                    format!(
                        "⚡ Route to NMEA 450 {} ({}:{})",
                        rec_grp.code(),
                        rec_grp.ip(),
                        rec_grp.port()
                    )
                } else {
                    format!(
                        "⚡ Send on NMEA 450 {} ({}:{})",
                        rec_grp.code(),
                        rec_grp.ip(),
                        rec_grp.port()
                    )
                };
                if ui
                    .button(RichText::new(btn_label).strong())
                    .on_hover_text(format!(
                        "Automatically configure & route this sensor to IEC 61162-450 UDP Multicast {}:{} ({}) with UdPbC\\0 + TAG block header (\\s:{}*)",
                        rec_grp.ip(),
                        rec_grp.port(),
                        rec_grp.code(),
                        rec_sfi
                    ))
                    .clicked()
                {
                    apply = true;
                }
            }
        });
        apply
    }

    fn draw_port_combo_and_quick_add(
        ui: &mut Ui,
        pal: &ThemePalette,
        id_salt: &str,
        rec_grp: IecMulticastGroup,
        target_ports: &mut Vec<String>,
        ports: &[PortConfig],
    ) -> Option<PortKind> {
        let mut new_port_kind = None;
        let current_label = Self::port_selection_label(target_ports, ports);

        ui.horizontal_wrapped(|ui| {
            ui.strong("🔌 Output Port:");
            egui::ComboBox::from_id_salt(format!("{}_port_sel", id_salt))
                .selected_text(current_label)
                .width(270.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            target_ports.is_empty(),
                            "All Active Ports (Broadcast to all)",
                        )
                        .clicked()
                    {
                        target_ports.clear();
                    }
                    if !ports.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new("Select Single Port:")
                                .small()
                                .strong()
                                .color(pal.text_secondary),
                        );
                        for p in ports {
                            let is_single = target_ports.len() == 1 && target_ports[0] == p.id;
                            let label = format!(
                                "{} [{} - {}]",
                                p.name,
                                p.kind.label(),
                                p.summary_endpoint()
                            );
                            if ui.selectable_label(is_single, label).clicked() {
                                target_ports.clear();
                                target_ports.push(p.id.clone());
                            }
                        }
                        if ports.len() > 1 {
                            ui.separator();
                            ui.label(
                                RichText::new("Or Route to Multiple Ports:")
                                    .small()
                                    .strong()
                                    .color(pal.text_secondary),
                            );
                            for p in ports {
                                let mut checked = target_ports.contains(&p.id);
                                if ui
                                    .checkbox(
                                        &mut checked,
                                        format!("{} ({})", p.name, p.kind.label()),
                                    )
                                    .changed()
                                {
                                    if checked {
                                        if !target_ports.contains(&p.id) {
                                            target_ports.push(p.id.clone());
                                        }
                                    } else {
                                        target_ports.retain(|id| id != &p.id);
                                    }
                                }
                            }
                        }
                    }
                });

            ui.separator();
            ui.label(RichText::new("Assign New:").small().strong());
            if ui.small_button("➕ Serial").clicked() {
                new_port_kind = Some(PortKind::Serial);
            }
            if ui.small_button("➕ UDP Unicast").clicked() {
                new_port_kind = Some(PortKind::UdpUnicast);
            }
            if ui
                .small_button(format!("➕ NMEA 450 ({})", rec_grp.code()))
                .on_hover_text(format!(
                    "Create a new IEC 61162-450 UDP Multicast port on {}:{} with UdPbC\\0 + TAG header",
                    rec_grp.ip(),
                    rec_grp.port()
                ))
                .clicked()
            {
                new_port_kind = Some(PortKind::UdpMulticast);
            }
            ui.menu_button("➕ More", |ui| {
                if ui.button("UDP Broadcast").clicked() {
                    new_port_kind = Some(PortKind::UdpBroadcast);
                    ui.close_menu();
                }
                if ui.button("TCP Server").clicked() {
                    new_port_kind = Some(PortKind::TcpServer);
                    ui.close_menu();
                }
                if ui.button("TCP Client").clicked() {
                    new_port_kind = Some(PortKind::TcpClient);
                    ui.close_menu();
                }
            });
        });

        new_port_kind
    }

    fn port_selection_label(target_ports: &[String], ports: &[PortConfig]) -> String {
        if target_ports.is_empty() {
            if ports.is_empty() {
                "No Port Configured (Use NMEA 450 above or Add below)".to_string()
            } else {
                format!("All Active Ports ({})", ports.len())
            }
        } else if target_ports.len() == 1 {
            ports
                .iter()
                .find(|p| p.id == target_ports[0])
                .map(|p| format!("{} ({})", p.name, p.summary_endpoint()))
                .unwrap_or_else(|| "All Active Ports".to_string())
        } else {
            format!("Multiple Selected Ports ({})", target_ports.len())
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_inline_port_editor(
        ui: &mut Ui,
        pal: &ThemePalette,
        id_salt: &str,
        rec_grp: IecMulticastGroup,
        rec_sfi: &str,
        sample_sentence: &str,
        p: &mut PortConfig,
        serial_list: &[String],
    ) -> bool {
        let mut sync_needed = false;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut p.enabled, RichText::new("Port Active").strong())
                .changed()
            {
                sync_needed = true;
            }
            ui.label("Type:");
            egui::ComboBox::from_id_salt(format!("{}_inline_kind", id_salt))
                .selected_text(p.kind.label())
                .show_ui(ui, |ui| {
                    for k in [
                        PortKind::Serial,
                        PortKind::UdpUnicast,
                        PortKind::UdpMulticast,
                        PortKind::UdpBroadcast,
                        PortKind::TcpServer,
                        PortKind::TcpClient,
                    ] {
                        if ui.selectable_value(&mut p.kind, k, k.label()).changed() {
                            if k == PortKind::UdpMulticast {
                                p.iec_61162_450 = true;
                                p.multicast_group = rec_grp.ip().to_string();
                                p.multicast_port = rec_grp.port();
                            }
                            sync_needed = true;
                        }
                    }
                });

            if Self::draw_inline_transport_fields(ui, id_salt, p, serial_list) {
                sync_needed = true;
            }
        });

        if p.kind.is_udp()
            && Self::draw_inline_iec450_options(ui, pal, rec_sfi, sample_sentence, p)
        {
            sync_needed = true;
        }
        sync_needed
    }

    fn draw_inline_transport_fields(
        ui: &mut Ui,
        id_salt: &str,
        p: &mut PortConfig,
        serial_list: &[String],
    ) -> bool {
        let mut changed = false;
        match p.kind {
            PortKind::Serial => {
                ui.label("Serial Port:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut p.serial_port_name).desired_width(135.0))
                    .changed();
                egui::ComboBox::from_id_salt(format!("{}_inline_ser", id_salt))
                    .selected_text("Detected")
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
                ui.label("Baud:");
                egui::ComboBox::from_id_salt(format!("{}_inline_baud", id_salt))
                    .selected_text(format!("{} bps", p.baud_rate))
                    .show_ui(ui, |ui| {
                        for baud in [4800u32, 9600, 19200, 38400, 57600, 115200, 230400] {
                            changed |= ui
                                .selectable_value(&mut p.baud_rate, baud, format!("{} bps", baud))
                                .changed();
                        }
                    });
            }
            PortKind::UdpUnicast | PortKind::UdpBroadcast => {
                ui.label("Target IP:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut p.remote_host).desired_width(110.0))
                    .changed();
                ui.label("UDP Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.remote_port).range(1..=65535))
                    .changed();
            }
            PortKind::UdpMulticast => {
                ui.label("IEC 61162-450 Group:");
                egui::ComboBox::from_id_salt(format!("{}_iec_mcast_grp", id_salt))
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
                ui.label("Multicast IP:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut p.multicast_group).desired_width(105.0))
                    .changed();
                ui.label("UDP Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.multicast_port).range(1..=65535))
                    .changed();
            }
            PortKind::TcpServer => {
                ui.label("Listen IP:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut p.local_bind_host).desired_width(105.0))
                    .changed();
                ui.label("Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.local_bind_port).range(1..=65535))
                    .changed();
            }
            PortKind::TcpClient => {
                ui.label("Server IP:");
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut p.remote_host).desired_width(105.0))
                    .changed();
                ui.label("Port:");
                changed |= ui
                    .add(egui::DragValue::new(&mut p.remote_port).range(1..=65535))
                    .changed();
            }
        }
        changed
    }

    fn draw_inline_iec450_options(
        ui: &mut Ui,
        pal: &ThemePalette,
        rec_sfi: &str,
        sample_sentence: &str,
        p: &mut PortConfig,
    ) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            changed |= ui
                .checkbox(
                    &mut p.iec_61162_450,
                    RichText::new("IEC 61162-450 Header (UdPbC\\0 + TAG)")
                        .small()
                        .strong(),
                )
                .on_hover_text(
                    "Wrap outgoing UDP datagrams with the IEC 61162-450 6-byte UdPbC\\0 token and \\s:<SFI>*<CS>\\ TAG block",
                )
                .changed();
            if p.iec_61162_450 {
                ui.label(RichText::new("SFI:").small());
                changed |= ui
                    .add(
                        egui::TextEdit::singleline(&mut p.iec_61162_450_source_id)
                            .desired_width(68.0),
                    )
                    .on_hover_text(
                        "6-character System Function ID (e.g. GP0001) or AUTO to use each sensor's SFI",
                    )
                    .changed();
                if ui.small_button("AUTO").clicked() {
                    p.iec_61162_450_source_id = "AUTO".to_string();
                    changed = true;
                }
                changed |= ui
                    .checkbox(
                        &mut p.iec_61162_450_include_timestamp,
                        RichText::new("Timestamp (c:)").small(),
                    )
                    .changed();
                let eff_sfi =
                    iec61162_450::effective_port_sfi(&p.iec_61162_450_source_id, Some(rec_sfi));
                let preview = iec61162_450::encode_display(
                    sample_sentence,
                    eff_sfi,
                    p.iec_61162_450_include_timestamp,
                );
                ui.label(
                    RichText::new(preview)
                        .small()
                        .monospace()
                        .color(pal.nmea0183_teal),
                );
            }
        });
        changed
    }
}
