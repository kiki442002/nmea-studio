use egui::{RichText, ScrollArea, Ui};

use crate::model::instruments::{ErrorInjectionConfig, N2kWireFormat};
use crate::protocols::nmea0183::{compute_checksum, wrap_sentence};
use crate::protocols::nmea2000::{format_n2k_frames, parse_hex_stream};
use crate::ui::app::NmeaStudioApp;
use crate::ui::theme::ThemePalette;

pub struct CustomBuilderState {
    pub nmea0183_body: String,
    pub nmea0183_prefix: char,
    pub nmea0183_corrupt_cs: bool,
    pub nmea0183_periodic: bool,
    pub nmea0183_interval_sec: f64,
    pub nmea0183_elapsed: f64,

    pub n2k_pgn: u32,
    pub n2k_priority: u8,
    pub n2k_source: u8,
    pub n2k_hex_payload: String,
    pub n2k_wire_format: N2kWireFormat,
    pub n2k_periodic: bool,
    pub n2k_interval_sec: f64,
    pub n2k_elapsed: f64,
}

impl Default for CustomBuilderState {
    fn default() -> Self {
        Self {
            nmea0183_body:
                "GPRMC,123519,A,4821.4800,N,00429.1000,W,007.8,245.0,131126,001.8,W,D".to_string(),
            nmea0183_prefix: '$',
            nmea0183_corrupt_cs: false,
            nmea0183_periodic: false,
            nmea0183_interval_sec: 1.0,
            nmea0183_elapsed: 0.0,

            n2k_pgn: 129025,
            n2k_priority: 2,
            n2k_source: 15,
            n2k_hex_payload: "80 79 D9 1C C0 A1 B2 FD".to_string(),
            n2k_wire_format: N2kWireFormat::YachtDevicesRawSingleLine,
            n2k_periodic: false,
            n2k_interval_sec: 1.0,
            n2k_elapsed: 0.0,
        }
    }
}

impl CustomBuilderState {
    pub fn build_nmea0183_sentence(&self) -> String {
        let err = ErrorInjectionConfig {
            corrupt_checksum: self.nmea0183_corrupt_cs,
            omit_checksum: false,
            omit_crlf: false,
        };
        wrap_sentence(self.nmea0183_prefix, &self.nmea0183_body, &err)
    }

    pub fn build_n2k_frames(&self) -> Vec<String> {
        let payload = parse_hex_stream(&self.n2k_hex_payload);
        format_n2k_frames(
            self.n2k_pgn,
            self.n2k_priority,
            self.n2k_source,
            payload.len() > 8,
            0,
            &payload,
            self.n2k_wire_format,
            &ErrorInjectionConfig::default(),
        )
    }
}

pub fn parse_hex_bytes(s: &str) -> Vec<u8> {
    parse_hex_stream(s)
}

impl NmeaStudioApp {
    pub(crate) fn draw_custom_builder_tab(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        let mut to_send: Vec<(String, bool, String)> = Vec::new();

        ScrollArea::vertical()
            .id_salt("custom_builder_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| self.draw_custom_0183_card(ui, &pal, &mut to_send));
                    cols[1].vertical(|ui| self.draw_custom_n2k_card(ui, &pal, &mut to_send));
                });
            });

        for (src, is_n2k, line) in to_send {
            self.dispatch_generated_line(&src, is_n2k, &[], false, line);
        }
    }

    fn draw_custom_0183_card(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        to_send: &mut Vec<(String, bool, String)>,
    ) {
        let cb = &mut self.custom_builder;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("🔬 NMEA 0183 Custom Sentence Studio");
            ui.label("Sentence body (without leading $/! or trailing *CS):");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("custom_0183_prefix")
                    .width(45.0)
                    .selected_text(cb.nmea0183_prefix.to_string())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut cb.nmea0183_prefix, '$', "$");
                        ui.selectable_value(&mut cb.nmea0183_prefix, '!', "!");
                    });
                ui.text_edit_singleline(&mut cb.nmea0183_body);
            });

            let exact_cs = compute_checksum(&cb.nmea0183_body);
            let full_sentence = cb.build_nmea0183_sentence();

            ui.horizontal_wrapped(|ui| {
                ui.label("XOR Checksum:");
                ui.strong(
                    RichText::new(format!("✔ *{:02X} (dec {})", exact_cs, exact_cs))
                        .color(pal.positive),
                );
                ui.checkbox(&mut cb.nmea0183_corrupt_cs, "Inject Bad Checksum");
            });

            ui.label("Wire Preview:");
            ui.add(
                egui::Label::new(
                    RichText::new(&full_sentence)
                        .monospace()
                        .color(pal.text_primary),
                )
                .truncate(),
            );

            ui.horizontal_wrapped(|ui| {
                if ui.button("📡 Transmit Sentence Once").clicked() {
                    to_send.push(("Custom 0183".to_string(), false, full_sentence.clone()));
                }
                ui.checkbox(&mut cb.nmea0183_periodic, "Auto-Repeat every:");
                ui.add(
                    egui::DragValue::new(&mut cb.nmea0183_interval_sec)
                        .speed(0.1)
                        .range(0.1..=60.0)
                        .suffix(" s"),
                );
            });
        });
    }

    fn draw_custom_n2k_card(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        to_send: &mut Vec<(String, bool, String)>,
    ) {
        let cb = &mut self.custom_builder;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("⚡ NMEA 2000 Custom PGN Builder");
            egui::Grid::new("custom_n2k_grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("PGN Number:");
                    ui.add(egui::DragValue::new(&mut cb.n2k_pgn).range(59392..=131071));
                    ui.end_row();

                    ui.label("Priority (0..7) / Source (0..253):");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut cb.n2k_priority).range(0..=7).prefix("Prio "));
                        ui.add(egui::DragValue::new(&mut cb.n2k_source).range(0..=253).prefix("Src "));
                    });
                    ui.end_row();

                    ui.label("Framing Format:");
                    egui::ComboBox::from_id_salt("custom_n2k_wf")
                        .selected_text(cb.n2k_wire_format.label())
                        .show_ui(ui, |ui| {
                            for wf in N2kWireFormat::ALL {
                                ui.selectable_value(&mut cb.n2k_wire_format, wf, wf.label());
                            }
                        });
                    ui.end_row();

                    ui.label("Hex Payload Bytes:");
                    ui.text_edit_singleline(&mut cb.n2k_hex_payload);
                    ui.end_row();
                });

            let preview_frames = cb.build_n2k_frames();
            ui.label("Generated Frame Preview:");
            ScrollArea::vertical()
                .id_salt("custom_n2k_preview_scroll")
                .max_height(48.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for pf in &preview_frames {
                        ui.add(
                            egui::Label::new(
                                RichText::new(pf).monospace().color(pal.text_primary),
                            )
                            .truncate(),
                        );
                    }
                });

            ui.horizontal_wrapped(|ui| {
                if ui.button("⚡ Transmit PGN Now").clicked() {
                    for pf in preview_frames {
                        to_send.push(("Custom N2K".to_string(), true, pf));
                    }
                }
                ui.checkbox(&mut cb.n2k_periodic, "Auto-Repeat every:");
                ui.add(
                    egui::DragValue::new(&mut cb.n2k_interval_sec)
                        .speed(0.1)
                        .range(0.1..=60.0)
                        .suffix(" s"),
                );
            });
        });
    }
}
