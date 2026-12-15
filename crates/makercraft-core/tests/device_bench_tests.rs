//! Device test bench tests (roadmap E10 slice 1): toolchain probe, dry-run firmware
//! build wrapper, and 30-note MIDI pedalboard note-map verification + bring_up journal.

use makercraft_core::device_bench::{
    build_firmware, probe_device_bench_tools, read_bring_up_records, record_midi_bring_up,
    verify_midi_note_events, MidiEvent, MidiNoteMapPlan,
};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-bench-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn probe_returns_expected_toolchain_entries() {
    let tools = probe_device_bench_tools();
    assert!(tools.iter().any(|t| t.binary == "cargo"));
    assert!(tools.iter().any(|t| t.binary == "elf2uf2-rs"));
}

#[test]
fn firmware_build_is_dry_run_by_default_and_extracts_package_name() {
    let root = scratch("fw");
    let _ = std::fs::create_dir_all(root.join("firmware/.cargo"));
    let _ = std::fs::write(
        root.join("firmware/Cargo.toml"),
        "[package]\nname = \"pedal-fw\"\nversion = \"0.1.0\"\n",
    );
    let _ = std::fs::write(
        root.join("firmware/.cargo/config.toml"),
        "[build]\ntarget = \"thumbv6m-none-eabi\"\n",
    );

    let rep = build_firmware(&root, "firmware", false);
    assert!(rep.is_ok(), "{rep:?}");
    if let Ok(r) = rep {
        assert!(r.dry_run);
        assert!(!r.executed);
        assert_eq!(r.package_name.as_deref(), Some("pedal-fw"));
        assert_eq!(r.target_hint.as_deref(), Some("thumbv6m-none-eabi"));
    }

    let esc = build_firmware(&root, "../escape", false);
    assert!(esc.is_err());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn midi_verifier_checks_all_30_pedalboard_notes_on_channel_4_and_records_journal() {
    let root = scratch("midi");
    let plan = MidiNoteMapPlan::pedalboard_30();

    // Missing note 65 -> fails
    let incomplete: Vec<MidiEvent> = (36..65)
        .map(|n| MidiEvent {
            channel: 4,
            note: n,
            velocity: 100,
        })
        .collect();
    let fail_rep = verify_midi_note_events(&plan, &incomplete);
    assert!(!fail_rep.ok);
    assert_eq!(fail_rep.missing_notes, vec![65]);

    // All 30 notes (36..=65) on ch 4 -> passes and writes journal/bring_up.jsonl
    let complete: Vec<MidiEvent> = (36..=65)
        .map(|n| MidiEvent {
            channel: 4,
            note: n,
            velocity: 100,
        })
        .collect();
    let res = record_midi_bring_up(&root, "firmware", &plan, &complete);
    assert!(res.is_ok(), "{res:?}");
    if let Ok((rep, rec)) = res {
        assert!(rep.ok);
        assert!(rec.ok);
        assert_eq!(rec.seq, 1);
    }

    let recs = read_bring_up_records(&root).unwrap_or_default();
    assert_eq!(recs.len(), 1);
    assert!(recs[0].ok);

    let _ = std::fs::remove_dir_all(&root);
}
