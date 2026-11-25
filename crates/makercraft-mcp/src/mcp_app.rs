//! SEP-1865 MCP App support for Antigravity (`ui://makercraft/dashboard.html`).

use makercraft_core::{dispatch, Command};
use serde_json::{json, Value};

pub const APP_URI: &str = "ui://makercraft/dashboard.html";
pub const APP_MIME: &str = "text/html;profile=mcp-app";
pub const TOOL_NAME: &str = "makercraft_dashboard";

const EMBEDDED_HTML: &str = include_str!("dashboard.html");

pub fn resource_entry() -> Value {
    json!({
        "uri": APP_URI,
        "name": "MakerCraft Dashboard",
        "description": "Interactive MakerCraft fabrication bench UI (Klipper, GRBL, Bus Pirate, G-code linter).",
        "mimeType": APP_MIME,
        "_meta": { "ui": { "prefersBorder": false } }
    })
}

pub fn load_html() -> String {
    if let Ok(path) = std::env::var("MAKERCRAFT_APP_HTML") {
        let trimmed = path.trim();
        if !trimmed.is_empty() {
            if let Ok(html) = std::fs::read_to_string(trimmed) {
                return html;
            }
        }
    }
    EMBEDDED_HTML.to_string()
}

pub fn resource_read() -> Value {
    json!({
        "contents": [
            {
                "uri": APP_URI,
                "mimeType": APP_MIME,
                "text": load_html(),
                "_meta": { "ui": { "prefersBorder": false } }
            }
        ]
    })
}

pub fn tool_spec() -> Value {
    json!({
        "name": TOOL_NAME,
        "title": "MakerCraft",
        "description": "Open the interactive MakerCraft fabrication bench dashboard (Klipper, GRBL CNC, Bus Pirate, G-code linter, and bench instruments).",
        "inputSchema": { "type": "object", "properties": {} },
        "_meta": {
            "ui": { "resourceUri": APP_URI },
            "com.google.antigravity/ui": {
                "entrypoints": [
                    { "type": "aux_pane", "title": "MakerCraft" },
                    { "type": "global", "title": "MakerCraft" }
                ]
            }
        }
    })
}

pub fn call_dashboard() -> Value {
    let status = dispatch(Command::Status);
    let printer = dispatch(Command::PrinterStatus);
    let cnc = dispatch(Command::CncStatus);
    let pins = dispatch(Command::BusPins);
    let instruments = dispatch(Command::InstrumentSources);

    let pr_state = printer["state"].as_str().unwrap_or("UNKNOWN");
    let cnc_state = cnc["state"].as_str().unwrap_or("UNKNOWN");
    let text = format!(
        "MakerCraft bench ready: Klipper printer {pr_state}, GRBL CNC {cnc_state}."
    );

    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": {
            "status": status,
            "printer": printer,
            "cnc": cnc,
            "pins": pins,
            "instruments": instruments
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makercraft_mcp_app_metadata_valid() {
        let spec = tool_spec();
        assert_eq!(spec["name"], TOOL_NAME);
        assert_eq!(spec["_meta"]["ui"]["resourceUri"], APP_URI);
        let read = resource_read();
        assert!(read["contents"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("<!doctype html>"));
    }
}
