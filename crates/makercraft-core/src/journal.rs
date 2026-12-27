//! The one way a line gets into a `.jsonl` journal.

use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;

/// Append one line. When an earlier write was cut off, the file does not end with a line break;
/// one is added first, so the damaged line stays alone and the new one is read.
pub(crate) fn append_line(path: &Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    let mut out = String::new();
    if file.seek(SeekFrom::End(0))? > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0_u8];
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            out.push('\n');
        }
    }
    out.push_str(line);
    out.push('\n');
    file.write_all(out.as_bytes())
}
