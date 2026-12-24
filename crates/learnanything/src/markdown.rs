//! Le peu de Markdown qu'on lit dans les messages du tuteur : les titres, les blocs de code, ses deux encadrés.

/// Suit les blocs de code d'un texte, ligne après ligne.
#[derive(Debug, Default)]
pub struct Fences {
    /// Le caractère et la longueur de la ligne qui a ouvert le bloc en cours.
    open: Option<(char, usize)>,
}

impl Fences {
    /// Lit la ligne suivante. Vrai si elle appartient à un bloc de code, lignes d'ouverture et de fin comprises.
    pub fn covers(&mut self, line: &str) -> bool {
        let line = line.trim();
        let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'));
        let length = line.chars().take_while(|c| Some(*c) == mark).count();
        let rest = &line[length..];
        match (self.open, mark) {
            (Some((mark, longest)), found) => {
                if found == Some(mark) && length >= longest && rest.is_empty() {
                    self.open = None;
                }
                true
            }
            // « ```code``` » sur une seule ligne n'ouvre rien.
            (None, Some(mark)) if length >= 3 && !(mark == '`' && rest.contains('`')) => {
                self.open = Some((mark, length));
                true
            }
            (None, _) => false,
        }
    }
}

/// Le rang et le texte d'un titre : `## La division ##` donne 2 et « La division ».
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let depth = line.bytes().take_while(|byte| *byte == b'#').count();
    let name = line.get(depth..)?.strip_prefix(' ')?.trim();
    // Des dièses à la fin ferment le titre s'ils en sont séparés : « C# » est un nom.
    let name = match name.trim_end_matches('#') {
        "" => "",
        kept if kept.len() < name.len() && kept.ends_with(' ') => kept.trim_end(),
        _ => name,
    };
    (1..=6).contains(&depth).then(|| (depth, name.trim_matches('*').trim()))
}

/// Ce qui suit la marque d'un encadré, `> [!marque]`, sur sa ligne.
pub fn callout<'a>(line: &'a str, mark: &str) -> Option<&'a str> {
    let quoted = line.trim_start().strip_prefix('>')?.trim_start().strip_prefix("[!")?;
    let (name, rest) = quoted.split_once(']')?;
    name.trim().eq_ignore_ascii_case(mark).then(|| rest.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_bloc_de_code_se_ferme_comme_il_s_est_ouvert() {
        let covered = |text: &str| {
            let mut fences = Fences::default();
            text.lines().map(|line| u8::from(fences.covers(line)).to_string()).collect::<String>()
        };
        assert_eq!(covered("a\n```svg\n<svg>\n```\nb"), "01110");
        assert_eq!(covered("````\n```\n````\nb"), "1110", "un bloc plus long en contient un plus court");
        assert_eq!(covered("~~~\n```\n~~~\nb"), "1110");
        assert_eq!(covered("```code``` sur une ligne\nb"), "00");
        assert_eq!(covered("  ```\n  a\n  ```\nb"), "1110", "dans une liste");
    }

    #[test]
    fn un_titre_se_lit_sans_ses_marques() {
        assert_eq!(heading("## La division"), Some((2, "La division")));
        assert_eq!(heading("### **Note** ###"), Some((3, "Note")));
        assert_eq!(heading("## C#"), Some((2, "C#")));
        assert_eq!((heading("#pas un titre"), heading("####### non")), (None, None));
    }

    #[test]
    fn un_encadre_se_reconnait_a_sa_marque() {
        assert_eq!(callout("> [!appris] La pente ", "appris"), Some("La pente"));
        assert_eq!(callout(" >[!Question]", "question"), Some(""));
        assert_eq!(callout("> [!question] Combien ?", "appris"), None);
        assert_eq!(callout("> Une citation", "question"), None);
    }
}
