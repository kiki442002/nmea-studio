use chrono::Utc;

use crate::protocols::nmea0183::compute_checksum;

/// Standard 6-byte IEC 61162-450 UDP datagram token header: `"UdPbC\0"`.
pub const IEC_450_HEADER_BYTES: &[u8; 6] = b"UdPbC\0";

/// Printable representation of the 6-byte IEC 61162-450 header for UI logs and inspector.
pub const IEC_450_HEADER_DISPLAY: &str = "UdPbC\\0";

/// Formats a 6-character IEC 61162-450 System Function ID (SFI) from a 2-letter talker ID
/// and a 1-based instance number (e.g. `("GP", 1)` -> `"GP0001"`, `("GP", 2)` -> `"GP0002"`).
pub fn format_sfi(talker: &str, instance_num: usize) -> String {
    let letters: String = talker
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let num = instance_num.clamp(1, 9999);
    if letters.len() == 2 {
        format!("{}{:04}", letters, num)
    } else {
        format!("II{:04}", num)
    }
}

/// Default System Function ID (SFI) derived from a 2-letter NMEA talker ID (e.g. `"GP"` -> `"GP0001"`).
pub fn default_sfi_for_talker(talker: &str) -> String {
    format_sfi(talker, 1)
}

/// Picks the next unused IEC 61162-450 SFI for `talker` (e.g. `GP0001`, then `GP0002`, `GP0003`, ...).
pub fn next_available_sfi<'a>(
    talker: &str,
    existing_sfis: impl IntoIterator<Item = &'a str>,
) -> String {
    let taken: Vec<String> = existing_sfis
        .into_iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();

    for n in 1..=9999 {
        let candidate = format_sfi(talker, n);
        if !taken.iter().any(|t| t == &candidate) {
            return candidate;
        }
    }
    format_sfi(talker, 9999)
}

/// Updates the 2-letter talker prefix of a standard `<AA><NNNN>` SFI while preserving its numeric suffix.
pub fn replace_sfi_talker_prefix(current_sfi: &str, new_talker: &str) -> String {
    let trimmed = current_sfi.trim();
    if trimmed.len() == 6
        && trimmed[..2].chars().all(|c| c.is_ascii_alphabetic())
        && trimmed[2..].chars().all(|c| c.is_ascii_digit())
    {
        if let Ok(num) = trimmed[2..].parse::<usize>() {
            return format_sfi(new_talker, num);
        }
    }
    default_sfi_for_talker(new_talker)
}

/// Resolves the effective SFI when combining a port's configured SFI with an optional per-sensor SFI.
/// If the port is set to `"AUTO"` (or empty), the sensor's SFI is used; otherwise the port's override wins.
pub fn effective_port_sfi<'a>(port_sfi: &'a str, sensor_sfi: Option<&'a str>) -> &'a str {
    let trimmed = port_sfi.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("AUTO") {
        if let Some(s) = sensor_sfi {
            let st = s.trim();
            if !st.is_empty() && !st.eq_ignore_ascii_case("AUTO") {
                return st;
            }
        }
    }
    port_sfi
}

/// Resolves the IEC 61162-450 Source Identification (SFI) for a given sentence.
///
/// If `configured_sfi` is empty or `"AUTO"` (case-insensitive), derives `<TALKER>0001`
/// from the sentence's 2-letter talker ID (e.g. `$GPGGA` -> `GP0001`, `!AIVDM` -> `AI0001`),
/// falling back to `II0001`.
pub fn resolve_source_id(configured_sfi: &str, sentence: &str) -> String {
    let sanitized: String = configured_sfi
        .trim()
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric() || *c == '-' || *c == '_'
        })
        .map(|c| c.to_ascii_uppercase())
        .collect();

    if !sanitized.is_empty() && sanitized != "AUTO" {
        return sanitized;
    }

    let trimmed = sentence.trim();
    if (trimmed.starts_with('$') || trimmed.starts_with('!'))
        && !trimmed.starts_with("$PCDIN,")
        && trimmed.len() >= 3
    {
        let talker = &trimmed[1..3];
        if talker.chars().all(|c| c.is_ascii_alphabetic()) {
            return format!("{}0001", talker.to_ascii_uppercase());
        }
    }

    "II0001".to_string()
}

/// Builds an IEC 61162-450 TAG block (`\s:<SFI>[,c:<ts>]*<CS>\`) for `sentence`.
pub fn build_tag_block(source_id: &str, sentence: &str, include_timestamp: bool) -> String {
    let sfi = resolve_source_id(source_id, sentence);
    let body = if include_timestamp {
        format!("s:{},c:{}", sfi, Utc::now().timestamp())
    } else {
        format!("s:{}", sfi)
    };
    let cs = compute_checksum(&body);
    format!("\\{}*{:02X}\\", body, cs)
}

/// Encapsulates a sentence into exact IEC 61162-450 UDP wire bytes:
/// `UdPbC\0\s:<SFI>[,c:<ts>]*<CS>\<sentence>\r\n` (omitting `\r\n` if `omit_crlf` is true).
pub fn encode_wire(
    sentence: &str,
    source_id: &str,
    include_timestamp: bool,
    omit_crlf: bool,
) -> Vec<u8> {
    let tag = build_tag_block(source_id, sentence, include_timestamp);
    let mut out =
        Vec::with_capacity(IEC_450_HEADER_BYTES.len() + tag.len() + sentence.len() + 2);
    out.extend_from_slice(IEC_450_HEADER_BYTES);
    out.extend_from_slice(tag.as_bytes());
    out.extend_from_slice(sentence.as_bytes());
    if !omit_crlf {
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// Formats an IEC 61162-450 frame as a printable string (with visible `UdPbC\0` prefix)
/// suitable for UI traffic logs, previews, and packet inspection.
pub fn encode_display(sentence: &str, source_id: &str, include_timestamp: bool) -> String {
    let tag = build_tag_block(source_id, sentence, include_timestamp);
    format!("{}{}{}", IEC_450_HEADER_DISPLAY, tag, sentence)
}

/// Extracts logical lines from a received UDP datagram, recognizing binary `UdPbC\0` headers.
pub fn extract_udp_datagram_lines(bytes: &[u8]) -> Vec<String> {
    if let Some(rest) = bytes.strip_prefix(IEC_450_HEADER_BYTES) {
        let text = String::from_utf8_lossy(rest);
        text.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| format!("{}{}", IEC_450_HEADER_DISPLAY, l))
            .collect()
    } else {
        let text = String::from_utf8_lossy(bytes);
        text.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .map(|l| l.to_string())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedIec450Frame<'a> {
    pub has_udpbc_header: bool,
    pub raw_tag_block: Option<&'a str>,
    pub tag_checksum_valid: Option<bool>,
    pub tag_checksum_display: Option<String>,
    pub source_id: Option<String>,
    pub timestamp: Option<String>,
    pub tag_params: Vec<(String, String)>,
    pub payload: &'a str,
}

/// Parses an IEC 61162-450 header (`UdPbC\0` binary or printable `UdPbC\0`) and/or TAG block (`\...*XX\`).
/// Returns `None` if the line is a plain sentence with no IEC 61162-450 header or TAG block.
pub fn parse_frame(raw_line: &str) -> Option<ParsedIec450Frame<'_>> {
    let trimmed = raw_line.trim();
    let (has_udpbc_header, mut rest) = if let Some(r) = trimmed.strip_prefix("UdPbC\0") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix(IEC_450_HEADER_DISPLAY) {
        (true, r)
    } else {
        (false, trimmed)
    };

    let mut raw_tag_block = None;
    let mut tag_checksum_valid = None;
    let mut tag_checksum_display = None;
    let mut source_id = None;
    let mut timestamp = None;
    let mut tag_params = Vec::new();

    if let Some(after_open) = rest.strip_prefix('\\') {
        if let Some(close_pos) = after_open.find('\\') {
            let tag_inner = &after_open[..close_pos];
            raw_tag_block = Some(tag_inner);
            rest = after_open[close_pos + 1..].trim();

            let (tag_body, cs_valid, cs_disp) =
                if let Some((body, cs_str)) = tag_inner.rsplit_once('*') {
                    let expected = compute_checksum(body);
                    let parsed = u8::from_str_radix(cs_str.trim(), 16).ok();
                    let valid = parsed == Some(expected);
                    (
                        body,
                        Some(valid),
                        format!("*{} (Expected {:02X})", cs_str.trim(), expected),
                    )
                } else {
                    (tag_inner, Some(false), "Missing *CS".to_string())
                };

            tag_checksum_valid = cs_valid;
            tag_checksum_display = Some(cs_disp);

            for part in tag_body.split(',') {
                if let Some((k, v)) = part.split_once(':') {
                    let key = k.trim();
                    let val = v.trim();
                    match key {
                        "s" => source_id = Some(val.to_string()),
                        "c" => timestamp = Some(val.to_string()),
                        _ => {}
                    }
                    tag_params.push((key.to_string(), val.to_string()));
                }
            }
        }
    }

    if !has_udpbc_header && raw_tag_block.is_none() {
        return None;
    }

    Some(ParsedIec450Frame {
        has_udpbc_header,
        raw_tag_block,
        tag_checksum_valid,
        tag_checksum_display,
        source_id,
        timestamp,
        tag_params,
        payload: rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_source_id_auto_and_custom() {
        assert_eq!(resolve_source_id("AUTO", "$GPGGA,123519*00"), "GP0001");
        assert_eq!(resolve_source_id("", "!AIVDM,1,1,,A,13P,0*00"), "AI0001");
        assert_eq!(resolve_source_id("auto", "$HCHDT,243.5,T*29"), "HC0001");
        assert_eq!(resolve_source_id("AUTO", "$PCDIN,01F112,00*00"), "II0001");
        assert_eq!(resolve_source_id("gp0042", "$GPGGA,123519*00"), "GP0042");
        assert_eq!(default_sfi_for_talker("sd"), "SD0001");
        assert_eq!(default_sfi_for_talker(""), "II0001");
        assert_eq!(format_sfi("gp", 2), "GP0002");
        assert_eq!(
            next_available_sfi("GP", ["GP0001", "GP0002", "HC0001"]),
            "GP0003"
        );
        assert_eq!(
            next_available_sfi("GP", ["GP0001", "GP0003"]),
            "GP0002"
        );
        assert_eq!(replace_sfi_talker_prefix("GP0002", "GN"), "GN0002");
        assert_eq!(effective_port_sfi("AUTO", Some("GP0002")), "GP0002");
        assert_eq!(effective_port_sfi("GP0099", Some("GP0002")), "GP0099");
    }

    #[test]
    fn test_encode_wire_and_extract_roundtrip() {
        let sentence = "$HCHDT,243.5,T*29";
        let wire = encode_wire(sentence, "HC0001", false, false);
        assert!(wire.starts_with(b"UdPbC\0\\s:HC0001*"));
        assert!(wire.ends_with(b"$HCHDT,243.5,T*29\r\n"));

        let lines = extract_udp_datagram_lines(&wire);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("UdPbC\\0\\s:HC0001*"));
        assert!(lines[0].ends_with("$HCHDT,243.5,T*29"));

        let parsed = parse_frame(&lines[0]).expect("should parse IEC 61162-450 frame");
        assert!(parsed.has_udpbc_header);
        assert_eq!(parsed.tag_checksum_valid, Some(true));
        assert_eq!(parsed.source_id.as_deref(), Some("HC0001"));
        assert_eq!(parsed.timestamp, None);
        assert_eq!(parsed.payload, "$HCHDT,243.5,T*29");
    }

    #[test]
    fn test_encode_with_timestamp_and_invalid_checksum() {
        let sentence = "$GPRMC,123519,A*00";
        let disp = encode_display(sentence, "AUTO", true);
        let parsed = parse_frame(&disp).expect("should parse frame with timestamp");
        assert!(parsed.has_udpbc_header);
        assert_eq!(parsed.tag_checksum_valid, Some(true));
        assert_eq!(parsed.source_id.as_deref(), Some("GP0001"));
        assert!(parsed.timestamp.is_some());
        assert_eq!(parsed.payload, sentence);

        let bad = "UdPbC\\0\\s:GP0001*FF\\$GPRMC,123519,A*00";
        let parsed_bad = parse_frame(bad).expect("should parse bad checksum frame");
        assert_eq!(parsed_bad.tag_checksum_valid, Some(false));

        assert!(parse_frame("$GPRMC,123519,A*00").is_none());
    }
}
