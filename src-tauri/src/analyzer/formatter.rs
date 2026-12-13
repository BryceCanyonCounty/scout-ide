/// Clean deterministic Lua 5.4 & JSON auto-formatter for Scout IDE (`Shift+Alt+F` / Format on Save)
///
/// The file keeps its line-ending style: a CRLF file comes back as CRLF, an LF file as LF.
pub fn format_document(file_path: &str, content: &str, indent_size: usize) -> String {
    let lower = file_path.to_ascii_lowercase();
    if lower.ends_with(".json") {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(content) {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                // Pretty-printed JSON only has line breaks between tokens (inside strings they are
                // escaped as `\n`), so switching the line ending cannot change any value.
                let eol = detect_line_ending(content);
                let pretty = if eol == "\n" { pretty } else { pretty.replace('\n', eol) };
                return format!("{}{}", pretty, eol);
            }
        }
        return content.to_string();
    }
    if lower.ends_with(".lua") {
        return format_lua(content, indent_size.clamp(2, 8));
    }
    // Generic clean trailing-whitespace trim for other text files
    let eol = detect_line_ending(content);
    let mut out: Vec<&str> = content.lines().map(|l| l.trim_end()).collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    format!("{}{}", out.join(eol), eol)
}

/// The line ending a file uses: `"\r\n"` when most of its line breaks are CRLF, otherwise `"\n"`.
fn detect_line_ending(source: &str) -> &'static str {
    let crlf = source.matches("\r\n").count();
    let bare_lf = source.matches('\n').count() - crlf;
    if crlf > bare_lf {
        "\r\n"
    } else {
        "\n"
    }
}

/// Splits one piece of `split_inclusive('\n')` into the line text and its line break
/// (`"\r\n"`, `"\n"`, or `""` for a last line with no break).
fn split_line_ending(piece: &str) -> (&str, &str) {
    if let Some(body) = piece.strip_suffix("\r\n") {
        (body, &piece[body.len()..])
    } else if let Some(body) = piece.strip_suffix('\n') {
        (body, &piece[body.len()..])
    } else {
        (piece, "")
    }
}

/// One output line. `eol` is `None` for ordinary code lines (they get the file's line ending) and
/// `Some(original)` when the line break itself sits inside a long string / long comment and must
/// be written back exactly as it was.
struct OutLine<'a> {
    text: String,
    eol: Option<&'a str>,
}

/// Re-indents Lua code and collapses repeated blank lines.
///
/// Text inside long brackets — `[[ ... ]]`, `[==[ ... ]==]` and long comments `--[[ ... ]]` — is
/// never touched: lines inside them are written back byte-for-byte (indentation, trailing spaces,
/// blank lines and line breaks included), because for a long string that text is runtime data
/// (SQL, HTML, help text).
pub fn format_lua(source: &str, indent_size: usize) -> String {
    let unit = " ".repeat(indent_size);
    let file_eol = detect_line_ending(source);
    let mut depth: isize = 0;
    let mut out: Vec<OutLine> = Vec::new();
    let mut prev_blank = false;
    // `Some(level)` while a long bracket opened on an earlier line is still open.
    let mut long_level: Option<usize> = None;

    for piece in source.split_inclusive('\n') {
        let (raw_line, eol) = split_line_ending(piece);

        if let Some(level) = long_level {
            // This line starts inside a long string / comment.
            prev_blank = false;
            let Some(close_end) = find_long_close(raw_line.as_bytes(), 0, level) else {
                out.push(OutLine { text: raw_line.to_string(), eol: Some(eol) });
                continue;
            };
            // The bracket closes here. Everything up to and including the closer is kept as is
            // (so the line is not re-indented); only what follows it is code.
            let (inside, tail) = raw_line.split_at(close_end);
            let scan = scan_lua_code(tail);
            let (opens, closes) = count_lua_block_delta(&scan.code);
            depth = (depth + opens - closes).max(0);
            long_level = scan.open_long_level;
            if long_level.is_some() {
                // Another long bracket opened after the closer and runs on to the next line.
                out.push(OutLine { text: raw_line.to_string(), eol: Some(eol) });
            } else {
                out.push(OutLine { text: format!("{}{}", inside, tail.trim_end()), eol: None });
            }
            continue;
        }

        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !prev_blank && !out.is_empty() {
                out.push(OutLine { text: String::new(), eol: None });
            }
            prev_blank = true;
            continue;
        }
        prev_blank = false;

        let scan = scan_lua_code(trimmed);
        let code_only = &scan.code;
        let dedent_before = starts_with_dedent(code_only);
        let leading_close_braces = count_leading_closers(code_only);

        let effective_depth = (depth - dedent_before - leading_close_braces).max(0);
        let indent = unit.repeat(effective_depth as usize);
        if scan.open_long_level.is_some() {
            // A long bracket opens here and stays open: whatever follows the opener — trailing
            // spaces and the line break too — is inside it, so only the leading indentation changes.
            out.push(OutLine {
                text: format!("{}{}", indent, raw_line.trim_start()),
                eol: Some(eol),
            });
        } else {
            out.push(OutLine { text: format!("{}{}", indent, trimmed), eol: None });
        }

        // Update block & brace depth for subsequent lines
        let (opens, closes) = count_lua_block_delta(code_only);
        depth = (depth + opens - closes).max(0);
        long_level = scan.open_long_level;
    }

    // Drop trailing blank code lines (never lines that belong to a long bracket).
    while out.last().is_some_and(|l| l.eol.is_none() && l.text.is_empty()) {
        out.pop();
    }

    let mut result = String::with_capacity(source.len() + 16);
    for line in &out {
        result.push_str(&line.text);
        result.push_str(line.eol.unwrap_or(file_eol));
    }
    result
}

/// If a Lua long-bracket opener (`[[`, `[=[`, `[==[`, …) starts at `bytes[i]`, returns its level
/// (the number of `=`) and the index just past it.
fn long_open_at(bytes: &[u8], i: usize) -> Option<(usize, usize)> {
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    while bytes.get(j) == Some(&b'=') {
        j += 1;
    }
    if bytes.get(j) == Some(&b'[') {
        Some((j - i - 1, j + 1))
    } else {
        None
    }
}

/// Finds the closer of a long bracket of `level` (`]]`, `]=]`, `]==]`, …) at or after `from`.
/// Returns the index just past the closer.
fn find_long_close(bytes: &[u8], from: usize, level: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b']' {
            let mut j = i + 1;
            while bytes.get(j) == Some(&b'=') {
                j += 1;
            }
            if j - i - 1 == level && bytes.get(j) == Some(&b']') {
                return Some(j + 1);
            }
        }
        i += 1;
    }
    None
}

/// What a piece of a line looks like as code.
struct LineScan {
    /// The text with quoted strings, long strings and comments blanked out, for keyword and brace
    /// counting.
    code: String,
    /// `Some(level)` when a long string / long comment opens in this text and is not closed in it.
    open_long_level: Option<usize>,
}

/// Scans text that starts in normal code (not inside a string or comment), following Lua's own
/// lexing rules: `--` starts a comment (a long one when a long-bracket opener follows directly),
/// quotes start a string that ends on the same line, and a long-bracket opener starts a long
/// string. A `[[` inside a quoted string or after a `--` line comment is therefore just text.
fn scan_lua_code(line: &str) -> LineScan {
    let mut code = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                code.push_str("  ");
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            code.push(' ');
            i += 1;
            continue;
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'-') {
            let Some((level, after_open)) = long_open_at(bytes, i + 2) else {
                break; // plain line comment: the rest of the line is not code
            };
            match find_long_close(bytes, after_open, level) {
                Some(end) => {
                    code.push_str(&" ".repeat(end - i));
                    i = end;
                    continue;
                }
                None => return LineScan { code, open_long_level: Some(level) },
            }
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
            code.push(' ');
            i += 1;
            continue;
        }
        if let Some((level, after_open)) = long_open_at(bytes, i) {
            match find_long_close(bytes, after_open, level) {
                Some(end) => {
                    code.push_str(&" ".repeat(end - i));
                    i = end;
                    continue;
                }
                None => return LineScan { code, open_long_level: Some(level) },
            }
        }
        // Maintain the byte offsets of ASCII tokens after strings and non-ASCII text.
        code.push(if b.is_ascii() { b as char } else { ' ' });
        i += 1;
    }
    LineScan { code, open_long_level: None }
}

/// Source-sized code mask for token checks that need byte offsets.
pub(super) fn lua_code_mask(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut level = None;
    for piece in source.split_inclusive('\n') {
        let (line, eol) = split_line_ending(piece);
        let start = match level {
            None => Some(0),
            Some(open) => find_long_close(line.as_bytes(), 0, open),
        };
        let end = result.len() + line.len();
        if let Some(first) = start {
            let scan = scan_lua_code(&line[first..]);
            level = scan.open_long_level;
            result.push_str(&" ".repeat(first));
            result.push_str(&scan.code);
        }
        result.push_str(&" ".repeat(end - result.len()));
        result.push_str(eol);
    }
    result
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

    #[test]
    fn collapses_blank_lines_and_trims_code_as_before() {
        let messy = "\n\nlocal a = 1   \n\n\n\nif a then\n\t\tprint(a)\t\nend\n\n\n";
        assert_eq!(format_lua(messy, 2), "local a = 1\n\nif a then\n  print(a)\nend\n");
        assert_eq!(format_lua("", 4), "");
        assert_eq!(format_lua("\n  \n", 4), "");
    }

    #[test]
    fn long_string_body_is_kept_byte_for_byte() {
        // Indentation, trailing spaces, a whitespace-only line, repeated blank lines and Lua
        // keywords inside the string must all survive; the code around it is still re-indented.
        let source = concat!(
            "function Setup()\n",
            "local sql = [[\n",
            "        CREATE TABLE IF NOT EXISTS horses (\n",
            "            id INT,   \n",
            "\n",
            "\n",
            "   \n",
            "  name VARCHAR(50) -- if then end function\n",
            "        )\n",
            "    ]]\n",
            "MySQL.query(sql)\n",
            "end\n",
        );
        let expected = concat!(
            "function Setup()\n",
            "    local sql = [[\n",
            "        CREATE TABLE IF NOT EXISTS horses (\n",
            "            id INT,   \n",
            "\n",
            "\n",
            "   \n",
            "  name VARCHAR(50) -- if then end function\n",
            "        )\n",
            "    ]]\n",
            "    MySQL.query(sql)\n",
            "end\n",
        );
        let formatted = format_lua(source, 4);
        assert_eq!(formatted, expected);
        assert_eq!(format_lua(&formatted, 4), expected, "formatting twice changes nothing more");
    }

    #[test]
    fn text_after_the_opening_bracket_keeps_its_trailing_spaces() {
        let source = "  local banner = [[Welcome   \n   to Valentine  ]]   \nprint(banner)\n";
        let expected = "local banner = [[Welcome   \n   to Valentine  ]]\nprint(banner)\n";
        assert_eq!(format_lua(source, 4), expected);
    }

    #[test]
    fn leveled_long_string_ignores_lower_level_closers() {
        let source = concat!(
            "if ok then\n",
            "local html = [==[\n",
            "  <div data-x=\"a[1]]\">\n",
            "      ]] still inside ]=] and here\n",
            "  </div>]==]\n",
            "print(html)\n",
            "end\n",
        );
        let expected = concat!(
            "if ok then\n",
            "    local html = [==[\n",
            "  <div data-x=\"a[1]]\">\n",
            "      ]] still inside ]=] and here\n",
            "  </div>]==]\n",
            "    print(html)\n",
            "end\n",
        );
        assert_eq!(format_lua(source, 4), expected);
    }

    #[test]
    fn block_comment_is_kept_and_does_not_affect_indentation() {
        let source = concat!(
            "local function work()\n",
            "--[[\n",
            "      Usage:\n",
            "\n",
            "\n",
            "        if x then do something end\n",
            "   function ( {\n",
            "]]\n",
            "return 1\n",
            "end\n",
            "--[==[ one line ]==] local after = true\n",
        );
        let expected = concat!(
            "local function work()\n",
            "    --[[\n",
            "      Usage:\n",
            "\n",
            "\n",
            "        if x then do something end\n",
            "   function ( {\n",
            "]]\n",
            "    return 1\n",
            "end\n",
            "--[==[ one line ]==] local after = true\n",
        );
        assert_eq!(format_lua(source, 4), expected);
    }

    #[test]
    fn brackets_in_quoted_strings_and_line_comments_do_not_open_a_long_string() {
        let source = concat!(
            "local a = \"[[\"\n",
            "   local b = '[==['   \n",
            "  -- see [[ the docs\n",
            "if a then -- [[ not a string\n",
            "      print(a, b)\n",
            "end\n",
            "---[[ toggled line comment\n",
            "    local c = 1\n",
        );
        let expected = concat!(
            "local a = \"[[\"\n",
            "local b = '[==['\n",
            "-- see [[ the docs\n",
            "if a then -- [[ not a string\n",
            "    print(a, b)\n",
            "end\n",
            "---[[ toggled line comment\n",
            "local c = 1\n",
        );
        assert_eq!(format_lua(source, 4), expected);
    }

    #[test]
    fn keywords_inside_a_one_line_long_string_are_not_counted_as_blocks() {
        let source = "local help = [[ if you do this then function end ]]\nlocal x = 1\n";
        assert_eq!(format_lua(source, 4), source);
    }

    #[test]
    fn code_after_a_closing_bracket_still_drives_indentation() {
        let source = concat!(
            "MySQL.query([[\n",
            "    SELECT * FROM horses\n",
            "      WHERE owner = ?\n",
            "]], { owner }, function(rows)\n",
            "print(#rows)\n",
            "end)\n",
        );
        let expected = concat!(
            "MySQL.query([[\n",
            "    SELECT * FROM horses\n",
            "      WHERE owner = ?\n",
            "]], { owner }, function(rows)\n",
            "    print(#rows)\n",
            "end)\n",
        );
        assert_eq!(format_lua(source, 4), expected);
    }

    #[test]
    fn two_long_strings_meeting_on_one_line_are_both_left_alone() {
        let source = "local a, b = [[\n  one  \n]], [[\n  two  \n]]\nprint(a, b)\n";
        assert_eq!(format_lua(source, 4), source);
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let source = "if a then\r\nlocal q = [[\r\n   SELECT 1\r\n\r\n]]\r\nprint(q)\r\nend\r\n";
        let expected = "if a then\r\n    local q = [[\r\n   SELECT 1\r\n\r\n]]\r\n    print(q)\r\nend\r\n";
        assert_eq!(format_lua(source, 4), expected);

        // No final line break in the input: the added one matches the file's style.
        assert_eq!(format_lua("if a then\r\nb()\r\nend", 2), "if a then\r\n  b()\r\nend\r\n");
    }

    #[test]
    fn lf_files_stay_lf() {
        let formatted = format_lua("if a then\nb()\nend\n", 2);
        assert_eq!(formatted, "if a then\n  b()\nend\n");
        assert!(!formatted.contains('\r'));
    }

    #[test]
    fn unterminated_long_string_keeps_the_rest_of_the_file_untouched() {
        let source = "local s = [[\n   never closed\n\n   \n";
        assert_eq!(format_lua(source, 4), source);
        let no_final_break = "local s = [[\n   never closed  ";
        assert_eq!(format_lua(no_final_break, 4), no_final_break);
    }

    #[test]
    fn format_document_keeps_line_endings_for_every_file_type() {
        assert_eq!(
            format_document("a.lua", "if a then\r\nb()\r\nend\r\n", 4),
            "if a then\r\n    b()\r\nend\r\n"
        );
        assert_eq!(
            format_document("a.json", "{\r\n\"a\": [1],\r\n\"b\": \"x\\ny\"\r\n}\r\n", 4),
            "{\r\n  \"a\": [\r\n    1\r\n  ],\r\n  \"b\": \"x\\ny\"\r\n}\r\n"
        );
        assert_eq!(format_document("a.json", "{\"a\":1}", 4), "{\n  \"a\": 1\n}\n");
        assert_eq!(format_document("notes.txt", "one  \r\ntwo\r\n\r\n", 4), "one\r\ntwo\r\n");
        assert_eq!(format_document("notes.txt", "one  \ntwo\n\n", 4), "one\ntwo\n");
    }
}
