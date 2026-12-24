//! La fiche d'une notion, tirée des messages où le tuteur l'a expliquée : ce qu'il a écrit entre son titre et sa question.
//!
//! La lui faire réécrire coûterait deux fois l'explication, et autant d'attente avant que la leçon continue.

use crate::markdown::{Fences, callout, heading};
use crate::titles;

/// Ce que ces messages, du plus ancien au plus récent, disent de cette notion : une explication reprise sous un autre angle
/// complète la première. `None` si aucun ne l'explique sous ce titre, à un article ou une parenthèse près.
pub fn explanation(messages: &[&str], title: &str) -> Option<String> {
    let under = |matches: fn(&str, &str) -> bool| {
        let parts: Vec<String> =
            messages.iter().filter_map(|message| section(message, |t| matches(t, title))).collect();
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    };
    // Exactement ce titre d'abord : « Variance (population) » n'est pas « Variance (échantillon) ».
    under(titles::same).or_else(|| under(titles::alike))
}

fn section(message: &str, wanted: impl Fn(&str) -> bool) -> Option<String> {
    let mut fences = Fences::default();
    let mut level = None;
    let mut kept: Vec<&str> = Vec::new();
    for line in message.lines() {
        if fences.covers(line) {
            if level.is_some() {
                kept.push(line);
            }
            continue;
        }
        match (level, heading(line)) {
            (None, Some((depth, name))) if wanted(name) => level = Some(depth),
            (None, _) => {}
            (Some(level), Some((depth, _))) if depth <= level => break,
            (Some(_), _) if callout(line, "question").is_some() => break,
            // Une autre notion déclarée là n'est pas de l'explication.
            (Some(_), _) if callout(line, "appris").is_some() => {}
            (Some(_), _) => kept.push(line),
        }
    }
    let text = kept.join("\n").trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "Oui : $12 - 8 = 4$.\n\n> [!appris] Soustraction\n\n## La multiplication\n\nMultiplier, c'est \
        additionner.\n\n```svg\n<svg>\n## pas un titre\n> [!question]\n</svg>\n```\n\n### Un détail\n\nL'ordre ne change \
        rien.\n\n> [!question] Combien font 5 fois 6 ?\n\nÀ toi.";

    #[test]
    fn la_fiche_va_du_titre_a_la_question() {
        let card = explanation(&[MESSAGE], "Multiplication").unwrap();
        assert!(card.starts_with("Multiplier, c'est additionner."), "{card}");
        assert!(card.contains("## pas un titre") && card.contains("### Un détail"), "le dessin et les détails y sont");
        assert!(card.ends_with("L'ordre ne change rien."), "ni la question, ni ce qui la suit : {card}");
        assert!(!card.contains("12 - 8"), "ni le retour sur la réponse d'avant");
    }

    #[test]
    fn une_autre_notion_du_meme_message_n_y_est_pas() {
        let two = "## Addition\n\nRéunir.\n\n## Soustraction (retirer)\n\nRetirer.";
        assert_eq!(explanation(&[two], "Addition").as_deref(), Some("Réunir."));
        assert_eq!(explanation(&[two], "Soustraction").as_deref(), Some("Retirer."));
        assert_eq!(explanation(&[two], "Division"), None);
        assert_eq!(explanation(&["## Addition\n\n> [!question]\n> 2 + 3 ?"], "Addition"), None, "un titre sans rien");
    }

    #[test]
    fn une_explication_reprise_complete_la_premiere() {
        let messages = ["## Division\n\nPartager.", "Bonne question.", "## Division\n\nOu : combien de fois ?"];
        assert_eq!(explanation(&messages, "Division").as_deref(), Some("Partager.\n\nOu : combien de fois ?"));
    }

    #[test]
    fn deux_notions_au_nom_voisin_ont_chacune_la_leur() {
        let messages = ["## Variance (population)\n\nPar N.", "## Variance (échantillon)\n\nPar N - 1."];
        assert_eq!(explanation(&messages, "Variance (échantillon)").as_deref(), Some("Par N - 1."));
        let sigmas = ["## Symbole Σ\n\nLa somme.", "## Symbole σ\n\nL'écart-type."];
        assert_eq!(explanation(&sigmas, "Symbole σ").as_deref(), Some("L'écart-type."));
    }
}
