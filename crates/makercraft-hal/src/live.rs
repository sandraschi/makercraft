//! MakerCraft live hardware bridges (v2, read-only).
//!
//! - Moonraker HTTP (Klipper) with a 3 s timeout, `Demo` fallback.
//! - GRBL `?` status over serial (115200 8N1), `Demo` fallback. Never sends motion.
//! - Bus Pirate identity over serial (text mode `i`), `Demo` fallback. Read-only.
//! - Generic SCPI instrument (`*IDN?`) over TCP for oscilloscopes / PSUs / DMMs.
//! - 4-pin logic sampler: deterministic `Demo` pattern until SUMP lands (v3).
//!
//! Every function is sync (GUI-paint safe), never panics, and returns
//! `serde_json::Value` with `"live": bool` so callers can tell oracle
//! from hardware. No hardware is required for `cargo test`.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::time::Duration;

use super::{BusPiratePinState, HardwareAdapter};

const MOONRAKER_DEFAULT: &str = "http://127.0.0.1:7125";
const HTTP_TIMEOUT_SECS: u64 = 3;
const SERIAL_TIMEOUT_MS: u64 = 1500;

/// Explicit arg > env var > built-in default (empty default = Demo).
fn resolve_opt(explicit: Option<String>, env_key: &str) -> String {
    if let Some(v) = explicit {
        if !v.trim().is_empty() {
            return v;
        }
    }
    std::env::var(env_key).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Moonraker (Klipper HTTP)
// ---------------------------------------------------------------------------

/// Live Klipper telemetry via Moonraker. `url` like `http://printer:7125`.
#[must_use]
pub fn printer_live(url_opt: Option<String>) -> Value {
    let url = {
        let v = resolve_opt(url_opt, "MOONRAKER_URL");
        if v.is_empty() {
            MOONRAKER_DEFAULT.to_string()
        } else {
            v
        }
    };
    let base = url.trim_end_matches('/');
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .build();
    let client = match client {
        Ok(c) => c,
        Err(e) => return demo_printer(&url, &format!("http client: {e}")),
    };
    let server: Value = client
        .get(format!("{base}/server/info"))
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    let printer: Value = client
        .get(format!("{base}/printer/info"))
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    if server.is_null() && printer.is_null() {
        return demo_printer(
            &url,
            "moonraker unreachable (is Klipper + Moonraker up? set MOONRAKER_URL)",
        );
    }
    let objects: Value = client
        .get(format!(
            "{base}/printer/objects/query?extruder&heater_bed&toolhead&print_stats"
        ))
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    let mock = HardwareAdapter::mock_klipper_printer();
    json!({
        "live": true,
        "firmware": "klipper-moonraker",
        "url": url,
        "machine_type": "Klipper3DPrinter",
        "is_connected": true,
        "toolhead_fallback_mm": [mock.toolhead_x_mm, mock.toolhead_y_mm, mock.toolhead_z_mm],
        "server": server,
        "printer": printer,
        "objects": objects,
    })
}

/// Live OctoPrint telemetry (`/api/version` + `/api/printer`). Demo when unreachable.
#[must_use]
pub fn printer_octoprint(url_opt: Option<String>, api_key_opt: Option<String>) -> Value {
    let url = {
        let v = resolve_opt(url_opt, "OCTOPRINT_URL");
        if v.is_empty() {
            "http://127.0.0.1:5000".to_string()
        } else {
            v
        }
    };
    let key = resolve_opt(api_key_opt, "OCTOPRINT_API_KEY");
    let base = url.trim_end_matches('/');
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .build()
    else {
        return json!({"live": false, "firmware": "octoprint", "url": url, "error": "http client init failed"});
    };
    let mut ver_req = client.get(format!("{base}/api/version"));
    let mut prn_req = client.get(format!("{base}/api/printer"));
    if !key.is_empty() {
        ver_req = ver_req.header("X-Api-Key", &key);
        prn_req = prn_req.header("X-Api-Key", &key);
    }
    let version: Value = ver_req
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    let printer: Value = prn_req
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    if version.is_null() && printer.is_null() {
        let mock = HardwareAdapter::mock_klipper_printer();
        return json!({
            "live": false,
            "firmware": "octoprint",
            "url": url,
            "error": "octoprint unreachable (set OCTOPRINT_URL / OCTOPRINT_API_KEY)",
            "demo_temp_c": mock.extruder_or_spindle_temp,
        });
    }
    json!({
        "live": true,
        "firmware": "octoprint",
        "url": url,
        "version": version,
        "printer": printer,
    })
}

/// Live PrusaLink telemetry (`/api/v1/status`). Demo when unreachable.
#[must_use]
pub fn printer_prusalink(url_opt: Option<String>, api_key_opt: Option<String>) -> Value {
    let url = {
        let v = resolve_opt(url_opt, "PRUSALINK_URL");
        if v.is_empty() {
            "http://127.0.0.1:8080".to_string()
        } else {
            v
        }
    };
    let key = resolve_opt(api_key_opt, "PRUSALINK_API_KEY");
    let base = url.trim_end_matches('/');
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .build()
    else {
        return json!({"live": false, "firmware": "prusalink", "url": url, "error": "http client init failed"});
    };
    let mut req = client.get(format!("{base}/api/v1/status"));
    if !key.is_empty() {
        req = req.header("X-Api-Key", &key);
    }
    let status: Value = req
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .unwrap_or(Value::Null);
    if status.is_null() {
        return json!({
            "live": false,
            "firmware": "prusalink",
            "url": url,
            "error": "prusalink unreachable (set PRUSALINK_URL / PRUSALINK_API_KEY)",
            "demo_state": "IDLE",
        });
    }
    json!({
        "live": true,
        "firmware": "prusalink",
        "url": url,
        "status": status,
    })
}

/// Probe a Marlin printer over serial (`M115` firmware info, read-only). Demo when missing.
#[must_use]
pub fn printer_marlin(port_opt: Option<String>) -> Value {
    let port_name = resolve_opt(port_opt, "MARLIN_PORT");
    if port_name.is_empty() {
        return json!({
            "live": false,
            "firmware": "marlin",
            "port": "",
            "error": "no MARLIN_PORT configured; returning Demo status",
            "demo_firmware": "Marlin 2.1.2 (Demo)",
        });
    }
    let port = serialport::new(&port_name, 115_200)
        .timeout(Duration::from_millis(SERIAL_TIMEOUT_MS))
        .open();
    let mut port = match port {
        Ok(p) => p,
        Err(e) => {
            return json!({
                "live": false,
                "firmware": "marlin",
                "port": port_name,
                "error": format!("serial open: {e}"),
            });
        }
    };
    let _ = port.write_all(b"M115\n");
    let _ = port.flush();
    let mut buf = [0u8; 512];
    let n = port.read(&mut buf).unwrap_or(0);
    let reply = String::from_utf8_lossy(&buf[..n]).trim().to_string();
    json!({
        "live": !reply.is_empty(),
        "firmware": "marlin",
        "port": port_name,
        "m115_reply": reply,
    })
}

fn demo_printer(url: &str, error: &str) -> Value {
    let mock = HardwareAdapter::mock_klipper_printer();
    json!({
        "live": false,
        "url": url,
        "machine_type": "Klipper3DPrinter",
        "is_connected": false,
        "state": mock.state,
        "toolhead_mm": [mock.toolhead_x_mm, mock.toolhead_y_mm, mock.toolhead_z_mm],
        "extruder_c": mock.extruder_or_spindle_temp,
        "target_c": mock.target_temp,
        "error": error,
        "hint": "set MOONRAKER_URL=http://<printer>:7125 or power on the Ender-3 rig",
    })
}

// ---------------------------------------------------------------------------
// GRBL (serial `?`, read-only)
// ---------------------------------------------------------------------------

/// Probe a GRBL controller with `?` (status report). Never sends motion.
#[must_use]
pub fn cnc_probe(port_opt: Option<String>) -> Value {
    let port = resolve_opt(port_opt, "GRBL_PORT");
    if port.is_empty() {
        return demo_cnc(
            "",
            "no port given (set GRBL_PORT, e.g. COM4 or /dev/ttyUSB0)",
        );
    }
    let opened = serialport::new(port.clone(), 115_200)
        .timeout(Duration::from_millis(SERIAL_TIMEOUT_MS))
        .open();
    let mut stream = match opened {
        Ok(s) => s,
        Err(e) => return demo_cnc(&port, &format!("serial open failed: {e}")),
    };
    // DTR open resets most 3018 controllers: drain the boot banner first
    // (grbl-mcp oracle: ~2 s), then ask. Best-effort - the `?` below is
    // the real gate.
    let mut drain = [0u8; 512];
    let _ = stream.read(&mut drain);
    if stream.write_all(b"?").is_err() {
        return demo_cnc(&port, "serial write failed");
    }
    let mut buf = vec![0u8; 256];
    let raw = match stream.read(&mut buf) {
        Ok(0) => String::new(),
        Ok(n) => String::from_utf8_lossy(&buf[..n]).to_string(),
        Err(e) => return demo_cnc(&port, &format!("serial read failed/timeout: {e}")),
    };
    if !raw.contains('<') {
        return demo_cnc(
            &port,
            "no status report in reply (controller still booting?)",
        );
    }
    let state = parse_grbl_state(&raw);
    let (mpos, wpos) = parse_grbl_positions(&raw);
    // Best-effort firmware identity; a failed `$I` never fails the probe.
    let mut info_buf = [0u8; 256];
    let firmware = if stream.write_all(b"$I\n").is_ok() {
        match stream.read(&mut info_buf) {
            Ok(0) => String::new(),
            Ok(n) => String::from_utf8_lossy(&info_buf[..n])
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" "),
            Err(_) => String::new(),
        }
    } else {
        String::new()
    };
    let mock = HardwareAdapter::mock_grbl_cnc();
    json!({
        "live": true,
        "port": port,
        "machine_type": "GrblCncRouter",
        "is_connected": true,
        "state": state,
        "machine_pos": mpos.map(|(x, y, z)| vec![x, y, z]),
        "work_pos": wpos.map(|(x, y, z)| vec![x, y, z]),
        "firmware": firmware,
        "raw": raw,
        "spindle_rpm_fallback": mock.extruder_or_spindle_temp,
    })
}

fn parse_grbl_state(raw: &str) -> String {
    let s = raw.trim();
    let inner = s.strip_prefix('<').unwrap_or(s);
    let end = inner.find(['|', '>']).unwrap_or(inner.len());
    normalize_grbl_state(inner[..end].trim())
}

/// Normalize GRBL state + sub-states (`Hold:0`, `Door:3`) the way the
/// firmware means them. Pure - cross-checked against the `grbl-mcp` oracle.
fn normalize_grbl_state(s: &str) -> String {
    let head = s.split(':').next().unwrap_or("");
    match head {
        "Idle" | "Run" | "Hold" | "Jog" | "Alarm" | "Door" | "Check" | "Home" | "Sleep" => {
            head.to_string()
        }
        _ if head.is_empty() => "UNKNOWN".to_string(),
        _ => s.to_string(),
    }
}

/// A parsed XYZ triple, if the report carried one.
type GrblPos = Option<(f64, f64, f64)>;

/// Extract `MPos:` and `WPos:` triples from a `<...>` status report. Pure.
fn parse_grbl_positions(raw: &str) -> (GrblPos, GrblPos) {
    let inner = raw.trim().strip_prefix('<').unwrap_or(raw.trim());
    let mut mpos = None;
    let mut wpos = None;
    for field in inner.split(['|', '>']) {
        if let Some(p) = field.strip_prefix("MPos:") {
            mpos = parse_triple(p);
        } else if let Some(p) = field.strip_prefix("WPos:") {
            wpos = parse_triple(p);
        }
    }
    (mpos, wpos)
}

fn parse_triple(s: &str) -> Option<(f64, f64, f64)> {
    let mut it = s.split(',');
    let x: f64 = it.next()?.trim().parse().ok()?;
    let y: f64 = it.next()?.trim().parse().ok()?;
    let z: f64 = it.next()?.trim().parse().ok()?;
    Some((x, y, z))
}

fn demo_cnc(port: &str, error: &str) -> Value {
    let mock = HardwareAdapter::mock_grbl_cnc();
    let ports: Vec<String> = serialport::available_ports()
        .map(|list| list.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default();
    json!({
        "live": false,
        "port": port,
        "machine_type": "GrblCncRouter",
        "is_connected": false,
        "state": mock.state,
        "toolhead_mm": [mock.toolhead_x_mm, mock.toolhead_y_mm, mock.toolhead_z_mm],
        "available_ports": ports,
        "error": error,
        "hint": "set GRBL_PORT to the 3018 USB serial port; read-only `?` probe, no motion ever",
    })
}

// ---------------------------------------------------------------------------
// Bus Pirate (serial text-mode identity, read-only)
// ---------------------------------------------------------------------------

/// Identify a Bus Pirate over serial (text-mode `i`). Pin levels stay mock
/// until binary-mode ADC lands; this call never drives pins.
#[must_use]
pub fn bus_probe(port_opt: Option<String>) -> Value {
    let port = resolve_opt(port_opt, "BUS_PIRATE_PORT");
    if port.is_empty() {
        return demo_bus("", "no port given (set BUS_PIRATE_PORT)");
    }
    let opened = serialport::new(port.clone(), 115_200)
        .timeout(Duration::from_millis(SERIAL_TIMEOUT_MS))
        .open();
    let mut stream = match opened {
        Ok(s) => s,
        Err(e) => return demo_bus(&port, &format!("serial open failed: {e}")),
    };
    if stream.write_all(b"i\n").is_err() {
        return demo_bus(&port, "serial write failed");
    }
    let mut buf = vec![0u8; 512];
    let banner = match stream.read(&mut buf) {
        Ok(0) => String::new(),
        Ok(n) => String::from_utf8_lossy(&buf[..n]).to_string(),
        Err(e) => return demo_bus(&port, &format!("serial read failed/timeout: {e}")),
    };
    json!({
        "live": true,
        "port": port,
        "banner": banner,
        "pins": HardwareAdapter::mock_bus_pirate(),
        "note": "pin levels are still the Demo oracle; binary-mode ADC lands in v3",
    })
}

fn demo_bus(port: &str, error: &str) -> Value {
    let pins: Vec<BusPiratePinState> = HardwareAdapter::mock_bus_pirate();
    let ports: Vec<String> = serialport::available_ports()
        .map(|list| list.into_iter().map(|p| p.port_name).collect())
        .unwrap_or_default();
    json!({
        "live": false,
        "port": port,
        "pins": pins,
        "available_ports": ports,
        "error": error,
        "hint": "set BUS_PIRATE_PORT to the Bus Pirate v4 USB serial port @3.3V",
    })
}

// ---------------------------------------------------------------------------
// SCPI instrument (oscilloscope / PSU / DMM over TCP, `*IDN?`)
// ---------------------------------------------------------------------------

/// Identify any SCPI instrument over TCP (`*IDN?`). Covers oscilloscopes,
/// bench PSUs, and DMMs with LAN (VXI-11 raw). Demo when unreachable.
#[must_use]
pub fn scope_idn(addr_opt: Option<String>) -> Value {
    let addr = resolve_opt(addr_opt, "SCOPE_ADDR");
    if addr.is_empty() {
        return demo_scope("", "no addr given (set SCOPE_ADDR, e.g. 192.168.1.50:5025)");
    }
    let socket: std::net::SocketAddr = match addr.parse() {
        Ok(a) => a,
        Err(e) => return demo_scope(&addr, &format!("bad addr (want ip:port): {e}")),
    };
    let stream = std::net::TcpStream::connect_timeout(&socket, Duration::from_secs(2));
    let stream = match stream {
        Ok(s) => s,
        Err(e) => return demo_scope(&addr, &format!("tcp connect failed: {e}")),
    };
    let mut stream = stream;
    if stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .is_err()
    {
        return demo_scope(&addr, "set_read_timeout failed");
    }
    if stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .is_err()
    {
        return demo_scope(&addr, "set_write_timeout failed");
    }
    if stream.write_all(b"*IDN?\n").is_err() {
        return demo_scope(&addr, "scpi write failed");
    }
    let mut line = String::new();
    let mut reader = std::io::BufReader::new(&stream);
    let idn = match reader.read_line(&mut line) {
        Ok(0) => String::new(),
        Ok(_) => line.trim().to_string(),
        Err(e) => return demo_scope(&addr, &format!("scpi read failed: {e}")),
    };
    if idn.is_empty() {
        return demo_scope(&addr, "empty *IDN? reply");
    }
    json!({
        "live": true,
        "addr": addr,
        "idn": idn,
        "waveform_hint": "use logic.capture for the Demo 4-pin pattern; SCPI waveform fetch lands in v3",
    })
}

fn demo_scope(addr: &str, error: &str) -> Value {
    json!({
        "live": false,
        "addr": addr,
        "idn": "DEMO,SCOPE,0,v2-demo",
        "waveform": demo_sine_8(),
        "error": error,
        "hint": "set SCOPE_ADDR=<scope-lan-ip>:5025; Demo trace is an 8-sample sine",
    })
}

fn demo_sine_8() -> Vec<f64> {
    let mut out = Vec::with_capacity(8);
    let mut i = 0;
    while i < 8 {
        let v = ((i as f64) * std::f64::consts::PI / 4.0).sin();
        out.push((v * 100.0).round() / 100.0);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Generic SCPI TCP helper + DMM / Function Generator read-only probes
// ---------------------------------------------------------------------------

fn scpi_query_lines(addr: &str, commands: &[&str]) -> Result<Vec<String>, String> {
    let socket: std::net::SocketAddr = addr
        .parse()
        .map_err(|e| format!("bad addr (want ip:port): {e}"))?;
    let mut stream = std::net::TcpStream::connect_timeout(&socket, Duration::from_secs(2))
        .map_err(|e| format!("tcp connect failed: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "set_read_timeout failed".to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|_| "set_write_timeout failed".to_string())?;

    let mut out = Vec::with_capacity(commands.len());
    for cmd in commands {
        let line_cmd = format!("{cmd}\n");
        stream
            .write_all(line_cmd.as_bytes())
            .map_err(|e| format!("scpi write failed ({cmd}): {e}"))?;
        let mut line = String::new();
        let mut reader = std::io::BufReader::new(&stream);
        let reply = match reader.read_line(&mut line) {
            Ok(0) => String::new(),
            Ok(_) => line.trim().to_string(),
            Err(e) => return Err(format!("scpi read failed ({cmd}): {e}")),
        };
        out.push(reply);
    }
    Ok(out)
}

/// Probe a bench digital multimeter via SCPI over TCP (`*IDN?`, `MEAS:VOLT:DC?`).
/// Read-only; falls back to Demo when unreachable.
#[must_use]
pub fn dmm_scpi(addr_opt: Option<String>) -> Value {
    let addr = resolve_opt(addr_opt, "DMM_ADDR");
    if addr.is_empty() {
        return json!({
            "live": false,
            "addr": "",
            "instrument": "multimeter",
            "idn": "DEMO,DMM,0,v3-demo",
            "dc_volts": 5.012,
            "unit": "VDC",
            "error": "no addr given (set DMM_ADDR, e.g. 192.168.1.51:5025)",
        });
    }
    match scpi_query_lines(&addr, &["*IDN?", "MEAS:VOLT:DC?"]) {
        Ok(replies) => {
            let idn = replies.first().cloned().unwrap_or_default();
            let raw_v = replies.get(1).cloned().unwrap_or_default();
            let dc_volts = raw_v.parse::<f64>().ok();
            json!({
                "live": !idn.is_empty(),
                "addr": addr,
                "instrument": "multimeter",
                "idn": idn,
                "dc_volts": dc_volts,
                "raw_measurement": raw_v,
                "unit": "VDC",
            })
        }
        Err(e) => json!({
            "live": false,
            "addr": addr,
            "instrument": "multimeter",
            "idn": "DEMO,DMM,0,v3-demo",
            "dc_volts": 5.012,
            "unit": "VDC",
            "error": e,
        }),
    }
}

/// Probe a bench function generator via SCPI over TCP (`*IDN?`, `FREQ?`, `VOLT?`).
/// Read-only; falls back to Demo when unreachable.
#[must_use]
pub fn fgen_scpi(addr_opt: Option<String>) -> Value {
    let addr = resolve_opt(addr_opt, "FGEN_ADDR");
    if addr.is_empty() {
        return json!({
            "live": false,
            "addr": "",
            "instrument": "function-generator",
            "idn": "DEMO,FGEN,0,v3-demo",
            "freq_hz": 1000.0,
            "amplitude_vpp": 2.5,
            "error": "no addr given (set FGEN_ADDR, e.g. 192.168.1.52:5025)",
        });
    }
    match scpi_query_lines(&addr, &["*IDN?", "FREQ?", "VOLT?"]) {
        Ok(replies) => {
            let idn = replies.first().cloned().unwrap_or_default();
            let raw_freq = replies.get(1).cloned().unwrap_or_default();
            let raw_volt = replies.get(2).cloned().unwrap_or_default();
            json!({
                "live": !idn.is_empty(),
                "addr": addr,
                "instrument": "function-generator",
                "idn": idn,
                "freq_hz": raw_freq.parse::<f64>().ok(),
                "amplitude_vpp": raw_volt.parse::<f64>().ok(),
                "raw_freq": raw_freq,
                "raw_volt": raw_volt,
            })
        }
        Err(e) => json!({
            "live": false,
            "addr": addr,
            "instrument": "function-generator",
            "idn": "DEMO,FGEN,0,v3-demo",
            "freq_hz": 1000.0,
            "amplitude_vpp": 2.5,
            "error": e,
        }),
    }
}

/// Enumerate locally attached serial/COM ports without opening them.
#[must_use]
pub fn list_serial_ports() -> Value {
    match serialport::available_ports() {
        Ok(ports) => {
            let items: Vec<Value> = ports
                .into_iter()
                .map(|p| match p.port_type {
                    serialport::SerialPortType::UsbPort(u) => json!({
                        "port_name": p.port_name,
                        "kind": "usb",
                        "vid": u.vid,
                        "pid": u.pid,
                        "manufacturer": u.manufacturer,
                        "product": u.product,
                        "serial_number": u.serial_number,
                    }),
                    serialport::SerialPortType::PciPort => json!({
                        "port_name": p.port_name,
                        "kind": "pci",
                    }),
                    serialport::SerialPortType::BluetoothPort => json!({
                        "port_name": p.port_name,
                        "kind": "bluetooth",
                    }),
                    serialport::SerialPortType::Unknown => json!({
                        "port_name": p.port_name,
                        "kind": "unknown",
                    }),
                })
                .collect();
            json!({
                "ok": true,
                "count": items.len(),
                "ports": items,
            })
        }
        Err(e) => json!({
            "ok": false,
            "count": 0,
            "ports": [],
            "error": format!("serial enumeration failed: {e}"),
        }),
    }
}

/// Send a confirm-gated GRBL relative jog (`$J=G91 ...`) or work-zero (`G92 X0 Y0 Z0`).
/// Never moves the machine unless `confirm` is `true`.
#[must_use]
pub fn grbl_jog(
    port_opt: Option<String>,
    axis: &str,
    step_mm: f64,
    feed_mm_min: f64,
    confirm: bool,
) -> Value {
    let axis_up = axis.trim().to_ascii_uppercase();
    let gcode = if axis_up == "ZERO" {
        "G92 X0 Y0 Z0".to_string()
    } else if matches!(axis_up.as_str(), "X" | "Y" | "Z") {
        if !step_mm.is_finite() || step_mm.abs() > 50.0 || step_mm == 0.0 {
            return json!({
                "live": false,
                "confirmed": confirm,
                "error": "step_mm must be finite, non-zero, and within [-50, 50] mm",
            });
        }
        let feed = if feed_mm_min.is_finite() && feed_mm_min > 0.0 {
            feed_mm_min.clamp(10.0, 3000.0)
        } else {
            600.0
        };
        format!("$J=G91 {axis_up}{step_mm:.3} F{feed:.0}")
    } else {
        return json!({
            "live": false,
            "confirmed": confirm,
            "error": format!("unsupported axis '{axis}' (expected X, Y, Z, or ZERO)"),
        });
    };

    let port = resolve_opt(port_opt, "GRBL_PORT");
    if !confirm {
        return json!({
            "live": false,
            "confirmed": false,
            "port": port,
            "would_send": gcode,
            "message": "confirm=true required before sending GRBL motion/zero command",
        });
    }
    if port.is_empty() {
        return json!({
            "live": false,
            "confirmed": true,
            "port": "",
            "would_send": gcode,
            "error": "no port given (set GRBL_PORT, e.g. COM4 or /dev/ttyUSB0)",
        });
    }
    let opened = serialport::new(port.clone(), 115_200)
        .timeout(Duration::from_millis(SERIAL_TIMEOUT_MS))
        .open();
    let mut stream = match opened {
        Ok(s) => s,
        Err(e) => {
            return json!({
                "live": false,
                "confirmed": true,
                "port": port,
                "would_send": gcode,
                "error": format!("serial open failed: {e}"),
            });
        }
    };
    let mut drain = [0u8; 512];
    let _ = stream.read(&mut drain);
    let wire = format!("{gcode}\n");
    if stream.write_all(wire.as_bytes()).is_err() {
        return json!({
            "live": false,
            "confirmed": true,
            "port": port,
            "sent": gcode,
            "error": "serial write failed",
        });
    }
    let reply = read_grbl_reply(&mut stream).unwrap_or_else(|e| format!("read timeout/err: {e}"));
    json!({
        "live": true,
        "confirmed": true,
        "port": port,
        "sent": gcode,
        "reply": reply,
    })
}

/// Read until GRBL has answered a line (`ok`, `error:` or `ALARM:`), however the bytes arrive.
/// Returns what came if it stops before that; an error only when nothing came at all.
pub(crate) fn read_grbl_reply(from: &mut dyn Read) -> std::io::Result<String> {
    let mut got: Vec<u8> = Vec::new();
    let mut buf = [0u8; 256];
    while got.len() < 4096 {
        match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if got.is_empty() => return Err(e),
            Err(_) => break,
        }
        let text = String::from_utf8_lossy(&got);
        let whole = text.rfind('\n').map_or("", |end| &text[..end]);
        if whole.lines().any(|l| {
            let l = l.trim();
            l == "ok" || l.starts_with("error:") || l.starts_with("ALARM:")
        }) {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&got).trim().to_string())
}

/// Whether a reply says that GRBL took the line.
pub(crate) fn grbl_took_it(reply: &str) -> bool {
    !reply.contains("error:")
        && !reply.contains("ALARM:")
        && reply.lines().any(|l| l.trim() == "ok")
}

#[cfg(test)]
mod grbl_reply_tests {
    use super::*;

    /// Hands out one piece per read, then times out.
    struct Pieces(Vec<&'static str>);

    impl Read for Pieces {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            let piece = self.0.remove(0).as_bytes();
            buf[..piece.len()].copy_from_slice(piece);
            Ok(piece.len())
        }
    }

    #[test]
    fn a_reply_in_pieces_is_read_whole() {
        let read = |pieces: Vec<&'static str>| read_grbl_reply(&mut Pieces(pieces));
        let ok = read(vec!["Grbl 1.1h\r\n", "o", "k\r\n", "ok\r\n"]).unwrap_or_default();
        assert_eq!(ok, "Grbl 1.1h\r\nok");
        assert!(grbl_took_it(&ok));
        let bad = read(vec!["er", "ror:9\r\n"]).unwrap_or_default();
        assert_eq!(bad, "error:9");
        assert!(!grbl_took_it(&bad));
        assert!(!grbl_took_it(
            &read(vec!["Grbl 1.1h\r\n"]).unwrap_or_default()
        ));
        assert!(read(vec![]).is_err());
    }
}

// ---------------------------------------------------------------------------
// Logic sampler (4-pin Demo pattern; SUMP firmware lands in v3)
// ---------------------------------------------------------------------------

/// Sample the 4 Bus Pirate pins as digital channels. Today the pattern is
/// deterministic Demo (phase-shifted squares); when a serial port opens
/// successfully the envelope reports `"live": true` with
/// `"samples_source": "demo"` so agents never mistake it for a capture.
#[must_use]
pub fn logic_capture(port_opt: Option<String>, hz: u32, samples: usize) -> Value {
    let port = resolve_opt(port_opt, "BUS_PIRATE_PORT");
    let hz = hz.clamp(1, 100_000);
    let samples = samples.clamp(1, 256);
    let port_ok = if port.is_empty() {
        false
    } else {
        serialport::new(port.clone(), 115_200)
            .timeout(Duration::from_millis(400))
            .open()
            .is_ok()
    };
    let pins = ["MOSI", "MISO", "CLK", "CS"];
    let mut channels = serde_json::Map::new();
    for (ch, name) in pins.iter().enumerate() {
        let mut seq = Vec::with_capacity(samples);
        let mut i = 0;
        while i < samples {
            let high = ((i + ch * 2) % 4) < 2;
            seq.push(high);
            i += 1;
        }
        channels.insert((*name).to_string(), Value::from(seq));
    }
    json!({
        "live": port_ok,
        "port": port,
        "hz": hz,
        "samples": samples,
        "channels": channels,
        "samples_source": "demo (SUMP capture lands in v3)",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moonraker_unreachable_is_demo_not_panic() {
        let v = printer_live(Some("http://127.0.0.1:9".to_string()));
        assert_eq!(v.get("live").and_then(|x| x.as_bool()), Some(false));
    }

    #[test]
    fn grbl_bad_port_is_demo_not_panic() {
        let v = cnc_probe(Some("DEMO_DOES_NOT_EXIST_000".to_string()));
        assert_eq!(v.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            v.get("machine_type").and_then(|x| x.as_str()),
            Some("GrblCncRouter")
        );
    }

    #[test]
    fn bus_bad_port_is_demo_not_panic() {
        let v = bus_probe(Some("DEMO_DOES_NOT_EXIST_000".to_string()));
        assert_eq!(v.get("live").and_then(|x| x.as_bool()), Some(false));
    }

    #[test]
    fn scope_closed_port_is_demo_not_panic() {
        let v = scope_idn(Some("127.0.0.1:9".to_string()));
        assert_eq!(v.get("live").and_then(|x| x.as_bool()), Some(false));
        assert!(v.get("waveform").and_then(|w| w.as_array()).is_some());
    }

    #[test]
    fn scope_bad_addr_is_demo_not_panic() {
        let v = scope_idn(Some("not-an-addr".to_string()));
        assert_eq!(v.get("live").and_then(|x| x.as_bool()), Some(false));
    }

    #[test]
    fn grbl_state_parses_idle() {
        assert_eq!(parse_grbl_state("<Idle|MPos:0,0,5.0|FS:0,0>"), "Idle");
        assert_eq!(parse_grbl_state(""), "UNKNOWN");
        assert_eq!(parse_grbl_state("garbage"), "garbage");
        // Sub-states normalize the way the firmware means them.
        assert_eq!(parse_grbl_state("<Hold:1|MPos:0,0,0>"), "Hold");
        assert_eq!(parse_grbl_state("<Door:3|MPos:0,0,0>"), "Door");
    }

    #[test]
    fn grbl_positions_parse() {
        let (m, w) = parse_grbl_positions("<Run|MPos:10.5,-2.0,5.0|WPos:1.0,2.0,3.0>");
        assert_eq!(m, Some((10.5, -2.0, 5.0)));
        assert_eq!(w, Some((1.0, 2.0, 3.0)));
        let (m2, w2) = parse_grbl_positions("<Idle|MPos:0,0,0>");
        assert!(m2.is_some());
        assert_eq!(w2, None);
    }

    #[test]
    fn logic_capture_shape_and_clamps() {
        let v = logic_capture(Some("".to_string()), 0, 9999);
        assert_eq!(v.get("hz").and_then(|x| x.as_u64()), Some(1));
        assert_eq!(v.get("samples").and_then(|x| x.as_u64()), Some(256));
        let ch = v
            .get("channels")
            .and_then(|c| c.as_object())
            .cloned()
            .unwrap_or_default();
        assert_eq!(ch.len(), 4);
    }

    #[test]
    fn octoprint_prusalink_marlin_demo_without_hardware() {
        let octo = printer_octoprint(Some("http://127.0.0.1:9".to_string()), None);
        assert_eq!(octo.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            octo.get("firmware").and_then(|x| x.as_str()),
            Some("octoprint")
        );

        let prusa = printer_prusalink(Some("http://127.0.0.1:9".to_string()), None);
        assert_eq!(prusa.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            prusa.get("firmware").and_then(|x| x.as_str()),
            Some("prusalink")
        );

        let marlin = printer_marlin(Some("DEMO_DOES_NOT_EXIST_000".to_string()));
        assert_eq!(marlin.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            marlin.get("firmware").and_then(|x| x.as_str()),
            Some("marlin")
        );
    }

    #[test]
    fn dmm_and_fgen_closed_port_are_demo_not_panic() {
        let dmm = dmm_scpi(Some("127.0.0.1:9".to_string()));
        assert_eq!(dmm.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            dmm.get("instrument").and_then(|x| x.as_str()),
            Some("multimeter")
        );

        let fgen = fgen_scpi(Some("127.0.0.1:9".to_string()));
        assert_eq!(fgen.get("live").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(
            fgen.get("instrument").and_then(|x| x.as_str()),
            Some("function-generator")
        );
    }

    #[test]
    fn grbl_jog_requires_confirm_and_validates_bounds() {
        let unconfirmed = grbl_jog(None, "X", 5.0, 600.0, false);
        assert_eq!(
            unconfirmed.get("confirmed").and_then(|x| x.as_bool()),
            Some(false)
        );
        assert_eq!(
            unconfirmed.get("would_send").and_then(|x| x.as_str()),
            Some("$J=G91 X5.000 F600")
        );

        let bad_step = grbl_jog(None, "Z", 200.0, 600.0, true);
        assert!(bad_step.get("error").is_some());
    }
}
