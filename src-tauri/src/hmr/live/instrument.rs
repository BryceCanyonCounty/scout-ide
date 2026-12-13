//! Add cooperative checkpoints at Lua statement boundaries. No runtime eval, debug hooks
//! or program-counter manipulation. Cfx does not expose debug.getlocal. Pass the lexically
//! visible identifiers when a point stops, without reading globals or invoking getters.
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeSet;
use tree_sitter::{Node, Parser};

const PROBE: &str = include_str!("../../../../packages/scout-hmr/debug/probe.lua");
const NAME: &str = "__scout_live_point";
const MAX_POINTS: usize = 5000;

#[derive(Debug)]
pub(super) struct Program {
    pub lines: BTreeSet<u32>,
    pub generated: String,
}

struct Walker<'a> {
    text: &'a str,
    points: Vec<(usize, String)>,
    lines: BTreeSet<u32>,
}

fn child<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    (0..node.named_child_count())
        .filter_map(|i| node.named_child(i as u32))
        .find(|n| n.kind() == kind)
}

impl<'a> Walker<'a> {
    fn text(&self, n: Node) -> &'a str {
        &self.text[n.byte_range()]
    }

    fn local(&self, n: Node, scope: &mut Vec<&'a str>) {
        let name = self.text(n);
        if name != "_ENV"
            && name != "_"
            && name.len() <= 80
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            scope.retain(|s| s != &name);
            scope.push(name);
        }
    }

    fn names(&self, node: Node, scope: &mut Vec<&'a str>) {
        let mut c = node.walk();
        for n in node.named_children(&mut c) {
            if n.kind() == "identifier" {
                self.local(n, scope);
            }
        }
    }

    fn point(&mut self, node: Node, scope: &[&str]) -> Result<()> {
        let line = node.start_position().row as u32 + 1;
        ensure!(
            self.points.len() < MAX_POINTS,
            "Too many statements for one live session. Choose a smaller file."
        );
        let vars = &scope[scope.len().saturating_sub(24)..];
        let names = vars.join(",");
        let args = if names.is_empty() {
            String::new()
        } else {
            format!(",{names}")
        };
        self.points.push((
            node.start_byte(),
            format!(";if {NAME}({line}) then {NAME}(-{line},'{names}'{args}) end;"),
        ));
        self.lines.insert(line);
        Ok(())
    }

    fn visit(&mut self, node: Node, scope: &[&'a str], depth: usize) -> Result<()> {
        ensure!(
            depth <= 110,
            "Lua is too deeply nested for the live debugger."
        );
        let mut names = scope.to_vec();
        if matches!(node.kind(), "function_declaration" | "function_definition") {
            if let Some(n) = node.child_by_field_name("name") {
                if n.kind() == "method_index_expression" {
                    names.retain(|s| *s != "self");
                    names.push("self");
                }
                if self.text(node).starts_with("local") && n.kind() == "identifier" {
                    self.local(n, &mut names);
                }
            }
            if let Some(params) = child(node, "parameters") {
                self.names(params, &mut names);
            }
        }
        let block = matches!(node.kind(), "chunk" | "block");
        let mut c = node.walk();
        for n in node.named_children(&mut c) {
            if matches!(
                n.kind(),
                "comment" | "hash_bang_line" | "empty_statement" | "label_statement"
            ) {
                continue;
            }
            if block {
                self.point(n, &names)?;
            }
            if n.kind() == "block" && node.kind() == "for_statement" {
                if let Some(clause) = node.child_by_field_name("clause") {
                    if let Some(list) = child(clause, "variable_list") {
                        self.names(list, &mut names);
                    } else if let Some(name) = clause.child_by_field_name("name") {
                        self.local(name, &mut names);
                    }
                }
            }
            if n.named_child_count() > 0 {
                self.visit(n, &names, depth + 1)?;
            }
            if block && n.kind() == "variable_declaration" && self.text(n).starts_with("local") {
                let parent = child(n, "assignment_statement").unwrap_or(n);
                if let Some(list) = child(parent, "variable_list") {
                    self.names(list, &mut names);
                }
            } else if block
                && n.kind() == "function_declaration"
                && self.text(n).starts_with("local")
            {
                if let Some(name) = n.child_by_field_name("name") {
                    self.local(name, &mut names);
                }
            }
        }
        Ok(())
    }
}

// Tree-sitter needs standard Lua delimiters. A Cfx hash consumes the same bytes as its
// quoted spelling. Skip comments, quoted strings and long brackets so offsets never move.
fn parser_input(source: &str) -> Vec<u8> {
    let mut v = source.as_bytes().to_vec();
    let mut i = 0;
    while i < v.len() {
        let comment = v[i..].starts_with(b"--");
        if comment {
            i += 2;
        }
        if v.get(i) == Some(&b'[') {
            let mut j = i + 1;
            while v.get(j) == Some(&b'=') {
                j += 1;
            }
            if v.get(j) == Some(&b'[') {
                let end = format!("]{}]", "=".repeat(j - i - 1));
                i = j + 1;
                while i < v.len() && !v[i..].starts_with(end.as_bytes()) {
                    i += 1;
                }
                i += end.len();
                continue;
            }
        }
        if comment {
            while i < v.len() && v[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if matches!(v[i], b'"' | b'\'' | b'`') {
            let quote = v[i];
            if quote == b'`' {
                v[i] = b'"';
            }
            i += 1;
            while i < v.len() && v[i] != quote {
                if v[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            if quote == b'`' && i < v.len() {
                v[i] = b'"';
            }
        }
        i += 1;
    }
    v
}

pub(super) fn prepare(src: &str, id: &str, server: bool, breaks: &[u32]) -> Result<Program> {
    ensure!(
        src.len() <= 512 * 1024 && !src.contains(NAME) && !src.starts_with("#!"),
        "Choose a normal Lua source file under 512 KiB without an existing probe."
    );
    ensure!(
        !id.is_empty() && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid session"
    );
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_lua::LANGUAGE.into())?;
    let input = parser_input(src);
    let tree = parser
        .parse(&input, None)
        .context("Could not parse the selected Lua")?;
    ensure!(
        !tree.root_node().has_error(),
        "Unsupported Lua syntax. Resolve parsing errors before attaching."
    );
    let mut walker = Walker {
        text: src,
        points: Vec::new(),
        lines: BTreeSet::new(),
    };
    walker.visit(tree.root_node(), &[], 0)?;
    ensure!(
        !walker.lines.is_empty(),
        "No executable Lua statements in this file."
    );
    validate(&walker.lines, breaks)?;
    let config = breaks
        .iter()
        .map(|n| format!("[{n}]=true"))
        .collect::<Vec<_>>()
        .join(",");
    let body = PROBE
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut generated = format!(
        "local {NAME}=(function(id,server,breaks) {body} end)('{id}',{server},{{{config}}});"
    );
    let mut from = 0;
    for (pos, insert) in walker.points {
        generated.push_str(&src[from..pos]);
        generated.push_str(&insert);
        from = pos;
    }
    generated.push_str(&src[from..]);
    // Compile the complete result without running it. Reject transformed chunks that hit
    // Lua's register/upvalue limits rather than breaking a running resource.
    mlua::Lua::new()
        .load(parser_input(&generated))
        .set_mode(mlua::ChunkMode::Text)
        .set_name("live debugger")
        .into_function()
        .map_err(|e| anyhow::anyhow!("Could not compile the instrumented Lua. {e}"))?;
    Ok(Program {
        lines: walker.lines,
        generated,
    })
}

pub(super) fn validate(lines: &BTreeSet<u32>, breaks: &[u32]) -> Result<()> {
    ensure!(breaks.len() <= 128, "Set at most 128 breakpoints per file.");
    for n in breaks {
        if !lines.contains(n) {
            let hint = lines
                .range(n..)
                .next()
                .or_else(|| lines.last())
                .unwrap_or(&1);
            bail!("Line {n} does not start an executable statement. Try line {hint}.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_actual_statements_and_lexical_scopes() {
        let src="-- test\nlocal outer = 1\nlocal a, b = 2, 3\nCreateThread(function(arg)\n    for i=1,10 do\n       local x=outer+i\n       print(x)\n    end\n    print(outer)\nend)\n";
        let p = prepare(src, "ab", true, &[7]).unwrap();
        assert_eq!(p.generated.lines().count(), src.lines().count());
        assert_eq!(
            p.lines.into_iter().collect::<Vec<_>>(),
            [2, 3, 4, 5, 6, 7, 9]
        );
        assert!(p
            .generated
            .contains("(-7,'outer,a,b,arg,i,x',outer,a,b,arg,i,x)"));
        assert!(p.generated.contains("(-9,'outer,a,b,arg',outer,a,b,arg)"));
        assert!(prepare(src, "ab", false, &[8]).is_err());
    }

    #[test]
    fn supports_hashes_and_long_literals_without_adding_executable_text_inside() {
        let src="local s=[=[\nhello `there`\n]=]\nlocal h=`a_c_horse_andalusian_darkbay`\nfunction Box:test(y)\n print(self,y)\nend";
        let p = prepare(src, "ab", false, &[6]).unwrap();
        assert_eq!(p.generated.lines().nth(1), Some("hello `there`"));
        assert!(p.generated.contains("(-6,'s,h,self,y',s,h,self,y)"));
        assert!(prepare("if end", "abc", true, &[]).is_err());
    }
}
