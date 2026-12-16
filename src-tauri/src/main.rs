#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

const STALE: Duration = Duration::from_secs(10 * 60);
const HIDDEN_ARG: &str = "--hidden";
const CLAUDE_PROCESS: &str = "claude";

/// Held while the widget runs Claude Code itself, so that run doesn't count as the user opening Claude.
static RENEWING: Mutex<()> = Mutex::new(());

/// Claude Code's config folder for whoever is logged in on this machine.
fn config_dir() -> PathBuf {
    std::env::var("CLAUDE_CONFIG_DIR").map_or_else(|_| home_dir().join(".claude"), PathBuf::from)
}

fn home_dir() -> PathBuf {
    std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default().into()
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn is_expired(creds: &Value) -> bool {
    creds["claudeAiOauth"]["expiresAt"].as_u64().is_some_and(|t| t < now_ms())
}

/// Places Claude Code may be installed: terminal installs first, then the VS Code extension.
fn claude_programs() -> Vec<PathBuf> {
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let mut programs = vec![home_dir().join(".local/bin").join(exe), exe.into()];
    if cfg!(windows) {
        programs.push("claude.cmd".into());
    } else {
        // Apps opened from Finder don't get the shell's PATH.
        programs.extend(["/opt/homebrew/bin/claude".into(), "/usr/local/bin/claude".into()]);
    }
    programs.extend(
        subdirs(&home_dir().join(".vscode/extensions"))
            .filter(|p| file_name(p).starts_with("anthropic.claude-code-"))
            .map(|p| p.join("resources/native-binary").join(exe)),
    );
    programs
}

/// Claude Code renews its own login (with its own file locking) when asked for usage; this spends no tokens.
fn renew_login() -> Result<Value, String> {
    let _renewing = RENEWING.lock();
    for program in claude_programs() {
        let mut cmd = Command::new(program);
        cmd.args(["-p", "/usage", "--no-session-persistence", "--strict-mcp-config", "--setting-sources", "local"])
            .current_dir(config_dir())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000); // CREATE_NO_WINDOW
        let Ok(mut child) = cmd.spawn() else { continue };
        let start = Instant::now();
        while matches!(child.try_wait(), Ok(None)) {
            if start.elapsed() > Duration::from_secs(45) {
                child.kill().ok();
                child.wait().ok();
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let creds = read_credentials()?;
        if !is_expired(&creds) {
            return Ok(creds);
        }
    }
    Err("Login expired. Sign in to Claude Code again, in a terminal or VS Code.".into())
}

fn read_credentials() -> Result<Value, String> {
    if let Ok(s) = fs::read_to_string(config_dir().join(".credentials.json")) {
        return serde_json::from_str(&s).map_err(|e| e.to_string());
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("security")
            .args(["find-generic-password", "-s", "Claude Code-credentials", "-w"])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return serde_json::from_slice(&out.stdout).map_err(|e| e.to_string());
        }
    }
    Err("Not logged in. Sign in to Claude Code in a terminal or VS Code.".into())
}

#[tauri::command]
async fn get_usage() -> Result<Value, String> {
    let mut creds = read_credentials()?;
    if is_expired(&creds) {
        creds = tauri::async_runtime::spawn_blocking(renew_login).await.map_err(|e| e.to_string())??;
    }
    let token = creds["claudeAiOauth"]["accessToken"].as_str().ok_or("No Claude login found.")?;
    let res = reqwest::Client::new()
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Usage request failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Usage request failed: HTTP {}", res.status()));
    }
    res.json().await.map_err(|e| e.to_string())
}

fn subdirs(dir: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir())
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Subagents that have not finished, from <config>/projects/<project>/<session>/subagents/*.meta.json.
fn running_agents(dir: &Path) -> Vec<Value> {
    let session_names: HashMap<String, String> = fs::read_dir(dir.join("sessions"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| serde_json::from_str::<Value>(&fs::read_to_string(e.path()).ok()?).ok())
        .filter_map(|s| Some((s["sessionId"].as_str()?.to_owned(), s["name"].as_str()?.to_owned())))
        .collect();

    let mut agents = vec![];
    for project in subdirs(&dir.join("projects")) {
        for session in subdirs(&project) {
            for meta_path in fs::read_dir(session.join("subagents")).into_iter().flatten().flatten().map(|e| e.path()) {
                let name = file_name(&meta_path);
                let Some(id) = name.strip_suffix(".meta.json") else { continue };
                let Some(meta) = fs::read_to_string(&meta_path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
                if meta["finished"].as_bool() == Some(true) {
                    continue;
                }
                // shortcut: a log idle for 10 min counts as dead (a crashed session never writes "finished"), upgrade by checking the parent session's pid.
                let idle = fs::metadata(meta_path.with_file_name(format!("{id}.jsonl"))).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if idle.map_or(true, |d| d > STALE) {
                    continue;
                }
                let running_secs = fs::metadata(&meta_path).and_then(|m| m.created()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs());
                let sid = file_name(&session);
                agents.push(json!({
                    "type": meta["agentType"],
                    "task": meta["description"],
                    "session": session_names.get(&sid).cloned().unwrap_or_else(|| file_name(&project)),
                    "seconds": running_secs,
                }));
            }
        }
    }
    agents
}

#[tauri::command]
fn get_agents() -> Vec<Value> {
    running_agents(&config_dir())
}

/// The Claude app, the VS Code extension and the terminal command all run as "claude".
fn claude_is_open() -> bool {
    let Ok(mut system) = System::new() else { return false };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let open = system.processes().values().any(|p| {
        let name = p.name().to_string_lossy().to_lowercase();
        name.strip_suffix(".exe").unwrap_or(&name) == CLAUDE_PROCESS
    });
    open
}

/// Shows the widget each time Claude goes from closed to open.
fn watch_claude(app: AppHandle, mut was_open: bool) {
    std::thread::spawn(move || loop {
        if let Ok(_not_renewing) = RENEWING.try_lock() {
            let open = claude_is_open();
            if open && !was_open {
                // No set_focus: the user is about to type in Claude.
                if let Some(w) = app.get_webview_window("main") {
                    w.show().ok();
                }
            }
            was_open = open;
        }
        std::thread::sleep(Duration::from_secs(3));
    });
}

/// Installs new releases by itself and restarts. On a Mac, Homebrew does the updating.
#[cfg(windows)]
fn keep_updated(app: AppHandle) {
    use tauri_plugin_updater::UpdaterExt;
    std::thread::spawn(move || loop {
        let result = tauri::async_runtime::block_on(async {
            if let Some(update) = app.updater()?.check().await? {
                update.download_and_install(|_, _| {}, || {}).await?;
            }
            Ok::<_, tauri_plugin_updater::Error>(())
        });
        // Offline or GitHub unreachable: the next round tries again.
        if let Err(e) = result {
            eprintln!("update check failed: {e}");
        }
        std::thread::sleep(Duration::from_secs(6 * 60 * 60));
    });
}

fn show_widget(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        w.show().ok();
        w.set_focus().ok();
    }
}

fn setup_tray(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    let show = MenuItem::with_id(app, "show", "Show widget", true, None::<&str>)?;
    let starts = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = CheckMenuItem::with_id(app, "autostart", "Start at login", true, starts, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().ok_or("missing app icon")?.clone())
        .tooltip(format!("Claude Monitor {}", app.package_info().version))
        .menu(&Menu::with_items(app, &[&show, &autostart, &quit])?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_widget(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => show_widget(app),
            "autostart" => {
                let launcher = app.autolaunch();
                let _ = if launcher.is_enabled().unwrap_or(false) { launcher.disable() } else { launcher.enable() };
                // Show what the system actually has, in case the change was refused.
                autostart.set_checked(launcher.is_enabled().unwrap_or(false)).ok();
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn main() {
    let remembered = StateFlags::POSITION | StateFlags::SIZE;
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_widget(app)))
        .plugin(tauri_plugin_autostart::Builder::new().args([HIDDEN_ARG]).build())
        .plugin(tauri_plugin_window_state::Builder::new().with_state_flags(remembered).build())
        .setup(|app| {
            setup_tray(app)?;
            let hidden = std::env::args().any(|a| a == HIDDEN_ARG);
            if !hidden {
                show_widget(app.handle());
            }
            watch_claude(app.handle().clone(), !hidden);
            #[cfg(windows)]
            if !cfg!(debug_assertions) {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
                keep_updated(app.handle().clone());
            }
            Ok(())
        })
        .on_window_event(move |window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                window.hide().ok();
            }
            // Saved here too, because shutting down the PC may not exit the app cleanly.
            WindowEvent::Focused(false) => {
                window.app_handle().save_window_state(remembered).ok();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![get_usage, get_agents])
        .build(tauri::generate_context!())
        .expect("error while running Claude Monitor")
        .run(|_app, _event| {
            // macOS reopens the running app instead of starting a second copy, so single-instance never fires there.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show_widget(_app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_unfinished_agents() {
        let dir = std::env::temp_dir().join(format!("claude-monitor-test-{}", std::process::id()));
        let sub = dir.join("projects/my-project/s1/subagents");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("agent-a.meta.json"), r#"{"agentType":"general-purpose","description":"still going"}"#).unwrap();
        fs::write(sub.join("agent-a.jsonl"), "").unwrap();
        fs::write(sub.join("agent-b.meta.json"), r#"{"agentType":"general-purpose","description":"done","finished":true}"#).unwrap();
        fs::write(sub.join("agent-b.jsonl"), "").unwrap();
        fs::write(sub.join("agent-c.meta.json"), r#"{"agentType":"x","description":"no log yet"}"#).unwrap();

        let agents = running_agents(&dir);
        fs::remove_dir_all(&dir).ok();

        assert_eq!(agents.len(), 1);
        assert_eq!(agents[0]["task"], "still going");
        assert_eq!(agents[0]["session"], "my-project");
    }
}
