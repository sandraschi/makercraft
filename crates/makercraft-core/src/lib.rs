//! MakerCraft Core Engine
//!
//! Real G-code parsing, collision detection, toolpath safety linting,
//! and digital manufacturing job estimation.
//!
//! Reference rig (everything is linted against this unless a custom
//! profile is supplied):
//! - 3D printer: Ender-3 class, Klipper/Moonraker, 220 x 220 x 250 mm
//! - CNC router: 3018 class, GRBL 1.1h, 300 x 180 x 45 mm, 20k RPM spindle
//! - Logic: Bus Pirate v4, 3.3 V pullups
//!
//! L1: transports (CLI/MCP/GUI) are forbidden from touching parsing or HAL
//! directly. Everything routes through [`dispatch`] with typed [`Command`]
//! params, so the MCP server is a thin frame around one function.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

pub mod bench;
pub mod bench_dsp;
pub mod build_book;
pub mod builds;
pub mod calc;
pub mod cam25d;
pub mod cam_collect;
pub mod cam_finish;
pub mod cam_mill;
pub mod cam_path;
pub mod cam_ramp;
pub mod cam_tools;
pub mod catalog;
pub mod catalog_builtin;
pub mod catalog_check;
pub mod catalog_kinds;
mod city_builtin;
pub mod city_find;
pub mod city_save;
pub mod city_seen;
pub mod city_share;
mod command;
pub mod device_bench;
mod dispatch;
pub mod dxf;
mod filament;
pub mod gates;
pub mod gcode_explain;
pub mod gcode_v2;
pub mod geom2d;
pub mod geometry_source;
pub mod home_city;
pub mod i18n;
pub mod i2c;
mod instruments;
pub mod job_queue;
mod journal;
pub mod kanban;
pub mod laser;
pub mod laser_box;
pub mod laser_card;
pub mod laser_job;
pub mod laser_kerf;
pub mod laser_kit;
pub mod laser_ops;
pub mod laser_tools;
pub mod laser_waffle;
pub mod limits_check;
mod lint;
pub mod llm_config;
pub mod metrology;
pub mod onboarding;
pub mod packs;
pub mod planner;
pub mod plate_slicing;
mod profiles;
pub mod project;
pub mod project_new;
pub mod regen_audit;
pub mod skills;
pub mod skins;
pub mod slicer;
pub mod stencilcraft;
mod stl;
mod toolpath;
pub mod workflows;

/// Embedded repository help manual (`HELP.md`).
pub const HELP_MD: &str = include_str!("../../../HELP.md");

pub use command::*;
pub use dispatch::dispatch;
pub use filament::*;
pub use instruments::*;
pub use lint::*;
pub use profiles::*;
pub use stl::*;

use thiserror::Error;

/// Documented reference rig. Declare it so hardware behavior stays
/// testable instead of theoretical (fleet KIBITZ rule).
pub const REFERENCE_RIG: &str = "Ender-3 class Klipper/Moonraker 220x220x250 + 3018 class GRBL 1.1h 300x180x45 + Bus Pirate v4 @3.3V";

#[derive(Error, Debug)]
pub enum MakerError {
    #[error("Safety violation: {0}")]
    Safety(String),
    #[error("Parse error: {0}")]
    Parse(String),
}
