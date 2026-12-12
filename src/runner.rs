use std::io::{self, Write};
use std::process::{Command as StdCommand, Stdio};

use crossterm::cursor;
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command as TokioCommand;
use tokio::sync::mpsc;

use crate::config::{CommandItem, ItemKind};

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Bytes(Vec<u8>),
    Finished { exit_code: Option<i32> },
    Error(String),
}

pub fn build_fish_payload(item: &CommandItem) -> Result<String, String> {
    match item.kind {
        ItemKind::Alias | ItemKind::Script => Ok(item.code.clone()),
        ItemKind::Function => {
            let fn_name = extract_fish_function_name(&item.code)
                .ok_or_else(|| "Could not determine fish function name.".to_string())?;
            Ok(format!("{}\n{}\n", item.code.trim_end(), fn_name))
        }
    }
}

fn extract_fish_function_name(code: &str) -> Option<String> {
    for line in code.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let rest = trimmed.strip_prefix("function ")?;
        let name = rest.split_whitespace().next()?;
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

pub fn spawn_capture(item: CommandItem, tx: mpsc::UnboundedSender<RunnerEvent>) {
    tokio::spawn(async move {
        let payload = match build_fish_payload(&item) {
            Ok(p) => p,
            Err(err) => {
                let _ = tx.send(RunnerEvent::Error(err));
                let _ = tx.send(RunnerEvent::Finished { exit_code: None });
                return;
            }
        };

        let mut child = match TokioCommand::new("fish")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(RunnerEvent::Error(format!("Failed to start fish: {e}")));
                let _ = tx.send(RunnerEvent::Finished { exit_code: None });
                return;
            }
        };

        if let Some(mut stdin) = child.stdin.take() {
            if let Err(e) = stdin.write_all(payload.as_bytes()).await {
                let _ = tx.send(RunnerEvent::Error(format!("Failed to write to fish stdin: {e}")));
            }
            let _ = stdin.shutdown().await;
        }

        let stdout_task = child.stdout.take().map(|mut out| {
            let tx_out = tx.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                while let Ok(n) = out.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let _ = tx_out.send(RunnerEvent::Bytes(buf[..n].to_vec()));
                }
            })
        });

        let stderr_task = child.stderr.take().map(|mut err| {
            let tx_err = tx.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                while let Ok(n) = err.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let _ = tx_err.send(RunnerEvent::Bytes(buf[..n].to_vec()));
                }
            })
        });

        if let Some(t) = stdout_task {
            let _ = t.await;
        }
        if let Some(t) = stderr_task {
            let _ = t.await;
        }

        match child.wait().await {
            Ok(status) => {
                let _ = tx.send(RunnerEvent::Finished {
                    exit_code: status.code(),
                });
            }
            Err(e) => {
                let _ = tx.send(RunnerEvent::Error(format!("Failed to wait for process: {e}")));
                let _ = tx.send(RunnerEvent::Finished { exit_code: None });
            }
        }
    });
}

pub fn run_interactive(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    item: &CommandItem,
) -> Result<Option<i32>, String> {
    let payload = build_fish_payload(item)?;

    disable_raw_mode().map_err(|e| format!("Failed to disable raw mode: {e}"))?;
    execute!(io::stdout(), LeaveAlternateScreen, cursor::Show)
        .map_err(|e| format!("Failed to leave alternate screen: {e}"))?;

    let status_res = StdCommand::new("fish")
        .arg("-c")
        .arg(&payload)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();

    print!("\nPress Enter to return to Finix...");
    let _ = io::stdout().flush();
    let mut dummy = String::new();
    let _ = io::stdin().read_line(&mut dummy);

    enable_raw_mode().map_err(|e| format!("Failed to enable raw mode: {e}"))?;
    execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)
        .map_err(|e| format!("Failed to enter alternate screen: {e}"))?;
    terminal
        .clear()
        .map_err(|e| format!("Failed to clear terminal: {e}"))?;

    match status_res {
        Ok(status) => Ok(status.code()),
        Err(e) => Err(format!("Failed to run interactive fish command: {e}")),
    }
}