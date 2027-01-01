use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn which(name: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(name);
    if direct.is_absolute() {
        return direct.is_file().then_some(direct);
    }
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for ext in ["exe", "cmd", "bat"] {
            let candidate = dir.join(format!("{name}.{ext}"));
            if candidate.symlink_metadata().is_ok() {
                return Some(candidate);
            }
        }
        if direct.extension().is_some() && dir.join(name).is_file() {
            return Some(dir.join(name));
        }
    }
    None
}

pub fn command(program: &str) -> Command {
    let resolved = which(program).unwrap_or_else(|| PathBuf::from(program));
    let mut cmd = Command::new(resolved);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null());
    cmd
}

pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub async fn run(program: &str, args: &[&str]) -> Result<Output> {
    let out = command(program)
        .args(args)
        .output()
        .await
        .with_context(|| format!("cannot start {program}"))?;
    Ok(Output {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

async fn pump(mut reader: impl AsyncRead + Unpin, on_line: impl Fn(&str)) {
    let mut buf = [0u8; 4096];
    let mut line = Vec::new();
    while let Ok(n) = reader.read(&mut buf).await {
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if b == b'\n' || b == b'\r' {
                emit(&line, &on_line);
                line.clear();
            } else {
                line.push(b);
            }
        }
    }
    emit(&line, &on_line);
}

fn emit(line: &[u8], on_line: &impl Fn(&str)) {
    let text = String::from_utf8_lossy(line);
    let text = text.trim();
    if !text.is_empty() && !matches!(text, "-" | "\\" | "|" | "/") {
        on_line(text);
    }
}

pub async fn run_streaming(
    program: &str,
    args: &[String],
    cancel: Arc<AtomicBool>,
    on_line: impl Fn(&str) + Send + Sync + 'static,
) -> Result<i32> {
    let mut child = command(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("cannot start {program}"))?;
    let on_line = Arc::new(on_line);
    let stdout = child.stdout.take().context("no stdout")?;
    let stderr = child.stderr.take().context("no stderr")?;
    let (a, b) = (on_line.clone(), on_line);
    let out = tokio::spawn(async move { pump(stdout, move |l| a(l)).await });
    let err = tokio::spawn(async move { pump(stderr, move |l| b(l)).await });
    let status = loop {
        tokio::select! {
            status = child.wait() => break status?,
            _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                if cancel.load(Ordering::SeqCst) {
                    child.kill().await?;
                    anyhow::bail!("cancelled");
                }
            }
        }
    };
    let _ = out.await;
    let _ = err.await;
    Ok(status.code().unwrap_or(-1))
}
