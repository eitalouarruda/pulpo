use std::sync::Arc;

use blocker::Blocker;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler, SetPermissionStateCompletedHandler,
    WebResourceRequestedEventHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};

use crate::services::Theme;

/// Engancha el bloqueo de red al webview, concede las notificaciones y carga `url`. Se llama dentro de
/// `Webview::with_webview`, en el hilo principal, antes de la primera carga.
pub fn attach(
    platform: tauri::webview::PlatformWebview,
    blocker: Option<Arc<Blocker>>,
    url: &str,
    theme: Theme,
) {
    let Some(platform) = platform.downcast_ref::<tauri_runtime_wry::Webview>() else {
        return;
    };
    // Los archivos del explorador deben llegar al DOM (WhatsApp, correo…),
    // no al manejador de drops de Tauri. El builder también lo desactiva.
    if let Err(e) = unsafe {
        platform
            .controller()
            .cast::<ICoreWebView2Controller4>()
            .and_then(|controller| controller.SetAllowExternalDrop(true))
    } {
        eprintln!("[pulpo] no se pudo habilitar el arrastre externo en WebView2: {e}");
    }
    if !theme.is_auto() {
        set_theme_inner(platform, theme);
    }
    if let Some(blocker) = blocker {
        if let Err(e) = unsafe { attach_inner(platform, blocker) } {
            eprintln!("[pulpo] no se pudo enganchar el bloqueo en WebView2: {e}");
        }
    }
    if crate::music::is_youtube_music(url) {
        // La página debe procesar el aviso también con el controlador oculto.
        let completed =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|result, _| {
                if let Err(e) = result {
                    eprintln!(
                        "[pulpo] YouTube Music: no se pudo mantener activa la reproducción: {e}"
                    );
                }
                Ok(())
            }));
        let result = unsafe {
            platform.controller().CoreWebView2().and_then(|webview| {
                webview.CallDevToolsProtocolMethod(
                    &HSTRING::from("Emulation.setFocusEmulationEnabled"),
                    &HSTRING::from(r#"{"enabled":true}"#),
                    &completed,
                )
            })
        };
        if let Err(e) = result {
            eprintln!("[pulpo] {url}: no se pudo mantener activa la reproducción: {e}");
        }
    }
    // La primera carga va después de conceder las notificaciones: la página lee
    // `Notification.permission` al cargar.
    let navigate = {
        let url = url.to_string();
        let webview = unsafe { platform.controller().CoreWebView2() };
        move || {
            if let Err(e) = webview.and_then(|w| unsafe { w.Navigate(&HSTRING::from(url)) }) {
                eprintln!("[pulpo] no se pudo cargar la app en WebView2: {e}");
            }
        }
    };
    allow_notifications(platform, url, navigate);
}

/// Notificaciones concedidas de antemano para el origen de la app. Con solo
/// responder a `PermissionRequested` no basta: WhatsApp y otras miran
/// `Notification.permission` al cargar, ven "default" y no lo piden hasta que
/// el usuario pulsa su aviso. Queda guardado en el perfil (solo de esta app),
/// y también pisa un "denegado" de antes. `then` corre al terminar, aunque falle.
fn allow_notifications(
    platform: &tauri_runtime_wry::Webview,
    url: &str,
    then: impl FnOnce() + 'static,
) {
    let Some(origin) = tauri::Url::parse(url)
        .ok()
        .map(|u| u.origin().ascii_serialization())
        .filter(|o| o != "null")
    else {
        return then();
    };
    let then = std::cell::RefCell::new(Some(then));
    let then = std::rc::Rc::new(then);
    let callback = then.clone();
    let result = unsafe {
        platform
            .controller()
            .CoreWebView2()
            .and_then(|w| w.cast::<ICoreWebView2_13>())
            .and_then(|w| w.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile4>())
            .and_then(|p| {
                p.SetPermissionState(
                    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
                    &HSTRING::from(origin.as_str()),
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                    &SetPermissionStateCompletedHandler::create(Box::new(move |result| {
                        if let Err(e) = result {
                            eprintln!("[pulpo] notificaciones no concedidas en {origin}: {e}");
                        }
                        if let Some(then) = callback.borrow_mut().take() {
                            then();
                        }
                        Ok(())
                    })),
                )
            })
    };
    if let Err(e) = result {
        eprintln!("[pulpo] no se pudieron conceder las notificaciones en WebView2: {e}");
        if let Some(then) = then.borrow_mut().take() {
            then();
        }
    }
}

/// El tema que la página ve en `prefers-color-scheme` (del perfil, que es
/// solo de esta app). Se fija al crear el webview.
fn set_theme_inner(platform: &tauri_runtime_wry::Webview, theme: Theme) {
    let scheme = match theme {
        Theme::Auto => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        Theme::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        Theme::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
    };
    let result = unsafe {
        platform
            .controller()
            .CoreWebView2()
            .and_then(|w| w.cast::<ICoreWebView2_13>())
            .and_then(|w| w.Profile())
            .and_then(|p| p.SetPreferredColorScheme(scheme))
    };
    if let Err(e) = result {
        eprintln!("[pulpo] no se pudo fijar el tema en WebView2: {e}");
    }
}

unsafe fn attach_inner(
    platform: &tauri_runtime_wry::Webview,
    blocker: Arc<Blocker>,
) -> windows::core::Result<()> {
    let webview = platform.controller().CoreWebView2()?;
    let env = platform.environment();
    let filter = HSTRING::from("*");

    // Con la API nueva también se ven las peticiones de iframes y workers.
    if let Ok(webview22) = webview.cast::<ICoreWebView2_22>() {
        webview22.AddWebResourceRequestedFilterWithRequestSourceKinds(
            &filter,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
    } else {
        webview.AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    }

    let mut token = 0i64;
    webview.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
            args.ResourceContext(&mut context)?;
            let uri = {
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                take_pwstr(uri)
            };
            let source = {
                let mut source = PWSTR::null();
                sender.Source(&mut source)?;
                take_pwstr(source)
            };
            if blocker.should_block(&uri, &source, request_type(context)) {
                let response = env.CreateWebResourceResponse(
                    None,
                    403,
                    &HSTRING::from("Blocked"),
                    &HSTRING::new(),
                )?;
                args.SetResponse(&response)?;
            }
            Ok(())
        })),
        &mut token,
    )?;
    Ok(())
}

fn request_type(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match context {
        // WebView2 no distingue el documento principal de un iframe. Como
        // iframe se bloquean los de anuncios y las listas no tocan las
        // páginas de los propios servicios ni las de login.
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        _ => "other",
    }
}

/// Evalúa `expression` en el marco principal de la página (con `await`, por
/// `Runtime.evaluate` del DevTools Protocol, como en Linux) y devuelve el texto
/// al que resuelve. `with_webview` y la respuesta llegan en el hilo principal:
/// se espera aquí como mucho `timeout`, así que no se llama desde él.
pub fn evaluate(
    webview: &tauri::Webview,
    expression: &str,
    timeout: std::time::Duration,
) -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
    let params = serde_json::json!({
        "expression": expression,
        "returnByValue": true,
        "awaitPromise": true,
        "timeout": timeout.as_millis() as u64,
    })
    .to_string();
    webview
        .with_webview(move |platform| {
            let Some(platform) = platform.downcast_ref::<tauri_runtime_wry::Webview>() else {
                let _ = tx.send(Err("WebView2 not available".into()));
                return;
            };
            let done = tx.clone();
            let completed = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |result, json| {
                    let _ = done.send(result.map(|()| json).map_err(|e| e.to_string()));
                    Ok(())
                },
            ));
            let called = unsafe {
                platform.controller().CoreWebView2().and_then(|webview| {
                    webview.CallDevToolsProtocolMethod(
                        &HSTRING::from("Runtime.evaluate"),
                        &HSTRING::from(params),
                        &completed,
                    )
                })
            };
            if let Err(e) = called {
                let _ = tx.send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    let json = rx
        .recv_timeout(timeout)
        .map_err(|_| "The page did not answer in time.".to_string())??;
    pulpo_mcp::cdp_value(json.as_bytes())
}
