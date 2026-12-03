use crate::snapshot::{is_not_found, UsageSnapshot, MISSING_MESSAGE};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

/// Minimal stdio JSON-RPC 2.0 handler for the single MCP `usage` tool.
pub struct McpServer<L, N> {
    version: String,
    load: L,
    now: N,
}

impl<L, N> McpServer<L, N>
where
    L: FnMut() -> io::Result<Vec<u8>>,
    N: FnMut() -> i64,
{
    pub fn new(version: impl Into<String>, load: L, now: N) -> Self {
        Self {
            version: version.into(),
            load,
            now,
        }
    }

    /// Processes one newline-delimited JSON-RPC message; returns `None` for blank lines and notifications.
    pub fn reply(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => return Some(encode_error(Value::Null, -32700, "Parse error")),
        };
        let Some(obj) = parsed.as_object() else {
            return Some(encode_error(Value::Null, -32600, "Invalid Request"));
        };
        let id = obj.get("id")?.clone();
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return Some(encode_error(id, -32600, "Invalid Request"));
        };
        match method {
            "initialize" => Some(encode_result(
                id,
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "aiusage", "version": self.version },
                }),
            )),
            "tools/list" => Some(encode_result(
                id,
                json!({
                    "tools": [{
                        "name": "usage",
                        "description": "Remaining quota per AI provider, most headroom first. Use it to choose where to route work.",
                        "inputSchema": { "type": "object", "properties": {} },
                    }],
                }),
            )),
            "tools/call" => {
                let name = obj
                    .get("params")
                    .and_then(|p| p.get("name"))
                    .and_then(Value::as_str);
                if name != Some("usage") {
                    return Some(encode_error(id, -32602, "Unknown tool"));
                }
                Some(self.call_usage(id))
            }
            _ => Some(encode_error(id, -32601, "Method not found")),
        }
    }

    fn call_usage(&mut self, id: Value) -> String {
        let data = match (self.load)() {
            Ok(d) => d,
            Err(e) => {
                let text = if is_not_found(&e) {
                    MISSING_MESSAGE.to_string()
                } else {
                    e.to_string()
                };
                return encode_result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": true,
                    }),
                );
            }
        };
        let snapshot = match UsageSnapshot::decode(&data) {
            Ok(s) => s,
            Err(e) => {
                return encode_result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": e }],
                        "isError": true,
                    }),
                );
            }
        };
        let text = snapshot.view((self.now)()).to_string();
        encode_result(
            id,
            json!({
                "content": [{ "type": "text", "text": text }],
            }),
        )
    }
}

/// Runs the newline-delimited JSON-RPC loop over `reader` and `writer` until EOF.
pub fn serve<R, W, L, N>(
    mut reader: R,
    mut writer: W,
    version: &str,
    load: L,
    now: N,
) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    L: FnMut() -> io::Result<Vec<u8>>,
    N: FnMut() -> i64,
{
    let mut server = McpServer::new(version, load, now);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if let Some(response) = server.reply(&line) {
            writeln!(writer, "{response}")?;
            writer.flush()?;
        }
    }
    Ok(())
}

fn encode_result(id: Value, result: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

fn encode_error(id: Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
    .to_string()
}
