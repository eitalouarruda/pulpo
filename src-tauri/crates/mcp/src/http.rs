//! Transporte "Streamable HTTP" de MCP, mínimo: `POST /mcp` con un mensaje
//! JSON-RPC y la respuesta en JSON (sin SSE, que este servidor no necesita:
//! nunca manda nada por su cuenta). Solo escucha en 127.0.0.1.
//!
//! Cada petición lleva el token: `Authorization: Bearer <token>` o en la ruta,
//! `/mcp/<token>`, para clientes que solo aceptan una URL (conectores de
//! claude.ai detrás de un túnel). Una página web no lo conoce, y además se
//! rechaza cualquier `Origin` que no sea local (DNS rebinding).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{Backend, Handler};

const MAX_HEADERS: usize = 16 * 1024;
const MAX_BODY: usize = 1024 * 1024;
const MAX_CONNECTIONS: usize = 16;
/// Una herramienta espera a la página como mucho unos segundos; esto es para
/// clientes que abren la conexión y no mandan nada.
const IO_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Deja de aceptar conexiones y libera el puerto. Las peticiones en curso
    /// terminan en sus hilos.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Despierta el `accept` bloqueado.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_secs(1),
        );
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.shutdown();
        }
    }
}

/// Escucha en `127.0.0.1:port` (0: uno libre).
pub fn serve<B: Backend + 'static>(
    port: u16,
    token: String,
    handler: Arc<Handler<B>>,
) -> std::io::Result<Server> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let port = listener.local_addr()?.port();
    let stop = Arc::new(AtomicBool::new(false));
    let token: Arc<str> = token.into();
    let thread = {
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("mcp-http".into())
            .spawn(move || accept_loop(listener, &stop, token, handler))?
    };
    Ok(Server {
        port,
        stop,
        thread: Some(thread),
    })
}

fn accept_loop<B: Backend + 'static>(
    listener: TcpListener,
    stop: &AtomicBool,
    token: Arc<str>,
    handler: Arc<Handler<B>>,
) {
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            let _ = respond(&mut stream, 503, "text/plain", b"busy", &[]);
            continue;
        }
        let (counter, token, handler) = (active.clone(), token.clone(), handler.clone());
        let spawned = std::thread::Builder::new()
            .name("mcp-conn".into())
            .spawn(move || {
                handle_connection(stream, &token, &handler);
                counter.fetch_sub(1, Ordering::SeqCst);
            });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

struct Request {
    method: String,
    path: String,
    authorization: Option<String>,
    origin: Option<String>,
    body: Vec<u8>,
}

fn handle_connection<B: Backend>(mut stream: TcpStream, token: &str, handler: &Handler<B>) {
    let request = match read_request(&mut stream) {
        Ok(request) => request,
        Err(status) => {
            let _ = respond(&mut stream, status, "text/plain", b"bad request", &[]);
            return;
        }
    };
    let (status, content_type, body) = route(&request, token, handler);
    let extra: &[(&str, &str)] = match status {
        401 => &[("WWW-Authenticate", "Bearer")],
        405 => &[("Allow", "POST")],
        _ => &[],
    };
    let _ = respond(&mut stream, status, content_type, &body, extra);
}

fn route<B: Backend>(
    request: &Request,
    token: &str,
    handler: &Handler<B>,
) -> (u16, &'static str, Vec<u8>) {
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let path_token = match path.trim_end_matches('/') {
        "/mcp" => None,
        p => match p.strip_prefix("/mcp/") {
            Some(t) if !t.contains('/') => Some(t),
            _ => return (404, "text/plain", b"not found".to_vec()),
        },
    };
    if request.origin.as_deref().is_some_and(|o| !local_origin(o)) {
        return (403, "text/plain", b"origin not allowed".to_vec());
    }
    let bearer = request
        .authorization
        .as_deref()
        .and_then(|a| {
            a.strip_prefix("Bearer ")
                .or_else(|| a.strip_prefix("bearer "))
        })
        .map(str::trim);
    let authorized = [path_token, bearer]
        .into_iter()
        .flatten()
        .any(|t| same(t.as_bytes(), token.as_bytes()));
    if !authorized {
        return (401, "text/plain", b"unauthorized".to_vec());
    }
    if request.method != "POST" {
        return (405, "text/plain", b"method not allowed".to_vec());
    }
    let Ok(text) = std::str::from_utf8(&request.body) else {
        return (400, "text/plain", b"body is not UTF-8".to_vec());
    };
    match handler.handle_text(text) {
        Some(reply) => (200, "application/json", reply.to_string().into_bytes()),
        // Solo notificaciones o respuestas: aceptado, sin cuerpo.
        None => (202, "text/plain", Vec::new()),
    }
}

/// Comparación en tiempo constante (para la longitud no hace falta: es fija).
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// `Origin` de una página servida desde esta máquina.
fn local_origin(origin: &str) -> bool {
    let Some(rest) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    let host = if rest.starts_with("[::1]") {
        "[::1]"
    } else {
        rest.split(':').next().unwrap_or("")
    };
    let after = &rest[host.len()..];
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
        && (after.is_empty()
            || (after.starts_with(':') && after[1..].bytes().all(|b| b.is_ascii_digit())))
}

fn read_request(stream: &mut TcpStream) -> Result<Request, u16> {
    let mut reader = BufReader::new(stream.take((MAX_HEADERS + MAX_BODY) as u64));
    let mut head_len = 0;
    let mut line = String::new();
    let mut next_line = |reader: &mut BufReader<_>, line: &mut String| -> Result<(), u16> {
        line.clear();
        let n = reader.read_line(line).map_err(|_| 400u16)?;
        head_len += n;
        if n == 0 || head_len > MAX_HEADERS {
            return Err(431);
        }
        Ok(())
    };
    next_line(&mut reader, &mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
        return Err(400);
    };
    let mut request = Request {
        method: method.to_string(),
        path: path.to_string(),
        authorization: None,
        origin: None,
        body: Vec::new(),
    };
    let mut length = 0usize;
    loop {
        next_line(&mut reader, &mut line)?;
        let header = line.trim_end_matches(['\r', '\n']);
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            return Err(400);
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().map_err(|_| 400u16)?,
            "transfer-encoding" => return Err(501),
            "authorization" => request.authorization = Some(value.to_string()),
            "origin" => request.origin = Some(value.to_string()),
            _ => {}
        }
    }
    if length > MAX_BODY {
        return Err(413);
    }
    request.body = vec![0; length];
    reader.read_exact(&mut request.body).map_err(|_| 400u16)?;
    Ok(request)
}

fn respond(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    extra: &[(&str, &str)],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in extra {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[derive(Debug)]
pub enum ClientError {
    /// No hay nadie escuchando: Pulpo cerrado o el servidor apagado.
    Unreachable,
    Other(String),
}

/// Manda un mensaje al servidor local, como hace el puente stdio. `None` si
/// no trae respuesta (202).
pub fn post(port: u16, token: &str, body: &str) -> Result<Option<String>, ClientError> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))
        .map_err(|_| ClientError::Unreachable)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .map_err(|e| ClientError::Other(e.to_string()))?;
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| ClientError::Other(e.to_string()))?;
    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| ClientError::Other(e.to_string()))?;
    let text = String::from_utf8(raw).map_err(|e| ClientError::Other(e.to_string()))?;
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| ClientError::Other("invalid HTTP response".into()))?;
    let status: u16 = head
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| ClientError::Other("invalid HTTP status".into()))?;
    match status {
        200 => Ok(Some(body.to_string())),
        202 => Ok(None),
        401 => Err(ClientError::Other(
            "Pulpo rejected the token (was it reset?)".into(),
        )),
        _ => Err(ClientError::Other(format!("HTTP {status}: {body}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppInfo, Offline};

    struct Echo;
    impl Backend for Echo {
        fn apps(&self) -> Result<Vec<AppInfo>, String> {
            Ok(Vec::new())
        }
        fn eval(&self, _: &str, _: &str) -> Result<String, String> {
            Err("no".into())
        }
    }

    fn raw(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    fn post_raw(port: u16, path: &str, headers: &str, body: &str) -> String {
        raw(
            port,
            &format!(
                "POST {path} HTTP/1.1\r\nHost: x\r\n{headers}Content-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    #[test]
    fn serves_with_token_only() {
        let token = "a".repeat(64);
        let server = serve(0, token.clone(), Arc::new(Handler::new(Echo, "1"))).unwrap();
        let port = server.port();
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

        // Por cabecera y por ruta.
        let reply = post(port, &token, ping).unwrap().unwrap();
        assert!(reply.contains(r#""result":{}"#), "{reply}");
        let out = post_raw(port, &format!("/mcp/{token}"), "", ping);
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");

        // Sin token, con otro o desde una página web.
        assert!(post_raw(port, "/mcp", "", ping).starts_with("HTTP/1.1 401"));
        assert!(post_raw(port, "/mcp/bbb", "", ping).starts_with("HTTP/1.1 401"));
        assert!(matches!(post(port, "b", ping), Err(ClientError::Other(_))));
        let auth = format!("Authorization: Bearer {token}\r\n");
        let evil = format!("{auth}Origin: https://evil.example\r\n");
        assert!(post_raw(port, "/mcp", &evil, ping).starts_with("HTTP/1.1 403"));
        let local = format!("{auth}Origin: http://localhost:6274\r\n");
        assert!(post_raw(port, "/mcp", &local, ping).starts_with("HTTP/1.1 200"));
        assert!(post_raw(port, "/otra", &auth, ping).starts_with("HTTP/1.1 404"));

        // Notificación: 202 sin cuerpo; GET no se sirve.
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(post(port, &token, note).unwrap().is_none());
        let get = raw(port, &format!("GET /mcp HTTP/1.1\r\n{auth}\r\n"));
        assert!(get.starts_with("HTTP/1.1 405"), "{get}");

        server.stop();
        assert!(matches!(
            post(port, &token, ping),
            Err(ClientError::Unreachable)
        ));
    }

    #[test]
    fn origins() {
        for ok in [
            "http://localhost",
            "http://127.0.0.1:8080",
            "http://[::1]:3000",
        ] {
            assert!(local_origin(ok), "{ok}");
        }
        for bad in [
            "null",
            "https://evil.com",
            "http://localhost.evil.com",
            "http://127.0.0.1.nip.io",
            "http://localhost:80/x",
        ] {
            assert!(!local_origin(bad), "{bad}");
        }
    }

    #[test]
    fn offline_backend_still_answers_initialize() {
        let h = Handler::new(Offline, "1");
        let reply = h
            .handle_text(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .unwrap();
        assert_eq!(reply["result"]["serverInfo"]["name"], "pulpo");
    }
}
