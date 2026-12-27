//! I2C decode (roadmap E7) from two logic lines, as sample arrays or as a VCD file.
//!
//! The decoder works on level changes, so a capture with uneven time steps (every VCD) needs no
//! resampling. A START is SDA falling while SCL is high, a STOP is SDA rising while SCL is high,
//! a bit is SDA at the rising edge of SCL, and every ninth bit is the acknowledge (low = ACK).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Larger capture files are refused.
const MAX_CAPTURE_BYTES: u64 = 64 * 1024 * 1024;

/// Input of `bench.decode_i2c`: either `vcd_file`, or `scl` and `sda` with their sample rate.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct I2cParams {
    pub scl: Vec<u8>,
    pub sda: Vec<u8>,
    pub sample_rate_hz: f64,
    pub vcd_file: String,
    /// Channel names in the VCD file, compared without regard to case.
    pub scl_channel: String,
    pub sda_channel: String,
}

impl Default for I2cParams {
    fn default() -> Self {
        Self {
            scl: Vec::new(),
            sda: Vec::new(),
            sample_rate_hz: 0.0,
            vcd_file: String::new(),
            scl_channel: "SCL".to_string(),
            sda_channel: "SDA".to_string(),
        }
    }
}

/// Both lines at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I2cLevel {
    /// Seconds from the start; `None` when the capture has no time base.
    pub t_s: Option<f64>,
    pub scl: bool,
    pub sda: bool,
    /// False when the capture says `x`; `sda` then holds the level before it.
    pub sda_known: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum I2cEnd {
    Stop,
    RepeatedStart,
    /// The capture ended before a STOP.
    CaptureEnd,
}

/// One transfer, from a START to the next START or STOP.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct I2cTransfer {
    pub start_s: Option<f64>,
    /// Without the read/write bit; `None` when the transfer ended inside the address.
    pub address: Option<u16>,
    pub address_hex: String,
    pub ten_bit: bool,
    pub read: bool,
    /// True when a device answered the address.
    pub address_ack: bool,
    pub data: Vec<u8>,
    pub data_hex: Vec<String>,
    /// One per data byte. The last byte of a read is normally not acknowledged.
    pub data_ack: Vec<bool>,
    pub end: I2cEnd,
    /// Bits of a byte that was cut off.
    pub stray_bits: usize,
    /// Bits read while SDA was unknown. They never count as an acknowledge.
    pub unknown_bits: usize,
}

/// What one address did over the whole capture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct I2cDevice {
    pub address_hex: String,
    pub answered: bool,
    pub writes: usize,
    pub reads: usize,
    pub bytes_written: usize,
    pub bytes_read: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct I2cReport {
    /// Median clock while bits were moving; `None` without a time base.
    pub clock_hz: Option<f64>,
    pub transfers: Vec<I2cTransfer>,
    pub devices: Vec<I2cDevice>,
    pub problems: Vec<String>,
}

/// Bits between a START and the next START or STOP.
struct Open {
    start_s: Option<f64>,
    bits: Vec<Bit>,
    /// Read at the rising clock, a bit only once the clock falls again: the clock also rises
    /// to make room for a STOP or a repeated START.
    held: Option<Bit>,
}

#[derive(Clone, Copy)]
struct Bit {
    high: bool,
    known: bool,
}

/// Decode both lines. Never fails: what does not add up is listed in `problems`.
#[must_use]
pub fn decode_i2c(levels: &[I2cLevel]) -> I2cReport {
    let mut transfers: Vec<I2cTransfer> = Vec::new();
    let mut problems = Vec::new();
    let mut open: Option<Open> = None;
    let mut periods = Vec::new();
    let mut last_rise: Option<f64> = None;
    let (mut clock_edges, mut data_edges) = (0_usize, 0_usize);

    for pair in levels.windows(2) {
        let [was, now] = pair else { continue };
        clock_edges += usize::from(was.scl != now.scl);
        data_edges += usize::from(was.sda != now.sda);
        if was.scl && now.scl && was.sda != now.sda {
            let end = if now.sda {
                I2cEnd::Stop
            } else {
                I2cEnd::RepeatedStart
            };
            if let Some(done) = open.take() {
                let high = transfers.last().and_then(ten_bit_high);
                transfers.push(read_transfer(done, end, high));
            }
            if !now.sda {
                open = Some(Open {
                    start_s: now.t_s,
                    bits: Vec::new(),
                    held: None,
                });
            }
            last_rise = None;
        } else if !was.scl && now.scl {
            if let Some(o) = &mut open {
                o.held = Some(Bit {
                    high: now.sda,
                    known: now.sda_known,
                });
                if let (Some(a), Some(b)) = (last_rise, now.t_s) {
                    periods.push(b - a);
                }
                last_rise = now.t_s;
            }
        } else if was.scl && !now.scl {
            if let Some(o) = &mut open {
                o.bits.extend(o.held.take());
            }
        }
    }
    if let Some(mut cut) = open.take() {
        cut.bits.extend(cut.held.take());
        let high = transfers.last().and_then(ten_bit_high);
        transfers.push(read_transfer(cut, I2cEnd::CaptureEnd, high));
        problems.push("the capture ends inside a transfer: the last one is incomplete".to_string());
    }

    if transfers.is_empty() {
        problems.push(
            match (clock_edges, data_edges) {
                (0, 0) => "neither line changes: nothing was sent, or the probe is not connected",
                (0, _) => "SCL never changes: check the clock connection",
                (_, 0) => "SDA never changes: check the data connection",
                _ => "no START found: check that SCL and SDA are not swapped",
            }
            .to_string(),
        );
    }
    for (i, t) in transfers.iter().enumerate() {
        let n = i + 1;
        if t.unknown_bits > 0 {
            problems.push(format!(
                "transfer {n}: SDA is unknown (x) in {} bits, so its data is not certain",
                t.unknown_bits
            ));
        }
        match t.address {
            None => problems.push(format!("transfer {n} ended before a full address")),
            Some(_) if !t.address_ack => problems.push(format!(
                "transfer {n}: no device answered at {}",
                t.address_hex
            )),
            Some(_) => {
                if let Some(k) = (!t.read)
                    .then(|| t.data_ack.iter().position(|ack| !ack))
                    .flatten()
                {
                    problems.push(format!(
                        "transfer {n}: {} refused data byte {}",
                        t.address_hex,
                        k + 1
                    ));
                }
                if t.stray_bits > 0 && t.end != I2cEnd::CaptureEnd {
                    problems.push(format!(
                        "transfer {n}: {} bits after the last full byte",
                        t.stray_bits
                    ));
                }
            }
        }
    }

    periods.sort_by(f64::total_cmp);
    let clock_hz = periods
        .get(periods.len() / 2)
        .filter(|p| **p > 0.0)
        .map(|p| (1.0 / p).round());
    I2cReport {
        clock_hz,
        devices: devices(&transfers),
        transfers,
        problems,
    }
}

/// The address a ten-bit write opened, which a following read only repeats in part.
fn ten_bit_high(t: &I2cTransfer) -> Option<u16> {
    (t.ten_bit && t.end == I2cEnd::RepeatedStart)
        .then_some(t.address)
        .flatten()
}

fn read_transfer(open: Open, end: I2cEnd, ten_bit_before: Option<u16>) -> I2cTransfer {
    let bits = open.bits;
    let mut bytes: Vec<(u8, bool)> = Vec::new();
    let (full, rest_bits) = bits.as_chunks::<9>();
    let stray_bits = rest_bits.len();
    for chunk in full {
        let value = chunk[..8]
            .iter()
            .fold(0_u8, |v, b| v << 1 | u8::from(b.high));
        bytes.push((value, chunk[8].known && !chunk[8].high));
    }
    let mut out = I2cTransfer {
        start_s: open.start_s,
        address: None,
        address_hex: String::new(),
        ten_bit: false,
        read: false,
        address_ack: false,
        data: Vec::new(),
        data_hex: Vec::new(),
        data_ack: Vec::new(),
        end,
        stray_bits,
        unknown_bits: bits.iter().filter(|b| !b.known).count(),
    };
    let mut rest = bytes.as_slice();
    if let Some(((first, ack), tail)) = rest.split_first() {
        rest = tail;
        out.read = first & 1 == 1;
        out.address_ack = *ack;
        let top = u16::from(first >> 1 & 0b11) << 8;
        if first >> 3 != 0b1_1110 {
            out.address = Some(u16::from(first >> 1));
        } else if out.read {
            out.ten_bit = true;
            out.address = ten_bit_before.filter(|a| a & 0x300 == top);
        } else if let Some(((low, low_ack), tail)) = rest.split_first() {
            rest = tail;
            out.ten_bit = true;
            out.address = Some(top | u16::from(*low));
            out.address_ack = *ack && *low_ack;
        }
    }
    if let Some(a) = out.address {
        out.address_hex = if out.ten_bit {
            format!("0x{a:03X}")
        } else {
            format!("0x{a:02X}")
        };
    }
    for (value, ack) in rest {
        out.data.push(*value);
        out.data_hex.push(format!("0x{value:02X}"));
        out.data_ack.push(*ack);
    }
    out
}

fn devices(transfers: &[I2cTransfer]) -> Vec<I2cDevice> {
    let mut map: BTreeMap<(bool, u16), I2cDevice> = BTreeMap::new();
    for t in transfers {
        let Some(address) = t.address else { continue };
        let d = map.entry((t.ten_bit, address)).or_default();
        d.address_hex.clone_from(&t.address_hex);
        d.answered |= t.address_ack;
        if t.read {
            d.reads += 1;
            d.bytes_read += t.data.len();
        } else {
            d.writes += 1;
            d.bytes_written += t.data.len();
        }
    }
    map.into_values().collect()
}

/// Levels from two sample arrays. A rate of 0 means no time base.
#[must_use]
pub fn levels_from_samples(scl: &[u8], sda: &[u8], sample_rate_hz: f64) -> Vec<I2cLevel> {
    scl.iter()
        .zip(sda)
        .enumerate()
        .map(|(i, (c, d))| I2cLevel {
            t_s: (sample_rate_hz > 0.0).then_some(i as f64 / sample_rate_hz),
            scl: *c != 0,
            sda: *d != 0,
            sda_known: true,
        })
        .collect()
}

/// Levels of two one-bit channels of a VCD file (PulseView, GTKWave, `bench.export_vcd`).
/// `z` counts as high, because the bus is pulled up; `x` keeps the level before it
/// and marks it as unknown.
pub fn levels_from_vcd(text: &str, scl: &str, sda: &str) -> Result<Vec<I2cLevel>, String> {
    let mut words = text.split_whitespace();
    let mut unit_s = 1e-9;
    let mut names: Vec<(String, String)> = Vec::new();
    while let Some(word) = words.next() {
        if !word.starts_with('$') {
            continue;
        }
        let body: Vec<&str> = words.by_ref().take_while(|w| *w != "$end").collect();
        match word {
            "$timescale" => unit_s = timescale(&body.concat())?,
            // $var <type> <width> <symbol> <name> [range] $end
            "$var" => {
                if let [_, "1", symbol, name, ..] = body.as_slice() {
                    names.push(((*symbol).to_string(), (*name).to_string()));
                }
            }
            "$enddefinitions" => break,
            _ => {}
        }
    }
    let find = |wanted: &str| {
        names
            .iter()
            .find(|(_, name)| name.eq_ignore_ascii_case(wanted.trim()))
            .map(|(symbol, _)| symbol.clone())
            .ok_or_else(|| {
                let have: Vec<&str> = names.iter().map(|(_, n)| n.as_str()).collect();
                format!(
                    "no channel '{wanted}' in the VCD file; it has: {}",
                    have.join(", ")
                )
            })
    };
    let (scl_symbol, sda_symbol) = (find(scl)?, find(sda)?);
    if scl_symbol == sda_symbol {
        return Err("SCL and SDA are the same channel".to_string());
    }

    let mut out: Vec<I2cLevel> = Vec::new();
    // Idle is high on both lines.
    let mut now = I2cLevel {
        t_s: Some(0.0),
        scl: true,
        sda: true,
        sda_known: true,
    };
    while let Some(word) = words.next() {
        if let Some(time) = word.strip_prefix('#') {
            let ticks: f64 = time.parse().map_err(|_| format!("bad time '{word}'"))?;
            out.push(now);
            now.t_s = Some(ticks * unit_s);
            continue;
        }
        if word.starts_with(['b', 'B', 'r', 'R']) {
            // A vector or real value; its symbol is the next word.
            words.next();
            continue;
        }
        let mut chars = word.chars();
        let level = match chars.next() {
            Some('1' | 'z' | 'Z') => Some(true),
            Some('0') => Some(false),
            Some('x' | 'X') => None,
            _ => continue,
        };
        if chars.as_str() == scl_symbol {
            now.scl = level.unwrap_or(now.scl);
        } else if chars.as_str() == sda_symbol {
            now.sda = level.unwrap_or(now.sda);
            now.sda_known = level.is_some();
        }
    }
    out.push(now);
    // The level before the first time mark is the assumed idle state, not a measurement.
    if out.len() > 1 {
        out.remove(0);
    }
    Ok(out)
}

fn timescale(text: &str) -> Result<f64, String> {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let count: f64 = text[..digits].parse().unwrap_or(1.0);
    let unit = match &text[digits..] {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "ns" => 1e-9,
        "ps" => 1e-12,
        "fs" => 1e-15,
        other => return Err(format!("unknown VCD time unit '{other}'")),
    };
    Ok(count * unit)
}

/// JSON dispatch helper for `bench.decode_i2c`.
#[must_use]
pub fn decode_i2c_json(p: &I2cParams) -> serde_json::Value {
    let file = p.vcd_file.trim();
    let levels = if file.is_empty() {
        if p.scl.is_empty() || p.scl.len() != p.sda.len() {
            Err(format!(
                "give vcd_file, or scl and sda with the same number of samples (got {} and {})",
                p.scl.len(),
                p.sda.len()
            ))
        } else {
            Ok(levels_from_samples(&p.scl, &p.sda, p.sample_rate_hz))
        }
    } else {
        read_capture(file).and_then(|t| levels_from_vcd(&t, &p.scl_channel, &p.sda_channel))
    };
    match levels {
        Ok(levels) => serde_json::to_value(decode_i2c(&levels))
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}

fn read_capture(file: &str) -> Result<String, String> {
    let size = std::fs::metadata(file)
        .map_err(|e| format!("read {file}: {e}"))?
        .len();
    if size > MAX_CAPTURE_BYTES {
        return Err(format!("{file} is larger than {MAX_CAPTURE_BYTES} bytes"));
    }
    std::fs::read_to_string(file).map_err(|e| format!("read {file}: {e}"))
}
