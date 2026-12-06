use std::{path::PathBuf, process::{Child, Command, Stdio}, sync::Mutex};
use tauri::State;

#[derive(Default)]
struct AudioProcess(Mutex<Option<Child>>);

fn cli_path() -> Result<PathBuf, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let beside = current.with_file_name("g733.exe");
    if beside.is_file() { return Ok(beside); }
    let resources = current.parent().unwrap_or_else(|| std::path::Path::new(".")).join("resources").join("g733.exe");
    if resources.is_file() { return Ok(resources); }
    Err("Não encontrei g733.exe. Coloque-o na mesma pasta de G733 Control.".into())
}

#[tauri::command]
fn run_cli(args: Vec<String>) -> Result<String, String> {
    if args.is_empty() { return Err("Nenhum comando informado.".into()); }
    let output = Command::new(cli_path()?).args(args).stdin(Stdio::null()).output()
        .map_err(|e| format!("Não foi possível executar o G733: {e}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    let err = String::from_utf8_lossy(&output.stderr);
    if !err.trim().is_empty() { if !text.is_empty() { text.push('\n'); } text.push_str(err.trim()); }
    if output.status.success() {
        Ok(if text.trim().is_empty() { "Comando concluído.".into() } else { text })
    } else {
        Err(if text.trim().is_empty() { format!("Comando terminou com código {}.", output.status) } else { text })
    }
}

#[tauri::command]
fn start_audio(state: State<'_, AudioProcess>) -> Result<String, String> {
    let mut slot = state.0.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    if let Some(child) = slot.as_mut() {
        if child.try_wait().map_err(|e| e.to_string())?.is_none() { return Ok("Blue VO!CE já está em execução.".into()); }
        *slot = None;
    }
    let child = Command::new(cli_path()?).args(["voice", "run"]).stdin(Stdio::null())
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map_err(|e| format!("Não foi possível iniciar o áudio: {e}"))?;
    *slot = Some(child);
    Ok("Processamento de áudio iniciado.".into())
}

#[tauri::command]
fn stop_audio(state: State<'_, AudioProcess>) -> Result<String, String> {
    let mut slot = state.0.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    let Some(mut child) = slot.take() else { return Ok("O processamento não está em execução.".into()); };
    if child.try_wait().map_err(|e| e.to_string())?.is_none() {
        child.kill().map_err(|e| format!("Não foi possível encerrar o áudio: {e}"))?;
        let _ = child.wait();
    }
    Ok("Processamento de áudio encerrado.".into())
}

#[tauri::command]
fn audio_running(state: State<'_, AudioProcess>) -> Result<bool, String> {
    let mut slot = state.0.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    if let Some(child) = slot.as_mut() {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() { *slot = None; return Ok(false); }
        return Ok(true);
    }
    Ok(false)
}

fn main() {
    tauri::Builder::default().manage(AudioProcess::default())
        .invoke_handler(tauri::generate_handler![run_cli, start_audio, stop_audio, audio_running])
        .run(tauri::generate_context!()).expect("erro ao iniciar G733 Control");
}
