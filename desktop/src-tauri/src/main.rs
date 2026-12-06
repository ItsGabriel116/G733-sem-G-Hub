use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
};
use tauri::State;

#[derive(Default)]
struct AudioProcess {
    child: Mutex<Option<Child>>,
    log_path: Mutex<Option<PathBuf>>,
}

#[derive(Default)]
struct WatchProcess {
    child: Mutex<Option<Child>>,
}

fn cli_path() -> Result<PathBuf, String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let beside = current.with_file_name("g733.exe");
    if beside.is_file() { return Ok(beside); }
    let resources = current.parent().unwrap_or_else(|| std::path::Path::new(".")).join("resources").join("g733.exe");
    if resources.is_file() { return Ok(resources); }
    Err("Não encontrei g733.exe. Coloque-o na mesma pasta de G733 Control.".into())
}

fn audio_log_path() -> Result<PathBuf, String> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from)
        .ok_or_else(|| "A variável APPDATA não está disponível.".to_string())?;
    let dir = base.join("G733 Control").join("logs");
    fs::create_dir_all(&dir).map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    Ok(dir.join("bluevoice-audio.log"))
}

fn read_log(path: &PathBuf) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| format!("Não foi possível ler o log: {e}"))
}

#[tauri::command]
async fn run_cli(args: Vec<String>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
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
    }).await.map_err(|e| format!("A consulta do G733 falhou: {e}"))?
}

#[tauri::command]
fn start_audio(state: State<'_, AudioProcess>, monitor: bool) -> Result<String, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    if let Some(child) = slot.as_mut() {
        if child.try_wait().map_err(|e| e.to_string())?.is_none() {
            return Ok("O processo de áudio já está iniciado.".into());
        }
        *slot = None;
    }

    let exe = cli_path()?;
    let log_path = audio_log_path()?;
    let mut log = OpenOptions::new().create(true).write(true).truncate(true).open(&log_path)
        .map_err(|e| format!("Não foi possível criar o log {}: {e}", log_path.display()))?;
    writeln!(log, "Iniciando: {} voice run", exe.display()).map_err(|e| e.to_string())?;
    log.flush().map_err(|e| e.to_string())?;
    let stderr = log.try_clone().map_err(|e| e.to_string())?;

    let mut command = Command::new(exe);
    command.args(["voice", "run"]);
    if monitor {
        command.args(["--monitor", "G733"]);
    }
    let child = command.stdin(Stdio::null())
        .stdout(Stdio::from(log)).stderr(Stdio::from(stderr)).spawn()
        .map_err(|e| format!("Não foi possível iniciar o áudio: {e}"))?;

    *state.log_path.lock().map_err(|_| "Falha ao guardar o caminho do log.")? = Some(log_path);
    *slot = Some(child);
    Ok("Processo iniciado; aguardando inicialização do Blue VO!CE.".into())
}

#[tauri::command]
fn stop_audio(state: State<'_, AudioProcess>) -> Result<String, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    let Some(mut child) = slot.take() else { return Ok("O processamento não está em execução.".into()); };
    if child.try_wait().map_err(|e| e.to_string())?.is_none() {
        child.kill().map_err(|e| format!("Não foi possível encerrar o áudio: {e}"))?;
        let _ = child.wait();
    }
    Ok("Processamento de áudio encerrado.".into())
}

#[tauri::command]
fn audio_status(state: State<'_, AudioProcess>) -> Result<String, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar processo de áudio.")?;
    let log_path = state.log_path.lock().map_err(|_| "Falha ao acessar o log.")?.clone();
    let log = log_path.as_ref().map(read_log).unwrap_or_default();

    if let Some(child) = slot.as_mut() {
        match child.try_wait().map_err(|e| e.to_string())? {
            None => {
                let last_active = log.rfind("Blue VO!CE ativo:");
                let last_error = log.rfind("g733 voice:");
                if last_active.is_some() && last_active > last_error {
                    return Ok(format!("ATIVO\n{log}"));
                }
                if last_error.is_some() {
                    return Ok(format!("AGUARDANDO\n{log}"));
                }
                return Ok(format!("INICIANDO\n{log}"));
            }
            Some(status) => {
                *slot = None;
                return Ok(format!("ENCERRADO (código {status})\n{log}"));
            }
        }
    }
    if log.trim().is_empty() { Ok("PARADO".into()) } else { Ok(format!("PARADO\n{log}")) }
}


#[tauri::command]
fn start_watch(state: State<'_, WatchProcess>) -> Result<String, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar o monitor de reconexão.")?;
    if let Some(child) = slot.as_mut() {
        if child.try_wait().map_err(|e| e.to_string())?.is_none() {
            return Ok("O monitor de reconexão já está ativo.".into());
        }
        *slot = None;
    }
    let child = Command::new(cli_path()?)
        .args(["watch", "--background"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("Não foi possível iniciar o watch: {e}"))?;
    *slot = Some(child);
    Ok("Monitor de reconexão iniciado.".into())
}

#[tauri::command]
fn stop_watch(state: State<'_, WatchProcess>) -> Result<String, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar o monitor de reconexão.")?;
    let Some(mut child) = slot.take() else { return Ok("O monitor não está em execução.".into()); };
    if child.try_wait().map_err(|e| e.to_string())?.is_none() {
        child.kill().map_err(|e| format!("Não foi possível encerrar o watch: {e}"))?;
        let _ = child.wait();
    }
    Ok("Monitor de reconexão encerrado.".into())
}

#[tauri::command]
fn watch_status(state: State<'_, WatchProcess>) -> Result<bool, String> {
    let mut slot = state.child.lock().map_err(|_| "Falha ao acessar o monitor de reconexão.")?;
    if let Some(child) = slot.as_mut() {
        match child.try_wait().map_err(|e| e.to_string())? {
            None => Ok(true),
            Some(_) => { *slot = None; Ok(false) }
        }
    } else {
        Ok(false)
    }
}

fn main() {
    tauri::Builder::default().manage(AudioProcess::default()).manage(WatchProcess::default())
        .invoke_handler(tauri::generate_handler![run_cli, start_audio, stop_audio, audio_status, start_watch, stop_watch, watch_status])
        .run(tauri::generate_context!()).expect("erro ao iniciar G733 Control");
}
