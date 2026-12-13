//! Reads RedM's own log (`CitizenFX_log_*.log`), where client script `print` output, script
//! errors and connection progress end up. Scout's agent uses it to see what a script really did
//! in game, the same way a person would read the F8 console.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The most this reads in one go, so a huge log never floods a reply.
const MAX_READ_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameLogRead {
    /// The log file read, by name, or None when RedM has never written one.
    pub file: Option<String>,
    /// Pass back as `after` to get only lines written since this read.
    pub cursor: String,
    pub lines: Vec<String>,
}

/// `%LOCALAPPDATA%\RedM\RedM.app\logs`, where RedM writes one log per start of the game.
pub fn redm_logs_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let dir = PathBuf::from(local).join("RedM").join("RedM.app").join("logs");
    dir.is_dir().then_some(dir)
}

/// The log of the latest start of the game.
pub fn newest_log(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("citizenfx_log") && name.ends_with(".log")
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

/// `[    754110] [b1491_GTAProce]             MainThrd/ [shop] bought` -> `[shop] bought`.
pub fn clean_line(raw: &str) -> String {
    let mut rest = raw.trim_end_matches(['\r', '\n']);
    for _ in 0..2 {
        let trimmed = rest.trim_start();
        match (trimmed.starts_with('['), trimmed.find(']')) {
            (true, Some(end)) => rest = &trimmed[end + 1..],
            _ => break,
        }
    }
    let rest = rest.trim_start();
    // The thread name, such as `MainThrd/` or `UV loop: httpClient/`.
    let rest = match rest.find("/ ") {
        Some(at) if at <= 24 && !rest[..at].contains('[') => &rest[at + 2..],
        _ => rest,
    };
    // Colour codes such as ^2 from the console.
    let mut out = String::with_capacity(rest.len());
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '^' && chars.peek().is_some_and(|d| d.is_ascii_digit()) {
            chars.next();
            continue;
        }
        out.push(c);
    }
    out.trim_end().to_string()
}

/// Reads the newest log. With `after` (a cursor from an earlier read of the same log), only
/// the lines written since then; otherwise the last `max_lines` lines. A cursor from an older
/// log (the game was restarted) reads the new log from its start.
pub fn read(dir: &Path, after: Option<&str>, max_lines: usize) -> GameLogRead {
    let Some(path) = newest_log(dir) else {
        return GameLogRead { cursor: String::new(), ..Default::default() };
    };
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let Ok(mut file) = File::open(&path) else {
        return GameLogRead { file: Some(name), ..Default::default() };
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);

    let start = match after.and_then(parse_cursor) {
        Some((f, offset)) if f == name && offset <= len => Some(offset),
        Some((f, _)) if f != name => Some(0),
        _ => None,
    };
    let from = match start {
        Some(offset) => offset.max(len.saturating_sub(MAX_READ_BYTES)),
        None => len.saturating_sub(MAX_READ_BYTES),
    };
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_ok() {
        let _ = file.take(len - from).read_to_end(&mut bytes);
    }
    // Only whole lines: a line still being written is read next time.
    let whole = bytes.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
    let text = String::from_utf8_lossy(&bytes[..whole]);
    let mut lines: Vec<&str> = text.lines().collect();
    // Reading from the middle of the file: the first line may be cut.
    if start.is_none() && from > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    let lines: Vec<String> = lines
        .into_iter()
        .map(clean_line)
        .filter(|l| !l.is_empty())
        .collect();
    let keep_from = lines.len().saturating_sub(max_lines.max(1));
    GameLogRead {
        cursor: format!("{}:{}", name, from + whole as u64),
        file: Some(name),
        lines: lines[keep_from..].to_vec(),
    }
}

fn parse_cursor(cursor: &str) -> Option<(String, u64)> {
    let (file, offset) = cursor.rsplit_once(':')?;
    Some((file.to_string(), offset.trim().parse().ok()?))
}

/// RedM writes to its log all the way through loading. Silence this long before it has
/// joined a server means it froze while starting (it can stop for good on an early step).
pub const FROZEN_AFTER_SECS: u64 = 120;

/// Seconds since the latest game log last changed.
pub fn quiet_for_secs(dir: &Path) -> Option<u64> {
    let modified = fs::metadata(newest_log(dir)?).ok()?.modified().ok()?;
    Some(SystemTime::now().duration_since(modified).map(|d| d.as_secs()).unwrap_or(0))
}

/// How long RedM has been silent, when the latest start never reached a server and has been
/// silent long enough to call it frozen. Only meaningful while RedM is open.
pub fn frozen_while_starting(dir: &Path) -> Option<u64> {
    if session(dir).joined_once {
        return None;
    }
    quiet_for_secs(dir).filter(|secs| *secs >= FROZEN_AFTER_SECS)
}

/// "3 minutes", "1 minute", "45 seconds".
pub fn spoken_duration(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} seconds"),
        60..=119 => "1 minute".into(),
        _ => format!("{} minutes", secs / 60),
    }
}

/// What the latest game start did with servers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Session {
    /// It reached a server at some point.
    pub joined_once: bool,
    /// It is on a server now: joined, and not dropped or disconnected since.
    pub on_server: bool,
}

/// True when the latest game start joined a server and has not left it since.
pub fn joined_server(dir: &Path) -> bool {
    session(dir).on_server
}

/// How RedM's own log lines start when it loses or gives up on a server. Matched at the start
/// of a line only, so a script that prints "player Bob disconnected" is not taken for one.
const LEFT_SERVER_LINES: [&str; 5] = [
    // Every drop, whatever the reason, ends with RedM tearing the connection down.
    "killing network",
    "client -> server connection timed out",
    "disconnected by server",
    "connection failed",
    "connectfailed",
];

/// Reads the latest game log for joins and drops. The whole file is read, not just its end:
/// on a long session the line where it joined is far behind, and the player is still on.
pub fn session(dir: &Path) -> Session {
    let mut s = Session::default();
    let Some(file) = newest_log(dir).and_then(|p| File::open(p).ok()) else {
        return s;
    };
    let mut reader = BufReader::new(file);
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match reader.read_until(b'\n', &mut raw) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let lower = clean_line(&String::from_utf8_lossy(&raw)).to_ascii_lowercase();
        if lower.contains("received connectok") {
            s.joined_once = true;
            s.on_server = true;
        } else if LEFT_SERVER_LINES.iter().any(|start| lower.starts_with(start)) {
            s.on_server = false;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scout_game_log_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cleans_redm_log_lines() {
        assert_eq!(
            clean_line("[    754110] [b1491_GTAProce]             MainThrd/ [wild-west-show] hour=0 horse=1"),
            "[wild-west-show] hour=0 horse=1"
        );
        assert_eq!(
            clean_line("[     42156] [b1491_GTAProce]               Render/ ^2Received connectOK: ServerID 1"),
            "Received connectOK: ServerID 1"
        );
        assert_eq!(
            clean_line("[    685250] [b1491_GTAProce]  UV loop: httpClient/ Required resources: a b"),
            "Required resources: a b"
        );
        assert_eq!(clean_line("plain text"), "plain text");
    }

    #[test]
    fn reads_only_new_lines_and_follows_a_restart() {
        let dir = temp_dir("read");
        let log = dir.join("CitizenFX_log_2026-01-01T000000.log");
        fs::write(&log, "[ 1] [b1491_GTAProce] MainThrd/ one\n[ 2] [b1491_GTAProce] MainThrd/ two\n").unwrap();

        let first = read(&dir, None, 50);
        assert_eq!(first.lines, vec!["one", "two"]);

        // Nothing new yet.
        assert!(read(&dir, Some(&first.cursor), 50).lines.is_empty());

        // A new whole line, and half a line still being written.
        let mut text = fs::read_to_string(&log).unwrap();
        text.push_str("[ 3] [b1491_GTAProce] MainThrd/ three\n[ 4] [b1491_GTAProce] MainThrd/ fo");
        fs::write(&log, &text).unwrap();
        let next = read(&dir, Some(&first.cursor), 50);
        assert_eq!(next.lines, vec!["three"]);
        text.push_str("ur\n");
        fs::write(&log, &text).unwrap();
        assert_eq!(read(&dir, Some(&next.cursor), 50).lines, vec!["four"]);

        // The game started again: a newer log is read from its start.
        std::thread::sleep(std::time::Duration::from_millis(30));
        fs::write(dir.join("CitizenFX_log_2026-01-01T010000.log"), "[ 1] [x] MainThrd/ fresh\n").unwrap();
        assert_eq!(read(&dir, Some(&next.cursor), 50).lines, vec!["fresh"]);

        // The last lines only, when asked for fewer.
        assert_eq!(read(&dir, None, 1).lines, vec!["fresh"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn knows_when_the_game_is_on_a_server() {
        let dir = temp_dir("joined");
        let log = dir.join("CitizenFX_log_a.log");
        fs::write(&log, "[1] [x] Render/ Connecting to server...\n").unwrap();
        assert!(!joined_server(&dir));
        fs::write(&log, "[1] [x] Render/ ^2Received connectOK: ServerID 1\n").unwrap();
        assert!(joined_server(&dir));
        fs::write(&log, "[1] [x] Render/ ^2Received connectOK: ServerID 1\n[2] [x] MainThrd/ Disconnected by server\n").unwrap();
        assert!(!joined_server(&dir));
        // The server stopped: RedM times out and tears the connection down.
        fs::write(
            &log,
            "[1] [x] MainThrd/ ^2Received connectOK: ServerID 1\n[2] [x] MainThrd/ Client -> server connection timed out. Please try again later.\n[3] [x] MainThrd/ Killing network: [md]# Timed out\n",
        )
        .unwrap();
        assert!(!joined_server(&dir));

        // A script that talks about other players leaving is not RedM leaving.
        fs::write(
            &log,
            "[1] [x] Render/ ^2Received connectOK: ServerID 1\n[2] [x] MainThrd/ [mychat] player Bob disconnected\n[3] [x] MainThrd/ [db] connection failed, retrying\n",
        )
        .unwrap();
        assert!(joined_server(&dir));

        // A long session: the join is far behind a lot of script output, and still counts.
        let mut long = String::from("[1] [x] Render/ ^2Received connectOK: ServerID 1\n");
        while long.len() < 3 * MAX_READ_BYTES as usize {
            long.push_str("[2] [x] MainThrd/ [busy_script] tick tick tick tick tick tick tick tick\n");
        }
        fs::write(&log, &long).unwrap();
        assert!(joined_server(&dir));
        age(&log, 400);
        assert_eq!(frozen_while_starting(&dir), None, "quiet while playing is not frozen");
        let _ = fs::remove_dir_all(&dir);
    }

    fn age(path: &Path, secs: u64) {
        let then = SystemTime::now() - std::time::Duration::from_secs(secs);
        File::options().write(true).open(path).unwrap().set_modified(then).unwrap();
    }

    #[test]
    fn a_silent_start_that_never_joined_is_frozen() {
        let dir = temp_dir("frozen");
        let log = dir.join("CitizenFX_log_a.log");
        fs::write(&log, "[1] [x] MainThrd/ pre-gameload component conhost:v2\n").unwrap();
        age(&log, 10);
        assert_eq!(frozen_while_starting(&dir), None, "still loading");
        age(&log, 400);
        assert!(frozen_while_starting(&dir).is_some_and(|s| s >= 400));
        // Quiet after joining is normal: the player is just playing.
        fs::write(&log, "[1] [x] MainThrd/ ^2Received connectOK: ServerID 1\n").unwrap();
        age(&log, 400);
        assert_eq!(frozen_while_starting(&dir), None);
        // Dropped from the server later: it loaded fine, so it did not freeze while starting.
        fs::write(&log, "[1] [x] MainThrd/ ^2Received connectOK: ServerID 1\n[2] [x] MainThrd/ Killing network: [md]# Timed out\n").unwrap();
        age(&log, 400);
        assert_eq!(frozen_while_starting(&dir), None);
        assert_eq!(session(&dir), Session { joined_once: true, on_server: false });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(spoken_duration(45), "45 seconds");
        assert_eq!(spoken_duration(90), "1 minute");
        assert_eq!(spoken_duration(400), "6 minutes");
    }
}
