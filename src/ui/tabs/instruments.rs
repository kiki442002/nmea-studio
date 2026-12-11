use egui::{RichText, ScrollArea, Ui};

use crate::model::instruments::{Instrument, InstrumentTemplate, N2kWireFormat, ProtocolMode};
use crate::model::route::Route;
use crate::model::vessel::VesselState;
use crate::protocols::iec61162_450;
use crate::protocols::nmea0183::generate_sentence;
use crate::protocols::nmea2000::generate_pgn_frames;
use crate::ui::app::NmeaStudioApp;
use crate::ui::port_selector::DevicePortSelector;
use crate::ui::theme::ThemePalette;

type PendingTx = (String, bool, Vec<String>, bool, String, Option<String>);

impl NmeaStudioApp {
    pub(crate) fn draw_instruments_tab(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        let (mut chosen_tmpl, mut chosen_ais) = self.draw_instruments_selector_bar(ui);
        ui.separator();

        if self.project.instruments.is_empty() {
            Self::draw_empty_instruments_prompt(ui, &mut chosen_tmpl, &mut chosen_ais);
            if let Some(tmpl) = chosen_tmpl {
                self.add_instrument_from_template(tmpl);
            }
            if let Some(arpa_only) = chosen_ais {
                self.add_ais_or_arpa_device(arpa_only);
            }
            return;
        }
        if let Some(tmpl) = chosen_tmpl {
            self.add_instrument_from_template(tmpl);
        }
        if let Some(arpa_only) = chosen_ais {
            self.add_ais_or_arpa_device(arpa_only);
            return;
        }

        let idx = self
            .selected_instrument_idx
            .min(self.project.instruments.len() - 1);
        self.selected_instrument_idx = idx;

        let mut manual_tx: Vec<PendingTx> = Vec::new();
        let mut delete_inst = false;
        let vessel_snap = self.project.vessel.clone();
        let route_snap = self.project.route.clone();
        let serial_list = self.transport.available_serial_ports.clone();

        if let Some(inst) = self.project.instruments.get_mut(idx) {
            if inst.iec_61162_450_sfi.trim().is_empty() {
                inst.iec_61162_450_sfi = iec61162_450::default_sfi_for_talker(&inst.talker_id);
            }

            Self::draw_instrument_header(ui, inst, &mut delete_inst);
            ui.add_space(4.0);

            let inst_name = inst.name.clone();
            let inst_talker = inst.talker_id.clone();
            let inst_sfi = inst.resolved_iec450_sfi();
            DevicePortSelector::draw(
                ui,
                &format!("inst_{}", idx),
                &inst_name,
                Some(&inst_talker),
                Some(&inst_sfi),
                &mut inst.target_ports,
                &mut self.project.ports,
                &serial_list,
                &mut self.transport,
            );
            ui.add_space(6.0);

            match inst.protocol_mode {
                ProtocolMode::Nmea0183Only => {
                    Self::draw_nmea0183_panel(ui, &pal, inst, &vessel_snap, &route_snap, &mut manual_tx);
                }
                ProtocolMode::Nmea2000Only => {
                    Self::draw_nmea2000_panel(ui, inst, &vessel_snap, &route_snap, &mut manual_tx);
                }
                ProtocolMode::Dual0183And2000 => {
                    ui.columns(2, |cols| {
                        cols[0].vertical(|ui| {
                            Self::draw_nmea0183_panel(
                                ui,
                                &pal,
                                inst,
                                &vessel_snap,
                                &route_snap,
                                &mut manual_tx,
                            );
                        });
                        cols[1].vertical(|ui| {
                            Self::draw_nmea2000_panel(
                                ui,
                                inst,
                                &vessel_snap,
                                &route_snap,
                                &mut manual_tx,
                            );
                        });
                    });
                }
            }
        }

        if delete_inst && idx < self.project.instruments.len() {
            self.project.instruments.remove(idx);
            self.selected_instrument_idx = 0;
        }
        for (src, is_n2k, ports, omit_crlf, line, sfi) in manual_tx {
            self.dispatch_generated_line_with_sfi(&src, is_n2k, &ports, omit_crlf, line, sfi.as_deref());
        }
    }

    fn draw_instruments_selector_bar(
        &mut self,
        ui: &mut Ui,
    ) -> (Option<InstrumentTemplate>, Option<bool>) {
        let mut chosen_tmpl = None;
        let mut chosen_ais = None;
        ui.horizontal_wrapped(|ui| {
            for (i, inst) in self.project.instruments.iter().enumerate() {
                if ui
                    .selectable_label(
                        self.selected_instrument_idx == i,
                        format!("{} {}", inst.icon(), inst.name),
                    )
                    .clicked()
                {
                    self.selected_instrument_idx = i;
                }
            }
            ui.menu_button("➕ Add Simulated Device / Instrument", |ui| {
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
            if !self.project.instruments.is_empty()
                && ui
                    .button("📡 Auto-Route All to NMEA 450")
                    .on_hover_text(
                        "Automatically configure & route every sensor to its standard IEC 61162-450 UDP Multicast group (NAVD/SATD/TGTD/PROP/MISC) with UdPbC\\0 + TAG headers",
                    )
                    .clicked()
            {
                self.auto_route_all_devices_to_iec450();
            }
        });
        (chosen_tmpl, chosen_ais)
    }

    fn draw_empty_instruments_prompt(
        ui: &mut Ui,
        chosen_tmpl: &mut Option<InstrumentTemplate>,
        chosen_ais: &mut Option<bool>,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("📡 Add a Simulated NMEA 0183 / NMEA 2000 Device");
            ui.label(
                "Select a device type below to add it to your project (just like in NemaStudio):",
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for &tmpl in InstrumentTemplate::ALL {
                    if ui.button(tmpl.label()).clicked() {
                        *chosen_tmpl = Some(tmpl);
                    }
                }
                if ui
                    .button("🚢 AIS Transponder & Target (!AIVDM / !AIVDO)")
                    .clicked()
                {
                    *chosen_ais = Some(false);
                }
                if ui.button("📡 ARPA Radar Target ($RATTM)").clicked() {
                    *chosen_ais = Some(true);
                }
            });
        });
    }

    fn draw_instrument_header(ui: &mut Ui, inst: &mut Instrument, delete_inst: &mut bool) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut inst.enabled, "Instrument Enabled");
                ui.label("Name:");
                ui.add(egui::TextEdit::singleline(&mut inst.name).desired_width(180.0));
                ui.label("NMEA 450 SFI:").on_hover_text(
                    "IEC 61162-450 Source Identification (6 chars, e.g. GP0001, GP0002)",
                );
                ui.add(
                    egui::TextEdit::singleline(&mut inst.iec_61162_450_sfi).desired_width(70.0),
                );
                ui.label("Protocol Mode:");
                egui::ComboBox::from_id_salt("inst_proto_mode")
                    .selected_text(inst.protocol_mode.label())
                    .show_ui(ui, |ui| {
                        for mode in [
                            ProtocolMode::Nmea0183Only,
                            ProtocolMode::Nmea2000Only,
                            ProtocolMode::Dual0183And2000,
                        ] {
                            ui.selectable_value(&mut inst.protocol_mode, mode, mode.label());
                        }
                    });
                if ui.small_button("🗑 Delete Instrument").clicked() {
                    *delete_inst = true;
                }
            });
        });
    }

    fn draw_nmea0183_panel(
        ui: &mut Ui,
        pal: &ThemePalette,
        inst: &mut Instrument,
        vessel_snap: &VesselState,
        route_snap: &Route,
        manual_tx: &mut Vec<PendingTx>,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("📄 NMEA 0183 Configuration");
            ui.horizontal_wrapped(|ui| {
                ui.label("Talker ID (2 chars):");
                if ui
                    .add(egui::TextEdit::singleline(&mut inst.talker_id).desired_width(45.0))
                    .changed()
                    && inst.talker_id.trim().len() == 2
                {
                    inst.iec_61162_450_sfi = iec61162_450::replace_sfi_talker_prefix(
                        &inst.iec_61162_450_sfi,
                        &inst.talker_id,
                    );
                }
                for preset_t in ["GP", "GN", "HC", "WI", "SD", "II", "EC", "AG"] {
                    if ui.small_button(preset_t).clicked() {
                        inst.talker_id = preset_t.to_string();
                        inst.iec_61162_450_sfi = iec61162_450::replace_sfi_talker_prefix(
                            &inst.iec_61162_450_sfi,
                            preset_t,
                        );
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Fault Injection:");
                ui.checkbox(&mut inst.error_injection.corrupt_checksum, "Corrupt *CS");
                ui.checkbox(&mut inst.error_injection.omit_checksum, "Omit *CS");
                ui.checkbox(&mut inst.error_injection.omit_crlf, "Omit CRLF");
            });
            ui.separator();

            let inst_sfi = Some(inst.resolved_iec450_sfi());
            ScrollArea::vertical()
                .id_salt("inst_0183_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for sched in &mut inst.sentences_0183 {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut sched.enabled, "");
                            ui.strong(format!("${}{}", inst.talker_id, sched.kind.code()));
                            ui.add(
                                egui::DragValue::new(&mut sched.interval_sec)
                                    .speed(0.1)
                                    .range(0.1..=60.0)
                                    .suffix(" s"),
                            );
                            if ui.small_button("Send Now").clicked() {
                                let lines = generate_sentence(
                                    &inst.talker_id,
                                    sched.kind,
                                    vessel_snap,
                                    route_snap,
                                    &inst.error_injection,
                                );
                                for l in lines {
                                    manual_tx.push((
                                        inst.name.clone(),
                                        false,
                                        inst.target_ports.clone(),
                                        inst.error_injection.omit_crlf,
                                        l,
                                        inst_sfi.clone(),
                                    ));
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(sched.kind.description())
                                        .small()
                                        .color(pal.text_muted),
                                )
                                .truncate(),
                            );
                        });
                    }
                });
        });
    }

    fn draw_nmea2000_panel(
        ui: &mut Ui,
        inst: &mut Instrument,
        vessel_snap: &VesselState,
        route_snap: &Route,
        manual_tx: &mut Vec<PendingTx>,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("⚡ NMEA 2000 PGN Configuration");
            ui.horizontal(|ui| {
                ui.label("CAN Source Address (0..253):");
                ui.add(egui::DragValue::new(&mut inst.n2k_source_addr).range(0..=253));
            });
            ui.horizontal(|ui| {
                ui.label("Wire Framing:");
                egui::ComboBox::from_id_salt("inst_n2k_wire")
                    .selected_text(inst.n2k_wire_format.label())
                    .show_ui(ui, |ui| {
                        for wf in N2kWireFormat::ALL {
                            ui.selectable_value(&mut inst.n2k_wire_format, wf, wf.label());
                        }
                    });
            });
            ui.separator();

            let inst_name = inst.name.clone();
            let inst_sfi = Some(inst.resolved_iec450_sfi());
            let src_addr = inst.n2k_source_addr;
            let wf = inst.n2k_wire_format;
            let err_inj = inst.error_injection.clone();
            let t_ports = inst.target_ports.clone();

            ScrollArea::vertical()
                .id_salt("inst_2000_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for psched in &mut inst.pgns_2000 {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut psched.enabled, "");
                            ui.add(
                                egui::DragValue::new(&mut psched.interval_sec)
                                    .speed(0.1)
                                    .range(0.1..=60.0)
                                    .suffix(" s"),
                            );
                            if ui.small_button("Send Now").clicked() {
                                let frames = generate_pgn_frames(
                                    psched.kind,
                                    0,
                                    0,
                                    src_addr,
                                    wf,
                                    vessel_snap,
                                    route_snap,
                                    &err_inj,
                                );
                                for f in frames {
                                    manual_tx.push((
                                        inst_name.clone(),
                                        true,
                                        t_ports.clone(),
                                        err_inj.omit_crlf,
                                        f,
                                        inst_sfi.clone(),
                                    ));
                                }
                            }
                            ui.add(
                                egui::Label::new(RichText::new(psched.kind.label()).strong())
                                    .truncate(),
                            );
                        });
                    }
                });
        });
    }
}
