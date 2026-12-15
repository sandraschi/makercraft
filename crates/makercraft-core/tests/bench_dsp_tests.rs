//! Integration tests for E7 slice 1 Bench DSP (waveform measurements, UART/SPI decode, VCD/CSV).

use makercraft_core::bench_dsp::{
    decode_spi, decode_uart, export_vcd, export_waveform_csv, measure_waveform,
};

#[test]
fn measures_1khz_square_wave_frequency_vpp_and_duty_cycle() {
    // 100 kHz sample rate, 1 kHz square wave (100 samples/period, 50% duty, 0..3.3V)
    let mut samples = Vec::new();
    for _period in 0..5 {
        for i in 0..100 {
            samples.push(if i < 50 { 0.0 } else { 3.3 });
        }
    }
    let m = measure_waveform(&samples, 100_000.0);
    assert!((m.v_pp - 3.3).abs() < 0.01, "{m:?}");
    assert!(
        (m.frequency_hz.unwrap_or(0.0) - 1000.0).abs() < 15.0,
        "{m:?}"
    );
    assert!(
        (m.duty_cycle_pct.unwrap_or(0.0) - 50.0).abs() < 2.0,
        "{m:?}"
    );

    let csv = export_waveform_csv(&samples[..4], 100_000.0);
    assert!(csv.starts_with("time_s,voltage_v\n"));
}

#[test]
fn decodes_uart_8n1_ascii_bytes_cleanly() {
    // Encode "OK" at 10 samples/bit (115200 * 10 = 1,152,000 Hz)
    let mut sig = vec![1u8; 20]; // idle high
    for &byte in b"OK" {
        sig.extend(std::iter::repeat_n(0u8, 10)); // start bit
        for bit in 0..8 {
            let level = (byte >> bit) & 1;
            sig.extend(std::iter::repeat_n(level, 10));
        }
        sig.extend(std::iter::repeat_n(1u8, 15)); // stop bit + idle
    }
    let rep = decode_uart(&sig, 1_152_000.0, 115_200);
    assert_eq!(rep.framing_errors, 0);
    assert_eq!(rep.ascii, "OK");
    assert_eq!(rep.bytes, b"OK");
}

#[test]
fn decodes_spi_mode0_and_exports_valid_vcd() {
    // Send 0xA5 (1010_0101) MSB-first on MOSI with rising-edge SCK
    let mut sck = vec![0u8];
    let mut mosi = vec![0u8];
    let mut cs = vec![1u8];
    let target: u8 = 0xA5;
    for bit in (0..8).rev() {
        let level = (target >> bit) & 1;
        cs.push(0);
        sck.push(0);
        mosi.push(level);
        cs.push(0);
        sck.push(1);
        mosi.push(level);
    }
    cs.push(1);
    sck.push(0);
    mosi.push(0);

    let spi = decode_spi(&sck, &mosi, Some(&cs));
    assert_eq!(spi.bytes, vec![0xA5]);
    assert_eq!(spi.hex, vec!["0xA5"]);

    let vcd = export_vcd(&[("SCK", &sck), ("MOSI", &mosi)], 1_000_000.0);
    assert!(vcd.contains("$var wire 1 ! SCK $end"));
    assert!(vcd.contains("$enddefinitions $end"));
}
