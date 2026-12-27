//! Talks to the real program as an AI assistant does: `DriveScope.exe --mcp`, one JSON message a line.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Assistant {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    id: u64,
}
impl Assistant {
    fn new() -> Assistant {
        let mut child = Command::new(env!("CARGO_BIN_EXE_DriveScope")).arg("--mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (to, from) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()));
        Assistant { child, to, from, id: 0 }
    }
    fn say(&mut self, m: Value) {
        writeln!(self.to.as_mut().unwrap(), "{m}").unwrap();
    }
    fn hear(&mut self) -> Value {
        let mut line = String::new();
        self.from.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.say(json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}));
        loop {
            let m = self.hear();
            if m["id"] == self.id {
                return m;
            }
            assert!(m.get("id").is_none(), "{m}");
        }
    }
    fn call(&mut self, tool: &str, args: Value) -> Result<Value, String> {
        let r = self.ask("tools/call", json!({"name": tool, "arguments": args}))["result"].take();
        let text = r["content"][0]["text"].as_str().unwrap().to_owned();
        if r["isError"] == true { Err(text) } else { Ok(serde_json::from_str(&text).unwrap()) }
    }
    fn end(mut self) {
        self.to = None;
        assert!(self.child.wait().unwrap().success());
    }
}
impl Drop for Assistant {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

struct Place(PathBuf);
impl Place {
    fn new(name: &str) -> Place {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Place(dir)
    }
    fn file(&self, at: &str, size: u64) {
        let p = self.0.join(at);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::File::create(p).unwrap().set_len(size).unwrap();
    }
    fn at(&self, p: &str) -> String {
        self.0.join(p).to_str().unwrap().trim_end_matches('\\').to_owned()
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
const MB: u64 = 1 << 20;

#[test]
fn an_assistant_can_find_out_what_fills_a_folder() {
    let p = Place::new("report");
    p.file("films\\holiday.mkv", 300 * MB);
    p.file("films\\notes.txt", 10);
    p.file("shop\\node_modules\\lib\\a.js", 40 * MB);
    p.file("shop\\src\\small.txt", 2 * MB);
    p.file("Windows\\not the real one.bin", 3 * MB);
    let mut a = Assistant::new();

    let hello = a.ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    assert!(hello["result"]["instructions"].as_str().unwrap().contains("Never delete"));
    a.say(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let tools = a.ask("tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 6);

    assert!(a.call("folder", json!({"path": p.at("")})).unwrap_err().contains("Call scan"));
    let s = a.call("scan", json!({"path": p.at("")})).unwrap();
    assert_eq!((&s["status"], &s["found"]["files"], &s["found"]["bytes"]), (&json!("finished"), &json!(5), &json!(345 * MB + 10)));
    assert_eq!(s["largestFolders"][0]["path"], p.at("films"));
    assert_eq!(s["explained"][0]["id"], "node-modules");
    assert_eq!(s["largestFiles"][0]["path"], p.at("films\\holiday.mkv"));
    assert_eq!(a.call("scan", json!({"path": p.at("").to_lowercase()})).unwrap()["scannedAt"], s["scannedAt"], "a finished scan is kept");

    let known = a.call("explained", json!({})).unwrap();
    assert_eq!((&known["found"][0]["advice"], &known["found"][0]["bytes"], &known["found"][0]["largestPlaces"][0]["path"]), (&json!("Safe to clear"), &json!(40 * MB), &json!(p.at("shop\\node_modules"))));
    assert!(known["found"][0]["steps"][0]["text"].is_string());
    let shop = a.call("folder", json!({"path": p.at("shop")})).unwrap();
    assert_eq!((&shop["contents"][0]["path"], &shop["contents"][0]["explained"]), (&json!(p.at("shop\\node_modules")), &json!("JavaScript project packages")));
    let inside = a.call("folder", json!({"path": p.at("shop\\node_modules\\lib")})).unwrap();
    assert_eq!(inside["advice"], "Safe to clear", "what is inside a known place is known too");
    let films = a.call("folder", json!({"path": p.at("films"), "every_file": true, "limit": 1})).unwrap();
    assert_eq!((&films["total"], &films["nextOffset"], &films["contents"][0]["bytes"]), (&json!(2), &json!(1), &json!(300 * MB)));
    assert!(a.call("folder", json!({"path": "C:\\Windows"})).unwrap_err().contains("not in the latest scan"));

    let large = a.call("large_files", json!({"under": p.at("films")})).unwrap();
    assert_eq!((&large["total"], &large["files"][0]["path"]), (&json!(1), &json!(p.at("films\\holiday.mkv"))));
    assert_eq!(a.call("large_files", json!({"older_than_months": 6})).unwrap()["total"], 0);
    assert!(Path::new(&p.at("films\\holiday.mkv")).exists());
    a.end();
}

#[test]
fn drives_and_applications_need_no_scan() {
    let mut a = Assistant::new();
    let d = a.call("list_drives", json!({})).unwrap();
    assert!(d["drives"].as_array().unwrap().iter().any(|d| d["path"] == "C:\\"));
    let apps = a.call("applications", json!({"sort": "last_opened", "limit": 5})).unwrap();
    assert!(apps["total"].is_u64() && apps["applications"].as_array().unwrap().len() <= 5);
    a.end();
}

#[test]
fn odd_requests_are_answered_and_do_no_harm() {
    let mut a = Assistant::new();
    // Programs made with .NET can begin with a byte order mark.
    a.to.as_mut().unwrap().write_all(b"\xEF\xBB\xBF").unwrap();
    assert_eq!(a.ask("ping", json!({}))["result"], json!({}));
    for path in ["Games", "\\\\server\\share", "C:\\no such folder here", env!("CARGO_BIN_EXE_DriveScope")] {
        assert!(a.call("scan", json!({"path": path})).is_err(), "{path}");
    }
    assert!(a.call("scan", json!({"path": "C:\\Windows", "mode": "delete"})).is_err());
    assert_eq!(a.ask("tools/call", json!({"name": "delete_file"}))["error"]["code"], -32602);
    assert_eq!(a.ask("resources/list", json!({}))["error"]["code"], -32601);
    writeln!(a.to.as_mut().unwrap(), "not json").unwrap();
    assert_eq!(a.hear()["error"]["code"], -32700);
    assert_eq!(a.ask("ping", json!({}))["result"], json!({}));
    a.end();
}

#[test]
fn a_scan_can_be_called_off() {
    let mut a = Assistant::new();
    a.say(json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "scan", "arguments": {"path": "C:\\Windows"}, "_meta": {"progressToken": "p"}}}));
    // Told until the scan has begun and stopped: the list of applications comes first.
    let answer = loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        a.say(json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 7}}));
        a.say(json!({"jsonrpc": "2.0", "id": 8, "method": "ping"}));
        let m = a.hear();
        if m["id"] == 7 {
            break m;
        }
    };
    let s: Value = serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(s["status"], "stopped");
    assert!(s["notes"][0].as_str().unwrap().contains("stopped"));
    a.end();
}
