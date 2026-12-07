//! Tier 11: Embedded Bring-Up (Serial Console, RP2040 UF2 / probe-rs / esptool)
//! and confirm-gated Live Job Delivery (Moonraker/OctoPrint/PrusaLink upload +
//! GRBL line-by-line streaming).
//!
//! All mutating operations (UF2 flash, printer upload, GRBL stream) require
//! `confirm == true` and return a structured dry-run receipt when `confirm == false`.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const HTTP_TIMEOUT_SECS: u64 = 5;

/// Bounded serial console exchange: optionally writes `send_line` (+ `\n`) and reads
/// available bytes for up to `read_ms` (clamped 50..=2000 ms).
#[must_use]
pub fn serial_exchange(
    port_opt: Option<String>,
    baud: u32,
    send_line_opt: Option<String>,
    read_ms: u64,
) -> Value {
    let port = port_opt.unwrap_or_default().trim().to_string();
    let baud = if baud == 0 { 115_200 } else { baud };
    let timeout_ms = read_ms.clamp(50, 2000);
    if port.is_empty() {
        return json!({
            "live": false,
            "port": "",
            "baud": baud,
            "lines": [],
            "error": "no serial port specified (scan ports with list_ports first)",
        });
    }

    let opened = serialport::new(port.clone(), baud)
        .timeout(Duration::from_millis(timeout_ms))
        .open();
    let mut stream = match opened {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "live": false,
                "port": port,
                "baud": baud,
                "lines": [],
                "error": format!("serial open failed: {e}"),
            });
        }
    };

    let sent = if let Some(line) = send_line_opt {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            let wire = format!("{trimmed}\n");
            if let Err(e) = stream.write_all(wire.as_bytes()) {
                return json!({
                    "live": false,
                    "port": port,
                    "baud": baud,
                    "error": format!("serial write failed: {e}"),
                });
            }
            Some(trimmed.to_string())
        } else {
            None
        }
    } else {
        None
    };

    let mut buf = [0u8; 4096];
    let (bytes_read, raw) = match stream.read(&mut buf) {
        Ok(n) => (n, String::from_utf8_lossy(&buf[..n]).to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => (0, String::new()),
        Err(e) => {
            return json!({
                "live": false,
                "port": port,
                "baud": baud,
                "sent": sent,
                "error": format!("serial read failed: {e}"),
            });
        }
    };

    let lines: Vec<String> = raw
        .lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    json!({
        "live": true,
        "port": port,
        "baud": baud,
        "sent": sent,
        "bytes_read": bytes_read,
        "lines": lines,
    })
}

fn probe_cli_version(bin: &str, arg: &str) -> Value {
    match Command::new(bin).arg(arg).output() {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let ver = if ver.is_empty() {
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .next()
                    .unwrap_or("installed")
                    .trim()
                    .to_string()
            } else {
                ver
            };
            json!({"available": true, "version": ver})
        }
        _ => json!({"available": false, "version": null}),
    }
}

/// Detect mounted RP2040 / RP2350 UF2 bootloader drives (`INFO_UF2.TXT` at root).
#[must_use]
pub fn detect_uf2_drives() -> Vec<Value> {
    let mut found = Vec::new();
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        for letter in b'D'..=b'Z' {
            candidates.push(PathBuf::from(format!("{}:\\", letter as char)));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        for base in ["/media", "/Volumes", "/run/media"] {
            if let Ok(rd) = std::fs::read_dir(base) {
                for entry in rd.flatten() {
                    candidates.push(entry.path());
                }
            }
        }
    }

    for root in candidates {
        let info_path = root.join("INFO_UF2.TXT");
        if info_path.is_file() {
            let info = std::fs::read_to_string(&info_path).unwrap_or_default();
            let model = info
                .lines()
                .find(|l| l.starts_with("Model:"))
                .unwrap_or("UF2 Bootloader")
                .trim()
                .to_string();
            found.push(json!({
                "drive": root.display().to_string(),
                "model": model,
            }));
        }
    }
    found
}

/// Probe installed MCU flasher toolchains (`probe-rs`, `elf2uf2-rs`, `picotool`, `esptool`, `cargo`)
/// and any currently mounted RP2040/RP2350 UF2 bootloader drives.
#[must_use]
pub fn mcu_probe_flashers() -> Value {
    let uf2_drives = detect_uf2_drives();
    json!({
        "tools": {
            "cargo": probe_cli_version("cargo", "--version"),
            "probe_rs": probe_cli_version("probe-rs", "--version"),
            "elf2uf2_rs": probe_cli_version("elf2uf2-rs", "--version"),
            "picotool": probe_cli_version("picotool", "version"),
            "esptool": probe_cli_version("esptool", "version"),
        },
        "uf2_drives": uf2_drives,
        "hint": "Hold BOOTSEL while plugging in a Raspberry Pi Pico to mount RPI-RP2 (INFO_UF2.TXT).",
    })
}

/// Confirm-gated RP2040/RP2350 UF2 flasher. Refuses unless target drive contains `INFO_UF2.TXT`.
#[must_use]
pub fn mcu_flash_uf2(uf2_path: &str, drive_opt: Option<String>, confirm: bool) -> Value {
    let src = Path::new(uf2_path.trim());
    if uf2_path.trim().is_empty() || !src.is_file() {
        return json!({
            "flashed": false,
            "confirmed": confirm,
            "error": format!("UF2 file not found: '{uf2_path}'"),
        });
    }
    if !src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("uf2"))
        .unwrap_or(false)
    {
        return json!({
            "flashed": false,
            "confirmed": confirm,
            "error": "file must have a .uf2 extension",
        });
    }

    let drive = match drive_opt
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
    {
        Some(d) => PathBuf::from(d),
        None => {
            let detected = detect_uf2_drives();
            match detected
                .first()
                .and_then(|v| v.get("drive"))
                .and_then(|s| s.as_str())
            {
                Some(d) => PathBuf::from(d),
                None => {
                    return json!({
                        "flashed": false,
                        "confirmed": confirm,
                        "error": "no UF2 bootloader drive (INFO_UF2.TXT) detected; hold BOOTSEL and replug Pico",
                    });
                }
            }
        }
    };

    if !drive.join("INFO_UF2.TXT").is_file() {
        return json!({
            "flashed": false,
            "confirmed": confirm,
            "drive": drive.display().to_string(),
            "error": "refused: target drive does not contain INFO_UF2.TXT (not a UF2 bootloader)",
        });
    }

    let fname = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("firmware.uf2");
    let dest = drive.join(fname);
    if !confirm {
        return json!({
            "flashed": false,
            "confirmed": false,
            "source": src.display().to_string(),
            "would_copy_to": dest.display().to_string(),
            "message": "confirm=true required to copy UF2 image to bootloader drive",
        });
    }

    match std::fs::copy(src, &dest) {
        Ok(bytes) => json!({
            "flashed": true,
            "confirmed": true,
            "source": src.display().to_string(),
            "dest": dest.display().to_string(),
            "bytes": bytes,
        }),
        Err(e) => json!({
            "flashed": false,
            "confirmed": true,
            "dest": dest.display().to_string(),
            "error": format!("UF2 copy failed: {e}"),
        }),
    }
}

/// Confirm-gated G-code upload to Moonraker, OctoPrint, or PrusaLink.
#[must_use]
pub fn printer_upload_gcode(
    firmware: &str,
    url_opt: Option<String>,
    api_key_opt: Option<String>,
    filename: &str,
    gcode: &str,
    start_print: bool,
    confirm: bool,
) -> Value {
    let fw = firmware.trim().to_ascii_lowercase();
    let base_url = url_opt
        .unwrap_or_default()
        .trim()
        .trim_end_matches('/')
        .to_string();
    let fname = if filename.trim().is_empty() {
        "makercraft_job.gcode"
    } else {
        filename.trim()
    };
    let endpoint = match fw.as_str() {
        "octoprint" => format!("{base_url}/api/files/local"),
        "prusalink" => format!("{base_url}/api/v1/files/local/{fname}"),
        _ => format!("{base_url}/server/files/upload"),
    };

    if !confirm {
        return json!({
            "uploaded": false,
            "confirmed": false,
            "firmware": fw,
            "endpoint": endpoint,
            "filename": fname,
            "bytes": gcode.len(),
            "start_print": start_print,
            "message": "confirm=true required to upload G-code to printer",
        });
    }
    if base_url.is_empty() {
        return json!({
            "uploaded": false,
            "confirmed": true,
            "firmware": fw,
            "error": "printer URL is empty",
        });
    }

    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .build()
    {
        Ok(c) => c,
        Err(e) => return json!({"uploaded": false, "error": format!("http client: {e}")}),
    };

    let api_key = api_key_opt.unwrap_or_default().trim().to_string();
    let resp = if fw == "prusalink" {
        let mut req = client
            .put(&endpoint)
            .header("Content-Type", "text/x.gcode")
            .header("Print-After-Upload", if start_print { "?1" } else { "?0" })
            .body(gcode.to_string());
        if !api_key.is_empty() {
            req = req.header("X-Api-Key", &api_key);
        }
        req.send()
    } else {
        let boundary = "----MakerCraftBoundary7MA4YWxkTrZu0gW";
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{fname}\"\r\nContent-Type: application/octet-stream\r\n\r\n{gcode}\r\n"
        );
        if start_print {
            body.push_str(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"print\"\r\n\r\ntrue\r\n"
            ));
        }
        body.push_str(&format!("--{boundary}--\r\n"));

        let mut req = client
            .post(&endpoint)
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
        if !api_key.is_empty() {
            req = req.header("X-Api-Key", &api_key);
        }
        req.send()
    };

    match resp {
        Ok(r) => {
            let status = r.status().as_u16();
            let ok = r.status().is_success();
            let text = r.text().unwrap_or_default();
            json!({
                "uploaded": ok,
                "confirmed": true,
                "firmware": fw,
                "endpoint": endpoint,
                "http_status": status,
                "response": text,
            })
        }
        Err(e) => json!({
            "uploaded": false,
            "confirmed": true,
            "firmware": fw,
            "endpoint": endpoint,
            "error": format!("upload request failed: {e}"),
        }),
    }
}

/// Confirm-gated line-by-line GRBL G-code streamer (max 500 executable lines per call).
/// Aborts immediately on `error:` or `ALARM:`.
#[must_use]
pub fn grbl_stream_gcode(port_opt: Option<String>, gcode: &str, confirm: bool) -> Value {
    let lines: Vec<String> = gcode
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        return json!({
            "streamed": false,
            "confirmed": confirm,
            "error": "no executable G-code lines to stream",
        });
    }
    if lines.len() > 500 {
        return json!({
            "streamed": false,
            "confirmed": confirm,
            "line_count": lines.len(),
            "error": "program exceeds 500-line safety cap for synchronous streaming",
        });
    }

    let port = port_opt.unwrap_or_default().trim().to_string();
    if !confirm {
        return json!({
            "streamed": false,
            "confirmed": false,
            "port": port,
            "line_count": lines.len(),
            "preview_first_5": lines.iter().take(5).cloned().collect::<Vec<_>>(),
            "message": "confirm=true required to stream G-code to GRBL controller",
        });
    }
    if port.is_empty() {
        return json!({
            "streamed": false,
            "confirmed": true,
            "error": "no GRBL serial port specified",
        });
    }

    let opened = serialport::new(port.clone(), 115_200)
        .timeout(Duration::from_millis(2000))
        .open();
    let mut stream = match opened {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "streamed": false,
                "confirmed": true,
                "port": port,
                "error": format!("serial open failed: {e}"),
            });
        }
    };

    let mut drain = [0u8; 512];
    let _ = stream.read(&mut drain);

    let mut sent_count = 0usize;
    let mut buf = [0u8; 256];
    for (idx, line) in lines.iter().enumerate() {
        let wire = format!("{line}\n");
        if let Err(e) = stream.write_all(wire.as_bytes()) {
            return json!({
                "streamed": false,
                "confirmed": true,
                "port": port,
                "lines_sent": sent_count,
                "failed_at_line": idx + 1,
                "error": format!("write failed: {e}"),
            });
        }
        let reply = match stream.read(&mut buf) {
            Ok(n) => String::from_utf8_lossy(&buf[..n]).trim().to_string(),
            Err(e) => {
                return json!({
                    "streamed": false,
                    "confirmed": true,
                    "port": port,
                    "lines_sent": sent_count,
                    "failed_at_line": idx + 1,
                    "error": format!("read reply failed: {e}"),
                });
            }
        };
        if reply.contains("error:") || reply.contains("ALARM:") {
            return json!({
                "streamed": false,
                "confirmed": true,
                "port": port,
                "lines_sent": sent_count,
                "failed_at_line": idx + 1,
                "grbl_reply": reply,
                "error": "GRBL reported error/alarm; streaming halted",
            });
        }
        sent_count += 1;
    }

    json!({
        "streamed": true,
        "confirmed": true,
        "port": port,
        "lines_sent": sent_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_gates_prevent_unconfirmed_mutations() {
        let up = printer_upload_gcode(
            "moonraker",
            Some("http://127.0.0.1:9".to_string()),
            None,
            "test.gcode",
            "G21\nG90\nM2",
            false,
            false,
        );
        assert_eq!(up.get("confirmed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(up.get("uploaded").and_then(|v| v.as_bool()), Some(false));

        let st = grbl_stream_gcode(Some("COM99".to_string()), "G21\nG90\nG0 Z10\nM2", false);
        assert_eq!(st.get("confirmed").and_then(|v| v.as_bool()), Some(false));
        assert_eq!(st.get("line_count").and_then(|v| v.as_u64()), Some(4));

        let fl = mcu_flash_uf2("nonexistent.uf2", None, false);
        assert_eq!(fl.get("flashed").and_then(|v| v.as_bool()), Some(false));
    }

    #[test]
    fn mcu_probe_and_serial_exchange_never_panic() {
        let probe = mcu_probe_flashers();
        assert!(probe.get("tools").is_some());
        let ser = serial_exchange(Some("DEMO_NO_PORT_000".to_string()), 115_200, None, 100);
        assert_eq!(ser.get("live").and_then(|v| v.as_bool()), Some(false));
    }
}
