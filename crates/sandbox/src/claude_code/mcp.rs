//! Le côté Claude Code du serveur MCP que le programme sert au tuteur, en HTTP « streamable ».
//!
//! Relevé entre Claude Code 2.1.358 et ce serveur-ci : le vrai demande d'abord `server/discover`, et parle ensuite la version
//! du protocole qui se passe de session. Chaque demande dit tout d'elle-même.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};

const PROTOCOL: &str = "2026-07-28";
/// En secondes. Un serveur qui ne répond pas est perdu : le vrai aussi continue sans lui.
const PATIENCE: u64 = 10;

pub struct Mcp {
    url: String,
    headers: Vec<(String, String)>,
    requests: u64,
    /// Ses outils, tels qu'il les annonce.
    pub tools: Vec<Value>,
}

/// Ce qu'un outil a rendu.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub text: String,
    pub is_error: bool,
}

/// Le nom du serveur de cette configuration : le tuteur n'en a qu'un.
pub fn server_name(configuration: &Value) -> Result<&str> {
    let servers = configuration["mcpServers"].as_object().context("--mcp-config n'a pas de mcpServers")?;
    let mut names = servers.keys();
    match (names.next(), names.next()) {
        (Some(name), None) => Ok(name),
        _ => bail!("--mcp-config doit donner un serveur, et un seul"),
    }
}

impl Mcp {
    pub fn connect(server: &Value) -> Result<Self> {
        ensure!(server["type"] == "http", "le serveur MCP n'est pas en HTTP : {server}");
        let headers = server["headers"].as_object().into_iter().flatten();
        let mut mcp = Self {
            url: server["url"].as_str().context("le serveur MCP n'a pas d'adresse")?.into(),
            headers: headers.map(|(name, value)| (name.clone(), value.as_str().unwrap_or_default().into())).collect(),
            requests: 0,
            tools: Vec::new(),
        };
        let discovered = mcp.ask("server/discover", None, json!({}))?;
        let versions = discovered["supportedVersions"].as_array().context("il ne dit pas ses versions")?;
        ensure!(versions.contains(&json!(PROTOCOL)), "il ne parle pas {PROTOCOL}");
        let mut list = mcp.ask("tools/list", None, json!({}))?;
        mcp.tools = list["tools"].as_array_mut().map(std::mem::take).unwrap_or_default();
        Ok(mcp)
    }

    pub fn call(&mut self, tool: &str, input: &Value, id: &str) -> Result<Answer> {
        let known = self.tools.iter().any(|known| known["name"] == tool);
        ensure!(known, "le serveur MCP n'annonce pas d'outil « {tool} »");
        let params = json!({ "name": tool, "arguments": input,
            "_meta": { "claudecode/toolUseId": id, "progressToken": self.requests } });
        let result = self.ask("tools/call", Some(tool), params)?;
        let content = result["content"].as_array().into_iter().flatten();
        let texts: Vec<&str> = content.filter_map(|part| part["text"].as_str()).collect();
        Ok(Answer { text: texts.join("\n\n"), is_error: result["isError"] == true })
    }

    /// `name` : ce que vise la demande, si elle vise quelque chose.
    fn ask(&mut self, method: &str, name: Option<&str>, mut params: Value) -> Result<Value> {
        let id = self.requests;
        self.requests += 1;
        let meta = &mut params["_meta"];
        meta["io.modelcontextprotocol/protocolVersion"] = json!(PROTOCOL);
        meta["io.modelcontextprotocol/clientInfo"] =
            json!({ "name": "claude-code", "title": "Claude Code", "version": super::VERSION });
        meta["io.modelcontextprotocol/clientCapabilities"] = json!({ "roots": { "listChanged": true } });
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });

        let mut request = minreq::post(&self.url)
            .with_headers(self.headers.clone())
            .with_header("Content-Type", "application/json")
            .with_header("Accept", "application/json, text/event-stream")
            .with_header("Mcp-Protocol-Version", PROTOCOL)
            .with_header("Mcp-Method", method)
            .with_timeout(PATIENCE)
            .with_body(body.to_string());
        if let Some(name) = name {
            request = request.with_header("Mcp-Name", name);
        }
        let answer = request.send().context("le serveur MCP ne répond pas")?;
        ensure!(answer.status_code == 200, "{method} : le serveur MCP a répondu {}", answer.status_code);
        let mut answer = read(answer.as_str()?, id).with_context(|| format!("{method} : réponse illisible"))?;
        ensure!(answer["error"].is_null(), "{method} : {}", answer["error"]);
        Ok(answer["result"].take())
    }
}

/// La réponse à cette demande : du JSON, ou un flux d'évènements dont l'un la porte.
fn read(answer: &str, id: u64) -> Option<Value> {
    let events = answer.lines().filter_map(|line| line.strip_prefix("data:"));
    let messages = std::iter::once(answer).chain(events).filter_map(|text| serde_json::from_str::<Value>(text).ok());
    messages.into_iter().find(|message| message["id"] == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_reponse_vient_en_json_ou_par_un_flux() {
        let expected = json!({ "jsonrpc": "2.0", "id": 3, "result": {} });
        assert_eq!(read(&expected.to_string(), 3), Some(expected.clone()));
        let stream = format!("id: 0\nretry: 3000\ndata:\n\nevent: message\ndata: {expected}\n\n");
        assert_eq!(read(&stream, 3), Some(expected));
        assert_eq!(read(&stream, 4), None);
    }

    #[test]
    fn le_tuteur_n_a_qu_un_serveur() {
        assert_eq!(server_name(&json!({ "mcpServers": { "cours": {} } })).unwrap(), "cours");
        assert!(server_name(&json!({ "mcpServers": { "cours": {}, "autre": {} } })).is_err());
        assert!(server_name(&json!({ "mcpServers": {} })).is_err());
    }
}
