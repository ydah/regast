use std::process::Command;

fn regast() -> Command {
    Command::new(env!("CARGO_BIN_EXE_regast"))
}

#[test]
fn ast_and_parse_commands_emit_public_formats() {
    let ast = regast()
        .args(["ast", "(a|b)*c", "--shape", "arena"])
        .output()
        .unwrap();
    assert!(ast.status.success());
    assert!(
        String::from_utf8(ast.stdout)
            .unwrap()
            .contains("\"schema_version\": 1")
    );

    let tree = regast()
        .args(["parse", "(a|b)*c", "abac", "--format", "sexpr"])
        .output()
        .unwrap();
    assert!(tree.status.success());
    assert!(String::from_utf8(tree.stdout).unwrap().contains("repeat"));
}

#[test]
fn check_uses_status_one_for_a_non_match() {
    let success = regast().args(["check", "a+", "aaa"]).status().unwrap();
    assert!(success.success());

    let failure = regast().args(["check", "a+", "bbb"]).status().unwrap();
    assert_eq!(failure.code(), Some(1));
}
