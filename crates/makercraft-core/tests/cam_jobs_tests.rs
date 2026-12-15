//! Integration tests for E5 2.5D CAM DXF peck-drilling and E6 SQLite Job Queue.

use makercraft_core::cam25d::{generate_dxf_drill_gcode, DrillParams};
use makercraft_core::job_queue::{enqueue_job, list_jobs, update_job_state, JobState};
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-e5e6-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn cam_drilling_generates_lint_passing_grbl_program_from_dxf_circles() {
    let root = scratch("cam");
    let dxf = root.join("plate.dxf");
    let sample = "\
0\nSECTION\n2\nENTITIES\n\
0\nCIRCLE\n8\nHOLES\n10\n20.0\n20\n20.0\n40\n2.0\n\
0\nCIRCLE\n8\nHOLES\n10\n120.0\n20\n20.0\n40\n2.0\n\
0\nCIRCLE\n8\nHOLES\n10\n120.0\n20\n80.0\n40\n2.0\n\
0\nENDSEC\n0\nEOF\n";
    let _ = std::fs::write(&dxf, sample);

    let params = DrillParams::default();
    let rep = generate_dxf_drill_gcode(&dxf, &params, None, false);
    assert!(rep.is_ok(), "{rep:?}");
    if let Ok(r) = rep {
        assert!(r.ok, "{r:?}");
        assert!(r.lint_passed, "{:?}", r.lint_errors);
        assert_eq!(r.hole_count, 3);
        assert!(r.gcode.contains("G21"));
        assert!(r.gcode.contains("M30"));
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sqlite_job_queue_enqueues_updates_and_confirm_gates_cancel() {
    let root = scratch("jobs");
    let db = root.join("journal/jobs.sqlite");

    let j = enqueue_job(&db, "prusa_mk4s", "Plate 1: spacers", "plates/plate1.gcode");
    assert!(j.is_ok(), "{j:?}");
    if let Ok(job) = j {
        assert_eq!(job.state, JobState::Queued);

        let running = update_job_state(&db, job.id, JobState::Running, "started", false);
        assert!(running.is_ok());

        // Cancel without confirm must fail.
        let unconfirmed = update_job_state(&db, job.id, JobState::Cancelled, "abort", false);
        assert!(unconfirmed.is_err());

        // Done succeeds and records outcome note.
        let done = update_job_state(&db, job.id, JobState::Done, "clean print, 0 warps", false);
        assert!(done.is_ok());
        if let Ok(d) = done {
            assert_eq!(d.state, JobState::Done);
            assert_eq!(d.outcome_note, "clean print, 0 warps");
        }

        let listed = list_jobs(&db, Some(JobState::Done)).unwrap_or_default();
        assert_eq!(listed.len(), 1);
    }

    let _ = std::fs::remove_dir_all(&root);
}
