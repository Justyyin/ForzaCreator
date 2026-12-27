//! Talks to the command line programs of Claude, Codex and Gemini that the user has installed. They use their own
//! sign-in; this app neither asks for nor stores keys.

use crate::system;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc::{Receiver, Sender, channel},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, Default)]
pub enum Provider {
    #[default]
    Claude,
    Codex,
    Gemini,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Gemini];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
        }
    }
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
        }
    }
    /// Commands for the terminal: installing and signing in
    pub fn setup(self) -> [&'static str; 2] {
        match self {
            Self::Claude if cfg!(windows) => ["irm https://claude.ai/install.ps1 | iex", "claude auth login"],
            Self::Claude => ["curl -fsSL https://claude.ai/install.sh | bash", "claude auth login"],
            Self::Codex => ["npm install -g @openai/codex", "codex login"],
            Self::Gemini => ["npm install -g @google/gemini-cli", "gemini"],
        }
    }
    pub fn company(self) -> &'static str {
        match self {
            Self::Claude => "Anthropic",
            Self::Codex => "OpenAI",
            Self::Gemini => "Google",
        }
    }
}

/// Places where such programs are installed. Apps started from the desktop do not know the PATH of the terminal.
fn folders() -> Vec<PathBuf> {
    let home = system::home();
    let mut all: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let own = [".local/bin", ".npm-global/bin", ".volta/bin", ".bun/bin", ".cargo/bin", ".asdf/shims", ".local/share/mise/shims"];
    all.extend(own.map(|p| home.join(p)));
    if cfg!(windows) {
        all.extend(["AppData/Roaming/npm", "AppData/Local/pnpm", "scoop/shims"].map(|p| home.join(p)));
    }
    all.extend(["/opt/homebrew/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin", "/opt/local/bin", "/usr/bin", "/bin", "/snap/bin"].map(PathBuf::from));
    let mut nodes: Vec<PathBuf> = std::fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
    nodes.sort();
    all.extend(nodes.into_iter().rev());
    let mut seen = std::collections::HashSet::new();
    all.retain(|p| p.is_absolute() && seen.insert(p.clone()));
    all
}

pub fn find(provider: Provider) -> Option<PathBuf> {
    // On Windows npm puts a script for other systems beside the one that can be started.
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    folders().into_iter().flat_map(|f| endings.iter().map(move |e| f.join(format!("{}{e}", provider.program())))).find(|p| p.is_file())
}

/// What a program reports while it works
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Number of the conversation, to go on with it later
    Session(String),
    /// Text of the answer. `true` if it continues the text before it directly
    Text(String, bool),
    /// Something it does, in a few words
    Action(String),
    /// A file it changes
    File(PathBuf),
    /// The answer once more, for programs that sent no text before
    Whole(String),
    Failed(String),
    /// The program has ended
    End,
}

pub struct Request<'a> {
    pub provider: Provider,
    pub program: &'a Path,
    pub folder: &'a Path,
    pub model: &'a str,
    pub session: Option<&'a str>,
    /// It may change files in the folder
    pub write: bool,
    pub text: &'a str,
}

/// The arguments. The text itself is sent through the input, where other programs cannot see it.
fn arguments(r: &Request) -> Vec<String> {
    let mut out: Vec<&str> = Vec::new();
    let folder = r.folder.to_string_lossy();
    match r.provider {
        Provider::Claude => {
            out.extend(["-p", "--output-format", "stream-json", "--verbose"]);
            if r.write {
                out.extend(["--permission-mode", "acceptEdits"]);
            } else {
                out.extend(["--permission-mode", "default", "--disallowedTools", "Edit,Write,NotebookEdit,Bash"]);
            }
            if !r.model.is_empty() {
                out.extend(["--model", r.model]);
            }
            if let Some(session) = r.session {
                out.extend(["--resume", session]);
            }
        }
        Provider::Codex => {
            out.extend(["exec", "--json", "--skip-git-repo-check", "--sandbox", if r.write { "workspace-write" } else { "read-only" }]);
            out.extend(["--cd", &folder]);
            if !r.model.is_empty() {
                out.extend(["--model", r.model]);
            }
            if let Some(session) = r.session {
                out.extend(["resume", session]);
            }
            out.push("-");
        }
        Provider::Gemini => {
            out.extend(["--output-format", "stream-json", "--approval-mode", if r.write { "auto_edit" } else { "plan" }]);
            if !r.model.is_empty() {
                out.extend(["--model", r.model]);
            }
            if let Some(session) = r.session {
                out.extend(["--resume", session]);
            }
        }
    }
    out.into_iter().map(str::to_owned).collect()
}

fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    if line.chars().count() > 120 { line.chars().take(119).chain(['…']).collect() } else { line.to_owned() }
}

/// Words for the use of a tool, and the file it changes
fn tool_use(name: &str, input: &Value, out: &mut Vec<Event>) {
    let field = |names: &[&str]| names.iter().find_map(|n| input[*n].as_str());
    let path = field(&["file_path", "path", "notebook_path", "absolute_path", "dir_path"]);
    let detail = field(&["command", "pattern", "query", "url", "description"]).or(path).unwrap_or_default();
    out.push(Event::Action(short(&format!("{name} {detail}"))));
    let changes = ["Edit", "MultiEdit", "Write", "NotebookEdit", "write_file", "replace"];
    if let Some(path) = path.filter(|_| changes.contains(&name)) {
        out.push(Event::File(path.into()));
    }
}

fn message(value: &Value) -> String {
    let text = value["message"].as_str().or_else(|| value.as_str());
    text.map_or_else(|| if value.is_null() { "The program reported an error".into() } else { value.to_string() }, str::to_owned)
}

/// Reads one line of the output. Unknown lines are left out, since the programs get new ones often.
pub fn parse(provider: Provider, line: &str) -> Vec<Event> {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
    let mut out = Vec::new();
    let kind = v["type"].as_str().unwrap_or_default();
    let text = |v: &Value| v.as_str().filter(|t| !t.is_empty()).map(str::to_owned);
    match provider {
        Provider::Claude => {
            // Helpers of the assistant have a conversation of their own.
            if !v["parent_tool_use_id"].is_null() {
                return out;
            }
            out.extend(text(&v["session_id"]).map(Event::Session));
            match kind {
                "assistant" => {
                    for part in v["message"]["content"].as_array().into_iter().flatten() {
                        match part["type"].as_str() {
                            Some("text") => out.extend(text(&part["text"]).map(|t| Event::Text(t, false))),
                            Some("tool_use") => tool_use(part["name"].as_str().unwrap_or_default(), &part["input"], &mut out),
                            _ => {}
                        }
                    }
                }
                "result" => {
                    let answer = text(&v["result"]);
                    if v["is_error"] == true {
                        out.push(Event::Failed(answer.unwrap_or_else(|| "Claude reported an error".into())));
                    } else {
                        out.extend(answer.map(Event::Whole));
                    }
                }
                _ => {}
            }
        }
        Provider::Codex => {
            let item = &v["item"];
            match (kind, item["type"].as_str().unwrap_or_default()) {
                ("thread.started", _) => out.extend(text(&v["thread_id"]).map(Event::Session)),
                ("item.completed", "agent_message") => out.extend(text(&item["text"]).map(|t| Event::Text(t, false))),
                ("item.started", "command_execution") => out.extend(text(&item["command"]).map(|c| Event::Action(short(&c)))),
                ("item.started", "web_search") => out.push(Event::Action("Web search".into())),
                ("item.completed", "file_change") if item["status"] != "failed" => {
                    for change in item["changes"].as_array().into_iter().flatten() {
                        if let Some(path) = text(&change["path"]) {
                            out.push(Event::Action(short(&format!("{} {path}", change["kind"].as_str().unwrap_or("change")))));
                            out.push(Event::File(path.into()));
                        }
                    }
                }
                ("turn.failed", _) => out.push(Event::Failed(message(&v["error"]))),
                ("error", _) => out.push(Event::Failed(message(&v))),
                _ => {}
            }
        }
        Provider::Gemini => match kind {
            "init" => out.extend(text(&v["session_id"]).map(Event::Session)),
            "message" if v["role"] == "assistant" => out.extend(text(&v["content"]).map(|t| Event::Text(t, v["delta"] == true))),
            "tool_use" => tool_use(v["tool_name"].as_str().unwrap_or("Tool"), &v["parameters"], &mut out),
            "result" if v["status"] == "error" => out.push(Event::Failed(message(&v["error"]))),
            "error" if v["severity"] != "warning" => out.push(Event::Failed(message(&v))),
            _ => {}
        },
    }
    out
}

/// A program at work. It ends when this is dropped.
pub struct Run {
    events: Receiver<Event>,
    group: u32,
    over: bool,
}

impl Run {
    /// `wake` is called for every event.
    pub fn start(request: &Request, wake: impl Fn() + Send + 'static) -> Result<Self, String> {
        if !request.folder.is_dir() {
            return Err("The working folder does not exist.".into());
        }
        let mut command = system::command(request.program);
        command.args(arguments(request)).current_dir(request.folder);
        if let Ok(path) = std::env::join_paths(folders()) {
            command.env("PATH", path);
        }
        // A group of its own, so that Stop also ends what the program has started.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let name = request.provider.name();
        let mut child = command.spawn().map_err(|e| format!("{name} could not be started: {e}"))?;
        let (Some(mut input), Some(output), Some(errors)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            return Err(format!("{name} could not be started"));
        };
        let (group, provider, text) = (child.id(), request.provider, request.text.to_owned());
        std::thread::spawn(move || {
            let _ = input.write_all(text.as_bytes());
        });
        let complaints = std::thread::spawn(move || {
            let mut text = Vec::new();
            let _ = errors.take(1 << 20).read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        let (sender, events): (Sender<Event>, _) = channel();
        std::thread::spawn(move || {
            let send = |event| {
                let _ = sender.send(event);
                wake();
            };
            let (mut failed, mut plain) = (false, String::new());
            for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line);
                if !line.trim_start().starts_with('{') && plain.len() < 4000 {
                    plain += &format!("{line}\n");
                }
                for event in parse(provider, &line) {
                    failed |= matches!(event, Event::Failed(_));
                    send(event);
                }
            }
            let good = child.wait().is_ok_and(|s| s.success());
            if !good && !failed {
                let mut text = complaints.join().unwrap_or_default().trim().to_owned();
                if text.is_empty() {
                    text = plain.trim().to_owned();
                }
                let from = text.char_indices().rev().nth(1500).map_or(0, |c| c.0);
                let text = if text.is_empty() { format!("{} ended without an answer.", provider.name()) } else { text[from..].to_owned() };
                send(Event::Failed(text));
            }
            send(Event::End);
        });
        Ok(Self { events, group, over: false })
    }

    pub fn next(&mut self) -> Option<Event> {
        let event = self.events.try_recv().ok();
        self.over |= event == Some(Event::End);
        event
    }

    pub fn stop(&self) {
        if !self.over {
            let mut command = if cfg!(windows) {
                let mut c = system::command(system::tool("taskkill"));
                c.args(["/T", "/F", "/PID", &self.group.to_string()]);
                c
            } else {
                let mut c = system::command("/bin/kill");
                c.args(["-TERM", "--", &format!("-{}", self.group)]);
                c
            };
            let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::{os::unix::fs::PermissionsExt, time::{Duration, Instant}};

    #[test]
    fn answers_of_all_programs_are_read() {
        let read = |p, lines: &[&str]| lines.iter().flat_map(|l| parse(p, l)).collect::<Vec<_>>();
        let (session, text) = (|s: &str| Event::Session(s.into()), |t: &str| Event::Text(t.into(), false));
        let claude = read(Provider::Claude, &[
            r#"{"type":"system","subtype":"init","session_id":"a"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hi"},{"type":"tool_use","name":"Edit","input":{"file_path":"/m/a.xml"}}]}}"#,
            r#"{"type":"assistant","parent_tool_use_id":"x","message":{"content":[{"type":"text","text":"hidden"}]}}"#,
            r#"{"type":"result","is_error":false,"result":"Hi"}"#,
            "not json",
        ]);
        assert_eq!(claude, [session("a"), text("Hi"), Event::Action("Edit /m/a.xml".into()), Event::File("/m/a.xml".into()), Event::Whole("Hi".into())]);
        let codex = read(Provider::Codex, &[
            r#"{"type":"thread.started","thread_id":"b"}"#,
            r#"{"type":"item.started","item":{"type":"command_execution","command":"ls"}}"#,
            r#"{"type":"item.completed","item":{"type":"file_change","status":"completed","changes":[{"path":"b.txt","kind":"add"}]}}"#,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Done"}}"#,
            r#"{"type":"turn.failed","error":{"message":"limit"}}"#,
        ]);
        let expected = [session("b"), Event::Action("ls".into()), Event::Action("add b.txt".into()), Event::File("b.txt".into()), text("Done"), Event::Failed("limit".into())];
        assert_eq!(codex, expected);
        let gemini = read(Provider::Gemini, &[
            r#"{"type":"init","session_id":"c"}"#,
            r#"{"type":"message","role":"user","content":"x"}"#,
            r#"{"type":"message","role":"assistant","content":"Yes","delta":true}"#,
            r#"{"type":"result","status":"success"}"#,
        ]);
        assert_eq!(gemini, [session("c"), Event::Text("Yes".into(), true)]);
    }

    #[cfg(unix)]
    /// A small script takes the place of the program.
    fn script(name: &str, text: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("fc-assistant-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("program");
        std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }
    #[cfg(unix)]
    fn all(run: &mut Run) -> Vec<Event> {
        let (start, mut out) = (Instant::now(), Vec::new());
        while out.last() != Some(&Event::End) {
            assert!(start.elapsed() < Duration::from_secs(90), "{out:?}");
            match run.next() {
                Some(event) => out.push(event),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        out
    }

    #[cfg(unix)]
    #[test]
    fn programs_are_started_and_stopped() {
        let request = |program, write| Request { provider: Provider::Claude, program, folder: Path::new("/"), model: "", session: Some("s1"), write, text: "Hello" };
        let echo = script("echo", r#"t=$(cat); echo "{\"type\":\"result\",\"result\":\"$t $*\"}""#);
        let events = all(&mut Run::start(&request(&echo, false), || {}).unwrap());
        let Event::Whole(text) = &events[0] else { panic!("{events:?}") };
        assert!(text.starts_with("Hello -p") && text.ends_with("--resume s1") && text.contains("--disallowedTools Edit"), "{text}");
        let broken = script("broken", "echo 'Please sign in' >&2; exit 1");
        assert_eq!(all(&mut Run::start(&request(&broken, true), || {}).unwrap()), [Event::Failed("Please sign in".into()), Event::End]);
        let slow = script("slow", "sleep 60 & wait");
        let mut run = Run::start(&request(&slow, true), || {}).unwrap();
        run.stop();
        assert_eq!(all(&mut run).last(), Some(&Event::End));
        for path in [echo, broken, slow] {
            std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
        }
    }
}
