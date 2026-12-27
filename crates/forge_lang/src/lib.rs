//! BlockForge language core.
//!
//! Blocks (editor) <-> [`ast::Project`] <-> text script ([`parse`] / [`print`])
//! and [`ast::Project`] -> [`bytecode::Program`] via [`compile::compile`].

pub mod api;
pub mod ast;
pub mod bytecode;
pub mod compile;
pub mod parse;
pub mod print;

pub use compile::{compile, CompileError};
pub use parse::{parse, SyntaxError};
pub use print::print_project;

/// Parse + compile in one go, formatting all errors as text.
pub fn build(src: &str) -> Result<bytecode::Program, String> {
    let ast = load_project_str(src)?;
    compile(&ast).map_err(|errs| errs.iter().map(|e| format!("error: {e}")).collect::<Vec<_>>().join("\n"))
}

/// Load a [`ast::Project`] from either JSON (`.bfproj` block tree) or text script (`.bf`).
pub fn load_project_str(src: &str) -> Result<ast::Project, String> {
    if src.trim_start().starts_with('{') {
        serde_json::from_str(src).map_err(|e| format!("invalid project JSON: {e}"))
    } else {
        parse(src).map_err(|e| format!("syntax error at {e}"))
    }
}

/// Serialize a [`ast::Project`] to pretty JSON (`.bfproj`).
pub fn to_json_pretty(project: &ast::Project) -> Result<String, String> {
    serde_json::to_string_pretty(project).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ast::*;

    const SAMPLE: &str = r#"
global score = 0
global names = ["a", "b"]

sprite Player {
    var speed = 4
    var hp = 3

    fn clamp2(v, lo, hi) {
        if v < lo {
            return lo
        } else if v > hi {
            return hi
        }
        return v
    }

    when start {
        goto(0, 0)
        forever {
            if key_down("right") and not key_down("left") {
                move(speed, 0)
            }
            hp -= 1
            x2 = 1
        }
    }

    when message "hit" {
        score += 1
        broadcast "score changed"
    }
}
"#;

    #[test]
    fn parses_sample() {
        // x2 is undeclared, so this only checks parsing.
        let p = parse(SAMPLE).unwrap();
        assert_eq!(p.globals.len(), 2);
        assert_eq!(p.sprites[0].procs[0].params, vec!["v", "lo", "hi"]);
        assert_eq!(p.sprites[0].scripts[1].event, Event::Message("hit".into()));
    }

    #[test]
    fn round_trip_text() {
        let p = parse(SAMPLE).unwrap();
        let text = print_project(&p);
        let p2 = parse(&text).unwrap();
        assert_eq!(p, p2, "printed:\n{text}");
        // Printing is a fixed point.
        assert_eq!(text, print_project(&p2));
    }

    #[test]
    fn round_trip_json() {
        let p = parse(SAMPLE).unwrap();
        let json = serde_json::to_string(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
    }

    #[test]
    fn precedence_round_trip() {
        for src in ["(1 + x) * 2", "a - (b - c)", "a - b - c", "not (a and b) or c", "-x * 3", "a * (-3)", "f(1, [2, 3]) % 4"] {
            let e = parse::parse_expr(src).unwrap();
            let printed = print::print_expr(&e);
            assert_eq!(parse::parse_expr(&printed).unwrap(), e, "{src} -> {printed}");
        }
    }

    #[test]
    fn reports_compile_errors() {
        let errs = compile(&parse(SAMPLE).unwrap()).unwrap_err();
        assert_eq!(errs.len(), 1);
        assert!(errs[0].msg.contains("x2"), "{:?}", errs);
    }

    #[test]
    fn arity_and_unknown_blocks() {
        let src = "sprite A { when start { goto(1) nope() } }";
        let errs = compile(&parse(src).unwrap()).unwrap_err();
        assert_eq!(errs.len(), 2, "{errs:?}");
    }

    #[test]
    fn constant_folding_and_dead_code() {
        let src = "sprite A { when start { if 1 < 2 { print(2 * 3 + 1) } else { print(\"never\") } } }";
        let prog = build(src).unwrap();
        let chunk = &prog.sprites[0].scripts[0].1;
        assert!(!chunk.code.iter().any(|op| matches!(op, bytecode::Op::JumpIfFalse(_))));
        assert_eq!(chunk.consts, vec![bytecode::Const::Num(7.0)]);
    }

    #[test]
    fn syntax_error_has_position() {
        let e = parse("sprite A {\n  when start {\n    x = \n  }\n}").unwrap_err();
        assert_eq!(e.line, 4);
    }
}
