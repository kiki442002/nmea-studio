use chrono::Local;
use egui::{RichText, Ui, Vec2};
use rand::Rng;
use std::fs;
use std::time::{Duration, Instant};

use crate::model::StudioProject;
use crate::model::ais::{AisClass, NavStatus, TargetVessel};
use crate::model::instruments::{Instrument, InstrumentTemplate, ProtocolMode};
use crate::protocols::iec61162_450;
use crate::protocols::is_nmea2000_line;
use crate::protocols::nmea0183::{
    encode_ais_position_report, encode_ais_static_report, encode_arpa_ttm, generate_sentence,
};
use crate::protocols::nmea2000::{encode_ais_n2k_position, generate_pgn_frames};
use crate::recorder::LogRecorderPlayer;
use crate::transport::{
    IecMulticastGroup, PortConfig, PortKind, TrafficDirection, TrafficLogEntry, TransportManager,
};
use crate::ui::branding::draw_app_logo_badge;
use crate::ui::file_dialog::{FileDialogAction, FileDialogMode, ProjectFileDialog};
use crate::ui::plotter::PlotterState;
use crate::ui::port_selector::DevicePortSelector;
use crate::ui::tabs::custom_builder::CustomBuilderState;
use crate::ui::theme::{ThemePalette, apply_ui_density, configure_studio_theme};
use crate::ui::traffic_monitor::TrafficMonitor;

type PendingTx = (String, bool, Vec<String>, bool, String, Option<String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    HelmAndSensors,
    ChartAndRadar,
    InstrumentsAndPgns,
    PortsAndNetwork,
    AisAndArpa,
    LogRecorderPlayer,
    CustomBuilder,
}

impl WorkspaceTab {
    pub const ALL: [(WorkspaceTab, &'static str); 7] = [
        (Self::HelmAndSensors, "☸ Helm & Sensors"),
        (Self::ChartAndRadar, "🗺 Chart & Radar"),
        (Self::InstrumentsAndPgns, "📡 Instruments"),
        (Self::PortsAndNetwork, "🔌 Ports"),
        (Self::AisAndArpa, "🚢 AIS & ARPA"),
        (Self::LogRecorderPlayer, "⏺ Recorder & Player"),
        (Self::CustomBuilder, "🔬 Custom Studio"),
    ];
}

pub struct NmeaStudioApp {
    pub project: StudioProject,
    pub project_file_path: String,
    pub project_status_msg: String,
    pub selected_preset_idx: usize,
    pub file_dialog: ProjectFileDialog,

    pub sim_running: bool,
    last_frame_instant: Instant,

    pub active_tab: WorkspaceTab,
    pub selected_instrument_idx: usize,
    pub selected_port_idx: usize,
    pub selected_ais_idx: usize,

    // Touch / Responsive layout state
    pub touch_mode: bool,
    applied_touch_mode: Option<bool>,
    pub show_left_explorer: bool,
    pub show_traffic_dock: bool,

    pub plotter: PlotterState,
    pub transport: TransportManager,
    pub recorder: LogRecorderPlayer,
    pub custom_builder: CustomBuilderState,
    pub traffic_monitor: TrafficMonitor,
}

impl Default for NmeaStudioApp {
    fn default() -> Self {
        let project = StudioProject::default();
        let mut transport = TransportManager::default();
        transport.sync_ports(&project.ports);

        Self {
            project,
            project_file_path: "nmea_studio_preset.json".to_string(),
            project_status_msg: "Empty project ready".to_string(),
            selected_preset_idx: 0,
            file_dialog: ProjectFileDialog::default(),
            sim_running: true,
            last_frame_instant: Instant::now(),
            active_tab: WorkspaceTab::HelmAndSensors,
            selected_instrument_idx: 0,
            selected_port_idx: 0,
            selected_ais_idx: 0,
            touch_mode: false,
            applied_touch_mode: None,
            show_left_explorer: true,
            show_traffic_dock: true,
            plotter: PlotterState::default(),
            transport,
            recorder: LogRecorderPlayer::default(),
            custom_builder: CustomBuilderState::default(),
            traffic_monitor: TrafficMonitor::default(),
        }
    }
}

impl NmeaStudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_studio_theme(&cc.egui_ctx);
        Self::default()
    }

    pub fn save_project_to_path(&mut self, path: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.project)
            .map_err(|e| format!("Serialize error: {}", e))?;
        fs::write(path, json).map_err(|e| format!("Save error: {}", e))?;
        self.project_file_path = path.to_string();
        self.project_status_msg = format!("Saved preset to {}", path);
        Ok(())
    }

    pub fn load_project_from_path(&mut self, path: &str) -> Result<(), String> {
        let data = fs::read_to_string(path).map_err(|e| format!("Read error: {}", e))?;
        let proj: StudioProject =
            serde_json::from_str(&data).map_err(|e| format!("Parse error: {}", e))?;
        self.project = proj;
        self.transport.sync_ports(&self.project.ports);
        self.project_file_path = path.to_string();
        self.project_status_msg = format!("Loaded preset from {}", path);
        Ok(())
    }

    pub fn add_instrument_from_template(&mut self, template: InstrumentTemplate) {
        let prefix = template.id_prefix();
        let mut instance_num = 1usize;
        while self.project.instruments.iter().any(|existing| {
            existing.id == format!("{}-{}", prefix, instance_num)
                || (instance_num == 1 && existing.id == prefix)
                || (existing.name.ends_with(&format!("#{}", instance_num))
                    && existing.id.starts_with(prefix))
        }) {
            instance_num += 1;
        }

        let mut inst = Instrument::from_template(template, instance_num);
        let existing_sfis: Vec<String> = self
            .project
            .instruments
            .iter()
            .map(|i| i.resolved_iec450_sfi())
            .chain(std::iter::once(
                self.project.ais_config.iec_61162_450_sfi.clone(),
            ))
            .collect();
        inst.iec_61162_450_sfi = iec61162_450::next_available_sfi(
            &inst.talker_id,
            existing_sfis.iter().map(|s| s.as_str()),
        );

        self.project_status_msg = format!("Added {} (SFI: {})", inst.name, inst.iec_61162_450_sfi);
        self.project.instruments.push(inst);
        self.selected_instrument_idx = self.project.instruments.len() - 1;
        self.active_tab = WorkspaceTab::InstrumentsAndPgns;
    }

    pub fn add_ais_or_arpa_device(&mut self, arpa_only: bool) {
        self.project.ais_config.enabled = true;
        if !arpa_only {
            self.project.ais_config.emit_own_ship_vdo = true;
            self.project.ais_config.emit_nmea0183_vdm = true;
        }
        self.spawn_random_ais_target();
        if let Some(last) = self.project.ais_targets.last_mut() {
            if arpa_only {
                last.ais_class = AisClass::ArpaOnly;
                last.emit_arpa_ttm = true;
                last.name = format!("RADAR TARGET {:02}", last.id);
                self.project_status_msg = format!("Added ARPA Radar Target ({})", last.name);
            } else {
                self.project_status_msg = format!("Added AIS Target ({})", last.name);
            }
        }
        self.selected_ais_idx = self.project.ais_targets.len().saturating_sub(1);
        self.active_tab = WorkspaceTab::AisAndArpa;
    }

    pub fn create_port_config_of_kind(
        ports_len: usize,
        kind: PortKind,
        prefix: Option<&str>,
    ) -> PortConfig {
        DevicePortSelector::create_port_of_kind(ports_len, kind, prefix)
    }

    pub fn assign_device_to_iec450_port(
        device_name: &str,
        talker_id: Option<&str>,
        target_ports: &mut Vec<String>,
        ports: &mut Vec<PortConfig>,
    ) -> IecMulticastGroup {
        DevicePortSelector::assign_device_to_iec450(device_name, talker_id, target_ports, ports)
    }

    pub fn auto_route_all_devices_to_iec450(&mut self) {
        for inst in &mut self.project.instruments {
            Self::assign_device_to_iec450_port(
                &inst.name,
                Some(&inst.talker_id),
                &mut inst.target_ports,
                &mut self.project.ports,
            );
        }
        if self.project.ais_config.enabled || !self.project.ais_targets.is_empty() {
            Self::assign_device_to_iec450_port(
                "AIS / ARPA",
                Some("AI"),
                &mut self.project.ais_config.target_ports,
                &mut self.project.ports,
            );
        }
        self.transport.sync_ports(&self.project.ports);
        self.project_status_msg =
            "All configured sensors routed to standard IEC 61162-450 UDP Multicast groups"
                .to_string();
    }

    pub fn add_port_of_kind(&mut self, kind: PortKind) {
        let mut p = Self::create_port_config_of_kind(self.project.ports.len(), kind, None);
        p.enabled = false;
        self.project_status_msg = format!("Added {}", p.name);
        self.project.ports.push(p);
        self.transport.sync_ports(&self.project.ports);
        self.selected_port_idx = self.project.ports.len() - 1;
        self.active_tab = WorkspaceTab::PortsAndNetwork;
    }

    pub fn spawn_random_ais_target(&mut self) {
        let mut rng = rand::thread_rng();
        let next_id = self.project.ais_targets.len() as u32 + 1;
        let d_lat = rng.gen_range(-0.035..0.035);
        let d_lon = rng.gen_range(-0.045..0.045);
        let cog = rng.gen_range(0.0..360.0f64).round();
        let sog = (rng.gen_range(4.0..19.0f64) * 10.0).round() / 10.0;
        let mmsi = rng.gen_range(227_000_000..250_999_999);

        self.project.ais_targets.push(TargetVessel {
            id: next_id,
            enabled: true,
            ais_class: if next_id % 2 == 0 {
                AisClass::ClassB
            } else {
                AisClass::ClassA
            },
            mmsi,
            imo: 9_000_000 + next_id * 137,
            name: format!("VESSEL {:02}", next_id),
            callsign: format!("FV{:03}", next_id),
            destination: "BREST".to_string(),
            ship_type: 70,
            nav_status: NavStatus::UnderWayUsingEngine,
            latitude: self.project.vessel.latitude + d_lat,
            longitude: self.project.vessel.longitude + d_lon,
            sog_knots: sog,
            cog_deg: cog,
            heading_deg: cog,
            rot_deg_per_min: 0.0,
            length_m: 95,
            beam_m: 16,
            draught_m: 5.5,
            report_interval_sec: 3.0,
            emit_arpa_ttm: true,
            time_since_dynamic_sec: 0.0,
            time_since_static_sec: 0.0,
            track_history: Vec::new(),
        });
    }

    pub fn dispatch_generated_line(
        &mut self,
        source_name: &str,
        is_nmea2000: bool,
        target_ports: &[String],
        omit_crlf: bool,
        line: String,
    ) {
        self.dispatch_generated_line_with_sfi(
            source_name,
            is_nmea2000,
            target_ports,
            omit_crlf,
            line,
            None,
        );
    }

    pub fn dispatch_generated_line_with_sfi(
        &mut self,
        source_name: &str,
        is_nmea2000: bool,
        target_ports: &[String],
        omit_crlf: bool,
        line: String,
        source_sfi: Option<&str>,
    ) {
        let timestamp = Local::now().format("%H:%M:%S%.3f").to_string();
        let mut routed_port_names = Vec::new();
        let mut routed_iec450_cfg: Option<(String, bool)> = None;
        let mut all_routed_iec450 = true;

        for p in &self.project.ports {
            if !p.should_route(is_nmea2000, target_ports) {
                continue;
            }
            self.transport
                .send_line_with_sfi(&p.id, &line, omit_crlf, source_sfi);
            routed_port_names.push(p.name.clone());
            if p.uses_iec_61162_450() {
                if routed_iec450_cfg.is_none() {
                    let eff_sfi =
                        iec61162_450::effective_port_sfi(&p.iec_61162_450_source_id, source_sfi);
                    routed_iec450_cfg =
                        Some((eff_sfi.to_string(), p.iec_61162_450_include_timestamp));
                }
            } else {
                all_routed_iec450 = false;
            }
        }

        self.recorder.record_line(&line, true);

        let display_line = if all_routed_iec450 {
            if let Some((ref sfi, include_ts)) = routed_iec450_cfg {
                iec61162_450::encode_display(&line, sfi, include_ts)
            } else {
                line
            }
        } else {
            line
        };

        let port_label = match routed_port_names.len() {
            0 => "Internal Bus".to_string(),
            1 => routed_port_names.remove(0),
            n => format!("{} Ports", n),
        };

        self.traffic_monitor.next_seq_id += 1;
        let entry = TrafficLogEntry {
            seq_id: self.traffic_monitor.next_seq_id,
            timestamp,
            port_id: "tx".to_string(),
            port_name: port_label,
            source_name: source_name.to_string(),
            direction: TrafficDirection::Tx,
            is_nmea2000,
            raw_line: display_line,
        };
        self.traffic_monitor.push_entry(entry);
    }

    pub fn step_simulation(&mut self, dt_raw_sec: f64) {
        let dt = (dt_raw_sec * self.project.sim_speed_multiplier).clamp(0.0, 2.0);
        let ap_bearing = self.project.route.step_navigation(
            self.project.vessel.latitude,
            self.project.vessel.longitude,
            self.project.vessel.sog_knots,
            self.project.vessel.cog_deg,
        );
        self.project.vessel.step(dt, ap_bearing);

        let mut pending_out = Vec::new();
        self.step_instruments(dt_raw_sec, &mut pending_out);
        self.step_ais_targets(dt, dt_raw_sec, &mut pending_out);
        self.step_custom_builder(dt_raw_sec, &mut pending_out);

        for (src, is_n2k, ports, omit_crlf, line, sfi) in pending_out {
            self.dispatch_generated_line_with_sfi(
                &src,
                is_n2k,
                &ports,
                omit_crlf,
                line,
                sfi.as_deref(),
            );
        }
    }

    fn step_instruments(&mut self, dt_raw_sec: f64, pending_out: &mut Vec<PendingTx>) {
        for inst in &mut self.project.instruments {
            if !inst.enabled {
                continue;
            }
            let inst_sfi = Some(inst.resolved_iec450_sfi());
            let emit_0183 = matches!(
                inst.protocol_mode,
                ProtocolMode::Nmea0183Only | ProtocolMode::Dual0183And2000
            );
            let emit_2000 = matches!(
                inst.protocol_mode,
                ProtocolMode::Nmea2000Only | ProtocolMode::Dual0183And2000
            );

            if emit_0183 {
                for sched in &mut inst.sentences_0183 {
                    if !sched.enabled {
                        continue;
                    }
                    sched.elapsed_sec += dt_raw_sec;
                    if sched.elapsed_sec >= sched.interval_sec.max(0.05) {
                        sched.elapsed_sec = 0.0;
                        let lines = generate_sentence(
                            &inst.talker_id,
                            sched.kind,
                            &self.project.vessel,
                            &self.project.route,
                            &inst.error_injection,
                        );
                        for l in lines {
                            pending_out.push((
                                inst.name.clone(),
                                false,
                                inst.target_ports.clone(),
                                inst.error_injection.omit_crlf,
                                l,
                                inst_sfi.clone(),
                            ));
                        }
                    }
                }
            }

            if emit_2000 {
                let mut due_pgns = Vec::new();
                for psched in &mut inst.pgns_2000 {
                    if !psched.enabled {
                        continue;
                    }
                    psched.elapsed_sec += dt_raw_sec;
                    if psched.elapsed_sec >= psched.interval_sec.max(0.05) {
                        psched.elapsed_sec = 0.0;
                        due_pgns.push(psched.kind);
                    }
                }
                for pkind in due_pgns {
                    let sid = inst.next_sid();
                    let fseq = inst.next_fast_seq();
                    let frames = generate_pgn_frames(
                        pkind,
                        sid,
                        fseq,
                        inst.n2k_source_addr,
                        inst.n2k_wire_format,
                        &self.project.vessel,
                        &self.project.route,
                        &inst.error_injection,
                    );
                    for f in frames {
                        pending_out.push((
                            inst.name.clone(),
                            true,
                            inst.target_ports.clone(),
                            inst.error_injection.omit_crlf,
                            f,
                            inst_sfi.clone(),
                        ));
                    }
                }
            }
        }
    }

    fn step_ais_targets(&mut self, dt: f64, dt_raw_sec: f64, pending_out: &mut Vec<PendingTx>) {
        if !self.project.ais_config.enabled {
            return;
        }
        let ais_ports = self.project.ais_config.target_ports.clone();
        let ais_sfi = Some(self.project.ais_config.iec_61162_450_sfi.clone());

        if self.project.ais_config.emit_own_ship_vdo {
            self.project.ais_config.vdo_elapsed_sec += dt_raw_sec;
            if self.project.ais_config.vdo_elapsed_sec
                >= self.project.ais_config.vdo_interval_sec.max(0.5)
            {
                self.project.ais_config.vdo_elapsed_sec = 0.0;
                let v = &self.project.vessel;
                let vdo = encode_ais_position_report(
                    true,
                    v.mmsi,
                    0,
                    v.rot_deg_per_min,
                    v.sog_knots,
                    v.latitude,
                    v.longitude,
                    v.cog_deg,
                    v.heading_true_deg,
                    false,
                );
                pending_out.push((
                    "Own Ship AIS (!AIVDO)".to_string(),
                    false,
                    ais_ports.clone(),
                    false,
                    vdo,
                    ais_sfi.clone(),
                ));
            }
        }

        for tgt in &mut self.project.ais_targets {
            if !tgt.enabled {
                continue;
            }
            tgt.step(dt);
            if tgt.time_since_dynamic_sec >= tgt.report_interval_sec.max(0.5) {
                tgt.time_since_dynamic_sec = 0.0;
                if self.project.ais_config.emit_nmea0183_vdm && tgt.ais_class != AisClass::ArpaOnly {
                    let vdm = encode_ais_position_report(
                        false,
                        tgt.mmsi,
                        tgt.nav_status.code(),
                        tgt.rot_deg_per_min,
                        tgt.sog_knots,
                        tgt.latitude,
                        tgt.longitude,
                        tgt.cog_deg,
                        tgt.heading_deg,
                        tgt.ais_class == AisClass::ClassB,
                    );
                    pending_out.push((
                        format!("AIS: {}", tgt.name),
                        false,
                        ais_ports.clone(),
                        false,
                        vdm,
                        ais_sfi.clone(),
                    ));
                }
                if tgt.emit_arpa_ttm || tgt.ais_class == AisClass::ArpaOnly {
                    let ttm = encode_arpa_ttm(tgt, &self.project.vessel);
                    pending_out.push((
                        format!("ARPA: {}", tgt.name),
                        false,
                        ais_ports.clone(),
                        false,
                        ttm,
                        ais_sfi.clone(),
                    ));
                }
                if self.project.ais_config.emit_nmea2000_pgns && tgt.ais_class != AisClass::ArpaOnly
                {
                    self.project.ais_config.fast_seq =
                        (self.project.ais_config.fast_seq + 1) & 0x07;
                    let frames = encode_ais_n2k_position(
                        tgt,
                        self.project.ais_config.n2k_source_addr,
                        self.project.ais_config.fast_seq,
                        self.project.ais_config.n2k_wire_format,
                    );
                    for f in frames {
                        pending_out.push((
                            format!("AIS N2K: {}", tgt.name),
                            true,
                            ais_ports.clone(),
                            false,
                            f,
                            ais_sfi.clone(),
                        ));
                    }
                }
            }

            if tgt.time_since_static_sec >= 15.0 {
                tgt.time_since_static_sec = 0.0;
                if self.project.ais_config.emit_nmea0183_vdm {
                    for s in encode_ais_static_report(tgt) {
                        pending_out.push((
                            format!("AIS Static: {}", tgt.name),
                            false,
                            ais_ports.clone(),
                            false,
                            s,
                            ais_sfi.clone(),
                        ));
                    }
                }
            }
        }
    }

    fn step_custom_builder(&mut self, dt_raw_sec: f64, pending_out: &mut Vec<PendingTx>) {
        if self.custom_builder.nmea0183_periodic {
            self.custom_builder.nmea0183_elapsed += dt_raw_sec;
            if self.custom_builder.nmea0183_elapsed
                >= self.custom_builder.nmea0183_interval_sec.max(0.1)
            {
                self.custom_builder.nmea0183_elapsed = 0.0;
                let line = self.custom_builder.build_nmea0183_sentence();
                pending_out.push(("Custom 0183".to_string(), false, Vec::new(), false, line, None));
            }
        }
        if self.custom_builder.n2k_periodic {
            self.custom_builder.n2k_elapsed += dt_raw_sec;
            if self.custom_builder.n2k_elapsed >= self.custom_builder.n2k_interval_sec.max(0.1) {
                self.custom_builder.n2k_elapsed = 0.0;
                for f in self.custom_builder.build_n2k_frames() {
                    pending_out.push(("Custom N2K".to_string(), true, Vec::new(), false, f, None));
                }
            }
        }
    }

    fn draw_top_ribbon(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_ribbon").show(ctx, |ui| {
            let pal = ThemePalette::from_ui(ui);
            let is_touch = self.touch_mode;
            ui.add_space(3.0);
            if is_touch {
                ui.horizontal_wrapped(|ui| self.draw_top_ribbon_contents(ui, &pal));
            } else {
                ui.horizontal(|ui| self.draw_top_ribbon_contents(ui, &pal));
            }
            ui.add_space(2.0);
        });
    }

    fn draw_top_ribbon_contents(&mut self, ui: &mut Ui, pal: &ThemePalette) {
        draw_app_logo_badge(ui, if self.touch_mode { 28.0 } else { 22.0 });
        ui.heading(RichText::new("NMEA Studio").color(pal.accent).strong());
        ui.separator();

        let run_btn_text = if self.sim_running {
            RichText::new("⏸ Pause").color(pal.warning).strong()
        } else {
            RichText::new("▶ Start").color(pal.positive).strong()
        };
        if ui.button(run_btn_text).clicked() {
            self.sim_running = !self.sim_running;
        }
        if ui.button("+1s").clicked() {
            self.step_simulation(1.0);
        }

        ui.label("Speed:");
        if self.touch_mode {
            if ui.button("-").clicked() {
                self.project.sim_speed_multiplier =
                    (self.project.sim_speed_multiplier * 0.5).clamp(0.25, 20.0);
            }
            ui.strong(format!("{:.2}x", self.project.sim_speed_multiplier));
            if ui.button("+").clicked() {
                self.project.sim_speed_multiplier =
                    (self.project.sim_speed_multiplier * 2.0).clamp(0.25, 20.0);
            }
        } else {
            ui.add(
                egui::DragValue::new(&mut self.project.sim_speed_multiplier)
                    .speed(0.1)
                    .range(0.25..=20.0)
                    .suffix("x"),
            );
        }
        ui.checkbox(&mut self.project.vessel.fluctuation.enabled, "Waves");

        ui.separator();
        let touch_lbl = if self.touch_mode {
            RichText::new("✋ Touch ON").color(pal.positive).strong()
        } else {
            RichText::new("✋ Touch").strong()
        };
        if ui
            .selectable_label(self.touch_mode, touch_lbl)
            .on_hover_text(
                "Toggle Touch Mode (larger 42px+ controls, Touch Bridge Pad & pinch-zoom)",
            )
            .clicked()
        {
            self.touch_mode = !self.touch_mode;
            self.project_status_msg = if self.touch_mode {
                "Touch Mode enabled".to_string()
            } else {
                "Desktop Mode enabled".to_string()
            };
        }
        if ui
            .selectable_label(self.show_left_explorer, "📌 Explorer")
            .on_hover_text("Show or hide the left Object Explorer sidebar")
            .clicked()
        {
            self.show_left_explorer = !self.show_left_explorer;
        }
        if ui
            .selectable_label(self.show_traffic_dock, "📄 Monitor")
            .on_hover_text("Show or hide the bottom Traffic Monitor & Packet Inspector")
            .clicked()
        {
            self.show_traffic_dock = !self.show_traffic_dock;
        }

        ui.separator();
        ui.label("Preset:");
        egui::ComboBox::from_id_salt("preset_selector")
            .width(if self.touch_mode { 200.0 } else { 185.0 })
            .selected_text(StudioProject::preset_names()[self.selected_preset_idx])
            .show_ui(ui, |ui| {
                for (idx, name) in StudioProject::preset_names().iter().enumerate() {
                    if ui
                        .selectable_value(&mut self.selected_preset_idx, idx, *name)
                        .clicked()
                    {
                        self.project = StudioProject::load_preset(idx);
                        self.transport.sync_ports(&self.project.ports);
                        self.project_status_msg = format!("Loaded preset: {}", name);
                    }
                }
            });

        if ui.button("💾 Save...").clicked() {
            self.file_dialog.open_save(&self.project_file_path);
        }
        if ui.button("📂 Load...").clicked() {
            self.file_dialog.open_load(&self.project_file_path);
        }

        if !self.touch_mode {
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new(&self.project_status_msg)
                        .small()
                        .strong()
                        .color(pal.text_secondary),
                )
                .truncate(),
            );
        }
    }

    fn handle_file_dialog(&mut self, ctx: &egui::Context) {
        let action = self.file_dialog.draw(ctx, &mut self.project.project_name);
        match action {
            FileDialogAction::None => {}
            FileDialogAction::Save(path) => match self.save_project_to_path(&path) {
                Ok(()) => self.file_dialog.mode = FileDialogMode::Closed,
                Err(e) => self.file_dialog.error_message = e,
            },
            FileDialogAction::Load(path) => match self.load_project_from_path(&path) {
                Ok(()) => self.file_dialog.mode = FileDialogMode::Closed,
                Err(e) => self.file_dialog.error_message = e,
            },
        }
    }

    /// Adaptive repaint interval so Raspberry Pi Zero uses minimal CPU when idle or paused.
    fn next_repaint_interval(&self) -> Option<Duration> {
        let has_active_sim = self.sim_running
            && (!self.project.instruments.is_empty()
                || self.project.ais_config.enabled
                || self.custom_builder.nmea0183_periodic
                || self.custom_builder.n2k_periodic
                || self.project.vessel.sog_knots > 0.0
                || self.project.vessel.fluctuation.enabled);
        if has_active_sim || self.recorder.is_playing {
            // 20 FPS is smooth for marine telemetry while halving CPU load on Raspberry Pi Zero
            Some(Duration::from_millis(50))
        } else if self.transport.has_active_rx_ports() {
            Some(Duration::from_millis(120))
        } else {
            None
        }
    }
}

impl eframe::App for NmeaStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.applied_touch_mode != Some(self.touch_mode) {
            apply_ui_density(ctx, self.touch_mode);
            self.applied_touch_mode = Some(self.touch_mode);
        }

        let now = Instant::now();
        let dt_raw = now
            .duration_since(self.last_frame_instant)
            .as_secs_f64()
            .min(0.25);
        self.last_frame_instant = now;

        // 1. Poll incoming RX packets from async transport workers
        let rx_entries = self
            .transport
            .poll_events(&mut self.traffic_monitor.next_seq_id);
        for rx in rx_entries {
            self.recorder.record_line(&rx.raw_line, false);
            self.traffic_monitor.push_rx_entry(rx);
        }

        // 2. Step Log Player if playing
        for pline in self.recorder.update(dt_raw) {
            let is_n2k = is_nmea2000_line(&pline);
            self.dispatch_generated_line("Log Player", is_n2k, &[], false, pline);
        }

        // 3. Step live simulation if running
        if self.sim_running {
            self.step_simulation(dt_raw);
        }

        // Adaptive repaint rate (saves CPU/battery on Raspberry Pi Zero when idle)
        if let Some(delay) = self.next_repaint_interval() {
            ctx.request_repaint_after(delay);
        }

        self.draw_top_ribbon(ctx);
        self.handle_file_dialog(ctx);

        if self.show_traffic_dock {
            egui::TopBottomPanel::bottom("bottom_traffic_dock")
                .resizable(true)
                .default_height(if self.touch_mode { 220.0 } else { 240.0 })
                .min_height(110.0)
                .max_height(550.0)
                .show(ctx, |ui| self.traffic_monitor.draw(ui));
        }

        if self.show_left_explorer {
            egui::SidePanel::left("left_explorer_dock")
                .resizable(true)
                .default_width(if self.touch_mode { 290.0 } else { 255.0 })
                .min_width(160.0)
                .max_width(480.0)
                .show(ctx, |ui| self.draw_left_explorer(ui));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in WorkspaceTab::ALL {
                    if self.touch_mode {
                        let btn = egui::Button::new(RichText::new(label).strong())
                            .selected(self.active_tab == tab)
                            .min_size(Vec2::new(110.0, 42.0));
                        if ui.add(btn).clicked() {
                            self.active_tab = tab;
                        }
                    } else {
                        ui.selectable_value(&mut self.active_tab, tab, label);
                    }
                }
            });
            ui.separator();

            match self.active_tab {
                WorkspaceTab::HelmAndSensors => self.draw_helm_and_sensors_tab(ui),
                WorkspaceTab::ChartAndRadar => self.draw_chart_and_radar_tab(ui),
                WorkspaceTab::InstrumentsAndPgns => self.draw_instruments_tab(ui),
                WorkspaceTab::PortsAndNetwork => self.draw_ports_tab(ui),
                WorkspaceTab::AisAndArpa => self.draw_ais_tab(ui),
                WorkspaceTab::LogRecorderPlayer => self.draw_recorder_tab(ui),
                WorkspaceTab::CustomBuilder => self.draw_custom_builder_tab(ui),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::instruments::ErrorInjectionConfig;
    use crate::model::vessel::SteeringMode;
    use crate::protocols::inspect_packet;
    use crate::protocols::nmea0183::wrap_sentence;
    use crate::ui::branding::{encode_app_logo_ico, encode_rgba_to_png, generate_app_logo_rgba};
    use crate::ui::tabs::custom_builder::parse_hex_bytes;
    use crate::ui::traffic_monitor::matches_traffic_filter;
    use std::path::PathBuf;

    #[test]
    fn test_parse_hex_bytes_and_matches_traffic_filter() {
        assert_eq!(parse_hex_bytes("AA BB 01"), vec![0xAA, 0xBB, 0x01]);

        let tx_0183 = TrafficLogEntry {
            seq_id: 1,
            timestamp: "12:00:00.000".into(),
            port_id: "p1".into(),
            port_name: "UDP".into(),
            source_name: "GNSS".into(),
            direction: TrafficDirection::Tx,
            is_nmea2000: false,
            raw_line: "$GPRMC,123519,A*00".into(),
        };

        assert!(matches_traffic_filter(&tx_0183, true, true, true, true, ""));
        assert!(!matches_traffic_filter(&tx_0183, false, true, true, true, ""));
        assert!(!matches_traffic_filter(&tx_0183, true, true, false, true, ""));
        assert!(matches_traffic_filter(&tx_0183, true, true, true, true, "RMC"));
        assert!(!matches_traffic_filter(&tx_0183, true, true, true, true, "129025"));
    }

    #[test]
    fn test_app_step_simulation_and_dispatch_and_ais_spawn() {
        let mut app = NmeaStudioApp::default();
        assert!(app.project.instruments.is_empty());
        assert!(app.project.ports.is_empty());
        assert!(app.project.ais_targets.is_empty());
        assert!(app.project.route.waypoints.is_empty());

        app.add_instrument_from_template(InstrumentTemplate::GpsGnss);
        app.add_instrument_from_template(InstrumentTemplate::GyroCompass);
        app.add_instrument_from_template(InstrumentTemplate::WindWeather);
        assert_eq!(app.project.instruments.len(), 3);
        for inst in &app.project.instruments {
            assert_eq!(inst.protocol_mode, ProtocolMode::Nmea0183Only);
        }
        app.add_ais_or_arpa_device(false);
        app.add_ais_or_arpa_device(true);
        assert!(app.project.ais_config.enabled);
        assert!(!app.project.ais_config.emit_nmea2000_pgns);
        assert_eq!(app.project.ais_targets.len(), 2);

        let p_ser = NmeaStudioApp::create_port_config_of_kind(0, PortKind::Serial, Some("GPS"));
        assert_eq!(p_ser.kind, PortKind::Serial);
        assert_eq!(p_ser.baud_rate, 4800);
        let p_uni =
            NmeaStudioApp::create_port_config_of_kind(1, PortKind::UdpUnicast, Some("Gyro"));
        assert_eq!(p_uni.kind, PortKind::UdpUnicast);
        let p_mcast =
            NmeaStudioApp::create_port_config_of_kind(2, PortKind::UdpMulticast, Some("AIS"));
        assert_eq!(p_mcast.kind, PortKind::UdpMulticast);

        app.add_port_of_kind(PortKind::UdpUnicast);
        app.add_port_of_kind(PortKind::UdpMulticast);
        assert_eq!(app.project.ports.len(), 2);
        let first_port_id = app.project.ports[0].id.clone();
        app.project.instruments[0].target_ports = vec![first_port_id.clone()];
        assert_eq!(app.project.instruments[0].target_ports, vec![first_port_id]);

        app.project = StudioProject::load_preset(1);
        for p in &mut app.project.ports {
            p.enabled = false;
        }
        app.transport.sync_ports(&app.project.ports);

        let initial_ais_count = app.project.ais_targets.len();
        app.spawn_random_ais_target();
        assert_eq!(app.project.ais_targets.len(), initial_ais_count + 1);

        app.custom_builder.nmea0183_periodic = true;
        app.custom_builder.n2k_periodic = true;

        app.step_simulation(2.0);
        assert!(!app.traffic_monitor.entries.is_empty());
        assert!(app.traffic_monitor.entries.iter().any(|e| !e.is_nmea2000));
        assert!(app.traffic_monitor.entries.iter().any(|e| e.is_nmea2000));
        assert!(app.traffic_monitor.selected_packet_decoded.is_some());
    }

    #[test]
    fn test_project_file_dialog_and_save_load_roundtrip() {
        let mut app = NmeaStudioApp::default();
        app.project.project_name = "Custom User Preset".to_string();
        app.project.vessel.vessel_name = "OCEAN EXPLORER".to_string();
        app.project.instruments.push(Instrument::new_custom(1));

        let tmp_file = std::env::temp_dir().join("unit_test_preset_no_ext");
        let tmp_dir = tmp_file.parent().unwrap().to_string_lossy().to_string();
        let expected_json = tmp_file
            .with_extension("json")
            .to_string_lossy()
            .to_string();

        let mut dlg = ProjectFileDialog::default();
        dlg.open_save(&tmp_file.to_string_lossy());
        assert_eq!(dlg.mode, FileDialogMode::SaveProject);
        assert_eq!(dlg.current_dir, tmp_dir);
        assert_eq!(dlg.resolved_file_path(), expected_json);

        let save_path = dlg.resolved_file_path();
        app.save_project_to_path(&save_path).unwrap();

        dlg.open_load(&save_path);
        assert_eq!(dlg.mode, FileDialogMode::LoadProject);
        assert!(
            dlg.entries
                .iter()
                .any(|e| e.name == "unit_test_preset_no_ext.json")
        );

        dlg.navigate_up();
        dlg.navigate_to(&tmp_dir);
        assert_eq!(dlg.current_dir, tmp_dir);

        let mut app2 = NmeaStudioApp::default();
        assert!(app2.project.instruments.is_empty());
        app2.load_project_from_path(&save_path).unwrap();
        assert_eq!(app2.project.project_name, "Custom User Preset");
        assert_eq!(app2.project.vessel.vessel_name, "OCEAN EXPLORER");
        assert_eq!(app2.project.instruments.len(), 1);
        assert_eq!(app2.project.vessel.steering_mode, SteeringMode::ManualHeading);

        let _ = std::fs::remove_file(&save_path);
    }

    #[test]
    fn test_headless_ui_rendering_all_tabs_and_panels() {
        let ctx = egui::Context::default();
        configure_studio_theme(&ctx);
        assert_eq!(
            ctx.options(|opt| opt.theme_preference),
            egui::ThemePreference::System
        );

        let dark_pal = ThemePalette::for_dark(true);
        let light_pal = ThemePalette::for_dark(false);
        assert_ne!(dark_pal.card_fill, light_pal.card_fill);
        assert_ne!(dark_pal.text_primary, light_pal.text_primary);

        let mut app = NmeaStudioApp::default();
        app.file_dialog.open_save("/tmp/test_preset.json");
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            app.handle_file_dialog(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                app.draw_instruments_tab(ui);
                app.draw_ports_tab(ui);
            });
        });
        app.file_dialog.mode = FileDialogMode::Closed;

        app.project = StudioProject::load_preset(1);
        for p in &mut app.project.ports {
            p.enabled = false;
        }
        app.transport.sync_ports(&app.project.ports);
        app.step_simulation(1.0);

        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.set_theme(theme);
            for (tab, _) in WorkspaceTab::ALL {
                app.active_tab = tab;
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::SidePanel::left("test_left").show(ctx, |ui| {
                        app.draw_left_explorer(ui);
                    });
                    egui::TopBottomPanel::bottom("test_bottom").show(ctx, |ui| {
                        app.traffic_monitor.draw(ui);
                    });
                    egui::CentralPanel::default().show(ctx, |ui| match app.active_tab {
                        WorkspaceTab::HelmAndSensors => app.draw_helm_and_sensors_tab(ui),
                        WorkspaceTab::ChartAndRadar => app.draw_chart_and_radar_tab(ui),
                        WorkspaceTab::InstrumentsAndPgns => app.draw_instruments_tab(ui),
                        WorkspaceTab::PortsAndNetwork => app.draw_ports_tab(ui),
                        WorkspaceTab::AisAndArpa => app.draw_ais_tab(ui),
                        WorkspaceTab::LogRecorderPlayer => app.draw_recorder_tab(ui),
                        WorkspaceTab::CustomBuilder => app.draw_custom_builder_tab(ui),
                    });
                });
            }
        }

        app.touch_mode = true;
        apply_ui_density(&ctx, true);
        let touch_interact_y = ctx.style().spacing.interact_size.y;
        assert!(touch_interact_y >= 40.0);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.draw_helm_and_sensors_tab(ui);
                app.draw_chart_and_radar_tab(ui);
            });
        });
        apply_ui_density(&ctx, false);
        assert!(ctx.style().spacing.interact_size.y < touch_interact_y);

        ctx.fonts(|fonts| {
            let font_id = egui::FontId::proportional(14.0);
            let missing_job = egui::text::LayoutJob::simple_singleline(
                "\u{10FFFF}".to_string(),
                font_id.clone(),
                egui::Color32::WHITE,
            );
            let missing_uv = fonts.layout_job(missing_job).rows[0].glyphs[0].uv_rect;

            let mut all_chars = std::collections::BTreeSet::new();
            for file in [
                include_str!("../main.rs"),
                include_str!("../model/project.rs"),
                include_str!("../model/vessel.rs"),
                include_str!("../model/ais.rs"),
                include_str!("../model/instruments.rs"),
                include_str!("../model/route.rs"),
                include_str!("../transport/config.rs"),
                include_str!("../transport/manager.rs"),
                include_str!("../transport/workers.rs"),
                include_str!("../recorder/player.rs"),
                include_str!("../protocols/inspector.rs"),
                include_str!("../protocols/iec61162_450.rs"),
                include_str!("../protocols/nmea0183.rs"),
                include_str!("../protocols/nmea2000.rs"),
                include_str!("app.rs"),
                include_str!("branding.rs"),
                include_str!("file_dialog.rs"),
                include_str!("port_selector.rs"),
                include_str!("theme.rs"),
                include_str!("traffic_monitor.rs"),
                include_str!("gauges.rs"),
                include_str!("plotter.rs"),
                include_str!("tabs/ais.rs"),
                include_str!("tabs/chart.rs"),
                include_str!("tabs/custom_builder.rs"),
                include_str!("tabs/explorer.rs"),
                include_str!("tabs/helm.rs"),
                include_str!("tabs/instruments.rs"),
                include_str!("tabs/ports.rs"),
                include_str!("tabs/recorder.rs"),
            ] {
                for ch in file.chars() {
                    if !ch.is_ascii() && ch != '\u{FE0F}' && ch != '\u{10FFFF}' {
                        all_chars.insert(ch);
                    }
                }
            }
            let s: String = all_chars.iter().copied().collect();
            let job = egui::text::LayoutJob::simple_singleline(
                s,
                font_id.clone(),
                egui::Color32::WHITE,
            );
            let galley = fonts.layout_job(job);
            let mut missing = Vec::new();
            for row in &galley.rows {
                for g in &row.glyphs {
                    if g.uv_rect.min == missing_uv.min && g.uv_rect.max == missing_uv.max {
                        missing.push((g.chr, g.chr as u32));
                    }
                }
            }
            assert!(
                missing.is_empty(),
                "Found pictograms missing from egui font atlas: {:?}",
                missing
            );
        });
    }

    #[test]
    fn test_iec61162_450_auto_routing_and_dispatch_display() {
        let mut app = NmeaStudioApp::default();
        app.add_instrument_from_template(InstrumentTemplate::GpsGnss);
        app.add_instrument_from_template(InstrumentTemplate::GpsGnss);
        app.add_instrument_from_template(InstrumentTemplate::DepthSpeedLog);
        app.add_instrument_from_template(InstrumentTemplate::GyroCompass);
        app.add_instrument_from_template(InstrumentTemplate::WindWeather);
        app.add_instrument_from_template(InstrumentTemplate::EngineBatteryRudder);
        app.add_ais_or_arpa_device(false);

        assert_eq!(app.project.instruments[0].name, "GNSS / GPS Receiver #1");
        assert_eq!(app.project.instruments[0].iec_61162_450_sfi, "GP0001");
        assert_eq!(app.project.instruments[1].name, "GNSS / GPS Receiver #2");
        assert_eq!(app.project.instruments[1].iec_61162_450_sfi, "GP0002");
        assert_eq!(app.project.instruments[2].name, "Echo Sounder & Speed Log #1");
        assert_eq!(app.project.instruments[2].iec_61162_450_sfi, "SD0001");
        assert_eq!(app.project.instruments[3].name, "Gyro / Attitude Compass #1");
        assert_eq!(app.project.instruments[3].iec_61162_450_sfi, "HC0001");

        app.auto_route_all_devices_to_iec450();

        let gps1_port_id = app.project.instruments[0].target_ports[0].clone();
        let gps2_port_id = app.project.instruments[1].target_ports[0].clone();
        let depth_port_id = app.project.instruments[2].target_ports[0].clone();
        assert_eq!(gps1_port_id, gps2_port_id);
        assert_eq!(gps1_port_id, depth_port_id);
        let navd_port = app.project.ports.iter().find(|p| p.id == gps1_port_id).unwrap();
        assert_eq!(navd_port.kind, PortKind::UdpMulticast);
        assert_eq!(navd_port.multicast_group, "239.192.0.4");
        assert_eq!(navd_port.multicast_port, 60004);
        assert!(navd_port.iec_61162_450);
        assert_eq!(navd_port.iec_61162_450_source_id, "AUTO");

        let gga = wrap_sentence(
            '$',
            "GPGGA,123519.00,4821.4800,N,00429.7000,W,1,08,0.9,10.0,M,47.2,M,,",
            &ErrorInjectionConfig::default(),
        );
        app.dispatch_generated_line_with_sfi(
            "GNSS / GPS Receiver #1",
            false,
            &[gps1_port_id],
            false,
            gga.clone(),
            Some("GP0001"),
        );
        let entry1 = app.traffic_monitor.entries.back().unwrap().clone();
        assert!(entry1.raw_line.starts_with("UdPbC\\0\\s:GP0001*"));
        let decoded1 = inspect_packet(&entry1.raw_line);
        assert_eq!(decoded1.protocol, "IEC 61162-450 / NMEA 0183");
        assert_eq!(decoded1.checksum_valid, Some(true));

        app.dispatch_generated_line_with_sfi(
            "GNSS / GPS Receiver #2",
            false,
            &[gps2_port_id],
            false,
            gga,
            Some("GP0002"),
        );
        let entry2 = app.traffic_monitor.entries.back().unwrap().clone();
        assert!(entry2.raw_line.starts_with("UdPbC\\0\\s:GP0002*"));
        let decoded2 = inspect_packet(&entry2.raw_line);
        assert_eq!(decoded2.checksum_valid, Some(true));
        assert!(decoded2.summary.contains("[450 s:GP0002]"));

        app.transport.sync_ports(&[]);
    }

    #[test]
    fn test_adaptive_repaint_interval_and_ring_buffer_cap() {
        let mut app = NmeaStudioApp::default();
        // Empty project with no speed/sensors/RX ports should return None (0% idle redraws)
        assert_eq!(app.next_repaint_interval(), None);

        app.add_instrument_from_template(InstrumentTemplate::GpsGnss);
        assert!(app.next_repaint_interval().is_some());

        app.sim_running = false;
        assert_eq!(app.next_repaint_interval(), None);

        // Verify O(1) ring buffer respects max_entries
        app.traffic_monitor.max_entries = 5;
        for i in 0..10 {
            app.dispatch_generated_line("Test", false, &[], false, format!("$GPGGA,{}*00", i));
        }
        assert_eq!(app.traffic_monitor.entries.len(), 5);
        assert_eq!(app.traffic_monitor.entries.front().unwrap().raw_line, "$GPGGA,5*00");
        assert_eq!(app.traffic_monitor.entries.back().unwrap().raw_line, "$GPGGA,9*00");
    }

    #[test]
    fn test_generate_app_logo_rgba_and_icon_formats() {
        let icon64 = generate_app_logo_rgba(64);
        assert_eq!(icon64.width, 64);
        assert_eq!(icon64.height, 64);
        assert_eq!(icon64.rgba.len(), 64 * 64 * 4);
        let center_idx = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(icon64.rgba[center_idx + 3], 255);
        assert_eq!(icon64.rgba[3], 0);

        let png_bytes = encode_rgba_to_png(&icon64);
        assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

        let ico_bytes = encode_app_logo_ico(&[16, 32, 48, 64, 256]);
        assert_eq!(&ico_bytes[0..6], &[0, 0, 1, 0, 5, 0]);

        if std::env::var("GENERATE_ASSETS").is_ok() {
            let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
            let _ = fs::create_dir_all(&assets_dir);
            let icon512 = generate_app_logo_rgba(512);
            fs::write(assets_dir.join("icon.png"), encode_rgba_to_png(&icon512)).unwrap();
            fs::write(assets_dir.join("icon.ico"), &ico_bytes).unwrap();
        }
    }
}
