//! Bench in Rust (roadmap E7 slice 1):
//! - Analog waveform measurements (Vmin, Vmax, Vpp, Vmean, Vrms, frequency, duty cycle, 10-90% rise time).
//! - Digital logic decoders: UART (8N1) and SPI Mode 0 (useful for 74HC165 shift-register chains).
//! - IEEE 1364 VCD (Value Change Dump) and CSV waveform exporters.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaveformMeasurements {
    pub sample_count: usize,
    pub sample_rate_hz: f64,
    pub v_min: f64,
    pub v_max: f64,
    pub v_pp: f64,
    pub v_mean: f64,
    pub v_rms: f64,
    pub frequency_hz: Option<f64>,
    pub duty_cycle_pct: Option<f64>,
    pub rise_time_ns: Option<f64>,
}

/// Measure key oscilloscope parameters from a sampled analog waveform.
#[must_use]
pub fn measure_waveform(samples: &[f64], sample_rate_hz: f64) -> WaveformMeasurements {
    if samples.is_empty() || sample_rate_hz <= 0.0 {
        return WaveformMeasurements {
            sample_count: samples.len(),
            sample_rate_hz,
            v_min: 0.0,
            v_max: 0.0,
            v_pp: 0.0,
            v_mean: 0.0,
            v_rms: 0.0,
            frequency_hz: None,
            duty_cycle_pct: None,
            rise_time_ns: None,
        };
    }

    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    for &v in samples {
        if v < v_min {
            v_min = v;
        }
        if v > v_max {
            v_max = v;
        }
        sum += v;
        sum_sq += v * v;
    }
    let n = samples.len() as f64;
    let v_pp = v_max - v_min;
    let v_mean = sum / n;
    let v_rms = (sum_sq / n).sqrt();
    let mid = v_min + v_pp * 0.5;

    let mut rising_edges = Vec::new();
    let mut high_samples = 0usize;
    for i in 0..samples.len() {
        if samples[i] >= mid {
            high_samples += 1;
        }
        if i > 0 && samples[i - 1] < mid && samples[i] >= mid {
            // Linear interpolation for sub-sample crossing
            let denom = (samples[i] - samples[i - 1]).max(1e-12);
            let frac = (mid - samples[i - 1]) / denom;
            rising_edges.push((i - 1) as f64 + frac);
        }
    }

    let frequency_hz = if rising_edges.len() >= 2 && v_pp > 1e-6 {
        let mut period_sum = 0.0;
        for w in rising_edges.windows(2) {
            period_sum += w[1] - w[0];
        }
        let avg_period_samples = period_sum / ((rising_edges.len() - 1) as f64);
        if avg_period_samples > 0.0 {
            Some(((sample_rate_hz / avg_period_samples) * 100.0).round() / 100.0)
        } else {
            None
        }
    } else {
        None
    };

    let duty_cycle_pct = if v_pp > 1e-6 {
        Some(((high_samples as f64 / n) * 100.0 * 10.0).round() / 10.0)
    } else {
        None
    };

    // 10% -> 90% rise time on the first clean rising transition
    let lo10 = v_min + v_pp * 0.1;
    let hi90 = v_min + v_pp * 0.9;
    let mut rise_time_ns = None;
    if v_pp > 1e-6 {
        let mut t10: Option<f64> = None;
        for i in 1..samples.len() {
            if t10.is_none() && samples[i - 1] <= lo10 && samples[i] > lo10 {
                let frac = (lo10 - samples[i - 1]) / (samples[i] - samples[i - 1]).max(1e-12);
                t10 = Some((i - 1) as f64 + frac);
            } else if let Some(start) = t10 {
                if samples[i] >= hi90 {
                    let frac = (hi90 - samples[i - 1]) / (samples[i] - samples[i - 1]).max(1e-12);
                    let end = (i - 1) as f64 + frac;
                    let dt_s = (end - start).max(0.0) / sample_rate_hz;
                    rise_time_ns = Some((dt_s * 1e9 * 10.0).round() / 10.0);
                    break;
                }
            }
        }
    }

    WaveformMeasurements {
        sample_count: samples.len(),
        sample_rate_hz,
        v_min: (v_min * 1000.0).round() / 1000.0,
        v_max: (v_max * 1000.0).round() / 1000.0,
        v_pp: (v_pp * 1000.0).round() / 1000.0,
        v_mean: (v_mean * 1000.0).round() / 1000.0,
        v_rms: (v_rms * 1000.0).round() / 1000.0,
        frequency_hz,
        duty_cycle_pct,
        rise_time_ns,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UartDecodeReport {
    pub baud: u32,
    pub sample_rate_hz: f64,
    pub bytes: Vec<u8>,
    pub ascii: String,
    pub framing_errors: usize,
}

/// Decode 8N1 idle-high UART from digital logic samples (`0` or `1`).
#[must_use]
pub fn decode_uart(samples: &[u8], sample_rate_hz: f64, baud: u32) -> UartDecodeReport {
    if samples.is_empty() || sample_rate_hz <= 0.0 || baud == 0 {
        return UartDecodeReport {
            baud,
            sample_rate_hz,
            bytes: Vec::new(),
            ascii: String::new(),
            framing_errors: 0,
        };
    }
    let spb = sample_rate_hz / f64::from(baud);
    let mut bytes = Vec::new();
    let mut framing_errors = 0usize;
    let mut i = 1usize;

    while i < samples.len() {
        // Start bit: falling edge 1 -> 0
        if samples[i - 1] != 0 && samples[i] == 0 {
            let start_idx = i as f64;
            let mut val = 0u8;
            let mut in_bounds = true;
            for bit in 0..8 {
                let sample_pos = (start_idx + spb * (1.5 + f64::from(bit))).round() as usize;
                if sample_pos >= samples.len() {
                    in_bounds = false;
                    break;
                }
                if samples[sample_pos] != 0 {
                    val |= 1u8 << bit;
                }
            }
            let stop_pos = (start_idx + spb * 9.5).round() as usize;
            if !in_bounds || stop_pos >= samples.len() {
                break;
            }
            if samples[stop_pos] == 0 {
                framing_errors += 1;
            } else {
                bytes.push(val);
            }
            i = (start_idx + spb * 9.75).round() as usize;
        } else {
            i += 1;
        }
    }

    let ascii: String = bytes
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                char::from(b)
            } else {
                '.'
            }
        })
        .collect();

    UartDecodeReport {
        baud,
        sample_rate_hz,
        bytes,
        ascii,
        framing_errors,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpiDecodeReport {
    pub bytes: Vec<u8>,
    pub hex: Vec<String>,
    pub clock_edges: usize,
}

/// Decode SPI Mode 0 (CPOL=0, CPHA=0, MSB-first) bytes from `sck`, `mosi`, and optional active-low `cs`.
#[must_use]
pub fn decode_spi(sck: &[u8], mosi: &[u8], cs: Option<&[u8]>) -> SpiDecodeReport {
    let n = sck.len().min(mosi.len());
    let mut bytes = Vec::new();
    let mut cur_byte = 0u8;
    let mut bit_count = 0u8;
    let mut clock_edges = 0usize;

    for i in 1..n {
        if let Some(cs_line) = cs {
            if cs_line.get(i).copied().unwrap_or(0) != 0 {
                cur_byte = 0;
                bit_count = 0;
                continue;
            }
        }
        // Rising edge of SCK
        if sck[i - 1] == 0 && sck[i] != 0 {
            clock_edges += 1;
            cur_byte = (cur_byte << 1) | u8::from(mosi[i] != 0);
            bit_count += 1;
            if bit_count == 8 {
                bytes.push(cur_byte);
                cur_byte = 0;
                bit_count = 0;
            }
        }
    }
    let hex = bytes.iter().map(|b| format!("0x{b:02X}")).collect();
    SpiDecodeReport {
        bytes,
        hex,
        clock_edges,
    }
}

/// Export multi-channel digital logic captures to IEEE 1364 VCD (Value Change Dump).
#[must_use]
pub fn export_vcd(channels: &[(&str, &[u8])], sample_rate_hz: f64) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "$version MakerCraft Bench DSP $end");
    let ns_per_sample = if sample_rate_hz > 0.0 {
        (1e9 / sample_rate_hz).round().max(1.0) as u64
    } else {
        1000
    };
    let _ = writeln!(out, "$timescale 1ns $end");
    let _ = writeln!(out, "$scope module logic $end");
    for (idx, (name, _)) in channels.iter().enumerate() {
        let sym = char::from(b'!' + (idx as u8 % 90));
        let _ = writeln!(out, "$var wire 1 {sym} {name} $end");
    }
    let _ = writeln!(out, "$upscope $end");
    let _ = writeln!(out, "$enddefinitions $end");

    let max_len = channels.iter().map(|(_, s)| s.len()).max().unwrap_or(0);
    let mut prev: Vec<Option<u8>> = vec![None; channels.len()];
    for t in 0..max_len {
        let mut changes = Vec::new();
        for (idx, (_, samples)) in channels.iter().enumerate() {
            let bit = u8::from(samples.get(t).copied().unwrap_or(0) != 0);
            if prev[idx] != Some(bit) {
                prev[idx] = Some(bit);
                let sym = char::from(b'!' + (idx as u8 % 90));
                changes.push((bit, sym));
            }
        }
        if !changes.is_empty() {
            let _ = writeln!(out, "#{}", (t as u64) * ns_per_sample);
            for (bit, sym) in changes {
                let _ = writeln!(out, "{bit}{sym}");
            }
        }
    }
    out
}

/// Export analog waveform samples as `time_s,voltage_v` CSV.
#[must_use]
pub fn export_waveform_csv(samples: &[f64], sample_rate_hz: f64) -> String {
    let mut out = String::from("time_s,voltage_v\n");
    let dt = if sample_rate_hz > 0.0 {
        1.0 / sample_rate_hz
    } else {
        1.0
    };
    for (i, &v) in samples.iter().enumerate() {
        let _ = writeln!(out, "{:.9},{v:.6}", (i as f64) * dt);
    }
    out
}

/// JSON dispatch helper for `bench.measure_waveform`.
#[must_use]
pub fn measure_waveform_json(samples: &[f64], sample_rate_hz: f64) -> serde_json::Value {
    let rep = measure_waveform(samples, sample_rate_hz);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

/// JSON dispatch helper for `bench.decode_uart`.
#[must_use]
pub fn decode_uart_json(samples: &[u8], sample_rate_hz: f64, baud: u32) -> serde_json::Value {
    let rep = decode_uart(samples, sample_rate_hz, baud);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

/// JSON dispatch helper for `bench.decode_spi`.
#[must_use]
pub fn decode_spi_json(sck: &[u8], mosi: &[u8], cs: Option<&[u8]>) -> serde_json::Value {
    let rep = decode_spi(sck, mosi, cs);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

/// JSON dispatch helper for `bench.export_vcd`.
#[must_use]
pub fn export_vcd_json(channels: &[(String, Vec<u8>)], sample_rate_hz: f64) -> serde_json::Value {
    let borrowed: Vec<(&str, &[u8])> = channels
        .iter()
        .map(|(n, s)| (n.as_str(), s.as_slice()))
        .collect();
    let vcd = export_vcd(&borrowed, sample_rate_hz);
    serde_json::json!({
        "channel_count": channels.len(),
        "bytes": vcd.len(),
        "vcd": vcd,
    })
}
