//! Jotly as a connector for Claude Desktop (and other MCP apps on this computer).
//!
//! Started as `Jotly --mcp`, the app does not open a window. It speaks the
//! Model Context Protocol over stdin/stdout (one JSON-RPC message per line)
//! and passes each request to the running Jotly app through the local web
//! clipper channel (127.0.0.1, port and token from `clipper.json`). So notes
//! land in the open window straight away, and nothing is reachable from the
//! network.
//!
//! This module also writes Jotly into Claude Desktop's settings file, for the
//! "Add to Claude Desktop" button in Settings.

use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

/// Tauri's bundle identifier: the app data folder's name.
const IDENTIFIER: &str = "com.nexasecureai.jotly";
/// The name Jotly is listed under in Claude Desktop's settings.
pub const SERVER_NAME: &str = "jotly";
const SUPPORTED_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const LATEST_VERSION: &str = "2025-06-18";

const INSTRUCTIONS: &str = "Jotly is the user's notes app on this computer. \
Use save_note when the user asks to save, send, keep or jot something to Jotly. \
Save exactly what the user asks for, in full: when they ask to save this chat, \
the conversation, your answer or a document, put the whole text in the note \
word for word (every message, every section, code included), not a summary or \
an outline. Only shorten or summarize when the user asks for a summary. There \
is no length limit. Write the note's content in Markdown. If the user names a \
notebook, pass it; call list_notebooks first if you are unsure of the exact name.";

/// True when the app was started as a connector (`--mcp`).
pub fn wants_mcp() -> bool {
    std::env::args().skip(1).any(|a| a == "--mcp")
}

fn app_version() -> String {
    serde_json::from_str::<Value>(include_str!("../tauri.conf.json"))
        .ok()
        .and_then(|v| v["version"].as_str().map(str::to_string))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

// ── Where things live ─────────────────────────────────────────────────────

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Jotly's app data folder (the same one Tauri's `app_data_dir` gives).
pub fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("JOTLY_DATA_DIR") {
        return Some(PathBuf::from(d));
    }
    let base = if cfg!(target_os = "macos") {
        home()?.join("Library").join("Application Support")
    } else if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_DATA_HOME") {
            Some(d) if !d.is_empty() => PathBuf::from(d),
            _ => home()?.join(".local").join("share"),
        }
    };
    Some(base.join(IDENTIFIER))
}

// ── Talking to the running app ────────────────────────────────────────────

fn not_open() -> String {
    "Jotly isn't open. Open the Jotly app on this computer and try again.".to_string()
}

/// Send one request to the running app. Returns the HTTP status and JSON body.
fn local_request(
    data_dir: &Path,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<(u16, Value), String> {
    let raw = std::fs::read(data_dir.join("clipper.json")).map_err(|_| {
        "Jotly hasn't been opened on this computer yet. Open the Jotly app once and try again."
            .to_string()
    })?;
    let cfg: crate::clipper::ClipperConfig =
        serde_json::from_slice(&raw).map_err(|_| not_open())?;
    let addr = SocketAddr::from(([127, 0, 0, 1], cfg.port));
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|_| not_open())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Jotly-Token: {token}\r\n\
Content-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n",
        port = cfg.port,
        token = cfg.token,
        len = payload.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|_| stream.write_all(payload.as_bytes()))
        .map_err(|_| not_open())?;
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).map_err(|_| not_open())?;
    parse_http_response(&resp).ok_or_else(|| "Jotly sent an answer that could not be read.".into())
}

fn parse_http_response(resp: &[u8]) -> Option<(u16, Value)> {
    let split = resp.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&resp[..split]).ok()?;
    let mut body = resp[split + 4..].to_vec();
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    let chunked = head.lines().any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    if chunked {
        body = dechunk(&body)?;
    }
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    };
    Some((status, value))
}

fn dechunk(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = data.windows(2).position(|w| w == b"\r\n")?;
        let size_str = std::str::from_utf8(&data[..line_end]).ok()?;
        let size = usize::from_str_radix(size_str.split(';').next()?.trim(), 16).ok()?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(data.get(..size)?);
        data = data.get(size + 2..)?;
    }
}

fn error_text(status: u16, body: &Value) -> String {
    match body["error"].as_str() {
        Some(e) if status == 404 || status == 400 => e.to_string(),
        Some(e) => format!("Jotly couldn't do that: {e}"),
        None if status == 401 || status == 403 => {
            "Jotly refused the request. Quit and reopen Jotly, then try again.".to_string()
        }
        None => format!("Jotly couldn't do that (error {status})."),
    }
}

// ── Connector log ─────────────────────────────────────────────────────────

const LOG_FILE: &str = "claude-connector.log";

/// Note what the connector did (never note content), so Settings can show
/// whether Claude has started Jotly. Kept small.
fn connector_log(data_dir: &Path, what: &str) {
    let path = data_dir.join(LOG_FILE);
    if std::fs::metadata(&path)
        .map(|m| m.len() > 32 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(
            f,
            "{} {what}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
    }
}

fn last_lines(path: &Path, n: usize) -> Option<String> {
    let text = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&text);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    Some(lines[lines.len().saturating_sub(n)..].join("\n"))
}

// ── MCP ───────────────────────────────────────────────────────────────────

fn tools() -> Value {
    json!([
        {
            "name": "save_note",
            "title": "Save a note to Jotly",
            "description": "Create a new note in the user's Jotly notes app. Use it when the user asks to save, send or keep something in Jotly. Put the full text the user asked to save in content, verbatim: for a chat or conversation, include every message in order (for example under 'User' and 'Claude' headings), not a summary. Summarize only if the user asks for a summary. Long notes are fine; there is no length limit. The content is Markdown (headings, lists, tables, code, links).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "The note's title." },
                    "content": { "type": "string", "description": "The note's full body, in Markdown. The complete text the user asked to save, not a summary of it, unless they asked for a summary." },
                    "notebook": { "type": "string", "description": "Optional. The notebook to put the note in, by name. Leave out to use no notebook." },
                    "create_notebook": { "type": "boolean", "description": "Optional. Make the notebook if none has that name. Only when the user asked for a new notebook." },
                    "tags": { "type": "array", "items": { "type": "string" }, "description": "Optional. Tag names; new tags are made." }
                },
                "required": ["title", "content"]
            },
            "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
        },
        {
            "name": "list_notebooks",
            "title": "List Jotly notebooks",
            "description": "List the notebooks in the user's Jotly notes app, to pick one for save_note.",
            "inputSchema": { "type": "object", "properties": {} },
            "annotations": { "readOnlyHint": true, "openWorldHint": false }
        }
    ])
}

/// Run a tool. Returns the text for the model and whether it is an error.
fn call_tool(data_dir: &Path, name: &str, args: &Value) -> (String, bool) {
    match name {
        "list_notebooks" => match local_request(data_dir, "GET", "/notebooks", None) {
            Ok((200, body)) => {
                let names: Vec<String> = body["notebooks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|n| {
                        let name = n["name"].as_str()?;
                        Some(match n["stack"].as_str() {
                            Some(s) if !s.is_empty() => format!("- {name} (in stack {s})"),
                            _ => format!("- {name}"),
                        })
                    })
                    .collect();
                if names.is_empty() {
                    ("Jotly has no notebooks yet.".into(), false)
                } else {
                    (format!("Jotly notebooks:\n{}", names.join("\n")), false)
                }
            }
            Ok((status, body)) => (error_text(status, &body), true),
            Err(e) => (e, true),
        },
        "save_note" => {
            let title = args["title"].as_str().unwrap_or("").to_string();
            let content = args["content"].as_str().unwrap_or("").to_string();
            let mut req = json!({ "title": title, "content": content });
            if let Some(nb) = args["notebook"].as_str() {
                req["notebook"] = json!(nb);
            }
            if let Some(c) = args["create_notebook"].as_bool() {
                req["create_notebook"] = json!(c);
            }
            if let Some(tags) = args["tags"].as_array() {
                req["tags"] = json!(tags.iter().filter_map(|t| t.as_str()).collect::<Vec<_>>());
            }
            match local_request(data_dir, "POST", "/notes", Some(&req)) {
                Ok((200, body)) => {
                    let shown = if title.trim().is_empty() {
                        "Untitled"
                    } else {
                        title.trim()
                    };
                    let place = match body["notebook"].as_str() {
                        Some(nb) => format!(" in the notebook \"{nb}\""),
                        None => String::new(),
                    };
                    let words = content.split_whitespace().count();
                    let size = if words == 1 {
                        " (1 word)".to_string()
                    } else {
                        format!(" ({words} words)")
                    };
                    connector_log(
                        data_dir,
                        &format!("save_note ok, {} characters", content.chars().count()),
                    );
                    (format!("Saved \"{shown}\" to Jotly{place}{size}."), false)
                }
                Ok((status, body)) => {
                    let e = error_text(status, &body);
                    connector_log(data_dir, &format!("save_note failed: {e}"));
                    (e, true)
                }
                Err(e) => {
                    connector_log(data_dir, &format!("save_note failed: {e}"));
                    (e, true)
                }
            }
        }
        other => (format!("Unknown tool: {other}"), true),
    }
}

/// Answer one JSON-RPC message. `None` for notifications.
pub fn handle(data_dir: &Path, msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg["method"].as_str().unwrap_or("");
    let result = match method {
        "initialize" => {
            let asked = msg["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = if SUPPORTED_VERSIONS.contains(&asked) {
                asked
            } else {
                LATEST_VERSION
            };
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER_NAME, "title": "Jotly", "version": app_version() },
                "instructions": INSTRUCTIONS
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = msg["params"]["name"].as_str().unwrap_or("");
            let args = &msg["params"]["arguments"];
            let (text, is_error) = call_tool(data_dir, name, args);
            json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
        }
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }))
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The stdio loop. Returns the process exit code.
pub fn run() -> i32 {
    let Some(dir) = data_dir() else {
        eprintln!("jotly --mcp: could not find Jotly's data folder");
        return 1;
    };
    connector_log(
        &dir,
        &format!(
            "started by Claude ({})",
            std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        ),
    );
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&dir, &msg),
            Err(_) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Parse error" }
            })),
        };
        if let Some(r) = reply {
            if writeln!(stdout, "{r}")
                .and_then(|_| stdout.flush())
                .is_err()
            {
                break;
            }
        }
    }
    0
}

// ── Claude Desktop settings ───────────────────────────────────────────────

/// One place Claude Desktop may keep its settings.
#[derive(Debug, Clone)]
pub struct ClaudeHome {
    /// The `claude_desktop_config.json` file.
    pub config: PathBuf,
    /// Where Claude Desktop writes its logs (`mcp-server-jotly.log`).
    pub logs: PathBuf,
    /// Claude Desktop is installed here (the folder, or the Windows app
    /// package, exists), so this file is the one it reads.
    pub in_use: bool,
}

/// Where Claude Desktop keeps its settings on this computer, the ones it
/// actually reads first.
///
/// On Windows, Claude Desktop installed from claude.ai/download is an MSIX
/// app package. Windows redirects such an app's `%APPDATA%` into the
/// package's own folder, `%LOCALAPPDATA%\Packages\<Claude package>\
/// LocalCache\Roaming\Claude`, and that copy is the one it reads, not
/// `%APPDATA%\Claude`. The package folder's name varies (`Claude_…`,
/// `AnthropicPBC.Claude…`, `Anthropic.ClaudeDesktop_…`), so look for any
/// package with "claude" in its name.
pub fn claude_homes() -> Vec<ClaudeHome> {
    let file = "claude_desktop_config.json";
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(h) = home() {
            let dir = h.join("Library/Application Support/Claude");
            out.push(ClaudeHome {
                config: dir.join(file),
                logs: h.join("Library/Logs/Claude"),
                in_use: dir.is_dir(),
            });
        }
    } else if cfg!(windows) {
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            let l = PathBuf::from(l);
            out.extend(claude_data_homes(&l.join("Claude-Data")));
            out.extend(msix_homes(&l.join("Packages")));
        }
        if let Some(a) = std::env::var_os("APPDATA") {
            let dir = PathBuf::from(a).join("Claude");
            out.push(ClaudeHome {
                config: dir.join(file),
                logs: dir.join("logs"),
                in_use: dir.is_dir(),
            });
        }
    } else if let Some(h) = home() {
        let dir = h.join(".config/Claude");
        out.push(ClaudeHome {
            config: dir.join(file),
            logs: dir.join("logs"),
            in_use: dir.is_dir(),
        });
    }
    out
}

/// Newer Claude Desktop builds on Windows (19.x, Dec 2026) keep everything,
/// settings and logs included, in `%LOCALAPPDATA%\Claude-Data\<profile>`,
/// e.g. `Claude-Data\claude_pzs8sxrjxfjjc`. Each profile folder that has the
/// settings file, or looks like Claude's data folder, is one Claude reads.
fn claude_data_homes(root: &Path) -> Vec<ClaudeHome> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            p.join("claude_desktop_config.json").is_file()
                || p.join("Local Storage").is_dir()
                || p.join("logs").is_dir()
        })
        .collect();
    dirs.sort();
    for dir in dirs {
        out.push(ClaudeHome {
            config: dir.join("claude_desktop_config.json"),
            logs: dir.join("logs"),
            in_use: true,
        });
    }
    out
}

/// Claude Desktop app packages under a Windows `Packages` folder.
fn msix_homes(packages: &Path) -> Vec<ClaudeHome> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(packages) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains("claude")
        })
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for pkg in dirs {
        let dir = pkg.join("LocalCache").join("Roaming").join("Claude");
        out.push(ClaudeHome {
            config: dir.join("claude_desktop_config.json"),
            logs: dir.join("logs"),
            in_use: true,
        });
    }
    out
}

/// The entry Claude Desktop needs to start Jotly as a connector.
pub fn server_entry(exe: &Path) -> Value {
    json!({ "command": exe.to_string_lossy(), "args": ["--mcp"] })
}

/// Add (or update) Jotly in one Claude Desktop settings file, keeping
/// everything else in it. The old file is kept as `*.json.jotly-backup`.
pub fn add_to_claude_config(path: &Path, exe: &Path) -> Result<(), String> {
    let mut cfg: Value = match std::fs::read(path) {
        Ok(bytes) if !bytes.iter().all(|b| b.is_ascii_whitespace()) => {
            serde_json::from_slice(&bytes).map_err(|_| {
                format!(
                    "Claude's settings file isn't valid JSON, so Jotly left it alone: {}",
                    path.display()
                )
            })?
        }
        Ok(_) => json!({}),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("Couldn't read {}: {e}", path.display())),
    };
    if !cfg.is_object() {
        return Err(format!(
            "Claude's settings file has an unexpected shape, so Jotly left it alone: {}",
            path.display()
        ));
    }
    if path.exists() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".jotly-backup");
        std::fs::copy(path, PathBuf::from(backup)).map_err(|e| e.to_string())?;
    } else if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let servers = cfg
        .as_object_mut()
        .expect("checked above")
        .entry("mcpServers")
        .or_insert_with(|| json!({}));
    if !servers.is_object() {
        *servers = json!({});
    }
    servers[SERVER_NAME] = server_entry(exe);
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

/// Whether a settings file already starts this copy of Jotly.
fn claude_config_has(path: &Path, exe: &Path) -> bool {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .map(|v| v["mcpServers"][SERVER_NAME] == server_entry(exe))
        .unwrap_or(false)
}

/// A path Claude can't rely on: the installer disk image or a quarantine copy.
fn exe_location_warning(exe: &Path) -> Option<String> {
    let s = exe.to_string_lossy();
    if s.starts_with("/Volumes/") || s.contains("/AppTranslocation/") {
        Some("Move Jotly to your Applications folder and open it from there first, then come back here.".into())
    } else {
        None
    }
}

#[derive(Debug, serde::Serialize)]
pub struct ClaudeConnectorInfo {
    /// The settings snippet to paste by hand.
    pub snippet: String,
    /// The settings file Jotly would change (the one Claude reads).
    pub config_path: Option<String>,
    /// Every settings file Jotly writes to.
    pub config_paths: Vec<String>,
    /// Claude Desktop looks installed (its settings folder exists).
    pub claude_found: bool,
    /// Jotly is already in Claude Desktop's settings, pointing at this copy.
    pub added: bool,
    pub warning: Option<String>,
    /// The last thing the connector did, from Jotly's own log ("… started by Claude").
    pub last_used: Option<String>,
    /// The end of Claude Desktop's log for Jotly, to show what went wrong.
    pub claude_log: Option<String>,
}

fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| e.to_string())
}

/// The settings files to write: every one Claude Desktop may read, or the
/// usual one when Claude Desktop hasn't been installed or opened yet.
fn claude_targets(homes: &[ClaudeHome]) -> Vec<PathBuf> {
    let used: Vec<PathBuf> = homes
        .iter()
        .filter(|h| h.in_use)
        .map(|h| h.config.clone())
        .collect();
    if used.is_empty() {
        homes.last().map(|h| h.config.clone()).into_iter().collect()
    } else {
        used
    }
}

/// The last lines Claude Desktop logged about Jotly, from its newest log.
fn claude_log_tail(homes: &[ClaudeHome]) -> Option<String> {
    homes
        .iter()
        .map(|h| h.logs.join(format!("mcp-server-{SERVER_NAME}.log")))
        .filter_map(|p| {
            let modified = std::fs::metadata(&p).and_then(|m| m.modified()).ok()?;
            Some((modified, p))
        })
        .max_by_key(|(m, _)| *m)
        .and_then(|(_, p)| last_lines(&p, 12))
}

#[tauri::command]
pub fn claude_connector_info() -> Result<ClaudeConnectorInfo, String> {
    let exe = current_exe()?;
    let homes = claude_homes();
    let targets = claude_targets(&homes);
    let snippet = serde_json::to_string_pretty(&json!({
        "mcpServers": { SERVER_NAME: server_entry(&exe) }
    }))
    .map_err(|e| e.to_string())?;
    let claude_found = homes.iter().any(|h| h.in_use);
    Ok(ClaudeConnectorInfo {
        snippet,
        config_path: targets.first().map(|p| p.display().to_string()),
        config_paths: targets.iter().map(|p| p.display().to_string()).collect(),
        claude_found,
        added: claude_found && targets.iter().all(|p| claude_config_has(p, &exe)),
        warning: exe_location_warning(&exe),
        last_used: data_dir().and_then(|d| last_lines(&d.join(LOG_FILE), 1)),
        claude_log: claude_log_tail(&homes),
    })
}

/// Write Jotly into Claude Desktop's settings. Returns the files changed.
#[tauri::command]
pub fn claude_connector_add() -> Result<Vec<String>, String> {
    let exe = current_exe()?;
    if let Some(w) = exe_location_warning(&exe) {
        return Err(w);
    }
    let targets = claude_targets(&claude_homes());
    if targets.is_empty() {
        return Err("Couldn't find where Claude Desktop keeps its settings.".into());
    }
    let mut done = Vec::new();
    for p in targets {
        add_to_claude_config(&p, &exe)?;
        done.push(p.display().to_string());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    #[test]
    fn initialize_and_list_tools() {
        let dir = tempfile::tempdir().unwrap();
        let r = handle(
            dir.path(),
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}),
        )
        .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(r["result"]["capabilities"]["tools"].is_object());

        let r = handle(dir.path(), &json!({"jsonrpc":"2.0","id":"x","method":"initialize","params":{"protocolVersion":"1999-01-01"}})).unwrap();
        assert_eq!(r["result"]["protocolVersion"], LATEST_VERSION);
        assert_eq!(r["id"], "x");

        assert!(handle(
            dir.path(),
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .is_none());

        let r = handle(
            dir.path(),
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        )
        .unwrap();
        let names: Vec<_> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["save_note", "list_notebooks"]);

        let r = handle(dir.path(), &json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    #[test]
    fn says_when_jotly_is_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let (text, err) = call_tool(dir.path(), "list_notebooks", &json!({}));
        assert!(err);
        assert!(text.contains("hasn't been opened"));

        // Config present but nothing listening.
        let free = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        crate::clipper::save_config(
            dir.path(),
            &crate::clipper::ClipperConfig {
                port,
                token: "a".repeat(32),
            },
        )
        .unwrap();
        let (text, err) = call_tool(dir.path(), "save_note", &json!({"title":"t","content":"c"}));
        assert!(err);
        assert!(text.contains("isn't open"));
    }

    #[test]
    fn saves_notes_through_the_running_app() {
        let dir = tempfile::tempdir().unwrap();
        let token = "0123456789abcdef0123456789abcdef".to_string();
        let changed = Arc::new(AtomicU32::new(0));
        let c2 = changed.clone();
        let srv = crate::clipper::start(
            dir.path().join("jotly.db"),
            dir.path().join("blobs-root"),
            token.clone(),
            0,
            Some(Arc::new(move || {
                c2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })),
        )
        .unwrap();
        crate::clipper::save_config(
            dir.path(),
            &crate::clipper::ClipperConfig {
                port: srv.addr.port(),
                token,
            },
        )
        .unwrap();

        // A notebook to pick.
        {
            let conn = jotly_store::open(dir.path().join("jotly.db")).unwrap();
            let now = chrono::Utc::now();
            jotly_store::NotebookRepo::new(&conn)
                .insert(&jotly_core::Notebook {
                    id: jotly_core::EntityId::now_v7(),
                    name: "Work Ideas".into(),
                    stack: None,
                    parent_id: None,
                    color: None,
                    created: now,
                    updated: now,
                    deleted_at: None,
                })
                .unwrap();
        }

        let (text, err) = call_tool(dir.path(), "list_notebooks", &json!({}));
        assert!(!err, "{text}");
        assert!(text.contains("Work Ideas"));

        let (text, err) = call_tool(
            dir.path(),
            "save_note",
            &json!({"title":"Plan","content":"# Goals\n\n- **ship** it\n- test","notebook":"work ideas","tags":["#ai","claude"]}),
        );
        assert!(!err, "{text}");
        assert!(text.contains("Work Ideas"), "{text}");
        assert_eq!(changed.load(std::sync::atomic::Ordering::SeqCst), 1);

        let (text, err) = call_tool(
            dir.path(),
            "save_note",
            &json!({"title":"X","content":"y","notebook":"Missing"}),
        );
        assert!(err);
        assert!(text.contains("\"Work Ideas\""), "{text}");

        let (text, err) = call_tool(
            dir.path(),
            "save_note",
            &json!({"title":"X","content":"y","notebook":"Brand New","create_notebook":true}),
        );
        assert!(!err, "{text}");

        let conn = jotly_store::open(dir.path().join("jotly.db")).unwrap();
        let notes = jotly_store::NoteRepo::new(&conn).list().unwrap();
        assert_eq!(notes.len(), 2);
        let plan = notes.iter().find(|n| n.title == "Plan").unwrap();
        let html = String::from_utf8(plan.body_ydoc.clone()).unwrap();
        assert!(html.contains("<h1>Goals</h1>"), "{html}");
        assert!(html.contains("<strong>ship</strong>"), "{html}");
        assert!(plan.body_text.contains("Goals"));
        assert!(!plan.body_text.contains('<'));
        let tags = jotly_store::NoteTagRepo::new(&conn)
            .tags_for_note(plan.id)
            .unwrap();
        assert_eq!(tags.len(), 2);
        let nbs = jotly_store::NotebookRepo::new(&conn).list().unwrap();
        assert!(nbs.iter().any(|n| n.name == "Brand New"));

        // A long chat (about 5 MB, past axum's 2 MB default) is saved whole.
        let mut long = String::new();
        let mut i = 0;
        while long.len() < 5 * 1024 * 1024 {
            long.push_str(&format!(
                "## Message {i}\n\nSome words of the chat, number {i}.\n\n"
            ));
            i += 1;
        }
        long.push_str("THE-VERY-END");
        let (text, err) = call_tool(
            dir.path(),
            "save_note",
            &json!({"title":"Long chat","content":long}),
        );
        assert!(!err, "{text}");
        assert!(text.contains("words)"), "{text}");
        let notes = jotly_store::NoteRepo::new(&conn).list().unwrap();
        let saved = notes.iter().find(|n| n.title == "Long chat").unwrap();
        assert!(saved.body_text.contains("Message 0"));
        assert!(saved.body_text.contains(&format!("Message {}", i - 1)));
        assert!(saved.body_text.contains("THE-VERY-END"));

        // The connector notes what it did, never the content.
        let log = std::fs::read_to_string(dir.path().join(LOG_FILE)).unwrap();
        assert!(log.contains("save_note ok"), "{log}");
        assert!(!log.contains("Some words"));
    }

    #[test]
    fn finds_claude_data_profiles_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let prof = root.join("claude_pzs8sxrjxfjjc");
        std::fs::create_dir_all(prof.join("logs")).unwrap();
        std::fs::write(
            prof.join("claude_desktop_config.json"),
            r#"{"mcpServers":{"obsidian-vault":{"command":"mcp-server-filesystem"}},"preferences":{"x":1}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("unrelated")).unwrap();
        let homes = claude_data_homes(root);
        assert_eq!(homes.len(), 1);
        assert_eq!(homes[0].config, prof.join("claude_desktop_config.json"));
        let exe =
            PathBuf::from(r"C:\Users\a\AppData\Local\Jotly by NexaSecureAI\jotly-desktop.exe");
        add_to_claude_config(&homes[0].config, &exe).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&homes[0].config).unwrap()).unwrap();
        assert_eq!(
            v["mcpServers"]["obsidian-vault"]["command"],
            "mcp-server-filesystem"
        );
        assert_eq!(v["preferences"]["x"], 1);
        assert!(claude_config_has(&homes[0].config, &exe));
    }

    #[test]
    fn finds_claude_app_packages_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        let pk = dir.path();
        for name in [
            "Claude_pzs8sxrjxfjjc",
            "Anthropic.ClaudeDesktop_h6f0761",
            "Microsoft.Paint_8wekyb3d8bbwe",
        ] {
            std::fs::create_dir_all(pk.join(name)).unwrap();
        }
        let homes = msix_homes(pk);
        assert_eq!(homes.len(), 2);
        assert!(homes.iter().all(|h| h.in_use));
        assert!(homes.iter().all(|h| h
            .config
            .ends_with("LocalCache/Roaming/Claude/claude_desktop_config.json")));
        // Every package Claude may read gets Jotly; the folder is made if needed.
        let targets = claude_targets(&homes);
        assert_eq!(targets.len(), 2);
        let exe =
            PathBuf::from(r"C:\Users\a\AppData\Local\Jotly by NexaSecureAI\jotly-desktop.exe");
        for t in &targets {
            add_to_claude_config(t, &exe).unwrap();
            assert!(claude_config_has(t, &exe));
        }

        // Nothing installed yet: the usual file only.
        let none = vec![ClaudeHome {
            config: pk.join("a.json"),
            logs: pk.join("l"),
            in_use: false,
        }];
        assert_eq!(claude_targets(&none), vec![pk.join("a.json")]);
    }

    #[test]
    fn claude_settings_are_merged_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Claude").join("claude_desktop_config.json");
        let exe = PathBuf::from("/Applications/Jotly.app/Contents/MacOS/jotly-desktop");

        // New file.
        add_to_claude_config(&path, &exe).unwrap();
        assert!(claude_config_has(&path, &exe));

        // Existing settings and other servers are kept.
        std::fs::write(
            &path,
            r#"{"globalShortcut":"Cmd+K","mcpServers":{"other":{"command":"x"}}}"#,
        )
        .unwrap();
        add_to_claude_config(&path, &exe).unwrap();
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["globalShortcut"], "Cmd+K");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["jotly"]["args"][0], "--mcp");
        assert!(dir
            .path()
            .join("Claude/claude_desktop_config.json.jotly-backup")
            .exists());

        // Broken JSON is left alone.
        std::fs::write(&path, "{oops").unwrap();
        assert!(add_to_claude_config(&path, &exe).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{oops");
    }

    #[test]
    fn web_pages_cannot_use_the_local_routes() {
        assert!(crate::clipper::local_origin_allowed(None));
        assert!(crate::clipper::local_origin_allowed(Some(
            "chrome-extension://x"
        )));
        assert!(!crate::clipper::local_origin_allowed(Some(
            "https://evil.example"
        )));
        assert!(!crate::clipper::local_origin_allowed(Some("null")));
    }

    #[test]
    fn reads_chunked_answers() {
        let r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n3\r\n:1}\r\n0\r\n\r\n";
        let (s, v) = parse_http_response(r).unwrap();
        assert_eq!(s, 200);
        assert_eq!(v["a"], 1);
    }
}
