//! New electronics project scaffold: from a short description (what it is, case, power
//! supply, display, sensors, processor board) to a build pack folder that the Project page,
//! `build show` and the gates can read.
//!
//! The scaffold writes a starting point, not a design: every part is a line to check and
//! buy or draw. Nothing is claimed as made; the build status is `design`.

use crate::builds::{Part, Process, ASSEMBLIES_DIR, BUILD_FILE, JOURNAL_DIR};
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

fn find(list: &'static [Choice], id: &str) -> Option<Choice> {
    list.iter().copied().find(|c| c.id == id.trim())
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

fn plan(spec: &NewProjectSpec) -> Result<Plan, String> {
    let board = find(BOARDS, &spec.board).ok_or("choose a processor board")?;
    let case = find(CASES, &spec.case).ok_or("choose a case")?;
    let power = find(POWER, &spec.power).ok_or("choose a power supply")?;
    let display = find(DISPLAYS, &spec.display).ok_or("choose a display")?;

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
        vec![part(
            power.part,
            Process::Buy,
            "Size it from the measured current of the finished circuit, not from a guess.",
        )],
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
    Ok(Plan { assemblies })
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn to_toml<T: Serialize>(value: &T) -> Result<String, String> {
    toml::to_string(value).map_err(|e| format!("cannot write TOML: {e}"))
}

/// Create `<parent>/<slug of name>` with a build pack for `spec`. Returns the new folder.
///
/// Refuses when the name gives no usable id, a choice is missing, or the folder already
/// holds something. Writes only inside the new folder.
pub fn scaffold_project(parent: &Path, spec: &NewProjectSpec) -> Result<PathBuf, String> {
    let name = spec.name.trim();
    let id = slug(name);
    if !valid_id(&id) {
        return Err("give the project a name with at least one letter or digit".to_string());
    }
    let plan = plan(spec)?;
    let root = parent.join(&id);
    if root.exists()
        && std::fs::read_dir(&root)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(true)
    {
        return Err(format!(
            "{} already exists and is not empty",
            root.display()
        ));
    }
    for dir in [ASSEMBLIES_DIR, JOURNAL_DIR, "stl", "drawings", "firmware"] {
        std::fs::create_dir_all(root.join(dir))
            .map_err(|e| format!("cannot create {}: {e}", root.join(dir).display()))?;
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
         ## Parts by assembly\n{readme_parts}\n## Notes\n\n{}\n\n## Folders\n\n\
         - `assemblies/`: one file per assembly, read by MakerCraft (`build show`).\n\
         - `drawings/`: `bom.csv` and 2D drawings (DXF, SVG).\n\
         - `stl/`: printable parts.\n\
         - `firmware/`: the program for the board.\n\
         - `journal/`: measurements and photos once something is made.\n",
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
        }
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
