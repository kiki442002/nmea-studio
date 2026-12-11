use serde::{Deserialize, Serialize};

use crate::protocols::iec61162_450;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortKind {
    UdpUnicast,
    UdpMulticast,
    UdpBroadcast,
    Serial,
    TcpServer,
    TcpClient,
}

impl PortKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::UdpUnicast => "🎯 UDP Unicast",
            Self::UdpMulticast => "📡 UDP Multicast (IEC 61162-450)",
            Self::UdpBroadcast => "📢 UDP Broadcast",
            Self::Serial => "🔌 Serial Port (COM / tty)",
            Self::TcpServer => "🖥 TCP Server (Listener)",
            Self::TcpClient => "🔗 TCP Client",
        }
    }

    pub const ALL: [PortKind; 6] = [
        Self::UdpUnicast,
        Self::UdpMulticast,
        Self::UdpBroadcast,
        Self::Serial,
        Self::TcpServer,
        Self::TcpClient,
    ];

    pub fn is_udp(&self) -> bool {
        matches!(
            self,
            Self::UdpUnicast | Self::UdpMulticast | Self::UdpBroadcast
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortDirection {
    TxOnly,
    RxOnly,
    Bidirectional,
}

impl PortDirection {
    pub fn label(&self) -> &'static str {
        match self {
            Self::TxOnly => "TX Only (Output)",
            Self::RxOnly => "RX Only (Input Listen)",
            Self::Bidirectional => "TX + RX (Bidirectional)",
        }
    }

    pub fn can_tx(&self) -> bool {
        matches!(self, Self::TxOnly | Self::Bidirectional)
    }

    pub fn can_rx(&self) -> bool {
        matches!(self, Self::RxOnly | Self::Bidirectional)
    }
}

/// Official IEC 61162-450 (NMEA over IP / LWE) UDP Multicast Transmission Groups
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IecMulticastGroup {
    Misc, // 239.192.0.1 : 60001 - Miscellaneous / Weather / Wind
    Tgtd, // 239.192.0.2 : 60002 - Target Data (AIS, Radar ARPA)
    Satd, // 239.192.0.3 : 60003 - High-update / Gyro / Attitude / Heading
    Navd, // 239.192.0.4 : 60004 - Navigation (GPS/GNSS, Speed Log, Depth Sounder)
    Vdrd, // 239.192.0.5 : 60005 - VDR (Voyage Data Recorder)
    Rcom, // 239.192.0.6 : 60006 - Radio Communication
    Time, // 239.192.0.7 : 60007 - Time Data
    Prop, // 239.192.0.8 : 60008 - Propulsion, Engine & Autopilot / Rudder
}

impl IecMulticastGroup {
    pub const ALL: [IecMulticastGroup; 8] = [
        Self::Misc,
        Self::Tgtd,
        Self::Satd,
        Self::Navd,
        Self::Vdrd,
        Self::Rcom,
        Self::Time,
        Self::Prop,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Self::Misc => "MISC",
            Self::Tgtd => "TGTD",
            Self::Satd => "SATD",
            Self::Navd => "NAVD",
            Self::Vdrd => "VDRD",
            Self::Rcom => "RCOM",
            Self::Time => "TIME",
            Self::Prop => "PROP",
        }
    }

    pub fn ip(&self) -> &'static str {
        match self {
            Self::Misc => "239.192.0.1",
            Self::Tgtd => "239.192.0.2",
            Self::Satd => "239.192.0.3",
            Self::Navd => "239.192.0.4",
            Self::Vdrd => "239.192.0.5",
            Self::Rcom => "239.192.0.6",
            Self::Time => "239.192.0.7",
            Self::Prop => "239.192.0.8",
        }
    }

    pub fn port(&self) -> u16 {
        match self {
            Self::Misc => 60001,
            Self::Tgtd => 60002,
            Self::Satd => 60003,
            Self::Navd => 60004,
            Self::Vdrd => 60005,
            Self::Rcom => 60006,
            Self::Time => 60007,
            Self::Prop => 60008,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Misc => "MISC - 239.192.0.1:60001 (Wind / Meteo / Misc)",
            Self::Tgtd => "TGTD - 239.192.0.2:60002 (AIS / Radar ARPA Targets)",
            Self::Satd => "SATD - 239.192.0.3:60003 (Gyro / Heading / Attitude)",
            Self::Navd => "NAVD - 239.192.0.4:60004 (GPS / GNSS / Depth / Speed)",
            Self::Vdrd => "VDRD - 239.192.0.5:60005 (Voyage Data Recorder)",
            Self::Rcom => "RCOM - 239.192.0.6:60006 (Radio Communication)",
            Self::Time => "TIME - 239.192.0.7:60007 (Time Reference)",
            Self::Prop => "PROP - 239.192.0.8:60008 (Propulsion / Engine / Autopilot)",
        }
    }

    pub fn default_sfi(&self) -> &'static str {
        match self {
            Self::Misc => "II0001",
            Self::Tgtd => "AI0001",
            Self::Satd => "HE0001",
            Self::Navd => "GP0001",
            Self::Vdrd => "VR0001",
            Self::Rcom => "CR0001",
            Self::Time => "ZA0001",
            Self::Prop => "II0001",
        }
    }

    pub fn for_device_name(name: &str) -> Self {
        let upper = name.to_ascii_uppercase();
        if upper.contains("AIS") || upper.contains("ARPA") || upper.contains("RADAR") {
            Self::Tgtd
        } else if upper.contains("GYRO") || upper.contains("COMPASS") || upper.contains("HEADING") {
            Self::Satd
        } else if upper.contains("GPS")
            || upper.contains("GNSS")
            || upper.contains("DEPTH")
            || upper.contains("SPEED")
            || upper.contains("SOUNDER")
            || upper.contains("NAV")
        {
            Self::Navd
        } else if upper.contains("ENGINE")
            || upper.contains("BATTERY")
            || upper.contains("AUTOPILOT")
            || upper.contains("RUDDER")
            || upper.contains("PROP")
        {
            Self::Prop
        } else if upper.contains("VDR") {
            Self::Vdrd
        } else if upper.contains("RADIO") || upper.contains("VHF") || upper.contains("DSC") {
            Self::Rcom
        } else if upper.contains("TIME") || upper.contains("CLOCK") {
            Self::Time
        } else {
            Self::Misc
        }
    }

    pub fn for_device(name: &str, talker_id: Option<&str>) -> Self {
        let by_name = Self::for_device_name(name);
        if by_name != Self::Misc {
            return by_name;
        }
        match talker_id.map(|t| t.trim().to_ascii_uppercase()).as_deref() {
            Some("AI" | "RA") => Self::Tgtd,
            Some("HE" | "HC" | "HN") => Self::Satd,
            Some("GP" | "GN" | "GL" | "GA" | "GB" | "SD" | "VW" | "EC") => Self::Navd,
            Some("AG" | "AP" | "ER") => Self::Prop,
            Some("VR") => Self::Vdrd,
            Some("CR" | "CT") => Self::Rcom,
            Some("ZA" | "ZC") => Self::Time,
            _ => Self::Misc,
        }
    }
}

fn default_iec_450_source_id() -> String {
    "AUTO".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub kind: PortKind,
    pub direction: PortDirection,
    pub pass_nmea0183: bool,
    pub pass_nmea2000: bool,

    // Network settings
    pub remote_host: String,
    pub remote_port: u16,
    pub local_bind_host: String,
    pub local_bind_port: u16,

    // Multicast settings
    pub multicast_group: String,
    pub multicast_port: u16,
    pub multicast_interface: String,
    pub multicast_ttl: u32,
    pub multicast_loopback: bool,

    // IEC 61162-450 (NMEA over IP / LWE) framing settings (for UDP ports)
    #[serde(default)]
    pub iec_61162_450: bool,
    #[serde(default = "default_iec_450_source_id")]
    pub iec_61162_450_source_id: String,
    #[serde(default)]
    pub iec_61162_450_include_timestamp: bool,

    // Serial settings
    pub serial_port_name: String,
    pub baud_rate: u32,
    pub data_bits: u8,
    pub parity_none: bool,
    pub stop_bits: u8,
}

impl PortConfig {
    pub fn default_ports() -> Vec<Self> {
        vec![
            Self {
                id: "port-udp-uni".to_string(),
                name: "OpenCPN / Local UDP Unicast".to_string(),
                enabled: true,
                kind: PortKind::UdpUnicast,
                direction: PortDirection::Bidirectional,
                pass_nmea0183: true,
                pass_nmea2000: true,
                remote_host: "127.0.0.1".to_string(),
                remote_port: 10110,
                local_bind_host: "0.0.0.0".to_string(),
                local_bind_port: 10111,
                multicast_group: "239.192.0.1".to_string(),
                multicast_port: 60001,
                multicast_interface: "0.0.0.0".to_string(),
                multicast_ttl: 1,
                multicast_loopback: true,
                iec_61162_450: false,
                iec_61162_450_source_id: "AUTO".to_string(),
                iec_61162_450_include_timestamp: false,
                serial_port_name: "/dev/ttyUSB0".to_string(),
                baud_rate: 38400,
                data_bits: 8,
                parity_none: true,
                stop_bits: 1,
            },
            Self {
                id: "port-udp-mcast".to_string(),
                name: "Marine Multicast Bus (239.192.0.1:60001)".to_string(),
                enabled: true,
                kind: PortKind::UdpMulticast,
                direction: PortDirection::TxOnly,
                pass_nmea0183: true,
                pass_nmea2000: true,
                remote_host: "239.192.0.1".to_string(),
                remote_port: 60001,
                local_bind_host: "0.0.0.0".to_string(),
                local_bind_port: 60001,
                multicast_group: "239.192.0.1".to_string(),
                multicast_port: 60001,
                multicast_interface: "0.0.0.0".to_string(),
                multicast_ttl: 1,
                multicast_loopback: true,
                iec_61162_450: true,
                iec_61162_450_source_id: "AUTO".to_string(),
                iec_61162_450_include_timestamp: false,
                serial_port_name: "/dev/ttyUSB0".to_string(),
                baud_rate: 38400,
                data_bits: 8,
                parity_none: true,
                stop_bits: 1,
            },
            Self {
                id: "port-serial-1".to_string(),
                name: "RS-422 / USB Serial Gateway".to_string(),
                enabled: false,
                kind: PortKind::Serial,
                direction: PortDirection::Bidirectional,
                pass_nmea0183: true,
                pass_nmea2000: true,
                remote_host: "127.0.0.1".to_string(),
                remote_port: 10110,
                local_bind_host: "0.0.0.0".to_string(),
                local_bind_port: 0,
                multicast_group: "239.192.0.1".to_string(),
                multicast_port: 60001,
                multicast_interface: "0.0.0.0".to_string(),
                multicast_ttl: 1,
                multicast_loopback: true,
                iec_61162_450: false,
                iec_61162_450_source_id: "AUTO".to_string(),
                iec_61162_450_include_timestamp: false,
                serial_port_name: Self::default_serial_device_name(),
                baud_rate: 38400,
                data_bits: 8,
                parity_none: true,
                stop_bits: 1,
            },
        ]
    }

    pub fn default_serial_device_name() -> String {
        if cfg!(target_os = "windows") {
            "COM3".to_string()
        } else if cfg!(target_os = "macos") {
            "/dev/cu.usbserial-0001".to_string()
        } else {
            "/dev/ttyUSB0".to_string()
        }
    }

    pub fn uses_iec_61162_450(&self) -> bool {
        self.kind.is_udp() && self.iec_61162_450
    }

    pub fn summary_endpoint(&self) -> String {
        let tag_450 = if self.uses_iec_61162_450() {
            " [450]"
        } else {
            ""
        };
        match self.kind {
            PortKind::UdpUnicast => format!(
                "UDP {} -> {}:{}{}",
                self.local_bind_port, self.remote_host, self.remote_port, tag_450
            ),
            PortKind::UdpMulticast => format!(
                "MCAST {}:{} (TTL {}){}",
                self.multicast_group, self.multicast_port, self.multicast_ttl, tag_450
            ),
            PortKind::UdpBroadcast => format!(
                "BCAST {}:{}{}",
                self.remote_host, self.remote_port, tag_450
            ),
            PortKind::Serial => format!("{} @ {} bps", self.serial_port_name, self.baud_rate),
            PortKind::TcpServer => {
                format!("TCP Listen {}:{}", self.local_bind_host, self.local_bind_port)
            }
            PortKind::TcpClient => format!("TCP Connect {}:{}", self.remote_host, self.remote_port),
        }
    }

    pub fn should_route(&self, is_nmea2000: bool, target_ports: &[String]) -> bool {
        if !self.enabled || !self.direction.can_tx() {
            return false;
        }
        if is_nmea2000 && !self.pass_nmea2000 {
            return false;
        }
        if !is_nmea2000 && !self.pass_nmea0183 {
            return false;
        }
        target_ports.is_empty() || target_ports.contains(&self.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrafficDirection {
    Tx,
    Rx,
}

#[derive(Debug, Clone)]
pub struct TrafficLogEntry {
    pub seq_id: u64,
    pub timestamp: String,
    pub port_id: String,
    pub port_name: String,
    pub source_name: String,
    pub direction: TrafficDirection,
    pub is_nmea2000: bool,
    pub raw_line: String,
}

#[derive(Debug, Clone, Default)]
pub struct PortStats {
    pub tx_packets: u64,
    pub tx_bytes: u64,
    pub rx_packets: u64,
    pub rx_bytes: u64,
    pub is_open: bool,
    pub status_message: String,
}

pub(crate) enum WorkerEvent {
    RxLine {
        port_id: String,
        port_name: String,
        line: String,
    },
    Status {
        port_id: String,
        is_open: bool,
        message: String,
    },
    TxSent {
        port_id: String,
        bytes: usize,
    },
}

/// Wire framing helpers for NMEA 0183 / NMEA 2000 / IEC 61162-450 transport streams.
pub struct WireCodec;

impl WireCodec {
    pub fn format_message(line: &str, omit_crlf: bool) -> String {
        if omit_crlf {
            line.to_string()
        } else {
            format!("{}\r\n", line)
        }
    }

    pub fn format_bytes(
        line: &str,
        omit_crlf: bool,
        cfg: &PortConfig,
        sensor_sfi: Option<&str>,
    ) -> Vec<u8> {
        if cfg.uses_iec_61162_450() {
            let sfi = iec61162_450::effective_port_sfi(&cfg.iec_61162_450_source_id, sensor_sfi);
            iec61162_450::encode_wire(line, sfi, cfg.iec_61162_450_include_timestamp, omit_crlf)
        } else {
            Self::format_message(line, omit_crlf).into_bytes()
        }
    }

    pub fn extract_complete_lines(rx_accum: &mut String) -> Vec<String> {
        let mut lines = Vec::new();
        while let Some(pos) = rx_accum.find('\n') {
            let line = rx_accum[..pos].trim().to_string();
            rx_accum.drain(..=pos);
            if !line.is_empty() {
                lines.push(line);
            }
        }
        lines
    }
}

pub fn format_wire_message(line: &str, omit_crlf: bool) -> String {
    WireCodec::format_message(line, omit_crlf)
}

pub fn format_wire_bytes_with_sfi(
    line: &str,
    omit_crlf: bool,
    cfg: &PortConfig,
    sensor_sfi: Option<&str>,
) -> Vec<u8> {
    WireCodec::format_bytes(line, omit_crlf, cfg, sensor_sfi)
}

pub fn format_wire_bytes(line: &str, omit_crlf: bool, cfg: &PortConfig) -> Vec<u8> {
    WireCodec::format_bytes(line, omit_crlf, cfg, None)
}

pub fn extract_complete_lines(rx_accum: &mut String) -> Vec<String> {
    WireCodec::extract_complete_lines(rx_accum)
}
