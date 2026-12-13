//! The Interface preview's own address: `scout-preview://localhost/` (on Windows
//! `http://scout-preview.localhost/`).
//!
//! The main window runs under a strict Content Security Policy. A user's interface page needs the
//! opposite: inline scripts and styles, its own CDN links, and the css/js/images next to it. A page
//! loaded from a string (`srcdoc`) inherits the parent's policy, so the preview is served from this
//! separate address instead, with a permissive policy that applies to the preview only.
//!
//! The app hands over the page text (with the preview helper already added) and, when the page is
//! a file in the open folder, its path. The page is then served at its path inside its resource, so
//! `style.css`, `../img/logo.png` and `/app.js` resolve the way they do in the game. Every other
//! request is answered from that resource folder only: paths that leave it, or leave the open
//! folder, are refused.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::http::{header, Request, Response, StatusCode};

use crate::harness::paths::{resolve_in_workspace, Access};

pub const SCHEME: &str = "scout-preview";

/// Policy for the preview's own pages: anything a game interface may use, since it is the user's
/// own page. It is sent only on responses from this address and never reaches the main window.
const PREVIEW_CSP: &str = "default-src * data: blob: 'unsafe-inline' 'unsafe-eval'; \
script-src * data: blob: 'unsafe-inline' 'unsafe-eval'; \
style-src * data: blob: 'unsafe-inline'; \
img-src * data: blob:; font-src * data: blob:; media-src * data: blob:; \
connect-src * data: blob:; frame-src * data: blob:; worker-src * data: blob:";

#[derive(Default)]
pub struct PreviewState {
    page: Mutex<Option<PreviewPage>>,
    menu: Mutex<Option<(String, String)>>,
}

// Generated menus must not replace the active NUI resource or inherit its filesystem access.
#[tauri::command]
pub fn set_studio_menu_cmd(state: tauri::State<'_, PreviewState>, html: String) -> String {
    state.set_menu(html)
}

impl PreviewState {
    fn set_menu(&self, html: String) -> String {
        use sha2::{Digest, Sha256};
        let digest: String = Sha256::digest(html.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let path = format!("__studio_menu/{digest}.html");
        *self.menu.lock().unwrap_or_else(|e| e.into_inner()) = Some((path.clone(), html));
        path
    }
}

struct PreviewPage {
    /// The open folder, as the app spells it.
    workspace_root: Option<String>,
    /// The resource folder served at `/`. `None` when the page is not a file in the open folder.
    resource_dir: Option<PathBuf>,
    /// Where the page itself is served, without the leading `/` (for example `html/index.html`).
    page_path: String,
    html: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreviewTarget {
    /// The page's path at the preview address, without the leading `/`.
    pub page_path: String,
    /// True when files next to the page are served too.
    pub serves_folder: bool,
}

/// Store the page the preview shows and say where it is served.
#[tauri::command]
pub fn set_interface_preview_cmd(
    state: tauri::State<'_, PreviewState>,
    workspace_root: Option<String>,
    html_path: Option<String>,
    html: String,
) -> PreviewTarget {
    state.set_page(workspace_root, html_path.as_deref(), html)
}

impl PreviewState {
    fn set_page(&self, workspace_root: Option<String>, html_path: Option<&str>, html: String) -> PreviewTarget {
        let located = html_path.and_then(|p| locate_page(workspace_root.as_deref(), p));
        let (resource_dir, page_path) = match located {
            Some((dir, page)) => (Some(dir), page),
            None => (None, "index.html".to_string()),
        };
        let target = PreviewTarget {
            page_path: page_path.clone(),
            serves_folder: resource_dir.is_some(),
        };
        *self.page.lock().unwrap_or_else(|e| e.into_inner()) = Some(PreviewPage {
            workspace_root,
            resource_dir,
            page_path,
            html,
        });
        target
    }
}

/// The resource folder a page belongs to and the page's path inside it. The resource folder is
/// the nearest folder above the page that has an `fxmanifest.lua` (or `__resource.lua`), and the
/// page's own folder when there is none. Returns `None` for a page that is not a file in the open
/// folder (an unsaved scratch page, for example).
fn locate_page(workspace_root: Option<&str>, html_path: &str) -> Option<(PathBuf, String)> {
    let file = resolve_in_workspace(workspace_root, html_path, Access::Read).ok()?;
    if !file.is_file() {
        return None;
    }
    let root = resolve_in_workspace(workspace_root, ".", Access::Read).ok()?;
    let page_dir = file.parent()?.to_path_buf();
    let resource_dir = page_dir
        .ancestors()
        .take_while(|dir| dir.starts_with(&root))
        .find(|dir| dir.join("fxmanifest.lua").is_file() || dir.join("__resource.lua").is_file())
        .map(Path::to_path_buf)
        .unwrap_or(page_dir);
    let inside = file.strip_prefix(&resource_dir).ok()?;
    let page_path = url_path_of(inside)?;
    Some((resource_dir, page_path))
}

fn url_path_of(relative: &Path) -> Option<String> {
    let parts: Option<Vec<String>> = relative
        .components()
        .map(|c| match c {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let parts = parts?;
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Answer one request to the preview address.
pub fn handle_request(state: &PreviewState, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let Some(asked) = percent_decode(request.uri().path()) else {
        return not_found();
    };
    let asked = asked.trim_start_matches('/');
    if asked.starts_with("__studio_menu/") {
        let guard = state.menu.lock().unwrap_or_else(|e| e.into_inner());
        let Some((_, html)) = guard.as_ref().filter(|(path, _)| path == asked) else {
            return not_found();
        };
        return Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-store")
            .header("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: https:; base-uri 'none'; form-action 'none'")
            .body(Cow::Owned(html.clone().into_bytes()))
            .unwrap_or_else(|_| not_found());
    }

    let guard = state.page.lock().unwrap_or_else(|e| e.into_inner());
    let Some(page) = guard.as_ref() else {
        return not_found();
    };
    if asked == page.page_path || (asked.is_empty() && page.resource_dir.is_none()) {
        return respond(page.html.clone().into_bytes(), "text/html; charset=utf-8");
    }
    let Some(resource_dir) = page.resource_dir.clone() else {
        return not_found();
    };
    let workspace_root = page.workspace_root.clone();
    drop(guard);

    match file_in_resource(workspace_root.as_deref(), &resource_dir, asked) {
        Some(file) => match std::fs::read(&file) {
            Ok(bytes) => respond(bytes, mime_for(&file)),
            Err(_) => not_found(),
        },
        None => not_found(),
    }
}

/// The file a request names, when it is a file inside the resource folder (and so inside the open
/// folder). Anything else, including `..`, drive letters and links that lead out, gives `None`.
fn file_in_resource(workspace_root: Option<&str>, resource_dir: &Path, asked: &str) -> Option<PathBuf> {
    if asked.is_empty() || asked.contains('\\') || asked.contains(':') || asked.contains('\0') {
        return None;
    }
    let mut joined = resource_dir.to_path_buf();
    for part in asked.split('/') {
        match part {
            "" | "." => continue,
            ".." => return None,
            name => joined.push(name),
        }
    }
    let resolved = resolve_in_workspace(workspace_root, &joined.to_string_lossy(), Access::Read).ok()?;
    if !resolved.starts_with(resource_dir) || !resolved.is_file() {
        return None;
    }
    Some(resolved)
}

fn percent_decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn mime_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "txt" | "lua" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn respond(body: Vec<u8>, mime: &str) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-store")
        .header("Content-Security-Policy", PREVIEW_CSP)
        // The preview frame is sandboxed (an opaque origin), so module scripts and fetch() of
        // files next to the page are cross-origin requests.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| not_found())
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(Cow::Borrowed(&b"Not found"[..]))
        .expect("static response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_menu_is_isolated_and_stale_urls_expire() {
        let state = PreviewState::default();
        state.set_page(None, None, "NUI".into());
        let url = format!("/{}", state.set_menu("menu".into()));
        let reply = get(&state, &url);
        assert_eq!(reply.body().as_ref(), b"menu");
        assert!(reply.headers()["Content-Security-Policy"].to_str().unwrap().contains("default-src 'none'"));
        assert!(!reply.headers().contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
        state.set_menu("next".into());
        assert_eq!(get(&state, &url).status(), StatusCode::NOT_FOUND);
        assert_eq!(get(&state, "/index.html").body().as_ref(), b"NUI");
    }

    fn temp_workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("scout-preview-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("resources/my_res/html/css")).unwrap();
        std::fs::create_dir_all(dir.join("resources/other_res")).unwrap();
        std::fs::write(dir.join("resources/my_res/fxmanifest.lua"), "fx_version 'cerulean'").unwrap();
        std::fs::write(dir.join("resources/my_res/html/index.html"), "<p>on disk</p>").unwrap();
        std::fs::write(dir.join("resources/my_res/html/css/style.css"), "p{}").unwrap();
        std::fs::write(dir.join("resources/my_res/app.js"), "1").unwrap();
        std::fs::write(dir.join("resources/other_res/secret.lua"), "x").unwrap();
        std::fs::write(dir.join("server.cfg"), "rcon_password x").unwrap();
        dir
    }

    fn get(state: &PreviewState, path: &str) -> Response<Cow<'static, [u8]>> {
        let req = Request::builder()
            .uri(format!("http://scout-preview.localhost{path}"))
            .body(Vec::new())
            .unwrap();
        handle_request(state, &req)
    }

    fn set(state: &PreviewState, root: &Path, html_path: Option<&str>, html: &str) -> PreviewTarget {
        state.set_page(Some(root.to_string_lossy().into_owned()), html_path, html.to_string())
    }

    #[test]
    fn serves_the_page_and_files_in_its_resource() {
        let root = temp_workspace("serve");
        let state = PreviewState::default();
        let html_path = root.join("resources/my_res/html/index.html");
        let target = set(&state, &root, Some(&html_path.to_string_lossy()), "<p>edited</p>");
        assert_eq!(target, PreviewTarget { page_path: "html/index.html".into(), serves_folder: true });

        let page = get(&state, "/html/index.html");
        assert_eq!(page.status(), StatusCode::OK);
        assert_eq!(page.body().as_ref(), b"<p>edited</p>");
        assert!(page.headers().get("Content-Security-Policy").is_some());

        let css = get(&state, "/html/css/style.css");
        assert_eq!(css.status(), StatusCode::OK);
        assert!(css.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/css"));
        assert_eq!(get(&state, "/app.js").status(), StatusCode::OK);
        assert_eq!(get(&state, "/html/css/missing.css").status(), StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_paths_outside_the_resource() {
        let root = temp_workspace("escape");
        let state = PreviewState::default();
        let html_path = root.join("resources/my_res/html/index.html");
        set(&state, &root, Some(&html_path.to_string_lossy()), "<p>x</p>");

        for path in [
            "/../other_res/secret.lua",
            "/%2e%2e/other_res/secret.lua",
            "/html/%2e%2e/%2e%2e/other_res/secret.lua",
            "/..%2f..%2fserver.cfg",
            "/..%5c..%5cserver.cfg",
            "/C:%5cWindows%5cwin.ini",
            "/%2fetc%2fpasswd",
            "/fxmanifest.lua/../../server.cfg",
        ] {
            assert_eq!(get(&state, path).status(), StatusCode::NOT_FOUND, "{path}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_page_outside_the_open_folder_serves_only_itself() {
        let root = temp_workspace("outside");
        let state = PreviewState::default();
        let target = set(&state, &root.join("resources"), Some(&root.join("server.cfg").to_string_lossy()), "<p>x</p>");
        assert!(!target.serves_folder);

        let target = set(&state, &root, Some("playground/web/index.html"), "<p>scratch</p>");
        assert_eq!(target, PreviewTarget { page_path: "index.html".into(), serves_folder: false });
        assert_eq!(get(&state, "/index.html").body().as_ref(), b"<p>scratch</p>");
        assert_eq!(get(&state, "/server.cfg").status(), StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_page_without_a_manifest_uses_its_own_folder() {
        let root = temp_workspace("nomanifest");
        std::fs::create_dir_all(root.join("loose")).unwrap();
        std::fs::write(root.join("loose/page.html"), "x").unwrap();
        let state = PreviewState::default();
        let target = set(&state, &root, Some(&root.join("loose/page.html").to_string_lossy()), "x");
        assert_eq!(target.page_path, "page.html");
        assert_eq!(get(&state, "/server.cfg").status(), StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&root);
    }
}
