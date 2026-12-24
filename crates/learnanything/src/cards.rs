//! La fiche d'une notion, tirée des messages où le tuteur l'a expliquée : ce qu'il a écrit entre son titre et sa question.
//!
//! La lui faire réécrire coûterait deux fois l'explication, et autant d'attente avant que la leçon continue.

use crate::titles;

/// Ce que ces messages, du plus ancien au plus récent, disent de cette notion : une explication reprise sous un autre angle
/// complète la première. `None` si aucun ne l'explique sous ce titre.
pub fn explanation<'a>(messages: impl IntoIterator<Item = &'a str>, title: &str) -> Option<String> {
    let parts: Vec<String> = messages.into_iter().filter_map(|message| section(message, title)).collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

fn section(message: &str, title: &str) -> Option<String> {
    let mut in_code = false;
    let mut level = 0;
    let mut kept: Vec<&str> = Vec::new();
    for line in message.lines() {
        let fence = line.trim_start().starts_with("```");
        let heading = if in_code || fence { None } else { heading(line) };
        let question = !in_code && is_question(line);
        in_code ^= fence;
        match heading {
            _ if level > 0 && question => break,
            Some((depth, _)) if level > 0 && depth <= level => break,
            Some((depth, name)) if level == 0 && titles::alike(name, title) => level = depth,
            _ if level > 0 => kept.push(line),
            _ => {}
        }
    }
    let text = kept.join("\n").trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Le rang et le texte d'un titre Markdown.
fn heading(line: &str) -> Option<(usize, &str)> {
    let depth = line.bytes().take_while(|byte| *byte == b'#').count();
    let name = line.get(depth..)?.strip_prefix(' ')?;
    (1..=6).contains(&depth).then(|| (depth, name.trim_matches(['#', '*', ' '])))
}

fn is_question(line: &str) -> bool {
    line.trim_start().strip_prefix('>').is_some_and(|quoted| quoted.trim().eq_ignore_ascii_case("[!question]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGE: &str = "Oui : $12 - 8 = 4$.\n\n## La multiplication\n\nMultiplier, c'est additionner.\n\n\
        ```svg\n<svg>\n## pas un titre\n> [!question]\n</svg>\n```\n\n### Un détail\n\nL'ordre ne change rien.\n\n\
        > [!question]\n> Combien font 5 fois 6 ?\n\nÀ toi.";

    #[test]
    fn la_fiche_va_du_titre_a_la_question() {
        let card = explanation([MESSAGE], "Multiplication").unwrap();
        assert!(card.starts_with("Multiplier, c'est additionner."), "{card}");
        assert!(card.contains("## pas un titre") && card.contains("### Un détail"), "le dessin et les détails y sont");
        assert!(card.ends_with("L'ordre ne change rien."), "ni la question, ni ce qui la suit : {card}");
        assert!(!card.contains("12 - 8"), "ni le retour sur la réponse d'avant");
    }

    #[test]
    fn une_autre_notion_du_meme_message_n_y_est_pas() {
        let two = "## Addition\n\nRéunir.\n\n## Soustraction (retirer)\n\nRetirer.";
        assert_eq!(explanation([two], "Addition").as_deref(), Some("Réunir."));
        assert_eq!(explanation([two], "Soustraction").as_deref(), Some("Retirer."));
        assert_eq!(explanation([two], "Division"), None);
        assert_eq!(explanation(["## Addition\n\n> [!question]\n> 2 + 3 ?"], "Addition"), None, "un titre sans rien");
    }

    #[test]
    fn une_explication_reprise_complete_la_premiere() {
        let messages = ["## Division\n\nPartager.", "Bonne question.", "## La division\n\nOu : combien de fois ?"];
        assert_eq!(explanation(messages, "Division").as_deref(), Some("Partager.\n\nOu : combien de fois ?"));
    }
}
