use opencode_ai::{
    Client, Message, Request, ToolDefinition, ToolResultPart, ToolResultValue,
    providers::openai_compatible::OpenAiCompatible,
};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    process::{Command, Stdio},
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn line(prompt: &str) -> io::Result<String> {
    eprint!("{prompt}");
    io::stderr().flush()?;
    let mut s = String::new();
    io::stdin().read_line(&mut s)?;
    Ok(s.trim().to_owned())
}

fn tools() -> Vec<ToolDefinition> {
    [("read","Read a UTF-8 file",vec!["path"]),("write","Replace or create a UTF-8 file",vec!["path","content"]),("shell","Run a shell command in the working directory",vec!["command"])]
    .into_iter().map(|(name,desc,fields)|{
        let mut props=json!({});
        for k in &fields {props[*k]=json!({"type":"string"});}
        ToolDefinition::new(name,desc,json!({"type":"object","properties":props,"required":fields,"additionalProperties":false}))
    }).collect()
}

fn execute(name: &str, args: &Value) -> Result<String> {
    if !io::stdin().is_terminal() || line(&format!("\n{name:?} {args}\nAllow once? [y/N] "))? != "y"
    {
        return Err("Permission denied".into());
    }
    approved(name, args)
}

fn approved(name: &str, args: &Value) -> Result<String> {
    let field = |k: &str| args[k].as_str().ok_or("Missing string argument");
    match name {
        "read" => Ok(fs::read_to_string(field("path")?)?),
        "write" => {
            fs::write(field("path")?, field("content")?)?;
            Ok("Saved".into())
        }
        "shell" => {
            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("powershell.exe");
                c.args(["-NoProfile", "-NonInteractive", "-Command"]);
                c
            } else {
                let mut c = Command::new("sh");
                c.arg("-c");
                c
            };
            let out = cmd
                .arg(field("command")?)
                .env_remove("OPENAI_API_KEY")
                .env_remove("OPENCODE_API_KEY")
                .stdin(Stdio::null())
                .output()?;
            Ok(format!(
                "{}\n{}\n{}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ))
        }
        _ => Err("Unknown tool".into()),
    }
}

#[test]
fn approved_tools() -> Result<()> {
    let dir = env::temp_dir().join(format!("opencode-tools-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let path = dir.join("example.txt");
    approved("write", &json!({"path":path,"content":"hello λ"}))?;
    assert_eq!(approved("read", &json!({"path":path}))?, "hello λ");
    fs::remove_file(path)?;
    fs::remove_dir(dir)?;
    let command = if cfg!(windows) {
        "Write-Output 'shell-ok'"
    } else {
        "echo shell-ok"
    };
    assert!(approved("shell", &json!({"command":command}))?.contains("shell-ok"));
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let mut model = env::var("OPENCODE_MODEL").unwrap_or_else(|_| "gpt-4.1-mini".into());
    let mut once = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "opencode [-m MODEL] [run PROMPT]\nSet OPENAI_API_KEY or OPENCODE_BASE_URL and optional OPENCODE_API_KEY.\nInteractive commands: /new, /exit"
                );
                return Ok(());
            }
            "--version" | "-V" => {
                println!("opencode rust {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-m" | "--model" => model = args.next().ok_or("Expected model")?,
            "run" => {
                let s = args.collect::<Vec<_>>().join(" ");
                if s.trim().is_empty() {
                    return Err("Expected prompt".into());
                }
                once = Some(s);
                break;
            }
            _ => return Err(format!("Unknown argument {arg}. See --help").into()),
        }
    }
    let provider = if let Ok(url) = env::var("OPENCODE_BASE_URL") {
        let p = OpenAiCompatible::with_id("custom", url.trim_end_matches('/'));
        match env::var("OPENCODE_API_KEY") {
            Ok(key) => p.api_key(key),
            Err(_) => p.no_auth(),
        }
    } else {
        OpenAiCompatible::with_id("openai", "https://api.openai.com/v1").api_key(
            env::var("OPENAI_API_KEY").map_err(|_| "Set OPENAI_API_KEY or OPENCODE_BASE_URL")?,
        )
    };
    let client = Client::default_http();
    let system = format!(
        "You are OpenCode, a coding agent. Working directory: {:?}. Shell: {}. Ask before destructive actions. Respect denied permissions. Verify changes and report actual results.",
        env::current_dir()?,
        if cfg!(windows) {
            "Windows PowerShell"
        } else {
            "sh"
        }
    );
    let mut history = Vec::new();
    loop {
        let prompt = match &once {
            Some(s) => s.clone(),
            None => match line("opencode> ")?.as_str() {
                "" | "/exit" => break,
                "/new" => {
                    history.clear();
                    continue;
                }
                s => s.to_owned(),
            },
        };
        history.push(Message::user(prompt));
        for step in 0..24 {
            let req = Request::messages(provider.model(&model), history.clone())
                .system(&system)
                .tools(tools());
            let reply = tokio::time::timeout(Duration::from_secs(180), client.generate(req))
                .await??
                .message;
            let text = reply.text();
            if !text.is_empty() {
                println!("{text}")
            }
            history.push(Message::assistant(reply.clone()));
            let calls = reply.tool_calls();
            if calls.is_empty() {
                if text.is_empty() {
                    return Err("Empty model response".into());
                }
                break;
            }
            if step == 23 {
                return Err("Tool step limit reached".into());
            }
            for call in calls {
                let result = match execute(&call.name, &call.input) {
                    Ok(mut s) => {
                        if s.len() > 64000 {
                            s.truncate(s.floor_char_boundary(64000));
                            s.push_str("\n[truncated]")
                        }
                        json!({"output":s})
                    }
                    Err(e) => json!({"error":e.to_string()}),
                };
                history.push(Message::tool(ToolResultPart::new(
                    &call.id,
                    &call.name,
                    ToolResultValue::json(result),
                )));
            }
        }
        if once.is_some() {
            break;
        }
    }
    Ok(())
}
