use crate::protocols::{iec61162_450, nmea0183, nmea2000};

#[derive(Debug, Clone)]
pub struct DecodedPacketInfo {
    pub protocol: String,
    pub identifier: String,
    pub summary: String,
    pub checksum_valid: Option<bool>,
    pub fields: Vec<(String, String)>,
}

/// Unified packet classifier and decoder for NMEA 0183, NMEA 2000, and IEC 61162-450 frames.
pub struct PacketInspector;

impl PacketInspector {
    pub fn is_nmea2000(raw_line: &str) -> bool {
        let trimmed = raw_line.trim();
        let payload = iec61162_450::parse_frame(trimmed)
            .map(|p| p.payload)
            .unwrap_or(trimmed);
        payload.starts_with("$PCDIN,") || (!payload.starts_with('$') && !payload.starts_with('!'))
    }

    pub fn inspect(raw_line: &str) -> DecodedPacketInfo {
        let trimmed = raw_line.trim();
        if let Some(iec) = iec61162_450::parse_frame(trimmed) {
            return Self::inspect_iec450(&iec);
        }
        Self::inspect_inner(trimmed)
    }

    fn inspect_inner(line: &str) -> DecodedPacketInfo {
        if Self::is_nmea2000(line) {
            nmea2000::inspect_nmea2000(line)
        } else {
            nmea0183::inspect_nmea0183(line)
        }
    }

    fn inspect_iec450(iec: &iec61162_450::ParsedIec450Frame<'_>) -> DecodedPacketInfo {
        let inner = Self::inspect_inner(iec.payload);
        let mut fields = Self::build_iec450_fields(iec);
        fields.extend(inner.fields);

        let checksum_valid = match (iec.tag_checksum_valid, inner.checksum_valid) {
            (Some(a), Some(b)) => Some(a && b),
            (Some(a), None) => Some(a),
            (None, b) => b,
        };

        let prefix_tag = match &iec.source_id {
            Some(sfi) => format!("[450 s:{}] ", sfi),
            None => "[450] ".to_string(),
        };

        DecodedPacketInfo {
            protocol: format!("IEC 61162-450 / {}", inner.protocol),
            identifier: inner.identifier,
            summary: format!("{}{}", prefix_tag, inner.summary),
            checksum_valid,
            fields,
        }
    }

    fn build_iec450_fields(iec: &iec61162_450::ParsedIec450Frame<'_>) -> Vec<(String, String)> {
        let mut fields = Vec::with_capacity(iec.tag_params.len() + 2);
        if iec.has_udpbc_header {
            fields.push((
                "IEC 61162-450 Header".to_string(),
                "UdPbC\\0 (6-byte LWE Token)".to_string(),
            ));
        }
        for (k, v) in &iec.tag_params {
            let label = match k.as_str() {
                "s" => "TAG Source ID (s:)".to_string(),
                "c" => "TAG UNIX Timestamp (c:)".to_string(),
                "n" => "TAG Line Count (n:)".to_string(),
                "g" => "TAG Group (g:)".to_string(),
                "d" => "TAG Destination (d:)".to_string(),
                "t" => "TAG Text (t:)".to_string(),
                other => format!("TAG Parameter ({}:)", other),
            };
            fields.push((label, v.clone()));
        }
        if let Some(cs_disp) = &iec.tag_checksum_display {
            fields.push(("TAG Checksum".to_string(), cs_disp.clone()));
        }
        fields
    }
}

pub fn is_nmea2000_line(raw_line: &str) -> bool {
    PacketInspector::is_nmea2000(raw_line)
}

pub fn inspect_packet(raw_line: &str) -> DecodedPacketInfo {
    PacketInspector::inspect(raw_line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_nmea2000_line() {
        assert!(!is_nmea2000_line("$GPRMC,123519,A*00"));
        assert!(!is_nmea2000_line("!AIVDM,1,1,,A,13P,0*00"));
        assert!(is_nmea2000_line("$PCDIN,01F112,0008AF20,18,01*00"));
        assert!(is_nmea2000_line("12:35:19.120 T 09F8010C 80 79 D9 1C C0 A1 B2 FD"));
        assert!(is_nmea2000_line("A12345.678 12FF2 1F801 8079D91CC0A1B2FD"));
    }

    #[test]
    fn test_inspect_packet_routing() {
        let p0183 = inspect_packet("$HCHDT,243.5,T*29");
        assert_eq!(p0183.protocol, "NMEA 0183");
        assert_eq!(p0183.checksum_valid, Some(true));

        let pn2k_pcdin = inspect_packet("$PCDIN,01F112,0008AF20,18,0165A80000AEFFFC*59");
        assert!(pn2k_pcdin.protocol.contains("PCDIN"));
        assert_eq!(pn2k_pcdin.identifier, "PGN 127250");

        let pn2k_yd = inspect_packet("12:35:19.120 T 09F8010C 80 79 D9 1C C0 A1 B2 FD");
        assert!(pn2k_yd.protocol.contains("Yacht Devices"));
        assert_eq!(pn2k_yd.identifier, "PGN 129025");

        let iec450_0183 = iec61162_450::encode_display("$HCHDT,243.5,T*29", "HC0001", false);
        assert!(!is_nmea2000_line(&iec450_0183));
        let dec450 = inspect_packet(&iec450_0183);
        assert_eq!(dec450.protocol, "IEC 61162-450 / NMEA 0183");
        assert_eq!(dec450.identifier, "HCHDT");
        assert_eq!(dec450.checksum_valid, Some(true));
        assert!(dec450.summary.contains("[450 s:HC0001]"));
        assert!(dec450
            .fields
            .iter()
            .any(|(k, v)| k.contains("Source ID") && v == "HC0001"));

        let pcdin_body = "PCDIN,01F112,0008AF20,18,0165A80000AEFFFC";
        let pcdin_line = format!("${}*{:02X}", pcdin_body, nmea0183::compute_checksum(pcdin_body));
        let iec450_n2k = iec61162_450::encode_display(&pcdin_line, "II0001", false);
        assert!(is_nmea2000_line(&iec450_n2k));
        let dec450_n2k = inspect_packet(&iec450_n2k);
        assert!(dec450_n2k.protocol.starts_with("IEC 61162-450 /"));
        assert_eq!(dec450_n2k.identifier, "PGN 127250");
        assert_eq!(dec450_n2k.checksum_valid, Some(true));
    }
}
