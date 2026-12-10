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
        .level_for("page", LevelFilter::Error)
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
        let record = format!(
            "Scout IDE {} hit an error it could not recover from (panic) in thread '{thread}' at {location}: {message}\nBacktrace:\n{}",
            env!("CARGO_PKG_VERSION"),
            backtrace_text()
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

/// The backtrace with function names when a symbol file is at hand (development builds). Installed
/// copies have none, and Rust then prints only `<unknown>` for each frame, so the frames are listed
/// as `module+offset` instead. Each offset can be looked up in the `scout_ide.pdb` kept with that
/// release (see docs/releasing.md).
fn backtrace_text() -> String {
    let named = std::backtrace::Backtrace::force_capture().to_string();
    // A frame Rust could name is followed by an "at file:line" line.
    if named.lines().any(|l| l.trim_start().starts_with("at ")) {
        return named;
    }
    module_offsets().unwrap_or(named)
}

#[cfg(windows)]
fn module_offsets() -> Option<String> {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };

    let mut frames = [std::ptr::null_mut(); 62];
    // SAFETY: the buffer holds the 62 frames asked for, and no hash is wanted.
    let count = unsafe { RtlCaptureStackBackTrace(0, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
    if count == 0 {
        return None;
    }
    let mut out = String::new();
    for (i, &address) in frames[..count as usize].iter().enumerate() {
        let mut module = std::ptr::null_mut();
        // SAFETY: FROM_ADDRESS takes any address and finds the module that holds it; with
        // UNCHANGED_REFCOUNT the handle needs no freeing.
        let found = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                address as *const u16,
                &mut module,
            )
        };
        if found == 0 || module.is_null() {
            out.push_str(&format!("  {i:>2}: {:#x}\n", address as usize));
            continue;
        }
        let mut name = [0u16; 260];
        // SAFETY: the buffer is 260 characters long, as passed.
        let len = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        let path = String::from_utf16_lossy(&name[..len.min(name.len())]);
        let file = path.rsplit(['\\', '/']).next().unwrap_or("?");
        out.push_str(&format!("  {i:>2}: {file}+{:#x}\n", address as usize - module as usize));
    }
    Some(out)
}

#[cfg(not(windows))]
fn module_offsets() -> Option<String> {
    None
}

/// Longest "quoted" or `quoted` text kept as it is in a page error. Longer quoted text can be a
/// piece of a file or a reply (JSON parse errors quote what they could not read), so it is left
/// out. Single quotes are left alone: they mark short names, and apostrophes look the same.
const MAX_QUOTED_CHARS: usize = 40;
const MAX_PAGE_MESSAGE_CHARS: usize = 600;
const MAX_PAGE_STACK_LINES: usize = 12;

/// The log line for an error the app's page did not handle: the message and the top of its stack,
/// with long quoted text taken out and anything shaped like a key hidden.
pub fn page_error_line(message: &str, stack: Option<&str>, context: Option<&str>) -> String {
    static QUOTED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r#""(?:[^"\\\n]|\\.)*"|`[^`]*`"#).expect("quoted text pattern")
    });
    let shorten_quotes = |text: &str| -> String {
        QUOTED
            .replace_all(text, |c: &regex::Captures| {
                let quoted = &c[0];
                if quoted.chars().count() - 2 > MAX_QUOTED_CHARS || quoted.contains('\n') {
                    format!("{0}[{1} characters left out]{0}", &quoted[..1], quoted.chars().count() - 2)
                } else {
                    quoted.to_string()
                }
            })
            .into_owned()
    };
    let cut = |text: &str, max: usize| -> String {
        if text.chars().count() > max {
            format!("{}…", text.chars().take(max).collect::<String>())
        } else {
            text.to_string()
        }
    };

    let mut line = cut(&shorten_quotes(message.trim()), MAX_PAGE_MESSAGE_CHARS);
    if let Some(context) = context.map(str::trim).filter(|c| !c.is_empty()) {
        line.push_str(&format!(" (in {})", cut(context, 120)));
    }
    if let Some(stack) = stack {
        // A stack starts with the message again; keep only the "at …" frames.
        let frames: Vec<String> = stack
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("at "))
            .take(MAX_PAGE_STACK_LINES)
            .map(|l| cut(&shorten_quotes(l), 300))
            .collect();
        if !frames.is_empty() {
            line.push_str("\n    ");
            line.push_str(&frames.join("\n    "));
        }
    }
    redact(&line).into_owned()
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
    fn page_errors_leave_out_long_quoted_text() {
        let message = r#"SyntaxError: Unexpected token 'x', "local Config = {} -- server secrets live here" is not valid JSON"#;
        let line = page_error_line(message, None, None);
        assert!(!line.contains("server secrets"), "{line}");
        assert!(line.contains("Unexpected token 'x'"), "{line}");
        assert!(line.contains("characters left out"), "{line}");
    }

    #[test]
    fn page_errors_keep_the_top_of_the_stack() {
        let stack = "TypeError: Cannot read properties of undefined (reading 'path')\n    at openTab (http://tauri.localhost/assets/index-abc.js:1:2345)\n    at HTMLButtonElement.onClick (http://tauri.localhost/assets/index-abc.js:9:10)";
        let line = page_error_line(
            "TypeError: Cannot read properties of undefined (reading 'path')",
            Some(stack),
            Some("component event handler"),
        );
        assert!(line.starts_with("TypeError: Cannot read properties of undefined (reading 'path') (in component event handler)"), "{line}");
        assert!(line.contains("\n    at openTab (http://tauri.localhost/assets/index-abc.js:1:2345)"), "{line}");
        assert_eq!(line.matches("TypeError").count(), 1, "{line}");
    }

    #[test]
    fn page_errors_are_cut_and_redacted() {
        let long = format!("Error: {} sk-abcdefghijklmnopqrstuvwx", "word ".repeat(400));
        let line = page_error_line(&long, None, None);
        assert!(line.chars().count() <= MAX_PAGE_MESSAGE_CHARS + 1, "{}", line.len());
        let line = page_error_line("Error: provider said sk-abcdefghijklmnopqrstuvwx", None, None);
        assert!(line.contains("[hidden key]") && !line.contains("abcdefghij"), "{line}");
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
