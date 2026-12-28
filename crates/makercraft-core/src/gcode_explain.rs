//! What one line of G-code says, word by word, in plain language.
//!
//! The texts are catalog rows `gcx.*`. A word without an entry is named as not explained; it is
//! never guessed.

use crate::i18n::{fmt, tr};
use crate::toolpath::line_words;

/// What a word does, for its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordKind {
    /// A quick move beside the work.
    Rapid,
    /// A move that cuts or prints, or a setting for moves.
    Move,
    /// Switches something: spindle, heater, fan, end of program.
    Switch,
    /// A number that belongs to the command.
    Value,
    /// The controller ignores it, or this page has no text for it.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordNote {
    pub word: String,
    pub text: String,
    pub kind: WordKind,
}

/// The settings from earlier lines that change what a line means.
#[derive(Clone, Copy)]
struct Modes {
    relative: bool,
    inches: bool,
    motion: i64,
}

/// The command a value belongs to.
#[derive(Clone, Copy, PartialEq)]
enum Command {
    Motion,
    Home,
    SetPosition,
    Pause,
    Spindle,
    Heat,
    Fan,
    Other,
}

const MOTION: [i64; 4] = [0, 10, 20, 30];

/// Explain line `index` (from 0) of `program`. `printer` is false for a mill.
#[must_use]
pub fn explain_line(program: &str, index: usize, printer: bool) -> Vec<WordNote> {
    let mut modes = Modes {
        relative: false,
        inches: false,
        motion: 0,
    };
    let mut raw = "";
    for (i, line) in program.lines().enumerate() {
        if i == index {
            raw = line;
            break;
        }
        // Only G words change how a later line reads, so the rest is not worth taking apart.
        if line.contains(['G', 'g']) {
            if let Ok(words) = line_words(line, i + 1) {
                follow(&mut modes, &words);
            }
        }
    }
    let mut notes = match line_words(raw, index + 1) {
        Ok(words) => {
            follow(&mut modes, &words);
            let mut notes = explain_words(&words, modes, printer);
            let code = raw.split(';').next().unwrap_or(raw).to_ascii_uppercase();
            for (note, (letter, value)) in notes.iter_mut().rev().zip(words.iter().rev()) {
                let number = |c: char| c.is_ascii_digit() || "+-. ".contains(c);
                let given = code
                    .split(*letter)
                    .skip(1)
                    .any(|after| after.trim_start().starts_with(number));
                if *value == 0.0 && !given {
                    note.word = letter.to_string();
                    note.text = tr("gcx.bare");
                }
            }
            notes
        }
        Err(_) => unreadable(raw),
    };
    if let Some(at) = raw.find([';', '(']) {
        notes.push(WordNote {
            word: raw[at..].trim().to_string(),
            text: tr("gcx.comment"),
            kind: WordKind::Other,
        });
    }
    notes
}

fn code(value: f64) -> i64 {
    (value * 10.0).round() as i64
}

fn follow(modes: &mut Modes, words: &[(char, f64)]) {
    for (_, v) in words.iter().filter(|(k, _)| *k == 'G') {
        match code(*v) {
            n if MOTION.contains(&n) => modes.motion = n,
            200 => modes.inches = true,
            210 => modes.inches = false,
            900 => modes.relative = false,
            910 => modes.relative = true,
            _ => {}
        }
    }
}

fn explain_words(words: &[(char, f64)], modes: Modes, printer: bool) -> Vec<WordNote> {
    let command = words
        .iter()
        .rev()
        .find_map(|(k, v)| command_of(*k, code(*v), printer));
    let mut out = Vec::new();
    // `X20` alone goes on with the last kind of move.
    if command.is_none() && words.iter().any(|(k, _)| "XYZ".contains(*k)) {
        out.push(WordNote {
            word: format!("(G{})", modes.motion / 10),
            text: format!(
                "{} {}",
                tr("gcx.repeat"),
                tr(&format!("gcx.g{}", modes.motion / 10))
            ),
            kind: motion_kind(modes.motion),
        });
    }
    let command = command.unwrap_or(Command::Motion);
    out.extend(words.iter().map(|(letter, value)| {
        let (id, kind) = if "GM".contains(*letter) {
            code_text(*letter, code(*value), printer)
        } else {
            (value_text(*letter, command, modes), WordKind::Value)
        };
        let unit = tr(if modes.inches {
            "gcx.unit_inch"
        } else {
            "gcx.unit_mm"
        });
        let number = value.to_string();
        WordNote {
            word: format!("{letter}{number}"),
            text: fmt(&tr(&id), &[("v", number.as_str()), ("unit", unit.as_str())]),
            kind,
        }
    }));
    out
}

fn motion_kind(code: i64) -> WordKind {
    if code == 0 {
        WordKind::Rapid
    } else {
        WordKind::Move
    }
}

fn command_of(letter: char, code: i64, printer: bool) -> Option<Command> {
    Some(match (letter, code) {
        ('G', n) if MOTION.contains(&n) => Command::Motion,
        ('G', 40) => Command::Pause,
        ('G', 280) => Command::Home,
        ('G', 920) => Command::SetPosition,
        // Units, planes and modes stand beside a move without taking its numbers.
        ('G', 170 | 180 | 190 | 200 | 210 | 900 | 910) => return None,
        ('M', 30 | 40) if !printer => Command::Spindle,
        ('M', 1040 | 1090 | 1400 | 1900) => Command::Heat,
        ('M', 1060) => Command::Fan,
        ('G' | 'M', _) => Command::Other,
        _ => return None,
    })
}

/// Catalog row and kind of a G or M code.
fn code_text(letter: char, code: i64, printer: bool) -> (String, WordKind) {
    // M862.1 to M862.6 differ only in what the printer compares.
    if printer && letter == 'M' && code / 10 == 862 {
        return ("gcx.m862".to_string(), WordKind::Switch);
    }
    let known = code % 10 == 0
        && match letter {
            'G' => matches!(
                code / 10,
                0..=4 | 17..=21 | 28 | 29 | 54 | 90 | 91 | 92
            ),
            _ => {
                let both = matches!(code / 10, 0 | 1 | 2 | 30);
                let own = if printer {
                    matches!(
                        code / 10,
                        17 | 18
                            | 73
                            | 82
                            | 83
                            | 84
                            | 104
                            | 105
                            | 106
                            | 107
                            | 109
                            | 140
                            | 190
                            | 201
                            | 203
                            | 204
                            | 205
                            | 220
                            | 221
                            | 115
                            | 142
                            | 302
                            | 486
                            | 555
                            | 569
                            | 572
                            | 593
                    )
                } else {
                    matches!(code / 10, 3..=5 | 7..=9)
                };
                both || own
            }
        };
    if !known {
        return ("gcx.unknown".to_string(), WordKind::Other);
    }
    let kind = match letter {
        'G' if MOTION.contains(&code) => motion_kind(code),
        'G' => WordKind::Move,
        _ => WordKind::Switch,
    };
    let id = format!("gcx.{}{}", letter.to_ascii_lowercase(), code / 10);
    (id, kind)
}

fn value_text(letter: char, command: Command, modes: Modes) -> String {
    let axis = letter.to_ascii_lowercase();
    match (letter, command) {
        ('N', _) => "gcx.line_number".to_string(),
        ('T', _) => "gcx.tool".to_string(),
        ('X'..='Z', Command::Motion) if modes.relative => format!("gcx.{axis}_by"),
        ('X'..='Z', Command::Motion) => format!("gcx.{axis}_to"),
        ('X'..='Z', Command::Home) => "gcx.axis_home".to_string(),
        ('X' | 'Y' | 'Z' | 'E', Command::SetPosition) => "gcx.axis_set".to_string(),
        ('E', Command::Motion) => "gcx.filament".to_string(),
        ('F', Command::Motion) => "gcx.feed".to_string(),
        ('I'..='K', Command::Motion) => "gcx.centre".to_string(),
        ('R', Command::Motion) => "gcx.radius".to_string(),
        ('P' | 'S', Command::Pause) => "gcx.wait".to_string(),
        ('S', Command::Spindle) => "gcx.rpm".to_string(),
        ('S' | 'R', Command::Heat) => "gcx.celsius".to_string(),
        ('S', Command::Fan) => "gcx.fan".to_string(),
        _ => "gcx.value".to_string(),
    }
}

/// A line such as `PRINT_START BED=60`, which is not made of letters and numbers only.
fn unreadable(raw: &str) -> Vec<WordNote> {
    vec![WordNote {
        word: raw.trim().to_string(),
        text: tr("gcx.unreadable"),
        kind: WordKind::Other,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{t, Lang};

    fn say(program: &str, index: usize, printer: bool) -> String {
        explain_line(program, index, printer)
            .iter()
            .map(|n| format!("{}: {}", n.word, n.text))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_move_is_told_in_words() {
        let text = say("G21\nG1 X50 Y20 F1200 ; edge", 1, false);
        for want in ["G1: ", "X50: ", "50 mm", "F1200: ", "1200 mm", "; edge: "] {
            assert!(text.contains(want), "{want} not in\n{text}");
        }
    }

    #[test]
    fn earlier_lines_change_the_meaning() {
        let to = say("G1 X5", 0, false);
        assert_ne!(to, say("G91\nG1 X5", 1, false), "a distance, not a place");
        assert!(say("G20\nG1 X5", 1, false).contains("5 inch"));
        let repeated = explain_line("G0 X1\nX5", 1, false);
        assert_eq!(repeated[0].word, "(G0)");
        assert_eq!(repeated[0].kind, WordKind::Rapid);
    }

    #[test]
    fn the_same_letter_belongs_to_its_command() {
        assert!(say("M104 S210", 0, true).contains("210 °C"));
        assert!(!say("M3 S8000", 0, false).contains("°C"));
        assert_ne!(say("G28 X0", 0, true), say("G92 X0", 0, true));
        // A code of the other machine, and one nobody described, are not explained.
        for line in ["M3", "M999", "G38.2"] {
            assert_eq!(explain_line(line, 0, true)[0].text, tr("gcx.unknown"));
        }
        assert_eq!(
            explain_line("PRINT_START BED=60", 0, true)[0].text,
            tr("gcx.unreadable")
        );
        let check = explain_line("M862.3 P \"MK4S\" ; model", 0, true);
        assert_eq!(check[0].text, tr("gcx.m862"));
        let motors = explain_line("M84 E ; off", 0, true);
        assert_eq!(
            (motors[1].word.as_str(), &motors[1].text),
            ("E", &tr("gcx.bare"))
        );
        assert_eq!(explain_line("G92 E0", 0, true)[1].word, "E0");
        assert!(explain_line("", 0, true).is_empty() && explain_line("G1", 9, true).is_empty());
    }

    /// Every row the code can ask for is in both catalogs.
    #[test]
    fn every_text_exists() {
        let mut ids: Vec<String> = Vec::new();
        for printer in [true, false] {
            for n in 0..=900 {
                ids.push(code_text('G', n * 10, printer).0);
                ids.push(code_text('M', n * 10, printer).0);
            }
        }
        let commands = [
            Command::Motion,
            Command::Home,
            Command::SetPosition,
            Command::Pause,
            Command::Spindle,
            Command::Heat,
            Command::Fan,
            Command::Other,
        ];
        for letter in 'A'..='Z' {
            for command in commands {
                for relative in [true, false] {
                    let modes = Modes {
                        relative,
                        inches: false,
                        motion: 0,
                    };
                    ids.push(value_text(letter, command, modes));
                }
            }
        }
        for id in [
            "bare",
            "comment",
            "repeat",
            "unreadable",
            "unit_mm",
            "unit_inch",
        ] {
            ids.push(format!("gcx.{id}"));
        }
        ids.sort();
        ids.dedup();
        assert!(ids.len() > 55, "{}", ids.len());
        for id in ids {
            assert_ne!(t(Lang::En, &id), id);
            assert_ne!(t(Lang::De, &id), id);
        }
    }
}
