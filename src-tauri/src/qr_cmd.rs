//! Tauri IPC commands for offline QR generation, decoding, and LAN pairing URIs.

use base64::Engine;
use pdfcore::error::PdfError;
use serde::Serialize;
use std::net::IpAddr;
use url::Url;

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "bindings", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct QrGenerateResult {
    pub png_base64: String,
    pub svg: String,
}

/// Builds a compact pairing URI encoded inside the LAN sync host QR code.
pub fn format_lan_pairing_uri(ip: &str, port: u16, code: &str) -> String {
    format!("omnioffice://pair?ip={ip}&port={port}&code={code}")
}

/// Parses `omnioffice://pair?ip=...&port=...&code=...` into `(ip, port, code)`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_lan_pairing_uri(uri: &str) -> Option<(String, u16, String)> {
    let parsed = Url::parse(uri.trim()).ok()?;
    if parsed.scheme() != "omnioffice" || parsed.host_str() != Some("pair") {
        return None;
    }
    let mut ip: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut code: Option<String> = None;
    for (key, value) in parsed.query_pairs() {
        match key.as_ref() {
            "ip" => ip = Some(value.into_owned()),
            "port" => port = value.parse::<u16>().ok(),
            "code" => code = Some(value.into_owned()),
            _ => {}
        }
    }
    let ip = ip?;
    let _: IpAddr = ip.parse().ok()?;
    let port = port.filter(|p| *p > 0)?;
    let code = code.filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()))?;
    Some((ip, port, code))
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn qr_generate(payload: String, size_px: Option<u32>) -> Result<QrGenerateResult, PdfError> {
    let size = size_px.unwrap_or(256).clamp(64, 1024);
    let png = pdfcore::qr::encode_qr_png(&payload, size, [0, 0, 0, 255], [255, 255, 255, 255])?;
    let svg = pdfcore::qr::encode_qr_svg(&payload, size)?;
    Ok(QrGenerateResult { png_base64: base64::engine::general_purpose::STANDARD.encode(png), svg })
}

#[tauri::command]
#[cfg_attr(feature = "bindings", specta::specta)]
pub fn qr_decode_image(image_base64: String) -> Result<Option<String>, PdfError> {
    let raw = image_base64.trim();
    let encoded = raw.split_once(";base64,").map(|(_, data)| data).unwrap_or(raw);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| PdfError::InvalidInput(format!("Invalid base64 image: {error}")))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(PdfError::InvalidInput("QR image exceeds 8 MiB limit.".to_string()));
    }
    pdfcore::qr::decode_qr_image_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_pairing_uri_roundtrips_and_rejects_bad_inputs() {
        let uri = format_lan_pairing_uri("192.168.1.42", 49152, "123456");
        assert_eq!(uri, "omnioffice://pair?ip=192.168.1.42&port=49152&code=123456");
        assert_eq!(parse_lan_pairing_uri(&uri), Some(("192.168.1.42".to_string(), 49152, "123456".to_string())));

        assert_eq!(parse_lan_pairing_uri("https://pair?ip=192.168.1.42&port=49152&code=123456"), None);
        assert_eq!(parse_lan_pairing_uri("omnioffice://pair?ip=not-an-ip&port=49152&code=123456"), None);
        assert_eq!(parse_lan_pairing_uri("omnioffice://pair?ip=192.168.1.42&port=0&code=123456"), None);
        assert_eq!(parse_lan_pairing_uri("omnioffice://pair?ip=192.168.1.42&port=49152&code=12ab"), None);
    }
}
