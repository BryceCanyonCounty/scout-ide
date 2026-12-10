//! Scout IDE's own log file, kept on this computer only.
//!
//! The log lives in `%LOCALAPPDATA%\scout-ide\logs\scout-ide.log` so a user who hits a bug has
//! something to attach to a report. Nothing here is sent anywhere.
//!
//! What goes in: when the app starts and stops, things that went wrong, and a crash record
//! (the panic message and backtrace) if the app stops unexpectedly. What never goes in: API keys,
//! prompts, chat text or file contents. Scout's own code only logs short status lines, other
//! libraries are held to warnings and errors, and every line passes through [`redact`] on its
//! way to the file in case a key turns up inside an error message.

use log::LevelFilter;
use once_cell::sync::Lazy;
use regex::Regex;
use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::plugin::TauriPlugin;
use tauri::Runtime;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};

/// Name of the log file, without its `.log` extension.
const LOG_FILE_STEM: &str = "scout-ide";
/// A log file is set aside and a new one started once it reaches this size.
const MAX_FILE_BYTES: u128 = 2 * 1024 * 1024;
/// How many set-aside log files are kept beside the current one (so at most 10 MB in all).
const KEEP_OLD_FILES: usize = 4;

/// Folder that holds the log files.
pub fn logs_dir() -> PathBuf {
    crate::app_data_root().join("logs")
}

/// The log file being written now.
pub fn log_file() -> PathBuf {
    logs_dir().join(format!("{LOG_FILE_STEM}.log"))
}

/// The Tauri log plugin, writing to [`logs_dir`] (and to the terminal in development builds).
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    let mut builder = tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(Target::new(TargetKind::Folder {
            path: logs_dir(),
            file_name: Some(LOG_FILE_STEM.to_string()),
        }))
        .max_file_size(MAX_FILE_BYTES)
        .rotation_strategy(RotationStrategy::KeepSome(KEEP_OLD_FILES))
        // Other libraries only report warnings and errors. Their routine lines can carry request
        // addresses and headers, which is where a key would show up.
        .level(LevelFilter::Warn)
        .level_for("scout_ide_lib", LevelFilter::Info)
        .level_for("scout_ide", LevelFilter::Info)
        .level_for(PANIC_TARGET, LevelFilter::Error)
        .format(|out, message, record| {
            let line = message.to_string();
            out.finish(format_args!(
                "{} {:<5} [{}] {}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                record.level(),
                record.target(),
                redact(&line)
            ))
        });
    if cfg!(debug_assertions) {
        builder = builder.target(Target::new(TargetKind::Stdout));
    }
    builder.build()
}

const PANIC_TARGET: &str = "crash";

/// Writes the panic message and backtrace to the log before the default handler runs.
///
/// Installed first thing in `run()`, before the log plugin starts; a panic that early is written
/// straight to the log file instead.
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".to_string());
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "an unknown place".to_string());
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("unnamed");
        let backtrace = std::backtrace::Backtrace::force_capture();
        let record = format!(
            "Scout IDE hit an error it could not recover from (panic) in thread '{thread}' at {location}: {message}\nBacktrace:\n{backtrace}"
        );

        if log::max_level() == LevelFilter::Off {
            // The log plugin has not started yet.
            let _ = append_directly(&logs_dir(), &record);
        } else {
            log::error!(target: PANIC_TARGET, "{record}");
            log::logger().flush();
        }
        default_hook(info);
    }));
}

fn append_directly(dir: &Path, record: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{LOG_FILE_STEM}.log")))?;
    writeln!(
        file,
        "{} ERROR [{PANIC_TARGET}] {}",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
        redact(record)
    )
}

/// Hides anything shaped like a secret: API keys, bearer tokens, key headers and `key=` values in
/// web addresses. A safety net only; nothing in Scout logs a key on purpose.
pub fn redact(text: &str) -> Cow<'_, str> {
    static PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
        [
            // Header lines and fields: `x-api-key: …`, `Authorization: Bearer …`.
            (
                r"(?i)\b(x-api-key|x-goog-api-key|api-key|authorization)(\s*[:=]\s*)(?:bearer\s+)?[^\s,;&]+",
                "$1$2[hidden]",
            ),
            (r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]{8,}", "Bearer [hidden]"),
            // Address parameters: `?key=…`, `&api_key=…`, `&token=…`.
            (
                r"(?i)([?&](?:key|api[_-]?key|access[_-]?token|token|secret|password)=)[^&\s#]+",
                "$1[hidden]",
            ),
            // Key shapes: Anthropic, OpenAI and OpenRouter (`sk-…`), Google (`AIza…`),
            // Hugging Face (`hf_…`).
            (r"\bsk-[A-Za-z0-9_-]{16,}", "[hidden key]"),
            (r"\bAIza[0-9A-Za-z_-]{30,}", "[hidden key]"),
            (r"\bhf_[A-Za-z0-9]{20,}", "[hidden key]"),
        ]
        .into_iter()
        .map(|(re, with)| (Regex::new(re).expect("redaction pattern"), with))
        .collect()
    });

    let mut out = Cow::Borrowed(text);
    for (re, with) in PATTERNS.iter() {
        if re.is_match(&out) {
            out = Cow::Owned(re.replace_all(&out, *with).into_owned());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_key_shapes() {
        let line = "call failed with sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123 and AIzaSyA1234567890abcdefghijklmnopqrstu";
        let out = redact(line);
        assert!(!out.contains("abcdefghijklmnop"), "{out}");
        assert!(!out.contains("AIzaSy"), "{out}");
        assert!(out.contains("call failed with"));
    }

    #[test]
    fn hides_headers_and_bearer_tokens() {
        let out = redact("x-api-key: sk-short-1 Authorization: Bearer abc.def.ghi-jkl");
        assert!(!out.contains("sk-short-1"), "{out}");
        assert!(!out.contains("abc.def"), "{out}");
        let out = redact("sent Bearer eyJhbGciOiJIUzI1NiJ9.payload");
        assert!(!out.contains("eyJhbGci"), "{out}");
    }

    #[test]
    fn hides_key_parameters_in_addresses() {
        let out = redact("https://example.com/v1/models?key=secret123&alt=sse: status 400");
        assert_eq!(out, "https://example.com/v1/models?key=[hidden]&alt=sse: status 400");
    }

    #[test]
    fn leaves_ordinary_lines_alone() {
        let line = "Scout IDE 0.1.0 started on windows";
        assert!(matches!(redact(line), Cow::Borrowed(_)));
        // Paths and words that merely contain "sk" or "key" stay as they are.
        assert_eq!(redact(r"C:\Users\me\desk-top\monkey=1"), r"C:\Users\me\desk-top\monkey=1");
    }

    #[test]
    fn early_crash_record_reaches_the_file() {
        let dir = std::env::temp_dir().join(format!("scout-ide-log-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        append_directly(&dir, "boom with sk-abcdefghijklmnopqrstuvwx").unwrap();
        let text = std::fs::read_to_string(dir.join("scout-ide.log")).unwrap();
        assert!(text.contains("ERROR [crash] boom with [hidden key]"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
