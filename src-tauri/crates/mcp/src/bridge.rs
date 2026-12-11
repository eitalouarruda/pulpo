//! `pulpo mcp`: transporte stdio para clientes MCP que lanzan el servidor como
//! proceso (Claude Desktop, Claude Code…). Cada línea de stdin es un mensaje
//! JSON-RPC; se reenvía al servidor HTTP de la instancia de Pulpo abierta
//! (puerto y token de `mcp.json`) y la respuesta sale por stdout.
//!
//! Con Pulpo cerrado responde él mismo (`Offline`): el cliente se conecta y ve
//! las herramientas, que avisan de abrir Pulpo, y funcionan en cuanto se abre.

use std::io::{BufRead, Write};

use serde_json::{json, Value};

use crate::http::{post, ClientError};
use crate::{config, Handler, Offline};

pub fn run(version: &str) -> std::io::Result<()> {
    let offline = Handler::new(Offline, version);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = forward(&line, &offline) {
            // Una línea por mensaje: el JSON compacto no lleva saltos de línea.
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

fn forward(line: &str, offline: &Handler<Offline>) -> Option<String> {
    // Se relee cada vez: Pulpo puede abrirse, cambiar de puerto o de token.
    let config = config::data_dir().and_then(|dir| config::load(&config::path(&dir)));
    let Some(config) = config else {
        return offline.handle_text(line).map(|v| v.to_string());
    };
    match post(config.port, &config.token, line) {
        Ok(reply) => reply,
        Err(ClientError::Unreachable) => offline.handle_text(line).map(|v| v.to_string()),
        Err(ClientError::Other(e)) => {
            eprintln!("[pulpo mcp] {e}");
            let message: Value = serde_json::from_str(line).ok()?;
            // Solo las peticiones (con id) esperan respuesta.
            let id = message.get("id")?.clone();
            message.get("method")?;
            Some(
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": format!("Pulpo: {e}") } })
                    .to_string(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppInfo, Backend};
    use std::sync::Arc;

    struct One;
    impl Backend for One {
        fn apps(&self) -> Result<Vec<AppInfo>, String> {
            Ok(vec![AppInfo {
                id: "wa".into(),
                name: "WhatsApp".into(),
                url: "https://web.whatsapp.com/".into(),
                group: None,
                open: true,
                active: false,
            }])
        }
        fn eval(&self, _: &str, _: &str) -> Result<String, String> {
            Err("no".into())
        }
    }

    #[test]
    fn forwards_to_pulpo_or_answers_offline() {
        let home = std::env::temp_dir().join(format!("pulpo-bridge-{}", std::process::id()));
        // Solo este test toca la variable (la lee `config::data_dir`).
        std::env::set_var("PULPO_DATA_HOME", &home);
        let offline = Handler::new(Offline, "1");
        let list =
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_apps"}}"#;

        // Sin mcp.json (Pulpo nunca encendió el servidor).
        let reply = forward(list, &offline).unwrap();
        assert!(reply.contains("Pulpo is not running"), "{reply}");
        assert!(forward(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &offline
        )
        .is_none());

        // Con Pulpo escuchando.
        let config = config::Config::new(0).unwrap();
        let server =
            crate::http::serve(0, config.token.clone(), Arc::new(Handler::new(One, "1"))).unwrap();
        let dir = config::data_dir().unwrap();
        let saved = config::Config {
            port: server.port(),
            ..config
        };
        config::save(&config::path(&dir), &saved).unwrap();
        let reply = forward(list, &offline).unwrap();
        assert!(reply.contains("web.whatsapp.com"), "{reply}");
        assert!(!reply.contains('\n'));

        // Pulpo cerrado otra vez: vuelve a contestar sin él.
        server.stop();
        let reply = forward(list, &offline).unwrap();
        assert!(reply.contains("Pulpo is not running"), "{reply}");
        std::fs::remove_dir_all(home).unwrap();
    }
}
