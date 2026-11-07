//! "Explain this line" and "the scene so far", from the Claude Code install on
//! this PC: `claude -p --output-format json`, run with no tools, so it uses
//! the user's own Claude Code login and only answers.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(180);

const SYSTEM: &str = "You help someone read a book in a language they are learning. \
Answer only from the text you are given. Never reveal or guess anything that happens after it. \
Write plain text in short paragraphs, with no headings, tables or Markdown.";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub available: bool,
    pub version: String,
    pub detail: String,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ExplainRequest {
    /// "line" (grammar and meaning of one line), "scene" (what has happened so
    /// far), "recap" (where you left off, after a while away) or "vn".
    pub kind: String,
    /// The line to explain.
    #[serde(default)]
    pub line: String,
    /// The text read before it (for "scene", everything read so far in the
    /// chapter; for "recap", the text before your place, chapters back).
    #[serde(default)]
    pub context: String,
    /// "recap": how many days since the book was last opened.
    #[serde(default)]
    pub away_days: u32,
    pub title: String,
    /// The book's language: ja, en…
    #[serde(default)]
    pub language: String,
    /// The language to answer in: en or ja.
    #[serde(default)]
    pub answer_in: String,
}

/// The claude executable: on PATH, or where the native installer puts it.
fn find() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd", "claude.bat"] } else { &["claude"] };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        dirs.push(PathBuf::from(&home).join(".local").join("bin"));
        dirs.push(PathBuf::from(&home).join(".claude").join("local"));
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
    }
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// The command for `exe`. An npm install's claude.cmd needs no `cmd /C`:
/// Rust (1.77.2 on) runs .cmd and .bat files through cmd.exe itself, quoting
/// the arguments safely, spaces in the profile path included. A hand-built
/// `cmd /C "C:\Users\Jo Smith\…\claude.cmd" … "…"` loses its outer quotes.
/// Arguments with a line break can't be passed to a .cmd, so SYSTEM is one line.
fn command(exe: &PathBuf) -> Command {
    let mut cmd = Command::new(exe);
    hide_console(&mut cmd);
    cmd
}

/// Keeps a console window from flashing up when a Windows GUI app runs a command.
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command;
}

/// Runs a command, feeding it `input`, and gives up after `timeout`.
fn run(mut cmd: Command, input: &str, timeout: Duration) -> Result<std::process::Output> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().context("couldn't start Claude Code")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
    }
    let id = child.id();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(timeout) {
        Ok(output) => Ok(output?),
        Err(_) => {
            kill(id);
            Err(anyhow!("Claude Code didn't answer within {} seconds", timeout.as_secs()))
        }
    }
}

fn kill(pid: u32) {
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]);
        c
    } else {
        let mut c = Command::new("kill");
        c.arg(pid.to_string());
        c
    };
    hide_console(&mut cmd);
    let _ = cmd.output();
}

pub fn status() -> Status {
    let Some(exe) = find() else {
        return Status {
            available: false,
            version: String::new(),
            detail: "Claude Code isn't installed on this PC (no claude command was found).".into(),
        };
    };
    let mut cmd = command(&exe);
    cmd.arg("--version");
    match run(cmd, "", Duration::from_secs(20)) {
        Ok(out) if out.status.success() => Status {
            available: true,
            version: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            detail: exe.display().to_string(),
        },
        Ok(out) => Status {
            available: false,
            version: String::new(),
            detail: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        },
        Err(e) => Status { available: false, version: String::new(), detail: format!("{e:#}") },
    }
}

/// The prompt for a request. Only text the reader has already read goes in.
pub fn prompt(req: &ExplainRequest) -> String {
    let answer_in = if req.answer_in == "ja" { "Japanese" } else { "English" };
    let book_language = match req.language.as_str() {
        "ja" => "Japanese",
        "zh" => "Chinese",
        "ko" => "Korean",
        "en" | "" => "the book's language",
        other => other,
    };
    // Keep the context to the most recent part if it is very long.
    let context: String = {
        let chars: Vec<char> = req.context.chars().collect();
        let start = chars.len().saturating_sub(12_000);
        chars[start..].iter().collect()
    };
    if req.kind == "vn" {
        return format!(
            "I'm reading 『{title}』, a book in {book_language}, one sentence at a time. Everything I have read of this chapter so far:\n\n\
             <read>\n{context}\n</read>\n\n\
             The sentence on screen now is:\n\n<line>{line}</line>\n\n\
             Reply with only a JSON object, no other text: \
             {{\"points\": [{{\"term\": \"…\", \"text\": \"…\"}}], \"scene\": \"…\"}}. \
             \"points\": two or three notes on this sentence for a learner (a word with its reading in brackets, a grammar point or a set phrase as \"term\"; \
             a short explanation in {answer_in} as \"text\"). \
             \"scene\": one sentence in {answer_in} on what has happened in the scene so far. Use only the text above.",
            title = req.title,
            line = req.line
        );
    }
    if req.kind == "recap" {
        let away = match req.away_days {
            0 => "some time".to_string(),
            1 => "a day".to_string(),
            n => format!("{n} days"),
        };
        return format!(
            "I'm coming back to 『{title}』, a book in {book_language}, after {away} away. \
             Here is the text just before the place where I stopped:\n\n\
             <read>\n{context}\n</read>\n\n\
             Write me a short \"previously on\" recap in {answer_in}, so I can pick up where I left off: \
             who is in the scene, what has been happening, and the last thing that happened before I stopped. \
             Write names as the book writes them, so I recognise them on the page. \
             Start with the recap itself, with no title. \
             Use only the text above, and don't guess at what comes next. Keep it under 150 words.",
            title = req.title
        );
    }
    if req.kind == "scene" {
        format!(
            "Here is everything I have read so far of the current chapter of 『{title}』, a book in {book_language}:\n\n\
             <read>\n{context}\n</read>\n\n\
             Summarise the scene so far for me in {answer_in}: who is there, what has happened, and anything I might have missed. \
             Use only the text above, and don't guess at what comes next. Keep it under 200 words.",
            title = req.title
        )
    } else {
        format!(
            "I'm reading 『{title}』, a book in {book_language}. The text just before the line:\n\n\
             <before>\n{context}\n</before>\n\n\
             Explain this line for a learner, in {answer_in}:\n\n<line>{line}</line>\n\n\
             Give a natural translation first. Then explain the grammar and any words or expressions a learner might trip on, \
             with readings for kanji words. Keep it under 220 words.",
            title = req.title,
            line = req.line
        )
    }
}

#[derive(Deserialize)]
struct CliResult {
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: String,
}

pub fn explain(req: &ExplainRequest, model: Option<&str>) -> Result<String> {
    let exe = find().ok_or_else(|| anyhow!("Claude Code isn't installed on this PC (no claude command was found)."))?;
    let mut cmd = command(&exe);
    cmd.args(["-p", "--output-format", "json", "--tools", "", "--no-session-persistence", "--system-prompt", SYSTEM]);
    // A model name is one word; anything else (a stray line break) can't go to a .cmd.
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty() && !m.contains(char::is_whitespace)) {
        cmd.args(["--model", model]);
    }
    let out = run(cmd, &prompt(req), TIMEOUT)?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match serde_json::from_str::<CliResult>(stdout.trim()) {
        Ok(r) if !r.is_error && !r.result.trim().is_empty() => Ok(r.result.trim().to_string()),
        Ok(r) => Err(anyhow!("Claude Code: {}", if r.result.is_empty() { "no answer" } else { r.result.trim() })),
        Err(_) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let detail = if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() };
            Err(anyhow!("Claude Code didn't answer: {}", detail.chars().take(400).collect::<String>()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_use_only_what_was_read() {
        let req = ExplainRequest {
            kind: "line".into(),
            line: "吾輩は猫である。".into(),
            context: "〇".repeat(20_000),
            title: "吾輩は猫である".into(),
            language: "ja".into(),
            answer_in: "en".into(),
            away_days: 0,
        };
        let p = prompt(&req);
        assert!(p.contains("<line>吾輩は猫である。</line>") && p.contains("in English"));
        assert_eq!(p.chars().filter(|&c| c == '〇').count(), 12_000);
        let recap = prompt(&ExplainRequest { kind: "recap".into(), away_days: 9, line: String::new(), ..req.clone() });
        assert!(recap.contains("after 9 days away") && recap.contains("don't guess") && !recap.contains("<line>"));
        assert_eq!(recap.chars().filter(|&c| c == '〇').count(), 12_000);
        let scene = prompt(&ExplainRequest { kind: "scene".into(), answer_in: "ja".into(), ..req });
        assert!(scene.contains("don't guess") && scene.contains("in Japanese"));
    }
}
