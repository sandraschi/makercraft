//! I2C decode (roadmap E7): bytes, acknowledge, addresses, faults, and the VCD reader.

use makercraft_core::bench_dsp::export_vcd;
use makercraft_core::i2c::{
    decode_i2c, levels_from_samples, levels_from_vcd, I2cEnd, I2cParams, I2cReport,
};
use makercraft_core::{dispatch, Command};

const RATE: f64 = 400_000.0;

/// Draws a bus: four samples per clock period, so 100 kHz at 400 kHz.
#[derive(Default)]
struct Bus {
    scl: Vec<u8>,
    sda: Vec<u8>,
}

impl Bus {
    fn put(&mut self, scl: u8, sda: u8) -> &mut Self {
        self.scl.push(scl);
        self.sda.push(sda);
        self
    }

    fn start(&mut self) -> &mut Self {
        // From idle or, repeated, from SCL low.
        self.put(0, 1).put(1, 1).put(1, 0).put(0, 0)
    }

    fn idle_start(&mut self) -> &mut Self {
        self.put(1, 1).put(1, 1).put(1, 0).put(0, 0)
    }

    fn bit(&mut self, b: u8) -> &mut Self {
        self.put(0, b).put(1, b).put(1, b).put(0, b)
    }

    fn byte(&mut self, value: u8, ack: bool) -> &mut Self {
        for i in (0..8).rev() {
            self.bit(value >> i & 1);
        }
        self.bit(u8::from(!ack))
    }

    fn stop(&mut self) -> &mut Self {
        self.put(0, 0).put(1, 0).put(1, 1).put(1, 1)
    }

    fn decode(&self) -> I2cReport {
        decode_i2c(&levels_from_samples(&self.scl, &self.sda, RATE))
    }
}

/// Write register 0x0F of a device at 0x3C, then read two bytes after a repeated START.
fn register_read() -> Bus {
    let mut bus = Bus::default();
    bus.idle_start().byte(0x3C << 1, true).byte(0x0F, true);
    bus.start().byte(0x3C << 1 | 1, true);
    bus.byte(0xA5, true).byte(0x5A, false).stop();
    bus
}

#[test]
fn decodes_a_register_read_with_repeated_start() {
    let rep = register_read().decode();
    assert_eq!(rep.transfers.len(), 2, "{rep:?}");
    let (w, r) = (&rep.transfers[0], &rep.transfers[1]);
    assert_eq!(
        (w.address, w.read, w.address_ack),
        (Some(0x3C), false, true)
    );
    assert_eq!(
        (w.data.as_slice(), w.end),
        (&[0x0F][..], I2cEnd::RepeatedStart)
    );
    assert_eq!((r.address, r.read, r.end), (Some(0x3C), true, I2cEnd::Stop));
    assert_eq!(r.data, [0xA5, 0x5A]);
    // The reader ends a read by not acknowledging the last byte: no fault.
    assert_eq!(r.data_ack, [true, false]);
    assert!(rep.problems.is_empty(), "{:?}", rep.problems);
    assert_eq!(rep.clock_hz, Some(100_000.0));
    assert_eq!(rep.devices.len(), 1);
    let d = &rep.devices[0];
    assert_eq!(
        (d.writes, d.reads, d.bytes_written, d.bytes_read),
        (1, 1, 1, 2)
    );
}

#[test]
fn names_a_missing_device_and_a_refused_byte() {
    let mut bus = Bus::default();
    bus.idle_start().byte(0x50 << 1, false).stop();
    bus.idle_start()
        .byte(0x51 << 1, true)
        .byte(1, true)
        .byte(2, false)
        .stop();
    let rep = bus.decode();
    assert_eq!(rep.problems.len(), 2, "{:?}", rep.problems);
    assert!(rep.problems[0].contains("no device answered at 0x50"));
    assert!(rep.problems[1].contains("0x51 refused data byte 2"));
    assert!(!rep.devices[0].answered && rep.devices[1].answered);
}

#[test]
fn a_missing_clock_pulse_is_never_an_acknowledge() {
    // Address without the ninth clock, then STOP.
    let mut bus = Bus::default();
    bus.idle_start();
    for i in (0..8).rev() {
        bus.bit(0x78 >> i & 1);
    }
    bus.stop();
    let rep = bus.decode();
    assert!(
        !rep.transfers[0].address_ack && rep.devices.is_empty(),
        "{rep:?}"
    );
    assert!(rep.problems[0].contains("ended before a full address"));

    // A data byte that lost one clock.
    let mut bus = Bus::default();
    bus.idle_start().byte(0x78, true);
    for b in [1, 0, 1, 0, 0, 1, 0, 0] {
        bus.bit(b);
    }
    bus.stop();
    let rep = bus.decode();
    assert!(rep.transfers[0].data.is_empty(), "{rep:?}");
    assert!(rep.problems[0].contains("8 bits after the last full byte"));
}

#[test]
fn an_unknown_level_is_not_an_acknowledge() -> Result<(), String> {
    let mut bus = Bus::default();
    bus.idle_start().byte(0x78, true).stop();
    let mut levels = levels_from_samples(&bus.scl, &bus.sda, RATE);
    // The ninth clock pulse: four samples of START, 8 bits of 4, then this one.
    for l in &mut levels[36..40] {
        l.sda_known = false;
    }
    let rep = decode_i2c(&levels);
    assert!(!rep.transfers[0].address_ack, "{rep:?}");
    assert!(rep
        .problems
        .iter()
        .any(|p| p.contains("unknown (x) in 1 bits")));

    let text = "$timescale 1us $end $var wire 1 a SCL $end $var wire 1 b SDA $end\n\
        $enddefinitions $end\n#0 0a 1b\n#1 xb\n#2 0b\n";
    let known: Vec<bool> = levels_from_vcd(text, "SCL", "SDA")?
        .iter()
        .map(|l| l.sda_known)
        .collect();
    assert_eq!(known, [true, false, true]);
    Ok(())
}

#[test]
fn decodes_ten_bit_addresses() {
    // 0x2A5: 11110 10 w, then 0xA5; the read repeats only the first byte.
    let mut bus = Bus::default();
    bus.idle_start()
        .byte(0b1111_0100, true)
        .byte(0xA5, true)
        .byte(7, true);
    bus.start().byte(0b1111_0101, true).byte(9, false).stop();
    let rep = bus.decode();
    for t in &rep.transfers {
        assert_eq!((t.address, t.ten_bit), (Some(0x2A5), true), "{t:?}");
    }
    assert_eq!(rep.transfers[0].data, [7]);
    assert_eq!(rep.transfers[1].data, [9]);
}

#[test]
fn says_what_is_wrong_with_a_bad_capture() {
    let good = register_read();
    let half = good.scl.len() / 3;
    let cut = decode_i2c(&levels_from_samples(
        &good.scl[..half],
        &good.sda[..half],
        RATE,
    ));
    assert!(
        cut.problems[0].contains("ends inside a transfer"),
        "{cut:?}"
    );

    let flat = decode_i2c(&levels_from_samples(&[1; 50], &[1; 50], RATE));
    assert!(flat.problems[0].contains("neither line changes"));
    let no_clock = decode_i2c(&levels_from_samples(&[0; 4], &[0, 1, 0, 1], RATE));
    assert!(no_clock.problems[0].contains("SCL never changes"));
    // Nothing decodes and nothing panics on noise or on empty input.
    assert!(!decode_i2c(&[]).problems.is_empty());
}

#[test]
fn a_vcd_file_gives_the_same_transfers_as_the_samples() -> Result<(), String> {
    let bus = register_read();
    let direct = bus.decode();
    let vcd = export_vcd(&[("CLK", &bus.scl), ("SDA", &bus.sda)], RATE);
    let read = decode_i2c(&levels_from_vcd(&vcd, "clk", "SDA")?);
    assert_eq!(read.devices, direct.devices);
    assert_eq!(read.clock_hz, direct.clock_hz);
    let data = |r: &I2cReport| {
        r.transfers
            .iter()
            .map(|t| t.data.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(data(&read), data(&direct));

    let err = levels_from_vcd(&vcd, "SCL", "SDA")
        .err()
        .unwrap_or_default();
    assert!(
        err.contains("CLK, SDA"),
        "names the channels there are: {err}"
    );

    let path = std::env::temp_dir().join(format!("makercraft-i2c-{}.vcd", std::process::id()));
    std::fs::write(&path, &vcd).map_err(|e| e.to_string())?;
    let out = dispatch(Command::BenchDecodeI2c {
        params: Box::new(I2cParams {
            vcd_file: path.display().to_string(),
            scl_channel: "CLK".to_string(),
            ..I2cParams::default()
        }),
    });
    let _ = std::fs::remove_file(&path);
    assert_eq!(out["devices"][0]["address_hex"], "0x3C", "{out}");
    Ok(())
}

#[test]
fn reads_vcd_details_other_tools_write() -> Result<(), String> {
    // Spaced timescale, a bus next to the lines, z for the released line, values in $dumpvars.
    let text = "$date today $end $timescale 10 us $end $scope module top $end\n\
        $var wire 1 a SCL $end $var wire 8 v DATA [7:0] $end $var wire 1 b SDA $end\n\
        $upscope $end $enddefinitions $end\n#0 $dumpvars za zb b0101 v $end\n#5 0b\n#6 0a\n";
    let levels = levels_from_vcd(text, "SCL", "SDA")?;
    let seen: Vec<(bool, bool)> = levels.iter().map(|l| (l.scl, l.sda)).collect();
    assert_eq!(seen, [(true, true), (true, false), (false, false)]);
    assert_eq!(levels[1].t_s.map(|t| (t * 1e6).round()), Some(50.0));
    Ok(())
}
