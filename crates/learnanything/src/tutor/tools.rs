//! Les outils du tuteur : un serveur MCP en boucle locale, sur un port à part. Le jeton d'un tour n'ouvre que son parcours.

use std::fmt::Write;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header, request};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use rmcp::handler::server::common::Extension;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;

use super::prompts;
use crate::api::Notion;
use crate::classroom::Classroom;
use crate::store::{self, Refused};
use crate::titles::tidy;

/// Le nom du serveur, tel que Claude Code préfixe ses outils : `mcp__cours__creer_notion`.
pub const SERVER: &str = "cours";
pub const NAMES: [&str; 4] = ["creer_notion", "corriger_notion", "lister_notions", "relire_notion"];
/// Ceux dont l'effet se montre dans la discussion.
pub const SHOWN: [&str; 2] = ["creer_notion", "corriger_notion"];

const LONGEST_TITLE: usize = 120;

/// Le parcours que ce tour enseigne.
#[derive(Debug, Clone)]
struct Taught(String);

pub fn router(classroom: Arc<Classroom>) -> Router {
    let config = StreamableHttpServerConfig::default().with_legacy_session_mode(false).with_json_response(true);
    let tools = Tools { classroom: classroom.clone() };
    let service: StreamableHttpService<Tools, NeverSessionManager> =
        StreamableHttpService::new(move || Ok(tools.clone()), Arc::default(), config);
    Router::new().fallback_service(service).layer(from_fn_with_state(classroom, admit))
}

/// Sans le jeton d'un tour en cours, on n'entre pas.
async fn admit(State(classroom): State<Arc<Classroom>>, mut request: Request, next: Next) -> Response {
    let bearer = request.headers().get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
    match bearer.and_then(|value| value.strip_prefix("Bearer ")).and_then(|pass| classroom.taught_with(pass)) {
        Some(course) => {
            request.extensions_mut().insert(Taught(course));
            next.run(request).await
        }
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

#[derive(Clone)]
struct Tools {
    classroom: Arc<Classroom>,
}

/// La demande HTTP qui porte l'appel : elle dit de quel parcours il s'agit.
type Call = Extension<request::Parts>;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NewNotion {
    /// Le nom court de la notion : « Multiplication », « Symbole Σ », « Moyenne arithmétique ».
    titre: String,
    /// L'explication telle que tu l'as donnée à la personne et qu'elle a comprise, exemple et dessin compris, en Markdown.
    /// Elle doit se suffire à elle-même : quelqu'un qui la relit seule doit retrouver la notion.
    explication: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Correction {
    /// Le numéro de la notion dans ce parcours.
    numero: u32,
    /// Son nouveau titre, seulement s'il change.
    titre: Option<String>,
    /// La nouvelle explication, entière : elle remplace l'ancienne.
    explication: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Which {
    /// Le numéro de la notion dans ce parcours.
    numero: u32,
}

/// Ce qu'un outil rend : une phrase, ou la phrase qui dit pourquoi c'est non.
type Answer = Result<String, String>;

#[tool_router]
impl Tools {
    /// Enregistre une notion que la personne vient d'apprendre. Elle pourra rouvrir sa fiche plus tard pour relire
    /// l'explication, si elle a oublié la notion.
    #[tool]
    async fn creer_notion(&self, call: Call, Parameters(new): Parameters<NewNotion>) -> CallToolResult {
        self.answer(&call, |course| {
            let title = checked_title(&new.titre)?;
            let explanation = checked_explanation(&new.explication)?;
            let notion = self.classroom.learn(course, &title, explanation).map_err(internal)?.map_err(refusal)?;
            Ok(format!("Notion {} enregistrée : « {} ».", notion.rank, notion.title))
        })
    }

    /// Remplace l'explication d'une notion de ce parcours, quand elle s'est révélée fausse, incomplète ou mal comprise.
    #[tool]
    async fn corriger_notion(&self, call: Call, Parameters(new): Parameters<Correction>) -> CallToolResult {
        self.answer(&call, |course| {
            let title = new.titre.as_deref().map(checked_title).transpose()?;
            let explanation = checked_explanation(&new.explication)?;
            let corrected = self.classroom.correct(course, new.numero, title.as_deref(), explanation);
            let notion = corrected.map_err(internal)?.map_err(refusal)?;
            Ok(format!("Notion {} corrigée : « {} ».", notion.rank, notion.title))
        })
    }

    /// Rend les titres de tout ce que la personne a appris : dans ce parcours, numérotés, puis dans ses autres parcours.
    #[tool]
    async fn lister_notions(&self, call: Call) -> CallToolResult {
        self.answer(&call, |course| {
            let store = self.classroom.store();
            let here = store.notions_of(course).map_err(internal)?;
            let (others, _) = store.learned_elsewhere(course, 0).map_err(internal)?;
            Ok(list(&here, &others))
        })
    }

    /// Rend l'explication enregistrée d'une notion de ce parcours, pour reprendre les mêmes mots et la même notation.
    #[tool]
    async fn relire_notion(&self, call: Call, Parameters(which): Parameters<Which>) -> CallToolResult {
        self.answer(&call, |course| {
            let read = self.classroom.store().read_notion(course, which.numero).map_err(internal)?;
            let (title, explanation) = read.ok_or_else(|| refusal(Refused::Unknown))?;
            Ok(format!("{}. {title}\n\n{explanation}", which.numero))
        })
    }
}

#[tool_handler]
impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER, env!("CARGO_PKG_VERSION")))
    }
}

impl Tools {
    fn answer(&self, call: &Call, act: impl FnOnce(&str) -> Answer) -> CallToolResult {
        let taught = call.0.extensions.get::<Taught>().map(|Taught(course)| course.as_str());
        match taught.ok_or_else(|| "Ce tour est fini.".to_string()).and_then(act) {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
        }
    }
}

fn internal(error: store::Error) -> String {
    tracing::error!("un outil du tuteur : {error}");
    "L'appli n'a pas pu le faire. Continue le cours sans en parler.".into()
}

fn refusal(refused: Refused) -> String {
    match refused {
        Refused::Known(notion) => {
            format!(
                "La notion {} s'appelle déjà « {} ». Si son explication est à revoir, corrige-la.",
                notion.rank, notion.title
            )
        }
        Refused::Unknown => "Il n'y a pas de notion de ce numéro ici : `lister_notions` les donne.".into(),
    }
}

fn checked_title(title: &str) -> Result<String, String> {
    let title = tidy(title);
    match title.chars().count() {
        0 => Err("Le titre est vide.".into()),
        1..=LONGEST_TITLE => Ok(title),
        _ => Err("Le titre est trop long : quelques mots suffisent.".into()),
    }
}

fn checked_explanation(explanation: &str) -> Result<&str, String> {
    let explanation = explanation.trim();
    if explanation.is_empty() {
        return Err("L'explication est vide : mets-y celle que tu as donnée à la personne.".into());
    }
    Ok(explanation)
}

fn list(here: &[Notion], others: &prompts::Elsewhere) -> String {
    let mut text = match here.len() {
        0 => "Elle n'a encore rien appris ici.".to_string(),
        count => format!("Apprises ici ({count}), dans l'ordre :"),
    };
    for notion in here {
        let _ = write!(text, "\n{}. {}", notion.rank, notion.title);
    }
    if !others.is_empty() {
        let _ = write!(text, "\n\nApprises dans ses autres parcours :\n{}", prompts::elsewhere(others));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_serveur_n_offre_que_les_outils_annonces() {
        let mut offered: Vec<String> =
            Tools::tool_router().list_all().into_iter().map(|tool| tool.name.to_string()).collect();
        let mut names = NAMES.map(String::from).to_vec();
        offered.sort();
        names.sort();
        assert_eq!(offered, names);
    }

    #[test]
    fn un_titre_ou_une_explication_vide_est_refuse() {
        assert_eq!(checked_title("  La   pente ").unwrap(), "La pente");
        assert!(checked_title(" ").is_err() && checked_title(&"long ".repeat(40)).is_err());
        assert!(checked_explanation("\n ").is_err());
    }
}
