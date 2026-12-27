//! New electronics project scaffold: from a short description (what it is, case, power
//! supply, display, sensors, actuators, audio, processor board, and for a thing that moves
//! its drive base and mast, plus size, weight and runtime targets) to a build pack folder
//! that the Project page, `build show` and the gates can read.
//!
//! The scaffold writes a starting point, not a design: every part is a line to check and
//! buy or draw. Nothing is claimed as made; the build status is `design`.

use crate::builds::{Limits, Part, Process, ASSEMBLIES_DIR, BUILD_FILE, JOURNAL_DIR};
use crate::packs::valid_id;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One choice in a selection list: stable id, label for the UI, and the BOM line it adds
/// (empty when the choice adds no part).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
    pub part: &'static str,
}

const fn choice(id: &'static str, label: &'static str, part: &'static str) -> Choice {
    Choice { id, label, part }
}

pub const BOARDS: &[Choice] = &[
    choice(
        "esp32",
        "ESP32 DevKit (WiFi + Bluetooth)",
        "ESP32 DevKit board",
    ),
    choice(
        "esp32-s3",
        "ESP32-S3 DevKit (USB, more RAM)",
        "ESP32-S3 DevKit board",
    ),
    choice("esp32-c3", "ESP32-C3 (small, RISC-V)", "ESP32-C3 board"),
    choice("pico", "Raspberry Pi Pico (RP2040)", "Raspberry Pi Pico"),
    choice(
        "pico-w",
        "Raspberry Pi Pico W (RP2040 + WiFi)",
        "Raspberry Pi Pico W",
    ),
    choice(
        "pi-zero-2w",
        "Raspberry Pi Zero 2 W (Linux)",
        "Raspberry Pi Zero 2 W",
    ),
    choice("pi-5", "Raspberry Pi 5 (Linux)", "Raspberry Pi 5"),
    choice("arduino-nano", "Arduino Nano (ATmega328P)", "Arduino Nano"),
    choice("stm32", "STM32 board (Blue Pill / Nucleo)", "STM32 board"),
    choice(
        "other",
        "Other board (name it in the notes)",
        "processor board",
    ),
];

pub const CASES: &[Choice] = &[
    choice("printed", "3D printed case", "printed case"),
    choice(
        "laser",
        "Laser-cut case (plywood or acrylic)",
        "laser-cut case panels",
    ),
    choice("bought", "Bought enclosure", "enclosure"),
    choice("none", "No case (open board)", ""),
];

pub const POWER: &[Choice] = &[
    choice("usb", "USB 5 V (cable or power bank)", "USB cable"),
    choice(
        "lipo",
        "LiPo cell with charger board",
        "LiPo cell 3.7 V with charger board",
    ),
    choice(
        "battery",
        "AA / AAA battery holder",
        "battery holder with cells",
    ),
    choice(
        "barrel-12v",
        "12 V wall adapter with step-down",
        "12 V adapter and step-down converter",
    ),
    choice(
        "mains-psu",
        "Mains power supply module",
        "enclosed mains power supply",
    ),
    choice("poe", "Power over Ethernet", "PoE splitter"),
];

pub const DISPLAYS: &[Choice] = &[
    choice("none", "No display", ""),
    choice(
        "oled",
        "Small OLED (SSD1306, I2C)",
        "OLED display SSD1306 0.96 inch",
    ),
    choice("tft", "Colour TFT (SPI)", "TFT display SPI"),
    choice("epaper", "E-paper display", "e-paper display module"),
    choice(
        "lcd1602",
        "Character LCD 16x2",
        "LCD 1602 with I2C backpack",
    ),
    choice("hdmi", "HDMI monitor (Linux boards)", "HDMI display"),
    choice("leds", "Status LEDs only", "status LEDs with resistors"),
];

/// Microphone and speaker. `part` is unused here: the parts depend on the choice.
pub const AUDIO: &[Choice] = &[
    choice("none", "No audio", ""),
    choice("mic", "Microphone", ""),
    choice("speaker", "Speaker", ""),
    choice("both", "Microphone and speaker", ""),
];

/// Drive base of a thing that moves. `part` is unused here.
pub const DRIVES: &[Choice] = &[
    choice("none", "No drive base", ""),
    choice("diff2", "2-wheel differential with caster", ""),
    choice("wheels4", "4-wheel drive", ""),
    choice("mecanum", "Mecanum wheels (moves sideways)", ""),
    choice("tracked", "Tracks", ""),
];

/// Mast or carrier stalk on top of the base. `part` is unused here.
pub const MASTS: &[Choice] = &[
    choice("none", "No mast", ""),
    choice("fixed", "Fixed mast", ""),
    choice("telescopic", "Telescopic stalk (extends and retracts)", ""),
];

/// Whether the project is a robot, and how it stands. `part` is unused here.
pub const ROBOTS: &[Choice] = &[
    choice("none", "Not a robot", ""),
    choice("wheeled", "Robot, wheeled", ""),
    choice("legged", "Robot, legged", ""),
    choice("fixed", "Robot, fixed in place", ""),
];

/// What sits at the end of each appendage. `part` is unused here.
pub const APPENDAGE_ENDS: &[Choice] = &[
    choice("hook", "Hook", ""),
    choice("gripper", "Gripper (two jaws)", ""),
    choice("three-finger", "Three-fingered hand", ""),
    choice("humanoid", "Humanoid hand (five fingers)", ""),
];

/// Most legs or appendages one project may ask for.
pub const MAX_LIMBS: u32 = 12;

/// Ways to decorate the finished thing; several can be chosen. `part` is unused here.
pub const DECORATIONS: &[Choice] = &[
    choice("paint", "Spray paint", ""),
    choice("shell", "Outer shell", ""),
    choice("textile", "Textile cover", ""),
    choice("tiles", "Decorative tiles", ""),
    choice("leds", "LED blinkenlights", ""),
];
/// Starting figure for the joints of one leg or one appendage.
const JOINTS_PER_LIMB: u32 = 3;

fn find(list: &'static [Choice], id: &str) -> Option<Choice> {
    list.iter().copied().find(|c| c.id == id.trim())
}

/// Like `find`, but an empty id means the list's `none` entry.
fn find_or_none(list: &'static [Choice], id: &str) -> Option<Choice> {
    if id.trim().is_empty() {
        find(list, "none")
    } else {
        find(list, id)
    }
}

/// What the New Project page collects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewProjectSpec {
    pub name: String,
    /// What the thing is and does, in the author's words.
    pub what: String,
    pub board: String,
    pub case: String,
    pub power: String,
    pub display: String,
    /// One sensor per entry, as the author names it (for example "BME280").
    pub sensors: Vec<String>,
    /// One actuator per entry, as the author names it (for example "SG90 servo").
    pub actuators: Vec<String>,
    /// Id from `AUDIO`; empty means none.
    pub audio: String,
    /// Id from `ROBOTS`; empty means not a robot.
    pub robot: String,
    /// Id from `DRIVES`. Read only for a wheeled robot, which needs one.
    pub drive: String,
    /// Number of legs. Read only for a legged robot, which needs 1 to `MAX_LIMBS`.
    pub legs: u32,
    /// Number of appendages (arms), 0 to `MAX_LIMBS`; 0 means none.
    pub appendages: u32,
    /// Id from `APPENDAGE_ENDS`. Read only when there are appendages.
    pub appendage_end: String,
    /// Id from `MASTS`; empty means none.
    pub mast: String,
    /// Decoration, one per entry: an id from `DECORATIONS`, or any other text, which
    /// becomes one part under that name.
    pub decorations: Vec<String>,
    /// Size, weight and runtime targets; all optional.
    pub limits: Limits,
    pub notes: String,
}

/// Folder and pack id for a project name: lower case, a-z 0-9 and '-', at most 64.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(64);
    out.trim_matches('-').to_string()
}

/// Split a free-text sensor list on commas, semicolons and line breaks.
#[must_use]
pub fn parse_sensors(text: &str) -> Vec<String> {
    text.split([',', ';', '\n'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Serialize)]
struct PackFile<'a> {
    kind: &'a str,
    id: &'a str,
    title: &'a str,
    version: &'a str,
    language: &'a str,
    description: &'a str,
    sources: Vec<&'a str>,
}

#[derive(Serialize)]
struct BuildFile<'a> {
    status: &'a str,
    summary: &'a str,
    assemblies: Vec<&'a str>,
    #[serde(skip_serializing_if = "Limits::is_empty")]
    limits: Limits,
}

#[derive(Serialize)]
struct AssemblyFile<'a> {
    title: &'a str,
    summary: &'a str,
    part: Vec<Part>,
}

fn part(name: &str, process: Process, note: &str) -> Part {
    Part {
        name: name.to_string(),
        qty: 1,
        process,
        source: None,
        material: None,
        size: None,
        place: None,
        note: if note.is_empty() {
            None
        } else {
            Some(note.to_string())
        },
        optional: false,
    }
}

fn parts(qty: u32, name: &str, process: Process, note: &str) -> Part {
    Part {
        qty,
        ..part(name, process, note)
    }
}

const NOT_DRAWN_PRINT: &str = "Not drawn yet. Export the STL to stl/ and name it as the source.";

fn audio_parts(id: &str) -> Vec<Part> {
    let mut out = Vec::new();
    if matches!(id, "mic" | "both") {
        out.push(part(
            "I2S microphone module (INMP441 or similar)",
            Process::Buy,
            "Needs an I2S input on the board. Boards without one take an analog microphone module or a USB microphone instead.",
        ));
    }
    if matches!(id, "speaker" | "both") {
        out.push(part(
            "I2S amplifier module (MAX98357A or similar)",
            Process::Buy,
            "Needs an I2S output on the board. Linux boards can use a USB sound adapter instead.",
        ));
        out.push(part(
            "speaker",
            Process::Buy,
            "Match impedance and power to the amplifier, and the diameter to the case.",
        ));
    }
    out
}

fn drive_parts(id: &str) -> Vec<Part> {
    const MOTOR_NOTE: &str =
        "Pick voltage and gear ratio from the target weight and speed; note the stall current.";
    const DRIVER_NOTE: &str =
        "Rate it above the stall current of the motors. Motors get their own supply rail, not the board's.";
    let chassis = part(
        "chassis plate with motor mounts",
        Process::Print,
        "Not drawn yet. Print or laser-cut it; set the process to match and name the file as the source.",
    );
    match id {
        "diff2" => vec![
            parts(2, "gear motor with encoder", Process::Buy, MOTOR_NOTE),
            parts(2, "wheel", Process::Buy, ""),
            part("caster wheel", Process::Buy, ""),
            part("dual motor driver", Process::Buy, DRIVER_NOTE),
            chassis,
        ],
        "wheels4" => vec![
            parts(4, "gear motor with encoder", Process::Buy, MOTOR_NOTE),
            parts(4, "wheel", Process::Buy, ""),
            parts(2, "dual motor driver", Process::Buy, DRIVER_NOTE),
            chassis,
        ],
        "mecanum" => vec![
            parts(4, "gear motor with encoder", Process::Buy, MOTOR_NOTE),
            parts(
                2,
                "mecanum wheel, left-handed",
                Process::Buy,
                "Left and right wheels sit diagonally opposite each other.",
            ),
            parts(2, "mecanum wheel, right-handed", Process::Buy, ""),
            parts(2, "dual motor driver", Process::Buy, DRIVER_NOTE),
            chassis,
        ],
        "tracked" => vec![
            parts(2, "gear motor with encoder", Process::Buy, MOTOR_NOTE),
            part(
                "track set with drive sprockets and idlers",
                Process::Buy,
                "",
            ),
            part("dual motor driver", Process::Buy, DRIVER_NOTE),
            chassis,
        ],
        _ => Vec::new(),
    }
}

fn mast_parts(id: &str) -> Vec<Part> {
    match id {
        "fixed" => vec![
            part(
                "mast tube or profile",
                Process::Buy,
                "Length from the height limit; check that the base does not tip with the load on top.",
            ),
            part("mast foot and head bracket", Process::Print, NOT_DRAWN_PRINT),
        ],
        "telescopic" => vec![
            part(
                "telescopic tube set",
                Process::Buy,
                "Check the play at full extension and the retracted length against the height limit.",
            ),
            part(
                "lift drive (leadscrew with motor, or cord winch)",
                Process::Buy,
                "Size it for the load on top plus the weight of the moving tubes.",
            ),
            parts(
                2,
                "end stop switch",
                Process::Buy,
                "One at each end of travel, so the drive cannot run into the stop.",
            ),
            part("tube guides and head bracket", Process::Print, NOT_DRAWN_PRINT),
        ],
        _ => Vec::new(),
    }
}

const JOINT_NOTE: &str =
    "Starting figure of three joints each; change the quantity to the real joint count.";

/// Parts for one decoration entry: a known id, or free text as a single part.
fn decoration_parts(entry: &str) -> Vec<Part> {
    match entry {
        "paint" => vec![
            part(
                "primer",
                Process::Buy,
                "Printed PLA and PETG need a plastic primer. Test primer and paint on a scrap of the same material first.",
            ),
            part(
                "spray paint",
                Process::Buy,
                "Paint before final assembly and mask screw holes, mating faces and vents.",
            ),
            part("clear coat", Process::Buy, ""),
        ],
        "shell" => vec![part(
            "outer shell",
            Process::Print,
            "Not drawn yet. Draw it around the finished mechanics, with openings for sensors, speaker, vents and charging. Export the STL to stl/ and name it as the source.",
        )],
        "textile" => vec![
            part(
                "textile cover",
                Process::Buy,
                "Cut to a pattern taken from the finished body. Keep it clear of moving parts, vents and anything that gets hot.",
            ),
            part(
                "fasteners for the textile (hook-and-loop or snaps)",
                Process::Buy,
                "Removable, so the electronics stay reachable.",
            ),
        ],
        "tiles" => vec![
            part(
                "decorative tiles",
                Process::Buy,
                "Tiles are heavy: weigh one and count them against the weight limit.",
            ),
            part(
                "tile adhesive",
                Process::Buy,
                "Must stick to the body material; test on a scrap.",
            ),
        ],
        "leds" => vec![
            part(
                "addressable LED strip (WS2812B or similar)",
                Process::Buy,
                "Up to 60 mA per LED at full white: add the LEDs to the power budget and feed long strips from both ends.",
            ),
            part(
                "level shifter 3.3 V to 5 V for the LED data line",
                Process::Buy,
                "Needed with 3.3 V boards; 5 V boards drive the strip directly.",
            ),
        ],
        other => vec![part(other, Process::Buy, "")],
    }
}

/// One 16-channel driver per 16 servos.
fn servo_drivers(servos: u32) -> Part {
    parts(
        servos.div_ceil(16).max(1),
        "16-channel servo driver (PCA9685 or similar)",
        Process::Buy,
        "Servos get their own supply rail sized for the sum of their stall currents.",
    )
}

fn leg_parts(legs: u32) -> Vec<Part> {
    let servos = legs * JOINTS_PER_LIMB;
    vec![
        parts(servos, "leg joint servo", Process::Buy, JOINT_NOTE),
        servo_drivers(servos),
        parts(legs, "leg segment set", Process::Print, NOT_DRAWN_PRINT),
        part("body frame", Process::Print, NOT_DRAWN_PRINT),
        part(
            "IMU (MPU6050 or similar)",
            Process::Buy,
            "For balance and to know which way is up.",
        ),
    ]
}

fn fixed_base_parts() -> Vec<Part> {
    vec![
        part(
            "base plate",
            Process::Print,
            "Not drawn yet. Print, laser-cut or mill it; set the process to match and name the file as the source.",
        ),
        part(
            "clamp or screws to fix the base",
            Process::Buy,
            "The base must not tip or slide with an appendage fully stretched out.",
        ),
    ]
}

fn appendage_parts(count: u32, end: &str) -> Vec<Part> {
    let joints = count * JOINTS_PER_LIMB;
    let (finger_servos, end_parts) = match end {
        "gripper" => (
            count,
            vec![
                parts(count, "two-jaw gripper", Process::Print, NOT_DRAWN_PRINT),
                parts(count, "gripper servo", Process::Buy, ""),
            ],
        ),
        "three-finger" => (
            count * 3,
            vec![
                parts(count, "three-fingered hand", Process::Print, NOT_DRAWN_PRINT),
                parts(
                    count * 3,
                    "finger servo",
                    Process::Buy,
                    "One per finger as a starting figure; one servo with a linkage also closes three fingers.",
                ),
            ],
        ),
        "humanoid" => (
            count * 5,
            vec![
                parts(count, "five-fingered hand", Process::Print, NOT_DRAWN_PRINT),
                parts(
                    count * 5,
                    "finger actuator (servo with tendon)",
                    Process::Buy,
                    "One per finger as a starting figure.",
                ),
            ],
        ),
        _ => (
            0,
            vec![parts(count, "hook", Process::Print, NOT_DRAWN_PRINT)],
        ),
    };
    let mut out = vec![
        parts(count, "arm segment set", Process::Print, NOT_DRAWN_PRINT),
        parts(joints, "arm joint servo", Process::Buy, JOINT_NOTE),
    ];
    out.extend(end_parts);
    out.push(servo_drivers(joints + finger_servos));
    out
}

/// The limits as README lines; empty when none is set.
fn limits_text(limits: &Limits) -> String {
    let rows = [
        ("Max length", limits.max_length_mm, "mm"),
        ("Max width", limits.max_width_mm, "mm"),
        ("Max height", limits.max_height_mm, "mm"),
        ("Max weight", limits.max_weight_g, "g"),
        ("Runtime on one charge", limits.runtime_h, "h"),
    ];
    rows.iter()
        .filter_map(|(label, value, unit)| value.map(|v| format!("- {label}: {v} {unit}\n")))
        .collect()
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

struct Plan {
    /// (assembly id, title, summary, parts), in build order.
    assemblies: Vec<(&'static str, &'static str, String, Vec<Part>)>,
}

/// The reason a project is refused, in the active language: catalog row `np.err.<id>` with
/// its `{name}` placeholders filled. The files a project gets stay English.
fn refuse(id: &str, args: &[(&str, &str)]) -> String {
    crate::i18n::fmt(&crate::i18n::tr(&format!("np.err.{id}")), args)
}

fn plan(spec: &NewProjectSpec) -> Result<Plan, String> {
    let max = MAX_LIMBS.to_string();
    let board = find(BOARDS, &spec.board).ok_or_else(|| refuse("choose_board", &[]))?;
    let case = find(CASES, &spec.case).ok_or_else(|| refuse("choose_case", &[]))?;
    let power = find(POWER, &spec.power).ok_or_else(|| refuse("choose_power", &[]))?;
    let display = find(DISPLAYS, &spec.display).ok_or_else(|| refuse("choose_display", &[]))?;
    let audio = find_or_none(AUDIO, &spec.audio).ok_or_else(|| refuse("unknown_audio", &[]))?;
    let robot = find_or_none(ROBOTS, &spec.robot).ok_or_else(|| refuse("unknown_robot", &[]))?;
    let drive = if robot.id == "wheeled" {
        find(DRIVES, &spec.drive)
            .filter(|d| d.id != "none")
            .ok_or_else(|| refuse("choose_drive", &[]))?
    } else {
        find_or_none(DRIVES, "").ok_or_else(|| refuse("unknown_drive", &[]))?
    };
    if robot.id == "legged" && !(1..=MAX_LIMBS).contains(&spec.legs) {
        return Err(refuse("legs", &[("max", &max)]));
    }
    if spec.appendages > MAX_LIMBS {
        return Err(refuse("appendages", &[("max", &max)]));
    }
    let appendage_end = if spec.appendages > 0 {
        Some(find(APPENDAGE_ENDS, &spec.appendage_end).ok_or_else(|| refuse("choose_end", &[]))?)
    } else {
        None
    };
    let mast = find_or_none(MASTS, &spec.mast).ok_or_else(|| refuse("unknown_mast", &[]))?;
    let power_note = match spec.limits.runtime_h {
        Some(hours) => format!(
            "Target runtime {hours} h: capacity in mAh is the measured average current in mA times {hours}, plus a margin."
        ),
        None => {
            "Size it from the measured current of the finished circuit, not from a guess."
                .to_string()
        }
    };

    let mut assemblies = Vec::new();
    assemblies.push((
        "controller",
        "Controller",
        format!("{} and what it needs to run.", board.label),
        vec![
            part(
                board.part,
                Process::Buy,
                "Check the pinout against the sensors before ordering.",
            ),
            part("breadboard or perfboard with pin headers", Process::Buy, ""),
            part("jumper wires", Process::Buy, ""),
        ],
    ));
    assemblies.push((
        "power",
        "Power",
        format!("{}.", power.label),
        vec![part(power.part, Process::Buy, &power_note)],
    ));
    if !display.part.is_empty() {
        assemblies.push((
            "display",
            "Display",
            format!("{}.", display.label),
            vec![part(
                display.part,
                Process::Buy,
                "Check the supply voltage: 3.3 V or 5 V.",
            )],
        ));
    }
    if !spec.sensors.is_empty() {
        let parts = spec
            .sensors
            .iter()
            .map(|s| {
                part(
                    s,
                    Process::Buy,
                    "Check bus (I2C, SPI, analog) and supply voltage.",
                )
            })
            .collect();
        assemblies.push((
            "sensors",
            "Sensors",
            "The sensors named when the project was created.".to_string(),
            parts,
        ));
    }
    if !spec.actuators.is_empty() {
        let mut list: Vec<Part> = spec
            .actuators
            .iter()
            .map(|a| {
                part(
                    a,
                    Process::Buy,
                    "Note supply voltage and stall or coil current. Most need a driver, not a GPIO pin.",
                )
            })
            .collect();
        list.push(part(
            "driver for the actuators",
            Process::Buy,
            "Choose once the actuators are fixed: servo driver, stepper driver, or relay or MOSFET module.",
        ));
        assemblies.push((
            "actuators",
            "Actuators",
            "The actuators named when the project was created, and what drives them.".to_string(),
            list,
        ));
    }
    if audio.id != "none" {
        assemblies.push((
            "audio",
            "Audio",
            format!("{}.", audio.label),
            audio_parts(audio.id),
        ));
    }
    if drive.id != "none" {
        assemblies.push((
            "drive",
            "Drive base",
            format!("{}.", drive.label),
            drive_parts(drive.id),
        ));
    }
    if robot.id == "legged" {
        assemblies.push((
            "legs",
            "Legs",
            format!("{} legs and the body they carry.", spec.legs),
            leg_parts(spec.legs),
        ));
    }
    if robot.id == "fixed" {
        assemblies.push((
            "base",
            "Base",
            "The robot stands in one place.".to_string(),
            fixed_base_parts(),
        ));
    }
    if let Some(end) = appendage_end {
        assemblies.push((
            "appendages",
            "Appendages",
            format!(
                "{} appendages, each ending in: {}.",
                spec.appendages, end.label
            ),
            appendage_parts(spec.appendages, end.id),
        ));
    }
    if mast.id != "none" {
        assemblies.push((
            "mast",
            "Mast",
            format!("{}.", mast.label),
            mast_parts(mast.id),
        ));
    }
    if !case.part.is_empty() {
        let (process, note) = match case.id {
            "printed" => (
                Process::Print,
                "Not drawn yet. Export the STL to stl/ and name it as the source.",
            ),
            "laser" => (
                Process::Laser,
                "Not drawn yet. Export the DXF to drawings/ and name it as the source.",
            ),
            _ => (Process::Buy, "Measure the assembled electronics first."),
        };
        assemblies.push((
            "case",
            "Case",
            format!("{}.", case.label),
            vec![part(case.part, process, note)],
        ));
    }
    let decoration: Vec<Part> = spec
        .decorations
        .iter()
        .map(|d| d.trim())
        .filter(|d| !d.is_empty())
        .flat_map(decoration_parts)
        .collect();
    if !decoration.is_empty() {
        assemblies.push((
            "decoration",
            "Decoration",
            "How the finished thing is dressed. Do it last, once everything fits and works."
                .to_string(),
            decoration,
        ));
    }
    assemblies.push((
        "firmware",
        "Firmware",
        format!("Program for the {}.", board.part),
        vec![part(
            "firmware",
            Process::Flash,
            "Not written yet. Put the firmware project in firmware/ and name it as the source.",
        )],
    ));
    // A part name may appear in one assembly only (`load_build` reports a repeat), so a
    // name that comes up again, such as a servo driver or a part the author typed twice,
    // gets its assembly's title added.
    let mut seen = std::collections::BTreeSet::new();
    for (_, title, _, list) in &mut assemblies {
        for p in list.iter_mut() {
            if !seen.insert(p.name.clone()) {
                p.name = format!("{} ({})", p.name, title.to_lowercase());
                seen.insert(p.name.clone());
            }
        }
    }
    Ok(Plan { assemblies })
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| {
        refuse(
            "cannot_write",
            &[
                ("path", &path.display().to_string()),
                ("error", &e.to_string()),
            ],
        )
    })
}

fn to_toml<T: Serialize>(value: &T) -> Result<String, String> {
    toml::to_string(value).map_err(|e| refuse("toml", &[("error", &e.to_string())]))
}

/// Create `<parent>/<slug of name>` with a build pack for `spec`. Returns the new folder.
///
/// Refuses when the name gives no usable id, a choice is missing, or the folder already
/// holds something. Writes only inside the new folder.
pub fn scaffold_project(parent: &Path, spec: &NewProjectSpec) -> Result<PathBuf, String> {
    let name = spec.name.trim();
    let id = slug(name);
    if !valid_id(&id) {
        return Err(refuse("name", &[]));
    }
    let plan = plan(spec)?;
    let root = parent.join(&id);
    if root.exists()
        && std::fs::read_dir(&root)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(true)
    {
        return Err(refuse("exists", &[("path", &root.display().to_string())]));
    }
    for dir in [ASSEMBLIES_DIR, JOURNAL_DIR, "stl", "drawings", "firmware"] {
        std::fs::create_dir_all(root.join(dir)).map_err(|e| {
            refuse(
                "cannot_create",
                &[
                    ("path", &root.join(dir).display().to_string()),
                    ("error", &e.to_string()),
                ],
            )
        })?;
    }

    let what = spec.what.trim();
    let summary = if what.is_empty() { name } else { what };
    let pack = PackFile {
        kind: "build",
        id: &id,
        title: name,
        version: "0.1.0",
        language: "en",
        description: summary,
        sources: vec!["README.md", "drawings/bom.csv"],
    };
    write(&root.join("pack.toml"), &to_toml(&pack)?)?;

    let build = BuildFile {
        status: "design",
        summary,
        assemblies: plan.assemblies.iter().map(|a| a.0).collect(),
        limits: spec.limits,
    };
    write(&root.join(BUILD_FILE), &to_toml(&build)?)?;

    let mut csv = String::from("kind,part,qty,size (mm),notes\n");
    let mut readme_parts = String::new();
    for (aid, title, asm_summary, parts) in &plan.assemblies {
        let file = AssemblyFile {
            title,
            summary: asm_summary,
            part: parts.clone(),
        };
        write(
            &root.join(ASSEMBLIES_DIR).join(format!("{aid}.toml")),
            &to_toml(&file)?,
        )?;
        readme_parts.push_str(&format!("\n### {title}\n\n{asm_summary}\n\n"));
        for p in parts {
            let kind = match p.process {
                Process::Print => "printed",
                Process::Laser => "laser",
                Process::Flash => "firmware",
                _ => "buy",
            };
            csv.push_str(&format!(
                "{kind},{},{},,{}\n",
                csv_field(&p.name),
                p.qty,
                csv_field(p.note.as_deref().unwrap_or(""))
            ));
            readme_parts.push_str(&format!("- {} ({})\n", p.name, p.process.as_str()));
        }
    }
    write(&root.join("drawings").join("bom.csv"), &csv)?;

    let notes = spec.notes.trim();
    let readme = format!(
        "# {name}\n\n{summary}\n\nStatus: design. Nothing in this folder has been bought or made yet.\n\n\
         ## Limits\n\n{}\n## Parts by assembly\n{readme_parts}\n## Notes\n\n{}\n\n## Folders\n\n\
         - `assemblies/`: one file per assembly, read by MakerCraft (`build show`).\n\
         - `drawings/`: `bom.csv` and 2D drawings (DXF, SVG).\n\
         - `stl/`: printable parts.\n\
         - `firmware/`: the program for the board.\n\
         - `journal/`: measurements and photos once something is made.\n",
        if spec.limits.is_empty() {
            "None set.\n".to_string()
        } else {
            format!(
                "Targets set when the project was created. Measure the finished thing and record it with `build limits`; only that can pass them.\n\n{}",
                limits_text(&spec.limits)
            )
        },
        if notes.is_empty() { "None yet." } else { notes }
    );
    write(&root.join("README.md"), &readme)?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builds::load_build;
    use crate::packs::{load_layers, PackKind};
    use crate::project::inspect_project;
    use crate::FilamentMaterial;

    fn temp_parent(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "makercraft-project-new-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn weather_station() -> NewProjectSpec {
        NewProjectSpec {
            name: "Balcony Weather Station".to_string(),
            what: "Logs temperature, humidity and light, shows them on an OLED.".to_string(),
            board: "esp32".to_string(),
            case: "printed".to_string(),
            power: "usb".to_string(),
            display: "oled".to_string(),
            sensors: parse_sensors("BME280, BH1750 light sensor"),
            notes: "Reads \"every 60 s\", posts to MQTT.".to_string(),
            ..NewProjectSpec::default()
        }
    }

    #[test]
    fn scaffold_of_a_robot_adds_actuators_audio_drive_mast_and_limits() -> Result<(), String> {
        let parent = temp_parent("robot");
        let spec = NewProjectSpec {
            name: "Stalk Bot".to_string(),
            board: "pi-5".to_string(),
            case: "printed".to_string(),
            power: "lipo".to_string(),
            display: "none".to_string(),
            actuators: parse_sensors("SG90 servo; gripper solenoid"),
            audio: "both".to_string(),
            robot: "wheeled".to_string(),
            drive: "mecanum".to_string(),
            mast: "telescopic".to_string(),
            limits: Limits {
                max_height_mm: Some(1200),
                max_weight_g: Some(4500),
                runtime_h: Some(2),
                ..Limits::default()
            },
            ..NewProjectSpec::default()
        };
        let root = scaffold_project(&parent, &spec)?;

        let (registry, problems) = load_layers(Some(&root));
        assert!(problems.is_empty(), "{problems:?}");
        let pack = registry
            .get(PackKind::Build, "stalk-bot")
            .ok_or("build pack not found")?;
        let build = load_build(pack).map_err(|e| e.to_string())?;
        assert!(build.problems.is_empty(), "{:?}", build.problems);
        let ids: Vec<&str> = build.assemblies.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "controller",
                "power",
                "actuators",
                "audio",
                "drive",
                "mast",
                "case",
                "firmware"
            ]
        );
        assert_eq!(build.spec.limits, spec.limits);
        // Two named actuators plus their driver; mic, amplifier and speaker.
        assert_eq!(build.assemblies[2].parts.len(), 3);
        assert_eq!(build.assemblies[3].parts.len(), 3);
        let motors = &build.assemblies[4].parts[0];
        assert_eq!((motors.qty, motors.process), (4, Process::Buy));
        let power_note = build.assemblies[1].parts[0]
            .note
            .clone()
            .unwrap_or_default();
        assert!(power_note.contains("2 h"), "{power_note}");

        let readme = std::fs::read_to_string(root.join("README.md")).map_err(|e| e.to_string())?;
        assert!(readme.contains("- Max height: 1200 mm"));
        assert!(readme.contains("- Max weight: 4500 g"));
        assert!(!readme.contains("Max length"));
        let _ = std::fs::remove_dir_all(&parent);
        Ok(())
    }

    #[test]
    fn scaffold_refuses_an_unknown_drive_base() {
        let parent = temp_parent("bad-drive");
        let mut spec = weather_station();
        spec.robot = "wheeled".to_string();
        spec.drive = "hover".to_string();
        assert!(scaffold_project(&parent, &spec).is_err_and(|e| e.contains("drive")));
        assert!(!parent.exists());
    }

    #[test]
    fn scaffold_of_a_legged_robot_with_six_humanoid_arms() -> Result<(), String> {
        let parent = temp_parent("legged");
        let spec = NewProjectSpec {
            name: "Robokali".to_string(),
            board: "pi-5".to_string(),
            case: "none".to_string(),
            power: "lipo".to_string(),
            display: "none".to_string(),
            robot: "legged".to_string(),
            legs: 2,
            // Ignored: only a wheeled robot has a drive base.
            drive: "mecanum".to_string(),
            appendages: 6,
            appendage_end: "humanoid".to_string(),
            ..NewProjectSpec::default()
        };
        let root = scaffold_project(&parent, &spec)?;
        let (registry, problems) = load_layers(Some(&root));
        assert!(problems.is_empty(), "{problems:?}");
        let pack = registry
            .get(PackKind::Build, "robokali")
            .ok_or("build pack not found")?;
        let build = load_build(pack).map_err(|e| e.to_string())?;
        assert!(build.problems.is_empty(), "{:?}", build.problems);
        let ids: Vec<&str> = build.assemblies.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            ["controller", "power", "legs", "appendages", "firmware"]
        );
        let qty = |asm: usize, name: &str| {
            build.assemblies[asm]
                .parts
                .iter()
                .find(|p| p.name.starts_with(name))
                .map(|p| p.qty)
        };
        assert_eq!(qty(2, "leg joint servo"), Some(6));
        assert_eq!(qty(3, "arm segment set"), Some(6));
        assert_eq!(qty(3, "five-fingered hand"), Some(6));
        assert_eq!(qty(3, "finger actuator"), Some(30));
        // 18 joint servos + 30 finger actuators = 48 channels = 3 drivers.
        assert_eq!(qty(3, "16-channel servo driver"), Some(3));
        let _ = std::fs::remove_dir_all(&parent);
        Ok(())
    }

    #[test]
    fn scaffold_adds_a_decoration_assembly_from_ids_and_free_text() -> Result<(), String> {
        let parent = temp_parent("decoration");
        let mut spec = weather_station();
        spec.decorations = vec![
            "paint".to_string(),
            "leds".to_string(),
            " brass nameplate ".to_string(),
            String::new(),
        ];
        let root = scaffold_project(&parent, &spec)?;
        let (registry, problems) = load_layers(Some(&root));
        assert!(problems.is_empty(), "{problems:?}");
        let pack = registry
            .get(PackKind::Build, "balcony-weather-station")
            .ok_or("build pack not found")?;
        let build = load_build(pack).map_err(|e| e.to_string())?;
        assert!(build.problems.is_empty(), "{:?}", build.problems);
        let decoration = build
            .assemblies
            .iter()
            .find(|a| a.id == "decoration")
            .ok_or("no decoration assembly")?;
        let names: Vec<&str> = decoration.parts.iter().map(|p| p.name.as_str()).collect();
        // Primer, paint, clear coat; strip and level shifter; the free-text part.
        assert_eq!(names.len(), 6);
        assert!(names.contains(&"spray paint") && names.contains(&"brass nameplate"));
        // Decoration comes after the case and before the firmware.
        let ids: Vec<&str> = build.assemblies.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids[ids.len() - 3..], ["case", "decoration", "firmware"]);
        let _ = std::fs::remove_dir_all(&parent);
        Ok(())
    }

    #[test]
    fn scaffold_refuses_bad_limb_counts_and_a_missing_appendage_end() {
        let parent = temp_parent("limbs");
        let mut spec = weather_station();
        spec.robot = "legged".to_string();
        assert!(scaffold_project(&parent, &spec).is_err_and(|e| e.contains("legs")));
        let mut spec = weather_station();
        spec.appendages = MAX_LIMBS + 1;
        assert!(scaffold_project(&parent, &spec).is_err_and(|e| e.contains("appendages")));
        let mut spec = weather_station();
        spec.appendages = 2;
        assert!(scaffold_project(&parent, &spec).is_err_and(|e| e.contains("end of the")));
        assert!(!parent.exists());
    }

    #[test]
    fn slug_keeps_only_id_characters() {
        assert_eq!(
            slug("  Balcony Weather-Station #2 "),
            "balcony-weather-station-2"
        );
        assert_eq!(slug("!!!"), "");
    }

    #[test]
    fn scaffold_gives_a_build_that_loads_without_problems() -> Result<(), String> {
        let parent = temp_parent("loads");
        let root = scaffold_project(&parent, &weather_station())?;
        assert_eq!(
            root.file_name().and_then(|n| n.to_str()),
            Some("balcony-weather-station")
        );

        let (registry, problems) = load_layers(Some(&root));
        assert!(problems.is_empty(), "{problems:?}");
        let pack = registry
            .get(PackKind::Build, "balcony-weather-station")
            .ok_or("build pack not found")?;
        let build = load_build(pack).map_err(|e| e.to_string())?;
        assert!(build.problems.is_empty(), "{:?}", build.problems);
        let ids: Vec<&str> = build.assemblies.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "controller",
                "power",
                "display",
                "sensors",
                "case",
                "firmware"
            ]
        );
        assert_eq!(build.assemblies[3].parts.len(), 2);

        let report = inspect_project(&root, "printer", FilamentMaterial::Petg)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(report.bom_items.len() as u64, build.pieces());
        assert!(report.bom_items.iter().any(|i| i.part == "BME280"));
        let _ = std::fs::remove_dir_all(&parent);
        Ok(())
    }

    #[test]
    fn scaffold_leaves_out_what_was_not_chosen_and_refuses_a_used_folder() -> Result<(), String> {
        let parent = temp_parent("minimal");
        let spec = NewProjectSpec {
            name: "Blinker".to_string(),
            board: "pico".to_string(),
            case: "none".to_string(),
            power: "usb".to_string(),
            display: "none".to_string(),
            ..NewProjectSpec::default()
        };
        let root = scaffold_project(&parent, &spec)?;
        let build = std::fs::read_to_string(root.join(BUILD_FILE)).map_err(|e| e.to_string())?;
        assert!(build.contains("controller") && build.contains("firmware"));
        assert!(
            !build.contains("display") && !build.contains("sensors") && !build.contains("case")
        );
        assert!(!build.contains("limits") && !build.contains("drive") && !build.contains("audio"));

        let again = scaffold_project(&parent, &spec);
        assert!(again.is_err_and(|e| e.contains("already exists")));
        let _ = std::fs::remove_dir_all(&parent);
        Ok(())
    }

    #[test]
    fn scaffold_refuses_a_missing_name_or_choice() {
        let parent = temp_parent("refuse");
        let mut spec = weather_station();
        spec.name = "  ".to_string();
        assert!(scaffold_project(&parent, &spec).is_err());
        let mut spec = weather_station();
        spec.board = String::new();
        assert!(scaffold_project(&parent, &spec).is_err_and(|e| e.contains("board")));
        assert!(!parent.exists());
    }
}
