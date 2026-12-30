//! Runs one [`Command`]. Failures become JSON values, so the transports never branch.

use crate::*;
use serde_json::json;

fn encode_report(op: &str, result: Result<ToolpathLintReport, MakerError>) -> serde_json::Value {
    match result {
        Ok(report) => serde_json::to_value(&report)
            .unwrap_or_else(|e| serde_json::json!({"error": format!("{op} encode: {e}")})),
        Err(e) => serde_json::json!({"error": e.to_string()}),
    }
}

/// Dispatch one command headlessly. Never panics.
#[must_use]
pub fn dispatch(cmd: Command) -> serde_json::Value {
    match cmd {
        Command::Status => serde_json::json!({
            "app": "makercraft",
            "version": env!("CARGO_PKG_VERSION"),
            "mode": "pure-rust",
            "reference_rig": MakerEngine::reference_rig(),
            "commands": [
                CMD_STATUS, CMD_PRINTER_STATUS, CMD_CNC_STATUS, CMD_BUS_PINS,
                CMD_GCODE_LINT, CMD_GCODE_PREVIEW, CMD_GCODE_CHECK, CMD_GCODE_ESTIMATE,
                CMD_PRINTER_LIVE, CMD_CNC_PROBE, CMD_BUS_PROBE, CMD_SCOPE_IDN, CMD_LOGIC_CAPTURE,
                CMD_SCOPE_USB, CMD_LOGIC_USB,
                CMD_INSTRUMENT_SOURCES, CMD_INSTRUMENT_CAPTURE,
            ],
            "instruments": INSTRUMENT_SOURCES.iter().map(|s| serde_json::json!({
                "id": s.id,
                "former_repo": s.former_repo,
                "live_command": s.live_command,
            })).collect::<Vec<_>>(),
        }),
        Command::PrinterStatus => serde_json::to_value(MakerEngine::get_printer_status())
            .unwrap_or_else(
                |e| serde_json::json!({"error": format!("printer.status encode: {e}")}),
            ),
        Command::CncStatus => serde_json::to_value(MakerEngine::get_cnc_status())
            .unwrap_or_else(|e| serde_json::json!({"error": format!("cnc.status encode: {e}")})),
        Command::BusPins => serde_json::to_value(MakerEngine::get_bus_pins())
            .unwrap_or_else(|e| serde_json::json!({"error": format!("bus.pins encode: {e}")})),
        Command::GcodeLint { gcode, profile } => encode_report(
            "gcode.lint",
            find_profile(&profile).and_then(|m| MakerEngine::lint_gcode_with_profile(&gcode, &m)),
        ),
        Command::GcodeCheck { gcode, profile } => encode_report(
            "gcode.check",
            find_profile(&profile).and_then(|m| MakerEngine::lint_gcode_with_profile(&gcode, &m)),
        ),
        Command::GcodeEstimate { gcode, profile } => {
            match find_profile(&profile)
                .and_then(|m| MakerEngine::lint_gcode_with_profile(&gcode, &m))
            {
                Ok(report) => serde_json::json!({
                    "profile": pick_profile(&profile).name,
                    "segment_count": report.segment_count,
                    "travel_distance_mm": report.travel_distance_mm,
                    "estimated_minutes": report.estimated_minutes,
                    "passes_safety": report.passes_safety,
                    "errors": report.errors,
                    "warnings": report.warnings,
                }),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::GcodePreview { gcode } => match MakerEngine::preview_segments(&gcode) {
            Ok(path) => serde_json::to_value(&path).unwrap_or_else(
                |e| serde_json::json!({"error": format!("gcode.preview encode: {e}")}),
            ),
            Err(e) => serde_json::json!({"error": e.to_string()}),
        },
        Command::PrinterLive { url } => {
            makercraft_hal::live::printer_live(if url.trim().is_empty() {
                None
            } else {
                Some(url)
            })
        }
        Command::CncProbe { port } => makercraft_hal::live::cnc_probe(if port.trim().is_empty() {
            None
        } else {
            Some(port)
        }),
        Command::BusProbe { port } => makercraft_hal::live::bus_probe(if port.trim().is_empty() {
            None
        } else {
            Some(port)
        }),
        Command::ScopeIdn { addr } => makercraft_hal::live::scope_idn(if addr.trim().is_empty() {
            None
        } else {
            Some(addr)
        }),
        Command::LogicCapture { port, hz, samples } => makercraft_hal::live::logic_capture(
            if port.trim().is_empty() {
                None
            } else {
                Some(port)
            },
            hz,
            samples,
        ),
        Command::ScopeUsb { vid, pid } => makercraft_hal::usb::scope_usb(vid, pid),
        Command::LogicUsb {
            driver,
            hz,
            samples,
            cli,
        } => makercraft_hal::usb::logic_usb(
            if driver.trim().is_empty() {
                None
            } else {
                Some(driver)
            },
            hz,
            samples,
            if cli.trim().is_empty() {
                None
            } else {
                Some(cli)
            },
        ),
        Command::InstrumentSources => serde_json::json!({
            "sources": INSTRUMENT_SOURCES.iter().map(|s| serde_json::json!({
                "id": s.id,
                "former_repo": s.former_repo,
                "role": s.role,
                "live_command": s.live_command,
            })).collect::<Vec<_>>(),
        }),
        Command::InstrumentCapture { source, dir } => capture_instrument(&source, &dir),
        Command::PrinterOctoprint { url, api_key } => {
            makercraft_hal::live::printer_octoprint(non_empty_opt(url), non_empty_opt(api_key))
        }
        Command::PrinterPrusalink { url, api_key } => {
            makercraft_hal::live::printer_prusalink(non_empty_opt(url), non_empty_opt(api_key))
        }
        Command::PrinterMarlin { port } => {
            makercraft_hal::live::printer_marlin(non_empty_opt(port))
        }
        Command::DmmScpi { addr } => makercraft_hal::live::dmm_scpi(non_empty_opt(addr)),
        Command::FgenScpi { addr } => makercraft_hal::live::fgen_scpi(non_empty_opt(addr)),
        Command::GrblJog {
            port,
            axis,
            step_mm,
            feed_mm_min,
            confirm,
        } => makercraft_hal::live::grbl_jog(
            non_empty_opt(port),
            &axis,
            step_mm,
            feed_mm_min,
            confirm,
        ),
        Command::ListPorts => makercraft_hal::live::list_serial_ports(),
        Command::ProjectInspect {
            dir,
            profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            match project::inspect_project(std::path::Path::new(&dir), &profile, mat) {
                Ok(report) => serde_json::to_value(report)
                    .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::BatchStlAudit {
            dir,
            profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            match project::inspect_project(std::path::Path::new(&dir), &profile, mat) {
                Ok(report) => serde_json::json!({
                    "root": report.root,
                    "printer_profile": report.printer_profile,
                    "material": report.material,
                    "total_stl_files": report.total_stl_files,
                    "total_printed_parts": report.total_printed_parts,
                    "total_volume_cm3": report.total_volume_cm3,
                    "total_est_mass_g": report.total_est_mass_g,
                    "total_est_cost_eur": report.total_est_cost_eur,
                    "all_watertight": report.all_watertight,
                    "all_fit_bed": report.all_fit_bed,
                    "stl_audits": report.stl_audits,
                }),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::DxfInspect { path, profile } => match std::fs::read_to_string(&path) {
            Ok(text) => {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("drawing.dxf");
                match dxf::parse_dxf(name, &text, &profile) {
                    Ok(d) => serde_json::json!({
                        "name": d.name,
                        "entity_count": d.entity_count,
                        "width_mm": d.width_mm,
                        "height_mm": d.height_mm,
                        "hole_diameters": d.hole_diameters,
                        "machine_profile": d.machine_profile,
                        "fits_machine": d.fits_machine,
                        "fit_note": d.fit_note,
                    }),
                    Err(e) => serde_json::json!({"error": e.to_string()}),
                }
            }
            Err(e) => serde_json::json!({"error": format!("read {path}: {e}")}),
        },
        Command::MakerspacePack {
            project_dir,
            out_dir,
            printer_profile,
            cnc_profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            let target = if out_dir.trim().is_empty() {
                std::env::temp_dir().join("makercraft-pack")
            } else {
                std::path::PathBuf::from(&out_dir)
            };
            match dxf::export_makerspace_pack(
                std::path::Path::new(&project_dir),
                &target,
                &printer_profile,
                &cnc_profile,
                mat,
            ) {
                Ok(rep) => serde_json::to_value(rep)
                    .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::CalcFeedsSpeeds {
            material,
            tool_dia_mm,
            flutes,
            rpm,
        } => calc::cnc_feeds_speeds(&material, tool_dia_mm, flutes, rpm),
        Command::CalcHallMagnet {
            diameter_mm,
            thickness_mm,
            br_mt,
            gap_mm,
        } => calc::hall_magnet_field_mt(diameter_mm, thickness_mm, br_mt, gap_mm),
        Command::CalcScrewDrills => calc::screw_drill_table(),
        Command::PacksList { dir } => packs::list_json(&dir, chrono::Local::now().date_naive()),
        Command::PackRead {
            kind,
            id,
            file,
            dir,
        } => packs::read_json(&kind, &id, &file, &dir),
        Command::BuildShow { dir, id } => builds::show_json(&dir, &id),
        Command::BuildGates { dir, id } => gates::report_json(&dir, &id),
        Command::GateRun {
            dir,
            id,
            assembly,
            gate,
            profile,
        } => gates::run_json(&dir, &id, &assembly, &gate, &profile),
        Command::GeometrySources { dir } => geometry_source::sources_json(&dir),
        Command::GeometryRegenerate {
            dir,
            script,
            params,
            out_dir,
            confirm,
        } => geometry_source::regenerate_json(&dir, &script, &params, &out_dir, confirm),
        Command::SlicerProbe => slicer::probe_json(),
        Command::SlicerPack { dir, profile } => slicer::pack_project_plates(&dir, &profile),
        Command::SlicerSlice {
            dir,
            stl,
            out_gcode,
            profile,
            layer_height_mm,
            infill_pct,
            confirm,
        } => slicer::slice_json(
            &dir,
            &stl,
            &out_gcode,
            &profile,
            layer_height_mm,
            infill_pct,
            confirm,
        ),
        Command::MetrologyRecord {
            dir,
            assembly,
            part,
            printer,
            material,
            kind,
            nominal_mm,
            measured_mm,
            tolerance_mm,
            fits,
            note,
        } => metrology::record_json(
            &dir,
            &assembly,
            &part,
            &printer,
            &material,
            &kind,
            nominal_mm,
            measured_mm,
            tolerance_mm,
            fits,
            &note,
        ),
        Command::MetrologyReport { dir } => metrology::report_json(&dir),
        Command::DeviceBenchProbe => device_bench::probe_json(),
        Command::FirmwareBuild {
            dir,
            firmware_dir,
            confirm,
        } => device_bench::firmware_build_json(&dir, &firmware_dir, confirm),
        Command::MidiVerify {
            dir,
            assembly,
            channel,
            start_note,
            count,
            events,
        } => device_bench::midi_verify_json(&dir, &assembly, channel, start_note, count, &events),
        Command::BuildBook {
            dir,
            id,
            profile,
            out_rel,
            confirm,
        } => build_book::book_json(&dir, &id, &profile, &out_rel, confirm),
        Command::BuildPlan {
            dir,
            id,
            city,
            gear_tier,
        } => planner::plan_json(&dir, &id, &city, &gear_tier),
        Command::CityList { dir } => home_city::list_json(&dir),
        Command::CityShow { id, dir } => home_city::show_json(&id, &dir),
        Command::CitySetHome { id } => home_city::set_home_json(&id),
        Command::CityFind {
            name,
            pick,
            confirm,
        } => city_find::find_json(&name, pick, confirm, &makercraft_hal::web::ask),
        Command::CitySeen {
            city,
            sighting,
            undo,
            confirm,
        } => crate::city_seen::seen_json(&city, &sighting, undo, confirm),
        Command::CityExport {
            id,
            out_dir,
            confirm,
        } => crate::city_share::export_json(&id, &out_dir, confirm),
        Command::CityImport { path, confirm } => crate::city_share::import_json(&path, confirm),
        Command::BuildKanban { dir, id } => kanban::kanban_json(&dir, &id),
        Command::LaserMaterialCheck { material } => laser::material_check_json(&material),
        Command::LaserPreflight {
            file,
            material,
            thickness_mm,
            profile,
        } => laser::preflight_json(&file, &material, thickness_mm, &profile),
        Command::LaserJob { params } => laser_job::laser_job_json(&params),
        Command::LaserBox {
            params,
            out_dir,
            confirm,
        } => laser_tools::box_json(&params, &out_dir, confirm),
        Command::LaserWaffle {
            stl_file,
            params,
            out_dir,
            confirm,
        } => {
            let mesh_res = if stl_file.trim().is_empty() {
                Ok(sample_calibration_part_stl())
            } else {
                std::fs::read(&stl_file)
                    .map_err(|e| MakerError::Parse(format!("read STL '{stl_file}': {e}")))
                    .and_then(|bytes| parse_stl(&stl_file, &bytes))
            };
            match mesh_res.and_then(|m| laser_waffle::generate_waffle_kit(&m, &params)) {
                Ok(rep) => {
                    let mut written = Vec::new();
                    if confirm && !out_dir.trim().is_empty() {
                        match laser_waffle::write_waffle_outputs(
                            &rep,
                            std::path::Path::new(&out_dir),
                        ) {
                            Ok(files) => written = files,
                            Err(e) => return json!({"ok": false, "error": e.to_string()}),
                        }
                    }
                    json!({
                        "ok": true,
                        "dry_run": !(confirm && !out_dir.trim().is_empty()),
                        "written_files": written,
                        "report": rep,
                    })
                }
                Err(e) => json!({"ok": false, "error": e.to_string()}),
            }
        }
        Command::LaserKit {
            preset,
            spec_json,
            out_dir,
            confirm,
        } => {
            let spec_res = if !spec_json.trim().is_empty() {
                serde_json::from_str::<laser_kit::KitSpec>(&spec_json)
                    .map_err(|e| MakerError::Parse(format!("invalid kit spec JSON: {e}")))
            } else {
                let p = if preset.trim().is_empty() {
                    "gear_clock"
                } else {
                    preset.as_str()
                };
                laser_kit::KitSpec::preset(p)
            };
            match spec_res.and_then(|s| laser_kit::generate_kit(&s)) {
                Ok(rep) => {
                    let mut written = Vec::new();
                    if confirm && !out_dir.trim().is_empty() {
                        match laser_kit::write_kit_outputs(&rep, std::path::Path::new(&out_dir)) {
                            Ok(files) => written = files,
                            Err(e) => return json!({"ok": false, "error": e.to_string()}),
                        }
                    }
                    json!({
                        "ok": true,
                        "dry_run": !(confirm && !out_dir.trim().is_empty()),
                        "written_files": written,
                        "report": rep,
                    })
                }
                Err(e) => json!({"ok": false, "error": e.to_string()}),
            }
        }
        Command::LaserKerfCoupon {
            thickness_mm,
            out_dir,
            confirm,
        } => laser_tools::coupon_json(thickness_mm, &out_dir, confirm),
        Command::LaserKerfRecord {
            project_dir,
            measurement,
            confirm,
        } => laser_tools::kerf_record_json(&project_dir, &measurement, confirm),
        Command::LaserKerfList { project_dir } => laser_tools::kerf_list_json(&project_dir),
        Command::CamMill { params } => cam_mill::mill_json(&params),
        Command::CamTools {
            project_dir,
            tool,
            stock,
            max_feed_mm_min,
        } => cam_tools::tools_json(&project_dir, &tool, &stock, max_feed_mm_min),
        Command::CatalogList {
            dir,
            kind,
            pack,
            tag,
            level,
        } => catalog::list_json(
            &dir,
            &catalog::Filter {
                kind,
                pack,
                tag,
                level,
            },
        ),
        Command::CatalogSearch {
            dir,
            query,
            kind,
            limit,
        } => catalog::search_json(
            &dir,
            &query,
            &catalog::Filter {
                kind,
                ..catalog::Filter::default()
            },
            limit,
        ),
        Command::CatalogCheck { dir, online } => {
            catalog_check::check_json(&dir, online, chrono::Local::now().date_naive())
        }
        Command::WorkflowsList => workflows::list_json(),
        Command::WorkflowPlan { id, dir } => workflows::plan_json(&id, &dir),
        Command::OnboardingProbe => onboarding::probe_json(),
        Command::GcodeLayers { gcode } => gcode_v2::layers_json(&gcode),
        Command::GcodeDiff { gcode_a, gcode_b } => gcode_v2::diff_json(&gcode_a, &gcode_b),
        Command::CamDrillDxf {
            file,
            profile,
            depth_mm,
            peck_mm,
            safe_z_mm,
            plunge_feed_mm_min,
            spindle_rpm,
            out_gcode,
            confirm,
        } => {
            let params = cam25d::DrillParams {
                profile,
                depth_mm,
                peck_mm,
                safe_z_mm,
                plunge_feed_mm_min,
                spindle_rpm,
                ..cam25d::DrillParams::default()
            };
            cam25d::drill_dxf_json(&file, &params, &out_gcode, confirm)
        }
        Command::JobQueueAdd {
            dir,
            machine,
            title,
            file_path,
        } => job_queue::add_json(&dir, &machine, &title, &file_path),
        Command::JobQueueList { dir, state } => job_queue::list_json(&dir, &state),
        Command::JobQueueUpdate {
            dir,
            job_id,
            state,
            note,
            confirm,
        } => job_queue::update_json(&dir, job_id, &state, &note, confirm),
        Command::BenchMeasureWaveform {
            samples,
            sample_rate_hz,
        } => bench_dsp::measure_waveform_json(&samples, sample_rate_hz),
        Command::BenchDecodeUart {
            samples,
            sample_rate_hz,
            baud,
        } => bench_dsp::decode_uart_json(&samples, sample_rate_hz, baud),
        Command::BenchDecodeSpi { sck, mosi, cs } => {
            bench_dsp::decode_spi_json(&sck, &mosi, cs.as_deref())
        }
        Command::BenchDecodeI2c { params } => i2c::decode_i2c_json(&params),
        Command::BuildLimits {
            dir,
            id,
            measured,
            confirm,
        } => limits_check::limits_json(&dir, &id, &measured, confirm),
        Command::GeometryRegenerateAudit { params } => regen_audit::regenerate_audit_json(&params),
        Command::SlicerPlates { params } => plate_slicing::plates_json(&params),
        Command::BenchExportVcd {
            channels,
            sample_rate_hz,
        } => bench_dsp::export_vcd_json(&channels, sample_rate_hz),
        Command::SerialExchange {
            port,
            baud,
            send_line,
            read_ms,
        } => makercraft_hal::embedded::serial_exchange(
            non_empty_opt(port),
            baud,
            non_empty_opt(send_line),
            read_ms,
        ),
        Command::McuProbe => makercraft_hal::embedded::mcu_probe_flashers(),
        Command::McuFlashUf2 {
            uf2_path,
            drive,
            confirm,
        } => makercraft_hal::embedded::mcu_flash_uf2(&uf2_path, non_empty_opt(drive), confirm),
        Command::PrinterUploadGcode {
            firmware,
            url,
            api_key,
            filename,
            gcode,
            profile,
            start_print,
            confirm,
        } => {
            let name = if profile.trim().is_empty() {
                "printer"
            } else {
                profile.as_str()
            };
            let printer = match crate::profiles::find_profile(name) {
                Ok(p) if p.kind == crate::ProfileKind::Printer => p,
                Ok(p) => {
                    return serde_json::json!({
                        "uploaded": false,
                        "error": format!("{} is not a printer", p.name),
                    })
                }
                Err(e) => return serde_json::json!({"uploaded": false, "error": e.to_string()}),
            };
            // Safety gate: never upload unsafe printer G-code even if confirm=true.
            match MakerEngine::lint_gcode_with_profile(&gcode, &printer) {
                Ok(rep) if !rep.passes_safety => serde_json::json!({
                    "uploaded": false,
                    "blocked_by_safety_lint": true,
                    "errors": rep.errors,
                    "message": "refused to upload G-code that failed printer safety lint",
                }),
                Err(e) => serde_json::json!({
                    "uploaded": false,
                    "blocked_by_safety_lint": true,
                    "error": e.to_string(),
                }),
                Ok(_) => makercraft_hal::embedded::printer_upload_gcode(
                    &firmware,
                    non_empty_opt(url),
                    non_empty_opt(api_key),
                    &filename,
                    &gcode,
                    start_print,
                    confirm,
                ),
            }
        }
        Command::GrblStreamGcode {
            port,
            gcode,
            confirm,
        } => {
            // Safety gate: never stream unsafe CNC G-code even if confirm=true.
            match MakerEngine::lint_gcode_with_profile(&gcode, &MachineProfile::default_cnc()) {
                Ok(rep) if !rep.passes_safety => serde_json::json!({
                    "streamed": false,
                    "blocked_by_safety_lint": true,
                    "errors": rep.errors,
                    "message": "refused to stream G-code that failed GRBL CNC safety lint",
                }),
                Err(e) => serde_json::json!({
                    "streamed": false,
                    "blocked_by_safety_lint": true,
                    "error": e.to_string(),
                }),
                Ok(_) => makercraft_hal::embedded::grbl_stream_gcode(
                    non_empty_opt(port),
                    &toolpath::without_comments(&gcode),
                    confirm,
                ),
            }
        }
    }
}

fn non_empty_opt(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}
