use egui::{RichText, ScrollArea, Ui};
use egui_extras::{Column, TableBuilder};
use std::collections::VecDeque;

use crate::protocols::{DecodedPacketInfo, inspect_packet};
use crate::transport::{TrafficDirection, TrafficLogEntry};
use crate::ui::theme::ThemePalette;

/// O(1) ring-buffered Traffic Monitor & Packet Inspector.
/// Filters by index (`Vec<usize>`) without cloning `TrafficLogEntry` strings on every GUI frame,
/// avoiding thousands of per-frame heap allocations on low-power devices like Raspberry Pi Zero.
pub struct TrafficMonitor {
    pub entries: VecDeque<TrafficLogEntry>,
    pub max_entries: usize,
    pub next_seq_id: u64,
    pub paused: bool,
    pub show_tx: bool,
    pub show_rx: bool,
    pub show_0183: bool,
    pub show_n2k: bool,
    pub filter_search: String,
    pub selected_packet_seq: Option<u64>,
    pub selected_packet_decoded: Option<DecodedPacketInfo>,
    pub selected_packet_raw: String,
    filtered_indices: Vec<usize>,
}

impl Default for TrafficMonitor {
    fn default() -> Self {
        Self {
            entries: VecDeque::with_capacity(1500),
            max_entries: 1500,
            next_seq_id: 0,
            paused: false,
            show_tx: true,
            show_rx: true,
            show_0183: true,
            show_n2k: true,
            filter_search: String::new(),
            selected_packet_seq: None,
            selected_packet_decoded: None,
            selected_packet_raw: String::new(),
            filtered_indices: Vec::with_capacity(1500),
        }
    }
}

impl TrafficMonitor {
    pub fn push_entry(&mut self, entry: TrafficLogEntry) {
        if self.selected_packet_seq.is_none() {
            self.selected_packet_decoded = Some(inspect_packet(&entry.raw_line));
            self.selected_packet_raw = entry.raw_line.clone();
        }
        if !self.paused {
            if self.entries.len() >= self.max_entries {
                self.entries.pop_front();
            }
            self.entries.push_back(entry);
        }
    }

    pub fn push_rx_entry(&mut self, entry: TrafficLogEntry) {
        if !self.paused {
            if self.entries.len() >= self.max_entries {
                self.entries.pop_front();
            }
            self.entries.push_back(entry);
        }
    }

    pub fn draw(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        let search_upper = self.filter_search.trim().to_uppercase();

        // Reuse index buffer — zero String allocations during filtering!
        self.filtered_indices.clear();
        for (idx, e) in self.entries.iter().enumerate() {
            if matches_traffic_filter(
                e,
                self.show_tx,
                self.show_rx,
                self.show_0183,
                self.show_n2k,
                &search_upper,
            ) {
                self.filtered_indices.push(idx);
            }
        }

        let is_pinned = self.selected_packet_seq.is_some();
        let active_idx = if let Some(pinned_seq) = self.selected_packet_seq {
            self.entries.iter().position(|e| e.seq_id == pinned_seq)
        } else {
            self.filtered_indices.last().copied()
        };

        if !is_pinned {
            if let Some(i) = active_idx {
                if let Some(latest) = self.entries.get(i) {
                    if self.selected_packet_raw != latest.raw_line {
                        self.selected_packet_raw = latest.raw_line.clone();
                        self.selected_packet_decoded = Some(inspect_packet(&latest.raw_line));
                    }
                }
            }
        }

        let active_seq = self
            .selected_packet_seq
            .or_else(|| active_idx.and_then(|i| self.entries.get(i)).map(|e| e.seq_id));

        let mut newly_selected: Option<Option<(u64, String)>> = None;

        self.draw_decoder_panel(ui, &pal, active_seq, active_idx, is_pinned, &mut newly_selected);
        self.draw_stream_table(ui, &pal, active_seq, is_pinned, &mut newly_selected);

        if let Some(sel_change) = newly_selected {
            match sel_change {
                Some((seq, raw)) => {
                    self.selected_packet_seq = Some(seq);
                    self.selected_packet_decoded = Some(inspect_packet(&raw));
                    self.selected_packet_raw = raw;
                }
                None => {
                    self.selected_packet_seq = None;
                }
            }
        }
    }

    fn draw_decoder_panel(
        &self,
        ui: &mut Ui,
        pal: &ThemePalette,
        active_seq: Option<u64>,
        active_idx: Option<usize>,
        is_pinned: bool,
        newly_selected: &mut Option<Option<(u64, String)>>,
    ) {
        let active_entry = active_idx.and_then(|i| self.entries.get(i));

        egui::SidePanel::right("packet_decoder_split_panel")
            .resizable(true)
            .default_width(500.0)
            .width_range(260.0..=920.0)
            .show_inside(ui, |ui| {
                ui.set_clip_rect(ui.max_rect());
                egui::Frame::group(ui.style())
                    .fill(pal.card_fill)
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        Self::draw_decoder_header(ui, pal, active_seq, is_pinned, newly_selected);
                        ui.add_space(2.0);

                        if let Some(ref dec) = self.selected_packet_decoded {
                            self.draw_decoder_banner(ui, pal, active_entry, dec, is_pinned);
                            ui.add_space(2.0);
                            Self::draw_decoder_fields(ui, pal, dec);
                        } else {
                            ui.label("Click any frame in the Traffic Console on the left to pin and decode its fields.");
                        }
                    });
            });
    }

    fn draw_decoder_header(
        ui: &mut Ui,
        pal: &ThemePalette,
        active_seq: Option<u64>,
        is_pinned: bool,
        newly_selected: &mut Option<Option<(u64, String)>>,
    ) {
        ui.horizontal(|ui| {
            ui.strong("🔬 Packet Decoder");
            ui.separator();
            if let Some(seq) = active_seq {
                if is_pinned {
                    ui.label(
                        RichText::new(format!("📌 PINNED #{:05}", seq))
                            .color(pal.warning)
                            .monospace()
                            .strong(),
                    );
                    if ui.small_button("▶ Follow Live").clicked() {
                        *newly_selected = Some(None);
                    }
                } else {
                    ui.label(
                        RichText::new(format!("◎ LIVE FOLLOW #{:05}", seq))
                            .color(pal.positive)
                            .monospace()
                            .strong(),
                    );
                }
            } else {
                ui.label(
                    RichText::new("◎ No Frame Selected")
                        .color(pal.text_muted)
                        .small(),
                );
            }
        });
    }

    fn draw_decoder_banner(
        &self,
        ui: &mut Ui,
        pal: &ThemePalette,
        active_entry: Option<&TrafficLogEntry>,
        dec: &DecodedPacketInfo,
        is_pinned: bool,
    ) {
        let link_border_col = if is_pinned { pal.warning } else { pal.accent };
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(1.5, link_border_col))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    if let Some(entry) = active_entry {
                        let dir_str = match entry.direction {
                            TrafficDirection::Tx => "TX",
                            TrafficDirection::Rx => "RX",
                        };
                        ui.label(
                            RichText::new(format!(
                                "#{:05}  |  {}  |  {}  |  {}",
                                entry.seq_id, entry.timestamp, dir_str, entry.source_name
                            ))
                            .small()
                            .monospace()
                            .color(pal.text_secondary),
                        );
                        ui.separator();
                    }
                    ui.label(RichText::new(&dec.protocol).small().color(pal.accent).strong());
                    if let Some(valid) = dec.checksum_valid {
                        let (lbl, col) = if valid {
                            ("✔ CHECKSUM OK", pal.positive)
                        } else {
                            ("✖ CHECKSUM INVALID", pal.danger)
                        };
                        ui.label(RichText::new(lbl).color(col).small().strong());
                    }
                });

                ui.add(
                    egui::Label::new(
                        RichText::new(&self.selected_packet_raw)
                            .monospace()
                            .strong()
                            .color(pal.text_primary),
                    )
                    .truncate(),
                )
                .on_hover_text(&self.selected_packet_raw);

                ui.add(
                    egui::Label::new(
                        RichText::new(&dec.summary)
                            .small()
                            .color(pal.warning)
                            .strong(),
                    )
                    .truncate(),
                )
                .on_hover_text(&dec.summary);
            });
    }

    fn draw_decoder_fields(ui: &mut Ui, pal: &ThemePalette, dec: &DecodedPacketInfo) {
        ScrollArea::vertical()
            .id_salt("inspector_fields_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("decoded_fields_grid")
                    .striped(true)
                    .num_columns(2)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for (k, v) in &dec.fields {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(k).color(pal.text_secondary).strong(),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(v).monospace().color(pal.text_primary),
                                )
                                .truncate(),
                            );
                            ui.end_row();
                        }
                    });
            });
    }

    fn draw_stream_table(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        active_seq: Option<u64>,
        is_pinned: bool,
        newly_selected: &mut Option<Option<(u64, String)>>,
    ) {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.set_clip_rect(ui.max_rect());
                egui::Frame::group(ui.style())
                    .fill(pal.card_fill)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.strong("📡 Traffic Stream");
                            let pause_txt = if self.paused {
                                RichText::new("▶ Resume").color(pal.positive).strong()
                            } else {
                                RichText::new("⏸ Freeze").color(pal.warning).strong()
                            };
                            if ui.button(pause_txt).clicked() {
                                self.paused = !self.paused;
                            }
                            if ui.button("🗑 Clear").clicked() {
                                self.entries.clear();
                                self.filtered_indices.clear();
                            }
                            ui.separator();
                            ui.checkbox(&mut self.show_tx, "TX");
                            ui.checkbox(&mut self.show_rx, "RX");
                            ui.checkbox(&mut self.show_0183, "0183");
                            ui.checkbox(&mut self.show_n2k, "N2K");
                            ui.separator();
                            ui.label("🔍");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.filter_search)
                                    .hint_text("Filter (RMC, AIVDM, 129025...)")
                                    .desired_width(145.0),
                            );
                        });
                        ui.separator();

                        let text_height =
                            egui::TextStyle::Monospace.resolve(ui.style()).size + 4.0;
                        let selected_seq = self.selected_packet_seq;
                        let entries = &self.entries;
                        let indices = &self.filtered_indices;

                        TableBuilder::new(ui)
                            .striped(true)
                            .resizable(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .column(Column::initial(64.0).at_least(52.0).clip(true))
                            .column(Column::initial(78.0).at_least(60.0).clip(true))
                            .column(Column::initial(34.0).at_least(28.0).clip(true))
                            .column(Column::initial(42.0).at_least(36.0).clip(true))
                            .column(Column::initial(110.0).at_least(60.0).clip(true))
                            .column(Column::remainder().clip(true))
                            .stick_to_bottom(!self.paused && !is_pinned)
                            .header(18.0, |mut header| {
                                for title in [
                                    "#Seq",
                                    "Time",
                                    "Dir",
                                    "Proto",
                                    "Source / Port",
                                    "Raw Frame (Click to Pin in Decoder)",
                                ] {
                                    header.col(|ui| {
                                        ui.strong(title);
                                    });
                                }
                            })
                            .body(|body| {
                                body.rows(text_height, indices.len(), |mut row| {
                                    let entry = &entries[indices[row.index()]];
                                    let is_active = active_seq == Some(entry.seq_id);
                                    row.set_selected(is_active);
                                    Self::draw_table_row(
                                        &mut row,
                                        entry,
                                        pal,
                                        is_active,
                                        is_pinned,
                                        selected_seq,
                                        newly_selected,
                                    );
                                });
                            });
                    });
            });
    }

    fn draw_table_row(
        row: &mut egui_extras::TableRow<'_, '_>,
        entry: &TrafficLogEntry,
        pal: &ThemePalette,
        is_active: bool,
        is_pinned: bool,
        selected_seq: Option<u64>,
        newly_selected: &mut Option<Option<(u64, String)>>,
    ) {
        let mut toggle_select = || {
            if selected_seq == Some(entry.seq_id) {
                *newly_selected = Some(None);
            } else {
                *newly_selected = Some(Some((entry.seq_id, entry.raw_line.clone())));
            }
        };

        row.col(|ui| {
            let (seq_txt, seq_col) = if is_active {
                if is_pinned {
                    (format!("📌#{:04}", entry.seq_id % 10000), pal.warning)
                } else {
                    (format!("▶ #{:04}", entry.seq_id % 10000), pal.accent)
                }
            } else {
                (format!("  #{:04}", entry.seq_id % 10000), pal.text_muted)
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(seq_txt).monospace().color(seq_col).strong())
                        .frame(false)
                        .truncate(),
                )
                .clicked()
            {
                toggle_select();
            }
        });
        row.col(|ui| {
            ui.add(egui::Label::new(RichText::new(&entry.timestamp).monospace()).truncate());
        });
        row.col(|ui| {
            let (txt, col) = match entry.direction {
                TrafficDirection::Tx => ("TX", pal.accent),
                TrafficDirection::Rx => ("RX", pal.positive),
            };
            ui.add(
                egui::Label::new(RichText::new(txt).color(col).monospace().strong()).truncate(),
            );
        });
        row.col(|ui| {
            let (txt, col) = if entry.is_nmea2000 {
                ("N2K", pal.warning)
            } else {
                ("0183", pal.nmea0183_teal)
            };
            ui.add(
                egui::Label::new(RichText::new(txt).color(col).monospace().strong()).truncate(),
            );
        });
        row.col(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(&entry.source_name)
                        .small()
                        .color(pal.text_secondary),
                )
                .truncate(),
            );
        });
        row.col(|ui| {
            let line_col = if entry.is_nmea2000 {
                pal.warning
            } else if entry.raw_line.starts_with('!') {
                pal.ais_cyan
            } else {
                pal.text_primary
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(&entry.raw_line).monospace().color(line_col))
                        .selected(is_active)
                        .frame(is_active)
                        .truncate(),
                )
                .clicked()
            {
                toggle_select();
            }
        });
    }
}

pub fn matches_traffic_filter(
    e: &TrafficLogEntry,
    show_tx: bool,
    show_rx: bool,
    show_0183: bool,
    show_n2k: bool,
    search_upper: &str,
) -> bool {
    if e.direction == TrafficDirection::Tx && !show_tx {
        return false;
    }
    if e.direction == TrafficDirection::Rx && !show_rx {
        return false;
    }
    if e.is_nmea2000 && !show_n2k {
        return false;
    }
    if !e.is_nmea2000 && !show_0183 {
        return false;
    }
    if !search_upper.is_empty()
        && !e.raw_line.to_ascii_uppercase().contains(search_upper)
        && !e.source_name.to_ascii_uppercase().contains(search_upper)
    {
        return false;
    }
    true
}
