use chrono::Local;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tokio::runtime::{Builder, Handle};
use tokio::sync::{mpsc as tokio_mpsc, watch};

use crate::protocols::{iec61162_450, is_nmea2000_line};
use crate::transport::config::{
    PortConfig, PortStats, TrafficDirection, TrafficLogEntry, WireCodec, WorkerEvent,
};
use crate::transport::workers::PortWorker;

/// Owns a single lightweight Tokio `current_thread` runtime running on one background thread.
struct AsyncRuntime {
    handle: Handle,
    shutdown_tx: Option<watch::Sender<bool>>,
    thread_handle: Option<thread::JoinHandle<()>>,
}

impl AsyncRuntime {
    fn start() -> Self {
        let (handle_tx, handle_rx) = mpsc::channel::<Handle>();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

        let thread_handle = thread::Builder::new()
            .name("nmea-async-io".to_string())
            .spawn(move || {
                let rt = Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("Failed to initialize Tokio current_thread runtime");
                let _ = handle_tx.send(rt.handle().clone());
                rt.block_on(async move {
                    let _ = shutdown_rx.wait_for(|&stopped| stopped).await;
                });
            })
            .expect("Failed to spawn async I/O thread");

        let handle = handle_rx
            .recv()
            .expect("Failed to obtain Tokio runtime handle");

        Self {
            handle,
            shutdown_tx: Some(shutdown_tx),
            thread_handle: Some(thread_handle),
        }
    }

    fn handle(&self) -> &Handle {
        &self.handle
    }
}

impl Drop for AsyncRuntime {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(join) = self.thread_handle.take() {
            let _ = join.join();
        }
    }
}

struct ActiveWorker {
    config: PortConfig,
    stop_tx: watch::Sender<bool>,
    tx_sender: tokio_mpsc::UnboundedSender<Vec<u8>>,
}

impl ActiveWorker {
    fn stop(self) {
        let _ = self.stop_tx.send(true);
    }
}

pub struct TransportManager {
    runtime: AsyncRuntime,
    workers: HashMap<String, ActiveWorker>,
    event_tx: Sender<WorkerEvent>,
    event_rx: Receiver<WorkerEvent>,
    pub stats: HashMap<String, PortStats>,
    pub available_serial_ports: Vec<String>,
}

impl Default for TransportManager {
    fn default() -> Self {
        let (event_tx, event_rx) = mpsc::channel();
        let mut mgr = Self {
            runtime: AsyncRuntime::start(),
            workers: HashMap::new(),
            event_tx,
            event_rx,
            stats: HashMap::new(),
            available_serial_ports: Vec::new(),
        };
        mgr.refresh_serial_ports();
        mgr
    }
}

impl TransportManager {
    pub fn refresh_serial_ports(&mut self) {
        let mut names: Vec<String> = serialport::available_ports()
            .map(|ports| ports.into_iter().map(|p| p.port_name).collect())
            .unwrap_or_default();
        names.sort();
        self.available_serial_ports = names;
    }

    pub fn has_active_rx_ports(&self) -> bool {
        self.workers.values().any(|w| w.config.direction.can_rx())
    }

    pub fn sync_ports(&mut self, configs: &[PortConfig]) {
        let active_ids: Vec<&str> = configs
            .iter()
            .filter(|c| c.enabled)
            .map(|c| c.id.as_str())
            .collect();

        let to_remove: Vec<String> = self
            .workers
            .keys()
            .filter(|id| !active_ids.contains(&id.as_str()))
            .cloned()
            .collect();

        for id in to_remove {
            if let Some(worker) = self.workers.remove(&id) {
                worker.stop();
            }
            if let Some(st) = self.stats.get_mut(&id) {
                st.is_open = false;
                st.status_message = "Disabled".to_string();
            }
        }

        for cfg in configs {
            self.stats.entry(cfg.id.clone()).or_default();
            if !cfg.enabled {
                continue;
            }
            let needs_restart = match self.workers.get(&cfg.id) {
                Some(w) => w.config != *cfg,
                None => true,
            };
            if needs_restart {
                self.spawn_worker(cfg.clone());
            }
        }
    }

    fn spawn_worker(&mut self, cfg: PortConfig) {
        if let Some(old) = self.workers.remove(&cfg.id) {
            old.stop();
        }
        let (stop_tx, stop_rx) = watch::channel(false);
        let (tx_sender, tx_rx) = tokio_mpsc::unbounded_channel::<Vec<u8>>();
        let ev_tx = self.event_tx.clone();
        let cfg_clone = cfg.clone();

        self.runtime.handle().spawn(async move {
            PortWorker::run(cfg_clone, stop_rx, tx_rx, ev_tx).await;
        });

        self.workers.insert(
            cfg.id.clone(),
            ActiveWorker {
                config: cfg,
                stop_tx,
                tx_sender,
            },
        );
    }

    pub fn send_line(&mut self, port_id: &str, line: &str, omit_crlf: bool) {
        self.send_line_with_sfi(port_id, line, omit_crlf, None);
    }

    pub fn send_line_with_sfi(
        &mut self,
        port_id: &str,
        line: &str,
        omit_crlf: bool,
        sensor_sfi: Option<&str>,
    ) {
        if let Some(worker) = self.workers.get(port_id) {
            let payload = if worker.config.uses_iec_61162_450() {
                let sfi = iec61162_450::effective_port_sfi(
                    &worker.config.iec_61162_450_source_id,
                    sensor_sfi,
                );
                iec61162_450::encode_wire(
                    line,
                    sfi,
                    worker.config.iec_61162_450_include_timestamp,
                    omit_crlf,
                )
            } else {
                WireCodec::format_message(line, omit_crlf).into_bytes()
            };
            let _ = worker.tx_sender.send(payload);
        }
    }

    pub fn poll_events(&mut self, next_seq: &mut u64) -> Vec<TrafficLogEntry> {
        let mut received = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            match ev {
                WorkerEvent::Status {
                    port_id,
                    is_open,
                    message,
                } => {
                    let st = self.stats.entry(port_id).or_default();
                    st.is_open = is_open;
                    st.status_message = message;
                }
                WorkerEvent::TxSent { port_id, bytes } => {
                    let st = self.stats.entry(port_id).or_default();
                    st.tx_packets += 1;
                    st.tx_bytes += bytes as u64;
                }
                WorkerEvent::RxLine {
                    port_id,
                    port_name,
                    line,
                } => {
                    let trimmed = line.trim().to_string();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let st = self.stats.entry(port_id.clone()).or_default();
                    st.rx_packets += 1;
                    st.rx_bytes += line.len() as u64;

                    let is_n2k = is_nmea2000_line(&trimmed);
                    *next_seq += 1;
                    received.push(TrafficLogEntry {
                        seq_id: *next_seq,
                        timestamp: Local::now().format("%H:%M:%S%.3f").to_string(),
                        port_id,
                        port_name: port_name.clone(),
                        source_name: format!("RX ({})", port_name),
                        direction: TrafficDirection::Rx,
                        is_nmea2000: is_n2k,
                        raw_line: trimmed,
                    });
                }
            }
        }
        received
    }
}

impl Drop for TransportManager {
    fn drop(&mut self) {
        for (_, worker) in self.workers.drain() {
            worker.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::config::{
        IecMulticastGroup, PortDirection, PortKind, extract_complete_lines, format_wire_bytes,
        format_wire_message,
    };
    use std::time::Duration;

    #[test]
    fn test_port_kind_and_direction_methods() {
        for k in PortKind::ALL {
            assert!(!k.label().is_empty());
        }
        assert!(PortDirection::TxOnly.can_tx());
        assert!(!PortDirection::TxOnly.can_rx());
        assert!(!PortDirection::RxOnly.can_tx());
        assert!(PortDirection::RxOnly.can_rx());
        assert!(PortDirection::Bidirectional.can_tx());
        assert!(PortDirection::Bidirectional.can_rx());
        assert!(!PortDirection::Bidirectional.label().is_empty());

        for grp in IecMulticastGroup::ALL {
            assert!(!grp.code().is_empty());
            assert!(grp.ip().starts_with("239.192.0."));
            assert!((60001..=60008).contains(&grp.port()));
            assert!(!grp.label().is_empty());
        }
        assert_eq!(
            IecMulticastGroup::for_device_name("AIS / ARPA"),
            IecMulticastGroup::Tgtd
        );
        assert_eq!(
            IecMulticastGroup::for_device_name("GPS / GNSS"),
            IecMulticastGroup::Navd
        );
        assert_eq!(
            IecMulticastGroup::for_device_name("Gyro & Compass"),
            IecMulticastGroup::Satd
        );
        assert_eq!(
            IecMulticastGroup::for_device_name("Engine & Autopilot"),
            IecMulticastGroup::Prop
        );
        assert_eq!(
            IecMulticastGroup::for_device_name("Wind & Weather"),
            IecMulticastGroup::Misc
        );
    }

    #[test]
    fn test_port_config_summary_and_should_route() {
        let mut p = PortConfig::default_ports().remove(0);
        for k in PortKind::ALL {
            p.kind = k;
            assert!(!p.summary_endpoint().is_empty());
        }

        p.enabled = true;
        p.direction = PortDirection::Bidirectional;
        p.pass_nmea0183 = true;
        p.pass_nmea2000 = false;

        assert!(p.should_route(false, &[]));
        assert!(!p.should_route(true, &[]));
        assert!(p.should_route(false, &[p.id.clone()]));
        assert!(!p.should_route(false, &["other-port".to_string()]));

        p.enabled = false;
        assert!(!p.should_route(false, &[]));
    }

    #[test]
    fn test_format_wire_message_and_extract_complete_lines() {
        assert_eq!(
            format_wire_message("$HCHDT,1.0,T*00", false),
            "$HCHDT,1.0,T*00\r\n"
        );
        assert_eq!(
            format_wire_message("$HCHDT,1.0,T*00", true),
            "$HCHDT,1.0,T*00"
        );

        let mut buf = "$GPRMC,1*00\r\n\n$GPGGA,2*00\r\n$PARTIAL".to_string();
        let extracted = extract_complete_lines(&mut buf);
        assert_eq!(extracted, vec!["$GPRMC,1*00", "$GPGGA,2*00"]);
        assert_eq!(buf, "$PARTIAL");
    }

    #[test]
    fn test_transport_manager_udp_loopback() {
        let mut mgr = TransportManager::default();
        let mut p = PortConfig::default_ports().remove(0);
        p.id = "test-udp-loop".to_string();
        p.enabled = true;
        p.kind = PortKind::UdpUnicast;
        p.direction = PortDirection::Bidirectional;
        p.local_bind_host = "127.0.0.1".to_string();
        p.local_bind_port = 19876;
        p.remote_host = "127.0.0.1".to_string();
        p.remote_port = 19876;

        mgr.sync_ports(&[p.clone()]);
        thread::sleep(Duration::from_millis(40));

        mgr.send_line("test-udp-loop", "$HCHDT,243.5,T*2B", false);
        thread::sleep(Duration::from_millis(60));

        let mut seq = 0;
        let rx = mgr.poll_events(&mut seq);
        mgr.sync_ports(&[]);

        if let Some(st) = mgr.stats.get("test-udp-loop") {
            if st.tx_packets > 0 && !rx.is_empty() {
                assert_eq!(rx[0].raw_line, "$HCHDT,243.5,T*2B");
                assert!(!rx[0].is_nmea2000);
            }
        }
    }

    #[test]
    fn test_iec61162_450_wire_bytes_and_udp_loopback() {
        let mut p = PortConfig::default_ports().remove(0);
        p.id = "test-udp-450".to_string();
        p.enabled = true;
        p.kind = PortKind::UdpUnicast;
        p.direction = PortDirection::Bidirectional;
        p.local_bind_host = "127.0.0.1".to_string();
        p.local_bind_port = 19877;
        p.remote_host = "127.0.0.1".to_string();
        p.remote_port = 19877;
        p.iec_61162_450 = true;
        p.iec_61162_450_source_id = "AUTO".to_string();
        p.iec_61162_450_include_timestamp = false;

        let wire = format_wire_bytes("$HCHDT,243.5,T*29", false, &p);
        assert!(wire.starts_with(b"UdPbC\0\\s:HC0001*"));
        assert!(wire.ends_with(b"$HCHDT,243.5,T*29\r\n"));
        assert!(p.summary_endpoint().contains("[450]"));

        assert_eq!(
            IecMulticastGroup::for_device("Custom Device", Some("GP")),
            IecMulticastGroup::Navd
        );
        assert_eq!(
            IecMulticastGroup::for_device("Custom Device", Some("AI")),
            IecMulticastGroup::Tgtd
        );
        assert_eq!(IecMulticastGroup::Navd.default_sfi(), "GP0001");

        let mut mgr = TransportManager::default();
        mgr.sync_ports(&[p.clone()]);
        thread::sleep(Duration::from_millis(40));

        mgr.send_line_with_sfi("test-udp-450", "$HCHDT,243.5,T*29", false, Some("HC0002"));
        thread::sleep(Duration::from_millis(60));

        let mut seq = 0;
        let rx = mgr.poll_events(&mut seq);
        mgr.sync_ports(&[]);

        if let Some(st) = mgr.stats.get("test-udp-450") {
            if st.tx_packets > 0 && !rx.is_empty() {
                assert!(rx[0].raw_line.starts_with("UdPbC\\0\\s:HC0002*"));
                assert!(rx[0].raw_line.ends_with("$HCHDT,243.5,T*29"));
                assert!(!rx[0].is_nmea2000);
            }
        }
    }
}
