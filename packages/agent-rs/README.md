# OpenCode standalone Rust CLI

This fork runs a command-line agent directly on the repository's Rust opencode-ai SDK. It needs no Bun process or OpenCode server. The upstream TUI, desktop app, plugin system, persistent sessions and configuration are separate and remain unchanged.

From the repository root with stable Rust and a native linker installed, run these commands in PowerShell.

```powershell
cargo build --locked --manifest-path packages/agent-rs/Cargo.toml
$agent = (Resolve-Path packages/agent-rs/target/debug/opencode.exe).Path
$env:OPENAI_API_KEY = Read-Host -MaskInput "OpenAI key"
& $agent run "Explain the project layout"
& $agent
```

PowerShell 7 supports the masked prompt. The default model is gpt-4.1-mini. Override with OPENCODE_MODEL or pass -m MODEL before run. For another Chat Completions provider, set OPENCODE_BASE_URL to its API root including /v1 and optionally OPENCODE_API_KEY. The endpoint must support streaming and function calls. Custom endpoints do not inherit OPENAI_API_KEY.

Start the executable in the directory you want to work on. Enter one prompt per line, /new to clear memory, or /exit to quit. Each turn allows up to 24 model requests. Each file read, whole-file write or shell command requires y in a terminal. With redirected input all tools are denied. Approved operations have your account's access, including outside the working directory. Tool results go to the provider, limited to 64 KB each. Commands run synchronously without a timeout.

## Verification

```powershell
cargo test --locked --manifest-path packages/agent-rs/Cargo.toml
python packages/agent-rs/smoke.py
```

The Python test uses the debug binary built above and a temporary loopback server. It needs no credentials.
