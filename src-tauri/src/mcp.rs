//! Servidor MCP: deja que Claude (cualquier cliente MCP) lea lo que muestran
//! las apps abiertas en Pulpo, sobre todo los chats de WhatsApp, mientras
//! Pulpo está abierto. El protocolo y el transporte están en el crate
//! `pulpo-mcp`; aquí va el `Backend` (lista de apps y evaluar scripts en sus
//! páginas por el DevTools Protocol, ver `platform::evaluate`), el encendido y
//! los comandos del shell.
//!
//! Apagado por defecto (`settings.json` `mcp.enabled`, casilla en Gestionar
//! apps). Escucha solo en 127.0.0.1 y pide el token de `<datos>/mcp.json`.
//! `mcp.hidden`: apps que Claude no ve. `pulpo mcp` es el puente stdio
//! (`pulpo_mcp::bridge`) para clientes que lanzan el servidor como proceso.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pulpo_mcp::config::{self, Config};
use pulpo_mcp::http::Server;
use pulpo_mcp::{AppInfo, Backend, Handler};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::AppState;

/// Lo que se espera a la página en cada lectura (abrir un chat tarda).
const EVAL_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct McpSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Apps que Claude no puede ver.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
}

impl McpSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

pub struct Mcp {
    config_path: PathBuf,
    /// Solo un hilo enciende o apaga a la vez.
    server: Mutex<Option<Server>>,
    error: Mutex<Option<String>>,
}

impl Mcp {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            config_path: config::path(data_dir),
            server: Mutex::default(),
            error: Mutex::default(),
        }
    }

    /// Puerto y token guardados, o nuevos.
    fn config(&self) -> std::io::Result<Config> {
        if let Some(config) = config::load(&self.config_path) {
            return Ok(config);
        }
        let config = Config::new(config::DEFAULT_PORT)?;
        config::save(&self.config_path, &config)?;
        Ok(config)
    }
}

/// Lo que ve el servidor de Pulpo.
struct Pulpo(AppHandle);

impl Backend for Pulpo {
    fn apps(&self) -> Result<Vec<AppInfo>, String> {
        let state = self.0.state::<AppState>();
        let settings = {
            let settings = state.settings.lock().unwrap();
            settings.mcp.clone()
        };
        if !settings.enabled {
            return Err(pulpo_mcp::OFFLINE.into());
        }
        let active = state.active.lock().unwrap().clone();
        let services = state.services.lock().unwrap().clone();
        Ok(services
            .into_iter()
            .filter(|s| s.enabled && s.id != "shell" && !settings.hidden.contains(&s.id))
            .map(|s| AppInfo {
                open: self.0.get_webview(&s.id).is_some(),
                active: active.as_deref() == Some(s.id.as_str()),
                id: s.id,
                name: s.name,
                url: s.url,
                group: s.group,
            })
            .collect())
    }

    fn eval(&self, id: &str, expression: &str) -> Result<String, String> {
        // Solo apps que se pueden ver: nunca el shell ni una oculta.
        if !self.apps()?.iter().any(|a| a.id == id && a.open) {
            return Err(format!("App \"{id}\" is not available."));
        }
        let webview = self
            .0
            .get_webview(id)
            .ok_or_else(|| format!("App \"{id}\" is not loaded."))?;
        crate::platform::evaluate(&webview, expression, EVAL_TIMEOUT)
    }
}

/// Enciende o apaga el servidor según los ajustes y avisa al shell. No se
/// llama desde el hilo principal (une el hilo del servidor al apagar).
pub fn apply(app: &AppHandle) {
    let enabled = app.state::<AppState>().settings.lock().unwrap().mcp.enabled;
    let mcp = app.state::<Mcp>();
    {
        let mut server = mcp.server.lock().unwrap();
        if !enabled {
            if let Some(server) = server.take() {
                server.stop();
            }
            *mcp.error.lock().unwrap() = None;
        } else if server.is_none() {
            match start(app, &mcp) {
                Ok(started) => {
                    *server = Some(started);
                    *mcp.error.lock().unwrap() = None;
                }
                Err(e) => {
                    eprintln!("[pulpo] servidor MCP: {e}");
                    *mcp.error.lock().unwrap() = Some(e);
                }
            }
        }
    }
    let _ = app.emit_to("shell", "mcp-changed", status(app));
}

fn start(app: &AppHandle, mcp: &Mcp) -> Result<Server, String> {
    let mut config = mcp.config().map_err(|e| e.to_string())?;
    let handler = Arc::new(Handler::new(
        Pulpo(app.clone()),
        &app.package_info().version.to_string(),
    ));
    match pulpo_mcp::http::serve(config.port, config.token.clone(), handler.clone()) {
        Ok(server) => Ok(server),
        // Puerto ocupado (otra instancia, la de pruebas…) o reservado por el
        // sistema: uno libre, que se guarda para el puente stdio.
        Err(e) => {
            eprintln!(
                "[pulpo] servidor MCP: puerto {} no disponible: {e}",
                config.port
            );
            let server = pulpo_mcp::http::serve(0, config.token.clone(), handler)
                .map_err(|e| e.to_string())?;
            config.port = server.port();
            config::save(&mcp.config_path, &config).map_err(|e| e.to_string())?;
            Ok(server)
        }
    }
}

/// Como `McpStatus` en `main.ts`.
#[derive(Clone, Serialize)]
pub struct Status {
    enabled: bool,
    running: bool,
    error: Option<String>,
    /// Dirección con el token en la ruta, para clientes que solo aceptan una URL.
    url: Option<String>,
    /// Ejecutable para el transporte stdio (`<command> mcp`).
    command: String,
    hidden: Vec<String>,
}

fn status(app: &AppHandle) -> Status {
    let settings = app.state::<AppState>().settings.lock().unwrap().mcp.clone();
    let mcp = app.state::<Mcp>();
    let running = mcp.server.lock().unwrap().as_ref().map(Server::port);
    let url = running
        .zip(config::load(&mcp.config_path))
        .map(|(port, config)| format!("http://127.0.0.1:{port}/mcp/{}", config.token));
    Status {
        enabled: settings.enabled,
        running: running.is_some(),
        error: mcp.error.lock().unwrap().clone(),
        url,
        command: executable(),
        hidden: settings.hidden,
    }
}

/// El ejecutable que hay que lanzar: en un AppImage, el AppImage (el binario
/// de dentro vive en un montaje temporal).
fn executable() -> String {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pulpo".into())
}

fn save_settings(app: &AppHandle, change: impl FnOnce(&mut McpSettings)) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut settings = state.settings.lock().unwrap();
    let previous = settings.mcp.clone();
    change(&mut settings.mcp);
    if let Err(e) = crate::display::save(&state.settings_path, &settings) {
        settings.mcp = previous;
        return Err(e.to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn mcp_status(app: AppHandle) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || status(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mcp_set_enabled(app: AppHandle, enabled: bool) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        save_settings(&app, |s| s.enabled = enabled)?;
        apply(&app);
        Ok(status(&app))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Oculta (o vuelve a mostrar) una app a Claude.
#[tauri::command]
pub async fn mcp_set_hidden(app: AppHandle, id: String, hidden: bool) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        save_settings(&app, |s| {
            s.hidden.retain(|h| *h != id);
            if hidden {
                s.hidden.push(id);
            }
        })?;
        let result = status(&app);
        let _ = app.emit_to("shell", "mcp-changed", result.clone());
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Token nuevo: los clientes configurados con el anterior dejan de entrar.
#[tauri::command]
pub async fn mcp_reset_token(app: AppHandle) -> Result<Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mcp = app.state::<Mcp>();
        let port = config::load(&mcp.config_path).map_or(config::DEFAULT_PORT, |c| c.port);
        let config = Config::new(port).map_err(|e| e.to_string())?;
        config::save(&mcp.config_path, &config).map_err(|e| e.to_string())?;
        // El servidor guarda el token al arrancar: se reinicia con el nuevo.
        if let Some(server) = mcp.server.lock().unwrap().take() {
            server.stop();
        }
        apply(&app);
        Ok(status(&app))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `pulpo mcp`: transporte stdio, sin abrir la app (ver `main.rs`).
pub fn run_bridge() {
    if let Err(e) = pulpo_mcp::bridge::run(env!("CARGO_PKG_VERSION")) {
        eprintln!("[pulpo mcp] {e}");
        std::process::exit(1);
    }
}
