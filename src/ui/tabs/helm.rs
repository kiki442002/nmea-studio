use egui::{RichText, ScrollArea, Ui, Vec2};

use crate::model::vessel::{SampledVesselMetrics, SteeringMode, VesselState};
use crate::ui::app::NmeaStudioApp;
use crate::ui::gauges::{draw_compass_gauge, draw_depth_and_rudder_panel, draw_wind_gauge};
use crate::ui::theme::ThemePalette;

impl NmeaStudioApp {
    pub(crate) fn draw_helm_and_sensors_tab(&mut self, ui: &mut Ui) {
        let m = self.project.vessel.sampled_metrics();
        ScrollArea::vertical()
            .id_salt("helm_and_sensors_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.draw_helm_gauges_row(ui, &m);
                ui.separator();

                if self.touch_mode {
                    self.draw_touch_bridge_pad(ui);
                    ui.add_space(6.0);
                }

                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        self.draw_gnss_card(ui);
                        ui.add_space(8.0);
                        self.draw_gyro_ahrs_card(ui);
                        ui.add_space(8.0);
                        self.draw_depth_speed_card(ui, &m);
                    });
                    cols[1].vertical(|ui| {
                        self.draw_wind_meteo_card(ui, &m);
                        ui.add_space(8.0);
                        self.draw_engine_battery_card(ui);
                        ui.add_space(8.0);
                        self.draw_fluctuation_card(ui);
                    });
                });
            });
    }

    fn draw_helm_gauges_row(&mut self, ui: &mut Ui, m: &SampledVesselMetrics) {
        let max_gauge = if self.touch_mode { 245.0 } else { 210.0 };
        ui.columns(3, |cols| {
            let gauge_sz = (cols[0].available_width() - 12.0).clamp(135.0, max_gauge);
            cols[0].vertical_centered(|ui| {
                ui.add(
                    egui::Label::new(RichText::new("🎯 Compass & Course Rose (Drag)").strong())
                        .truncate(),
                );
                draw_compass_gauge(
                    ui,
                    gauge_sz,
                    &mut self.project.vessel.heading_true_deg,
                    &mut self.project.vessel.cog_deg,
                    m.sog_knots,
                    m.rot_deg_per_min,
                );
            });

            cols[1].vertical_centered(|ui| {
                ui.add(
                    egui::Label::new(RichText::new("💨 Wind Anemometer Rose (Drag)").strong())
                        .truncate(),
                );
                draw_wind_gauge(
                    ui,
                    gauge_sz,
                    &mut self.project.vessel.wind_true_dir_deg,
                    m.wind_true_speed_knots,
                    m.wind_apparent_angle_deg,
                    m.wind_apparent_speed_knots,
                    m.wind_true_angle_deg,
                    m.heading_true_deg,
                );
            });

            cols[2].vertical(|ui| {
                ui.add(
                    egui::Label::new(RichText::new("🌊 Bathymetry, Attitude & Rudder").strong())
                        .truncate(),
                );
                draw_depth_and_rudder_panel(
                    ui,
                    m.depth_transducer_m,
                    self.project.vessel.transducer_offset_m,
                    self.project.vessel.water_temp_c,
                    self.project.vessel.rudder_angle_deg,
                    m.pitch_deg,
                    m.roll_deg,
                    self.project.vessel.sim_elapsed_sec,
                );
                ui.add_space(6.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Steering:");
                        egui::ComboBox::from_id_salt("steer_mode_cb")
                            .selected_text(self.project.vessel.steering_mode.label())
                            .show_ui(ui, |ui| {
                                for mode in [
                                    SteeringMode::ManualHeading,
                                    SteeringMode::TurnRate,
                                    SteeringMode::FollowRoute,
                                ] {
                                    ui.selectable_value(
                                        &mut self.project.vessel.steering_mode,
                                        mode,
                                        mode.label(),
                                    );
                                }
                            });
                    });
                });
            });
        });
    }

    fn draw_touch_bridge_pad(&mut self, ui: &mut Ui) {
        let pal = ThemePalette::from_ui(ui);
        let btn_min = Vec2::new(66.0, 44.0);
        let wide_btn_min = Vec2::new(96.0, 44.0);

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new("✋ Touch Bridge Control Pad").color(pal.accent));
                ui.separator();
                for mode in [
                    SteeringMode::ManualHeading,
                    SteeringMode::TurnRate,
                    SteeringMode::FollowRoute,
                ] {
                    let sel = self.project.vessel.steering_mode == mode;
                    if ui
                        .add(
                            egui::Button::new(RichText::new(mode.label()).strong())
                                .selected(sel)
                                .min_size(Vec2::new(135.0, 40.0)),
                        )
                        .clicked()
                    {
                        self.project.vessel.steering_mode = mode;
                        if mode == SteeringMode::FollowRoute {
                            self.project.route.active = true;
                        }
                    }
                }
            });

            ui.add_space(6.0);
            ui.separator();
            self.draw_touch_heading_and_speed(ui, &pal, btn_min, wide_btn_min);
            ui.add_space(4.0);
            self.draw_touch_rudder_wind_depth(ui, btn_min, wide_btn_min);
        });
    }

    fn draw_touch_heading_and_speed(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        btn_min: Vec2,
        wide_btn_min: Vec2,
    ) {
        let v = &mut self.project.vessel;
        ui.horizontal_wrapped(|ui| {
            ui.strong("🎯 Heading:");
            for (lbl, delta) in [("-10°", -10.0), ("-1°", -1.0)] {
                if ui.add(egui::Button::new(lbl).min_size(btn_min)).clicked() {
                    v.heading_true_deg = VesselState::normalize_deg(v.heading_true_deg + delta);
                    v.cog_deg = v.heading_true_deg;
                }
            }
            ui.label(
                RichText::new(format!("{:05.1}°T", v.heading_true_deg))
                    .monospace()
                    .strong()
                    .size(19.0)
                    .color(pal.nmea0183_teal),
            );
            for (lbl, delta) in [("+1°", 1.0), ("+10°", 10.0)] {
                if ui.add(egui::Button::new(lbl).min_size(btn_min)).clicked() {
                    v.heading_true_deg = VesselState::normalize_deg(v.heading_true_deg + delta);
                    v.cog_deg = v.heading_true_deg;
                }
            }

            ui.separator();
            ui.strong("🚢 Speed:");
            if ui
                .add(
                    egui::Button::new(RichText::new("⏹ Stop").color(pal.danger).strong())
                        .min_size(wide_btn_min),
                )
                .clicked()
            {
                v.sog_knots = 0.0;
                v.stw_knots = 0.0;
            }
            for (lbl, delta) in [("-5 kn", -5.0), ("-1 kn", -1.0)] {
                if ui.add(egui::Button::new(lbl).min_size(btn_min)).clicked() {
                    v.sog_knots = (v.sog_knots + delta).clamp(0.0, 45.0);
                    v.stw_knots = v.sog_knots;
                }
            }
            ui.label(
                RichText::new(format!("{:4.1} kn", v.sog_knots))
                    .monospace()
                    .strong()
                    .size(19.0)
                    .color(pal.positive),
            );
            for (lbl, delta) in [("+1 kn", 1.0), ("+5 kn", 5.0)] {
                if ui.add(egui::Button::new(lbl).min_size(btn_min)).clicked() {
                    v.sog_knots = (v.sog_knots + delta).clamp(0.0, 45.0);
                    v.stw_knots = v.sog_knots;
                }
            }
        });
    }

    fn draw_touch_rudder_wind_depth(&mut self, ui: &mut Ui, btn_min: Vec2, wide_btn_min: Vec2) {
        let v = &mut self.project.vessel;
        ui.horizontal_wrapped(|ui| {
            ui.strong("☸ Rudder:");
            if ui.add(egui::Button::new("<< 20°P").min_size(wide_btn_min)).clicked() {
                v.rudder_angle_deg = -20.0;
            }
            if ui.add(egui::Button::new("-5°").min_size(btn_min)).clicked() {
                v.rudder_angle_deg = (v.rudder_angle_deg - 5.0).clamp(-35.0, 35.0);
            }
            if ui
                .add(
                    egui::Button::new(format!("0° ({:+.0}°)", v.rudder_angle_deg))
                        .min_size(wide_btn_min),
                )
                .clicked()
            {
                v.rudder_angle_deg = 0.0;
            }
            if ui.add(egui::Button::new("+5°").min_size(btn_min)).clicked() {
                v.rudder_angle_deg = (v.rudder_angle_deg + 5.0).clamp(-35.0, 35.0);
            }
            if ui.add(egui::Button::new("20°S >>").min_size(wide_btn_min)).clicked() {
                v.rudder_angle_deg = 20.0;
            }

            ui.separator();
            ui.strong("💨 Wind:");
            if ui.add(egui::Button::new("-15°").min_size(btn_min)).clicked() {
                v.wind_true_dir_deg = VesselState::normalize_deg(v.wind_true_dir_deg - 15.0);
            }
            ui.label(
                RichText::new(format!(
                    "{:03.0}° / {:4.1} kn",
                    v.wind_true_dir_deg, v.wind_true_speed_knots
                ))
                .monospace()
                .strong(),
            );
            if ui.add(egui::Button::new("+15°").min_size(btn_min)).clicked() {
                v.wind_true_dir_deg = VesselState::normalize_deg(v.wind_true_dir_deg + 15.0);
            }
            if ui.add(egui::Button::new("-5 kn").min_size(btn_min)).clicked() {
                v.wind_true_speed_knots = (v.wind_true_speed_knots - 5.0).clamp(0.0, 80.0);
            }
            if ui.add(egui::Button::new("+5 kn").min_size(btn_min)).clicked() {
                v.wind_true_speed_knots = (v.wind_true_speed_knots + 5.0).clamp(0.0, 80.0);
            }

            ui.separator();
            ui.strong("🌊 Depth:");
            if ui.add(egui::Button::new("-5 m").min_size(btn_min)).clicked() {
                v.depth_below_transducer_m = (v.depth_below_transducer_m - 5.0).clamp(0.5, 500.0);
            }
            ui.label(
                RichText::new(format!("{:.1} m", v.depth_below_transducer_m))
                    .monospace()
                    .strong(),
            );
            if ui.add(egui::Button::new("+5 m").min_size(btn_min)).clicked() {
                v.depth_below_transducer_m = (v.depth_below_transducer_m + 5.0).clamp(0.5, 500.0);
            }
        });
    }

    fn draw_gnss_card(&mut self, ui: &mut Ui) {
        let v = &mut self.project.vessel;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("🌐 GNSS Position, Course & Speed");
            egui::Grid::new("gnss_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Vessel Name / Callsign:");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut v.vessel_name).desired_width(120.0));
                        ui.add(egui::TextEdit::singleline(&mut v.callsign).desired_width(70.0));
                    });
                    ui.end_row();

                    ui.label("Latitude (°N+ / °S-):");
                    ui.add(
                        egui::DragValue::new(&mut v.latitude)
                            .speed(0.0005)
                            .range(-89.9..=89.9)
                            .fixed_decimals(6),
                    );
                    ui.end_row();

                    ui.label("Longitude (°E+ / °W-):");
                    ui.add(
                        egui::DragValue::new(&mut v.longitude)
                            .speed(0.0005)
                            .range(-180.0..=180.0)
                            .fixed_decimals(6),
                    );
                    ui.end_row();

                    ui.label("Altitude / Satellites / HDOP:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut v.altitude_m)
                                .speed(0.2)
                                .prefix("Alt ")
                                .suffix(" m"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.satellites_in_use)
                                .range(0..=32)
                                .prefix("Sats "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.hdop)
                                .speed(0.05)
                                .range(0.4..=10.0)
                                .prefix("HDOP "),
                        );
                    });
                    ui.end_row();

                    ui.label("Speed Over Ground (SOG):");
                    ui.add(egui::Slider::new(&mut v.sog_knots, 0.0..=45.0).suffix(" kn"));
                    ui.end_row();

                    ui.label("Course Over Ground (COG):");
                    ui.add(egui::Slider::new(&mut v.cog_deg, 0.0..=359.9).suffix(" °T"));
                    ui.end_row();
                });
        });
    }

    fn draw_gyro_ahrs_card(&mut self, ui: &mut Ui) {
        let v = &mut self.project.vessel;
        let hdm = v.heading_magnetic();
        let hdg_comp = (hdm - v.mag_dev_deg).rem_euclid(360.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("🎯 Gyrocompass, Heading & Attitude (AHRS)");
            egui::Grid::new("gyro_ahrs_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("True Heading (HDT):");
                    ui.add(egui::Slider::new(&mut v.heading_true_deg, 0.0..=359.9).suffix(" °T"));
                    ui.end_row();

                    ui.label("Computed Magnetic / Compass:");
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("HDM: {:05.1}°M  |  HDG: {:05.1}°C", hdm, hdg_comp))
                                .monospace(),
                        )
                        .truncate(),
                    );
                    ui.end_row();

                    ui.label("Magnetic Variation / Dev:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut v.mag_var_deg)
                                .speed(0.1)
                                .prefix("Var: ")
                                .suffix("°"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.mag_dev_deg)
                                .speed(0.1)
                                .prefix("Dev: ")
                                .suffix("°"),
                        );
                    });
                    ui.end_row();

                    ui.label("Rate of Turn (ROT):");
                    ui.add(egui::Slider::new(&mut v.rot_deg_per_min, -60.0..=60.0).suffix(" °/min"));
                    ui.end_row();

                    ui.label("Rudder Angle (RSA):");
                    ui.add(egui::Slider::new(&mut v.rudder_angle_deg, -35.0..=35.0).suffix(" °"));
                    ui.end_row();

                    ui.label("Pitch (Bow Up+ / Down-):");
                    ui.add(egui::Slider::new(&mut v.pitch_deg, -25.0..=25.0).suffix(" °"));
                    ui.end_row();

                    ui.label("Roll (Stbd+ / Port-):");
                    ui.add(egui::Slider::new(&mut v.roll_deg, -35.0..=35.0).suffix(" °"));
                    ui.end_row();

                    ui.label("Vertical Heave:");
                    ui.add(egui::Slider::new(&mut v.heave_m, -5.0..=5.0).suffix(" m"));
                    ui.end_row();
                });
        });
    }

    fn draw_depth_speed_card(&mut self, ui: &mut Ui, m: &SampledVesselMetrics) {
        let v = &mut self.project.vessel;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("🌊 Depth Sounder & Speed Log");
            egui::Grid::new("depth_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Depth Below Transducer (DBT):");
                    ui.add(
                        egui::Slider::new(&mut v.depth_below_transducer_m, 0.5..=250.0)
                            .logarithmic(true)
                            .suffix(" m"),
                    );
                    ui.end_row();

                    ui.label("Computed Surface / Keel:");
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "DBS: {:5.1} m  |  DBK: {:5.1} m",
                                m.depth_surface_m, m.depth_keel_m
                            ))
                            .monospace(),
                        )
                        .truncate(),
                    );
                    ui.end_row();

                    ui.label("Transducer / Keel Offset:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut v.transducer_offset_m)
                                .speed(0.05)
                                .prefix("Xdcr: ")
                                .suffix(" m"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.keel_offset_m)
                                .speed(0.05)
                                .prefix("Keel: ")
                                .suffix(" m"),
                        );
                    });
                    ui.end_row();

                    ui.label("Speed Through Water (STW):");
                    ui.add(egui::Slider::new(&mut v.stw_knots, 0.0..=45.0).suffix(" kn"));
                    ui.end_row();

                    ui.label("Water Temperature (MTW):");
                    ui.add(egui::Slider::new(&mut v.water_temp_c, -2.0..=38.0).suffix(" °C"));
                    ui.end_row();
                });
        });
    }

    fn draw_wind_meteo_card(&mut self, ui: &mut Ui, m: &SampledVesselMetrics) {
        let v = &mut self.project.vessel;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("💨 Wind & Meteorological Station");
            egui::Grid::new("wind_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("True Wind Speed (TWS):");
                    ui.add(
                        egui::Slider::new(&mut v.wind_true_speed_knots, 0.0..=75.0).suffix(" kn"),
                    );
                    ui.end_row();

                    ui.label("True Wind Direction (TWD):");
                    ui.add(egui::Slider::new(&mut v.wind_true_dir_deg, 0.0..=359.0).suffix(" °T"));
                    ui.end_row();

                    ui.label("Computed Apparent Wind:");
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "AWS: {:4.1} kn @ AWA: {:05.1}° (TWA: {:05.1}°)",
                                m.wind_apparent_speed_knots,
                                m.wind_apparent_angle_deg,
                                m.wind_true_angle_deg
                            ))
                            .monospace(),
                        )
                        .truncate(),
                    );
                    ui.end_row();

                    ui.label("Barometric Pressure:");
                    ui.add(
                        egui::Slider::new(&mut v.barometric_pressure_hpa, 950.0..=1050.0)
                            .suffix(" hPa"),
                    );
                    ui.end_row();

                    ui.label("Outside Air Temp / RH:");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut v.air_temp_c).speed(0.2).suffix(" °C"));
                        ui.add(
                            egui::DragValue::new(&mut v.relative_humidity_pct)
                                .speed(0.5)
                                .range(10.0..=100.0)
                                .suffix(" %RH"),
                        );
                    });
                    ui.end_row();
                });
        });
    }

    fn draw_engine_battery_card(&mut self, ui: &mut Ui) {
        let v = &mut self.project.vessel;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.heading("⚙ Propulsion, Battery & Fluid Tanks (N2K & XDR)");
            egui::Grid::new("eng_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Engine Speed (RPM):");
                    ui.add(egui::Slider::new(&mut v.port_engine_rpm, 0.0..=4500.0).suffix(" RPM"));
                    ui.end_row();

                    ui.label("Coolant Temp / Oil Press:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut v.engine_coolant_temp_c)
                                .speed(0.5)
                                .suffix(" °C"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.engine_oil_pressure_kpa)
                                .speed(2.0)
                                .suffix(" kPa"),
                        );
                    });
                    ui.end_row();

                    ui.label("Fuel Rate / Tank Level:");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut v.fuel_rate_lph).speed(0.5).suffix(" L/h"));
                        ui.add(
                            egui::DragValue::new(&mut v.fuel_tank_level_pct)
                                .speed(0.5)
                                .range(0.0..=100.0)
                                .suffix(" %"),
                        );
                    });
                    ui.end_row();

                    ui.label("Battery Voltage / Current:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut v.house_battery_voltage_v)
                                .speed(0.05)
                                .suffix(" V"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut v.battery_current_a)
                                .speed(0.2)
                                .suffix(" A"),
                        );
                    });
                    ui.end_row();
                });
        });
    }

    fn draw_fluctuation_card(&mut self, ui: &mut Ui) {
        let fl = &mut self.project.vessel.fluctuation;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("🌊 Sensor Fluctuation / Wave Noise");
                ui.checkbox(&mut fl.enabled, "Active");
            });
            egui::Grid::new("fluct_grid")
                .num_columns(2)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    ui.label("Heading / Speed Jitter:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut fl.heading_jitter_deg)
                                .speed(0.05)
                                .suffix("°"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut fl.speed_jitter_knots)
                                .speed(0.02)
                                .suffix(" kn"),
                        );
                    });
                    ui.end_row();

                    ui.label("Wave Pitch/Roll Amp & Period:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut fl.pitch_roll_wave_amp_deg)
                                .speed(0.2)
                                .suffix("°"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut fl.wave_period_sec)
                                .speed(0.2)
                                .suffix(" s"),
                        );
                    });
                    ui.end_row();
                });
        });
    }
}
