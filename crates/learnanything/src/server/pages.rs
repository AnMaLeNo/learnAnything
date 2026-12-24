//! La page, embarquée dans le programme.

use std::sync::LazyLock;

use axum::http::{Method, StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};
use rust_embed::{EmbeddedFile, RustEmbed};
use sha2::{Digest, Sha256};

use super::refusal::No;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct Built;

const NOT_BUILT: &str = "<!doctype html><meta charset=\"utf-8\"><title>learnAnything</title>\
    <p>La page n'est pas construite : <code>cargo xtask web</code>, puis recompile.";

/// L'empreinte de la page servie : une page ouverte qui en porte une autre se recharge.
pub fn version() -> &'static str {
    static VERSION: LazyLock<String> = LazyLock::new(|| {
        let mut names: Vec<_> = Built::iter().collect();
        names.sort();
        let mut all = Sha256::new();
        for file in names.iter().filter_map(|name| Built::get(name)) {
            all.update(file.metadata.sha256_hash());
        }
        all.finalize().iter().take(8).map(|byte| format!("{byte:02x}")).collect()
    });
    &VERSION
}

/// Un fichier de la page, ou la page elle-même : les lieux de l'interface sont ses affaires.
pub async fn page(method: Method, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if method != Method::GET || path.starts_with("api/") {
        return No::not_found("Introuvable.").into_response();
    }
    if let Some(file) = Built::get(path) {
        // Le nom des fichiers de `assets/` porte l'empreinte de leur contenu : ils ne changent jamais.
        let forever = path.starts_with("assets/");
        return serve(file, if forever { "public, max-age=31536000, immutable" } else { "no-cache" });
    }
    let last = path.rsplit('/').next().unwrap_or_default();
    if last.contains('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    match Built::get("index.html") {
        Some(index) => serve(index, "no-cache"),
        None => (StatusCode::SERVICE_UNAVAILABLE, Html(NOT_BUILT)).into_response(),
    }
}

fn serve(file: EmbeddedFile, cache: &'static str) -> Response {
    let mime = file.metadata.mimetype().to_string();
    let mime = if mime.starts_with("text/") { format!("{mime}; charset=utf-8") } else { mime };
    ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, cache.into())], file.data).into_response()
}
