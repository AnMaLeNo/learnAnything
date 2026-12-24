//! Ce qui change dans les anciens textes : la question du tuteur a maintenant son encadré, et un parcours, sa langue.

use learnanything::api::Language;

/// Les espaces en trop retirés, comme les titres des notions sont enregistrés.
pub fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// « **Petite question :** combien font 2 + 3 ? », en fin de message, devient un bloc `> [!question]`.
pub fn question(message: &str) -> String {
    let lines: Vec<&str> = message.lines().collect();
    let Some((at, asked)) = lines.iter().enumerate().rev().find_map(|(at, line)| Some((at, label(line)?))) else {
        return message.to_string();
    };
    let before = lines[..at].join("\n");
    let quoted: Vec<String> = std::iter::once(asked)
        .chain(lines[at + 1..].iter().copied())
        .map(|line| if line.is_empty() { ">".to_string() } else { format!("> {line}") })
        .collect();
    format!("{}\n\n> [!question]\n{}", before.trim_end(), quoted.join("\n")).trim_start().to_string()
}

/// Ce qui suit « **Petite question :** » sur sa ligne, si elle commence ainsi.
fn label(line: &str) -> Option<&str> {
    let (label, asked) = line.trim_start().strip_prefix("**")?.split_once("**")?;
    let label = label.to_lowercase();
    let is_one = label.contains("question") || label.contains("вопрос");
    (is_one && label.chars().count() < 40).then(|| asked.trim_start_matches([' ', '\u{a0}', ':']))
}

/// La langue où le tuteur a écrit : on n'a vu que du français et du russe.
pub fn language<'a>(messages: impl Iterator<Item = &'a str>) -> Language {
    let (mut cyrillic, mut letters) = (0, 0);
    for letter in messages.flat_map(str::chars).filter(|c| c.is_alphabetic()) {
        letters += 1;
        cyrillic += usize::from(('\u{400}'..='\u{4ff}').contains(&letter));
    }
    if cyrillic * 2 > letters { Language::Ru } else { Language::Fr }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_question_prend_son_encadre() {
        let cases = [
            ("Bien.\n\n**Petite question :** calcule $2 + 3$.", "Bien.\n\n> [!question]\n> calcule $2 + 3$."),
            ("**Question :** a ?\n- un\n\n- deux", "> [!question]\n> a ?\n> - un\n>\n> - deux"),
            ("Да.\n\n**Вопрос попроще.** Сколько?", "Да.\n\n> [!question]\n> Сколько?"),
            ("**Petite question** : a ?", "> [!question]\n> a ?"),
            ("Rien à demander.", "Rien à demander."),
            ("**Attention** : la question est ailleurs.", "**Attention** : la question est ailleurs."),
        ];
        for (before, after) in cases {
            assert_eq!(question(before), after);
        }
    }

    #[test]
    fn la_langue_est_celle_du_tuteur() {
        assert_eq!(language(["Начнём с начала : feature."].into_iter()), Language::Ru);
        assert_eq!(language(["Commençons."].into_iter()), Language::Fr);
        assert_eq!(language(std::iter::empty()), Language::Fr);
    }
}
