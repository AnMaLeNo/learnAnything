//! Ce que le tuteur est en train d'écrire : le texte à montrer, et les notions qu'il y déclare apprises.
//!
//! Il le fait dans son message, sur une ligne à elle : `> [!appris] Addition`. Par un outil, ce serait plus régulier, mais la
//! réponse qui suit un appel d'outil reste retenue cinq à sept secondes avant d'arriver d'un bloc (mesuré le 24 décembre
//! 2026), et il y en aurait un presque à chaque message.

/// Ce qui ouvre la ligne, après `>`.
const MARK: &str = "[!appris]";

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// La suite du texte à montrer.
    Text(String),
    /// Le titre d'une notion apprise.
    Learned(String),
}

/// Un message en cours.
#[derive(Debug, Default)]
pub struct Speech {
    raw: String,
    /// Jusqu'où il a été rendu, en octets.
    read: usize,
    in_code: bool,
}

impl Speech {
    /// Ajoute la suite du message, et rend ce qu'on sait déjà en montrer. Une ligne qui pourrait déclarer une notion attend
    /// d'être finie.
    pub fn hear(&mut self, more: &str) -> Vec<Said> {
        self.raw.push_str(more);
        self.read_on(false)
    }

    /// Le message est fini : rend le reste, et repart à vide. `whole` est son texte entier, tel que Claude Code le redonne.
    pub fn end(&mut self, whole: &str) -> Vec<Said> {
        if let Some(missed) = whole.strip_prefix(self.raw.as_str()) {
            self.raw.push_str(missed);
        }
        let rest = self.read_on(true);
        *self = Self::default();
        rest
    }

    fn read_on(&mut self, finished: bool) -> Vec<Said> {
        let mut said = Vec::new();
        while self.read < self.raw.len() {
            let start = self.raw[..self.read].rfind('\n').map_or(0, |newline| newline + 1);
            let end = self.raw[self.read..].find('\n').map(|newline| self.read + newline + 1);
            let line = &self.raw[start..end.unwrap_or(self.raw.len())];
            if end.is_none() && !finished && !self.in_code && may_declare(line) {
                break;
            }
            // Une ligne déjà commencée à l'écran n'en est plus une.
            match declared(line).filter(|_| !self.in_code && start == self.read) {
                Some(title) => said.push(Said::Learned(title.to_string())),
                None => {
                    let shown = &self.raw[self.read..end.unwrap_or(self.raw.len())];
                    match said.last_mut() {
                        Some(Said::Text(text)) => text.push_str(shown),
                        _ => said.push(Said::Text(shown.to_string())),
                    }
                }
            }
            if end.is_some() && line.trim_start().starts_with("```") {
                self.in_code = !self.in_code;
            }
            self.read = end.unwrap_or(self.raw.len());
        }
        said
    }
}

/// Le titre que cette ligne déclare appris.
fn declared(line: &str) -> Option<&str> {
    let title = line.trim().strip_prefix('>')?.trim_start().strip_prefix(MARK)?.trim_matches(['*', ' ']);
    (!title.is_empty()).then_some(title)
}

/// Ce début de ligne peut encore devenir une déclaration.
fn may_declare(line: &str) -> bool {
    line.trim_start().strip_prefix('>').is_some_and(|quoted| {
        let quoted = quoted.trim_start();
        MARK.starts_with(quoted) || quoted.starts_with(MARK)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "C'est juste.\n\n> [!appris] Soustraction\n\n## Division\n\nPartager.\n\n> Une citation.\n\n\
        ```\n> [!appris] du code\n```\n\n> [!question]\n> Combien ?";

    fn text(text: &str) -> Said {
        Said::Text(text.into())
    }

    /// Le même message, reçu par bouts de `size` caractères, recollé.
    fn heard(size: usize) -> Vec<Said> {
        let mut speech = Speech::default();
        let letters: Vec<char> = MESSAGE.chars().collect();
        let mut said: Vec<Said> =
            letters.chunks(size).flat_map(|c| speech.hear(&c.iter().collect::<String>())).collect();
        said.extend(speech.end(MESSAGE));
        said.into_iter().fold(Vec::new(), |mut all, next| {
            match (all.last_mut(), next) {
                (Some(Said::Text(before)), Said::Text(after)) => before.push_str(&after),
                (_, next) => all.push(next),
            }
            all
        })
    }

    #[test]
    fn une_notion_declaree_coupe_le_message_en_deux() {
        let after = MESSAGE.split_once("Soustraction\n").unwrap().1;
        let expected = [text("C'est juste.\n\n"), Said::Learned("Soustraction".into()), text(after)];
        for size in [1, 2, 7, 50, 1000] {
            assert_eq!(heard(size), expected, "par bouts de {size}");
        }
    }

    #[test]
    fn rien_de_la_declaration_ne_se_voit_avant_qu_elle_soit_finie() {
        let mut speech = Speech::default();
        assert_eq!(speech.hear("Oui.\n> [!app"), [text("Oui.\n")]);
        assert_eq!(speech.hear("ris] La"), []);
        assert_eq!(speech.hear(" pente\nSuite"), [Said::Learned("La pente".into()), text("Suite")]);
        // La question, elle, s'écrit au fil de l'eau dès qu'on sait que ce n'est pas une déclaration.
        assert_eq!(speech.hear("\n> [!q"), [text("\n> [!q")]);
    }

    #[test]
    fn un_message_recu_d_un_bloc_se_lit_pareil() {
        let mut speech = Speech::default();
        assert_eq!(speech.end("> [!appris] **Addition**"), [Said::Learned("Addition".into())]);
        assert_eq!(speech.end("Bonjour."), [text("Bonjour.")], "le message suivant repart à vide");
        assert_eq!(speech.end("> [!appris]"), [text("> [!appris]")], "sans titre, ce n'est rien");
    }
}
