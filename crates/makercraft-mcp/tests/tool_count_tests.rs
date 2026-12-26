//! The tool count in the docs and the tool list in the `.mcpb` manifest follow `tools/list`.
//!
//! After adding a tool, run this once to rewrite them:
//! `MAKERCRAFT_WRITE_TOOL_LIST=1 cargo test -p makercraft-mcp --test tool_count_tests`

use serde_json::Value;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Files that state how many tools there are now. Dated records, such as the changelog, are not
/// in the list.
const FILES: &[&str] = &[
    "README.md",
    "crates/makercraft-mcp/README.md",
    "docs/04_cli_and_mcp.md",
    "docs/PRD.md",
    "mcpb/manifest.json",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Name and description of every tool the server offers.
fn tools() -> Vec<(String, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_makercraft-mcp"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("the server starts");
    // Closing stdin at the end of this statement ends the server.
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
        .expect("the server reads");
    let out = child.wait_with_output().expect("the server ends");
    let reply: Value = serde_json::from_slice(&out.stdout).expect("one JSON reply");
    let list = reply["result"]["tools"].as_array().expect("a tool list");
    list.iter()
        .map(|t| {
            let text = |key: &str| t[key].as_str().unwrap_or_default().to_string();
            (text("name"), text("description"))
        })
        .collect()
}

/// Byte range and value of every number in front of "tools" or "MCP tools".
fn counts(text: &str) -> Vec<(std::ops::Range<usize>, usize)> {
    let lower = text.to_ascii_lowercase();
    let mut found = Vec::new();
    for unit in [" tools", " mcp tools"] {
        for (end, _) in lower.match_indices(unit) {
            let digits = lower[..end]
                .bytes()
                .rev()
                .take_while(u8::is_ascii_digit)
                .count();
            if let Ok(n) = lower[end - digits..end].parse() {
                found.push((end - digits..end, n));
            }
        }
    }
    found.sort_by_key(|(range, _)| range.start);
    found
}

/// The manifest's `tools` array as text, from `[` to `]`.
fn manifest_list(manifest: &str) -> std::ops::Range<usize> {
    let start = manifest.find("\"tools\": [").expect("a tools array") + "\"tools\": ".len();
    let end = manifest[start..].find("\n  ]").expect("its end") + start + "\n  ]".len();
    start..end
}

fn update(tools: &[(String, String)]) {
    for file in FILES {
        let path = root().join(file);
        let mut text = std::fs::read_to_string(&path).expect(file);
        for (range, _) in counts(&text).into_iter().rev() {
            text.replace_range(range, &tools.len().to_string());
        }
        if file.ends_with("manifest.json") {
            let items: Vec<String> = tools
                .iter()
                .map(|(name, about)| {
                    format!(
                        "    {{\n      \"name\": {},\n      \"description\": {}\n    }}",
                        Value::from(name.as_str()),
                        Value::from(about.as_str())
                    )
                })
                .collect();
            let list = format!("[\n{}\n  ]", items.join(",\n"));
            text.replace_range(manifest_list(&text), &list);
        }
        std::fs::write(&path, text).expect(file);
    }
}

#[test]
fn stated_tool_counts_and_the_manifest_match_the_server() {
    let tools = tools();
    assert!(tools.len() > 50, "only {} tools", tools.len());
    if std::env::var_os("MAKERCRAFT_WRITE_TOOL_LIST").is_some() {
        update(&tools);
    }
    assert_eq!(
        makercraft_core::MCP_TOOL_COUNT,
        tools.len(),
        "set MCP_TOOL_COUNT in makercraft-core/src/command.rs"
    );
    for file in FILES {
        let text = std::fs::read_to_string(root().join(file)).expect(file);
        let stated = counts(&text);
        assert!(!stated.is_empty(), "{file} states no tool count");
        for (_, n) in stated {
            assert_eq!(n, tools.len(), "{file}: see the top of this test file");
        }
    }
    let manifest = std::fs::read_to_string(root().join("mcpb/manifest.json")).expect("manifest");
    let manifest: Value = serde_json::from_str(&manifest).expect("valid JSON");
    let listed: Vec<(String, String)> = manifest["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| {
            let text = |key: &str| t[key].as_str().unwrap_or_default().to_string();
            (text("name"), text("description"))
        })
        .collect();
    assert!(
        listed == tools,
        "mcpb/manifest.json lists {} tools, or other texts: see the top of this test file",
        listed.len()
    );
}
