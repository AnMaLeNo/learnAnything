//! Les notions que le tuteur déclare apprises dans son message, seules sur leur ligne : `> [!appris] Addition`.
//!
//! Par un outil, ce serait plus régulier. Mais la réponse qui suit un appel d'outil reste retenue cinq à sept secondes avant
//! d'arriver d'un bloc (mesuré le 24 décembre 2026), et il y en aurait un presque à chaque message.

use crate::markdown::{Fences, callout};
use crate::titles::tidy;

/// Le message en cours, lu à mesure qu'il s'écrit.
#[derive(Debug, Default)]
pub struct Speech {
    /// Le début de la ligne en cours.
    line: String,
    fences: Fences,
    declared: Vec<String>,
}

impl Speech {
    /// Lit la suite du message, et rend les notions que ses lignes finies déclarent.
    pub fn hear(&mut self, more: &str) -> Vec<String> {
        let before = self.declared.len();
        for part in more.split_inclusive('\n') {
            self.line.push_str(part);
            if part.ends_with('\n') {
                self.close_line();
            }
        }
        self.declared[before..].to_vec()
    }

    /// Le message est fini, et voici son texte entier : il fait foi. Rend les notions qui n'avaient pas encore été rendues.
    pub fn end(&mut self, whole: &str) -> Vec<String> {
        let given = std::mem::take(self).declared;
        self.hear(whole);
        self.close_line();
        std::mem::take(self).declared.into_iter().filter(|title| !given.contains(title)).collect()
    }

    fn close_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        if self.fences.covers(&line) {
            return;
        }
        let title = callout(&line, "appris").map(|title| tidy(title.trim_matches('*')));
        if let Some(title) = title.filter(|title| !title.is_empty()) {
            self.declared.push(title);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "C'est juste.\n\n> [!appris] Soustraction\n\n## Division\n\n```\n> [!appris] du code\n```\n\n\
        > [!question]\n> Combien ?\n\n> [!appris]\n>[!Appris] **La  pente**";

    #[test]
    fn une_notion_se_declare_ou_que_le_texte_soit_coupe() {
        let letters: Vec<char> = MESSAGE.chars().collect();
        for size in [1, 2, 7, 50, 1000] {
            let mut speech = Speech::default();
            let mut declared: Vec<String> =
                letters.chunks(size).flat_map(|piece| speech.hear(&piece.iter().collect::<String>())).collect();
            assert_eq!(declared, ["Soustraction"], "la dernière ligne n'est pas finie");
            declared.extend(speech.end(MESSAGE));
            assert_eq!(declared, ["Soustraction", "La pente"], "par bouts de {size}");
        }
    }

    #[test]
    fn le_texte_entier_fait_foi() {
        let mut speech = Speech::default();
        assert_eq!(speech.hear("> [!appris] Addition\n> [!appris] Sou"), ["Addition"]);
        // Claude Code a recommencé son message : ce qui a déjà été rendu ne l'est pas deux fois.
        assert_eq!(speech.end("Oui.\n> [!appris] Addition\n> [!appris] Soustraction"), ["Soustraction"]);
        assert_eq!(speech.end("> [!appris] Addition"), ["Addition"], "le message suivant repart à vide");
    }
}
