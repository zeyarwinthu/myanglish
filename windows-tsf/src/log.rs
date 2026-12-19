use std::fmt::Display;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::paths::Paths;

const MAX_FILE_BYTES: u64 = 1_000_000;

pub fn info(message: &str) {
    write("info", message);
}

pub fn error(context: &str, err: &dyn Display) {
    write("error", &format!("{context}: {err}"));
}

fn write(level: &str, message: &str) {
    if cfg!(test) {
        return;
    }
    let Some(paths) = Paths::from_env() else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let line = line(now, process(), level, message);
    let _ = append(&paths.logs(), &file_name(now), &line);
}

fn process() -> &'static str {
    static PROCESS: OnceLock<String> = OnceLock::new();
    PROCESS.get_or_init(|| {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "?".to_string());
        format!("{exe} ({})", std::process::id())
    })
}

fn append(dir: &Path, name: &str, line: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    if fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_FILE_BYTES) {
        return Ok(());
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

fn line(now: u64, process: &str, level: &str, message: &str) -> String {
    let message = message.replace(['\r', '\n'], " ");
    format!(
        "{} {process} {level}: {}\n",
        timestamp(now),
        message.trim_end()
    )
}

fn file_name(now: u64) -> String {
    let (year, month, day) = civil_date(now);
    format!("myanglish-{year:04}-{month:02}-{day:02}.log")
}

fn timestamp(now: u64) -> String {
    let (year, month, day) = civil_date(now);
    let seconds = now % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn civil_date(now: u64) -> (i64, i64, i64) {
    let z = (now / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_utc() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(timestamp(1_797_638_399), "2026-12-18T23:59:59Z");
        assert_eq!(timestamp(4_107_542_400), "2100-03-01T00:00:00Z");
        assert_eq!(file_name(1_797_638_399), "myanglish-2026-12-18.log");
    }

    #[test]
    fn one_event_is_one_line() {
        assert_eq!(
            line(0, "notepad.exe (7)", "error", "register: failed\r\n"),
            "1970-01-01T00:00:00Z notepad.exe (7) error: register: failed\n"
        );
        assert_eq!(
            line(0, "x (1)", "info", "a\nb"),
            "1970-01-01T00:00:00Z x (1) info: a b\n"
        );
    }

    #[test]
    fn a_full_log_file_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("myanglish-tsf-log-{}", std::process::id()));
        append(&dir, "a.log", "one\n").unwrap();
        append(&dir, "a.log", "two\n").unwrap();
        assert_eq!(fs::read_to_string(dir.join("a.log")).unwrap(), "one\ntwo\n");
        fs::write(dir.join("b.log"), vec![b'x'; MAX_FILE_BYTES as usize]).unwrap();
        append(&dir, "b.log", "three\n").unwrap();
        assert_eq!(
            fs::metadata(dir.join("b.log")).unwrap().len(),
            MAX_FILE_BYTES
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
