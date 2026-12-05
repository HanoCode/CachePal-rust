//! CLI 与 MCP 的行为对比测试：退出码、stdout/stderr 分工、JSON 契约。

use serde_json::Value;
use std::io::Write as _;
use std::process::Command;

fn run_cli(args: &[&str]) -> (i32, String, String) {
    let exe = env!("CARGO_BIN_EXE_cachepal");
    let out = Command::new(exe).args(args).output().expect("run cachepal");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn version_prints_version_to_stdout() {
    let (code, stdout, _stderr) = run_cli(&["version"]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("CachePal "));
}

#[test]
fn help_goes_to_stderr_and_exits_zero() {
    let (code, stdout, stderr) = run_cli(&["help"]);
    assert_eq!(code, 0);
    assert!(stdout.is_empty(), "usage 必须走 stderr，stdout 只留 JSON");
    assert!(stderr.contains("cachepal scan"));
    assert!(stderr.contains("stdout 永远只有一份 JSON"));
}

#[test]
fn unknown_command_exits_3() {
    let (code, _stdout, stderr) = run_cli(&["definitely-not-a-command"]);
    assert_eq!(code, 3);
    assert!(stderr.contains("unknown command"));
}

#[test]
fn schema_emits_single_json_document() {
    let (code, stdout, stderr) = run_cli(&["schema"]);
    assert_eq!(code, 0);
    assert!(stderr.is_empty());
    let v: Value = serde_json::from_str(&stdout).expect("stdout 必须是单份 JSON");
    assert!(v["commands"].is_array());
    let names: Vec<String> = v["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str().map(str::to_string))
        .collect();
    for expected in [
        "scan",
        "plan",
        "clean",
        "history",
        "undo",
        "skills list",
        "skills trash",
        "large-files",
        "dupes",
        "projects",
        "projects purge",
        "attribution",
        "rules list",
        "rules lint",
        "rules stats",
        "schema",
        "mcp",
        "mcp config",
    ] {
        assert!(names.contains(&expected.to_string()), "缺少命令 {expected}");
    }
}

#[test]
fn rules_lint_strict_exits_6_on_error() {
    let (code, stdout, _stderr) = run_cli(&["rules", "lint", "--strict"]);
    let v: Value = serde_json::from_str(&stdout).expect("stdout 必须是单份 JSON");
    let errors = v["countsBySeverity"]["error"].as_i64().unwrap_or(0);
    if errors > 0 {
        assert_eq!(code, 6, "strict 模式下有 error 级问题应返回 6");
    } else {
        assert_eq!(code, 0);
    }
}

#[test]
fn clean_without_ids_exits_2() {
    let (code, stdout, stderr) = run_cli(&["clean"]);
    assert_eq!(code, 2);
    assert!(stdout.is_empty());
    assert!(stderr.contains("--ids"));
}

#[test]
fn mcp_serves_jsonrpc_over_stdio() {
    let exe = env!("CARGO_BIN_EXE_cachepal");
    let mut child = Command::new(exe)
        .arg("mcp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn cachepal mcp");
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18"}}}}"#
        )
        .unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"cachepal_rules","arguments":{{}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().expect("wait");
    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    // 通知不产生响应，因此只有 3 条。
    assert_eq!(lines.len(), 3, "{text}");
    let first: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(first["result"]["protocolVersion"], "2025-06-18");
    let second: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(second["result"]["tools"].as_array().unwrap().len(), 10);
    let third: Value = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(third["result"]["isError"], false);
}
