/// Clean deterministic Lua 5.4 & JSON auto-formatter for Scout IDE (`Shift+Alt+F` / Format on Save)
pub fn format_document(file_path: &str, content: &str, indent_size: usize) -> String {
    let lower = file_path.to_ascii_lowercase();
    if lower.ends_with(".json") {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(content) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                return format!("{}\n", pretty);
            }
        }
        return content.to_string();
    }
    if lower.ends_with(".lua") {
        return format_lua(content, indent_size.clamp(2, 8));
    }
    // Generic clean trailing-whitespace trim for other text files
    let mut out: Vec<&str> = content.lines().map(|l| l.trim_end()).collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    format!("{}\n", out.join("\n"))
}

pub fn format_lua(source: &str, indent_size: usize) -> String {
    let unit = " ".repeat(indent_size);
    let mut depth: isize = 0;
    let mut out = Vec::new();
    let mut prev_blank = false;

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !prev_blank && !out.is_empty() {
                out.push(String::new());
            }
            prev_blank = true;
            continue;
        }
        prev_blank = false;

        let code_only = strip_lua_comment_and_strings(trimmed);
        let dedent_before = starts_with_dedent(&code_only);
        let leading_close_braces = count_leading_closers(&code_only);

        let effective_depth = (depth - dedent_before - leading_close_braces).max(0);
        out.push(format!("{}{}", unit.repeat(effective_depth as usize), trimmed));

        // Update block & brace depth for subsequent lines
        let (opens, closes) = count_lua_block_delta(&code_only);
        depth = (depth + opens - closes).max(0);
    }

    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    if out.is_empty() {
        String::new()
    } else {
        format!("{}\n", out.join("\n"))
    }
}

fn strip_lua_comment_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            out.push(' ');
            i += 1;
            continue;
        }
        if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            break;
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
            out.push(' ');
            i += 1;
            continue;
        }
        out.push(b as char);
        i += 1;
    }
    out
}

fn starts_with_dedent(code: &str) -> isize {
    let first = code
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .find(|s| !s.is_empty())
        .unwrap_or("");
    match first {
        "end" | "else" | "elseif" | "until" => 1,
        _ => 0,
    }
}

fn count_leading_closers(code: &str) -> isize {
    let mut count = 0;
    for ch in code.chars() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '}' || ch == ')' {
            count += 1;
        } else {
            break;
        }
    }
    count
}

fn count_lua_block_delta(code: &str) -> (isize, isize) {
    let mut opens = 0isize;
    let mut closes = 0isize;

    for tok in code.split(|c: char| !c.is_alphanumeric() && c != '_') {
        match tok {
            "function" | "then" | "do" | "repeat" => opens += 1,
            "end" | "until" => closes += 1,
            _ => {}
        }
    }

    // Inline `elseif ... then` already counted `then` above, and `elseif` cancels itself out cleanly
    for tok in code.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if tok == "elseif" {
            closes += 1;
        }
    }

    for ch in code.chars() {
        match ch {
            '{' => opens += 1,
            '}' => closes += 1,
            _ => {}
        }
    }

    (opens, closes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_lua_blocks_and_tables_cleanly() {
        let messy = "CreateThread(function()\nif true then\nlocal t = {\na = 1,\nb = 2,\n}\nprint(t.a)\nend\nend)";
        let expected = "CreateThread(function()\n    if true then\n        local t = {\n            a = 1,\n            b = 2,\n        }\n        print(t.a)\n    end\nend)\n";
        assert_eq!(format_lua(messy, 4), expected);
    }
}
