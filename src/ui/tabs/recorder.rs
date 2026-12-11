use egui::{RichText, ScrollArea, Ui};

use crate::protocols::is_nmea2000_line;
use crate::ui::app::NmeaStudioApp;
use crate::ui::theme::ThemePalette;

impl NmeaStudioApp {
    pub(crate) fn draw_recorder_tab(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        ScrollArea::vertical()
            .id_salt("recorder_tab_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| self.draw_recorder_card(ui, &pal));
                    cols[1].vertical(|ui| self.draw_player_card(ui, &pal));
                });
            });
    }

    fn draw_recorder_card(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("⏺ NMEA Traffic File Recorder");
            ui.horizontal(|ui| {
                ui.label("Output Log File:");
                ui.text_edit_singleline(&mut self.recorder.record_file_path);
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.recorder.record_tx, "Record Generated TX");
                ui.checkbox(&mut self.recorder.record_rx, "Record Incoming RX");
            });
            ui.horizontal_wrapped(|ui| {
                if !self.recorder.is_recording {
                    if ui.button("⏺ Start Recording (Overwrite)").clicked() {
                        self.recorder.start_recording(false);
                    }
                    if ui.button("➕ Start Recording (Append)").clicked() {
                        self.recorder.start_recording(true);
                    }
                } else if ui.button("⏹ Stop Recording").clicked() {
                    self.recorder.stop_recording();
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "Status: {} | Recorded Lines: {}",
                        self.recorder.recorder_status, self.recorder.recorded_lines_count
                    ))
                    .color(pal.accent),
                )
                .truncate(),
            );
        });
    }

    fn draw_player_card(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("▶ NMEA Log File Player");
            ui.horizontal(|ui| {
                ui.label("Log File Path:");
                ui.text_edit_singleline(&mut self.recorder.play_file_path);
                if ui.button("📂 Load File").clicked() {
                    self.recorder.load_file();
                }
                if ui.button("Built-in Sample").clicked() {
                    self.recorder.load_builtin_sample();
                }
            });

            ui.horizontal_wrapped(|ui| {
                let play_lbl = if self.recorder.is_playing {
                    "⏸ Pause Playback"
                } else {
                    "▶ Play Log to Active Ports"
                };
                if ui.button(play_lbl).clicked() {
                    self.recorder.is_playing = !self.recorder.is_playing;
                }
                if ui.button("⏭ Step 1 Frame").clicked() {
                    if let Some(line) = self.recorder.step_one() {
                        let is_n2k = is_nmea2000_line(&line);
                        self.dispatch_generated_line("Log Player", is_n2k, &[], false, line);
                    }
                }
                ui.checkbox(&mut self.recorder.loop_playback, "Loop");
            });

            ui.horizontal(|ui| {
                ui.label("Playback Rate:");
                ui.add(
                    egui::Slider::new(&mut self.recorder.lines_per_second, 0.5..=100.0)
                        .suffix(" lines/s")
                        .logarithmic(true),
                );
            });

            if !self.recorder.loaded_lines.is_empty() {
                let max_idx = self.recorder.loaded_lines.len().saturating_sub(1);
                ui.horizontal(|ui| {
                    ui.label("Position:");
                    ui.add(
                        egui::Slider::new(&mut self.recorder.current_line_idx, 0..=max_idx)
                            .suffix(format!(" / {}", self.recorder.loaded_lines.len())),
                    );
                });
            }
            ui.add(
                egui::Label::new(
                    RichText::new(&self.recorder.player_status)
                        .small()
                        .color(pal.accent),
                )
                .truncate(),
            );
        });
    }
}
