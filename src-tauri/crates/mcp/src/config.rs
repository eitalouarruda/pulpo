//! `<datos>/mcp.json`: puerto y token del servidor. Lo escribe Pulpo y lo lee
//! el puente stdio (`pulpo mcp`), que corre sin Tauri y por eso busca la
//! carpeta de datos por su cuenta (la misma que `app_data_dir` de Tauri).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const FILE: &str = "mcp.json";
pub const DEFAULT_PORT: u16 = 17345;
const IDENTIFIER: &str = "com.pulpo.app";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub port: u16,
    pub token: String,
}

impl Config {
    /// Token nuevo: 32 bytes del sistema en hexadecimal.
    pub fn new(port: u16) -> std::io::Result<Self> {
        Ok(Self {
            port,
            token: new_token()?,
        })
    }
}

pub fn new_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    random(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn random(bytes: &mut [u8]) -> std::io::Result<()> {
    getrandom::getrandom(bytes).map_err(|e| std::io::Error::other(e.to_string()))
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

pub fn load(path: &Path) -> Option<Config> {
    let config: Config = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (config.port != 0 && config.token.len() >= 32).then_some(config)
}

/// Escritura atómica; en Unix solo legible por el usuario (lleva el token).
pub fn save(path: &Path, config: &Config) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        std::io::Write::write_all(&mut file, &serde_json::to_vec_pretty(config)?)?;
    }
    std::fs::rename(tmp, path)
}

/// Carpeta de datos de Pulpo sin Tauri: la de la instancia de pruebas si hay
/// `PULPO_DATA_HOME` (como `app_data_dir` en `lib.rs`), si no la del sistema.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("PULPO_DATA_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(home).join("data").join(IDENTIFIER));
    }
    system_data_dir().map(|dir| dir.join(IDENTIFIER))
}

#[cfg(target_os = "linux")]
fn system_data_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
}

#[cfg(target_os = "macos")]
fn system_data_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support"))
}

#[cfg(windows)]
fn system_data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn system_data_dir() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("pulpo-mcp-test-{}", std::process::id()));
        let file = path(&dir);
        let config = Config::new(DEFAULT_PORT).unwrap();
        assert_eq!(config.token.len(), 64);
        assert_ne!(config.token, Config::new(DEFAULT_PORT).unwrap().token);
        save(&file, &config).unwrap();
        save(&file, &config).unwrap();
        assert_eq!(load(&file), Some(config));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
