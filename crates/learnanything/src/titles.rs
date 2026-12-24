//! Les titres des notions : les comparer, et en tirer les mots par lesquels un texte les désigne.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Au-delà, ce qui est entre parenthèses est une explication, pas un autre nom.
const LONGEST_ALIAS: usize = 24;

/// Les espaces en trop retirés : un seul entre deux mots, aucun au bord.
pub fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le même texte sans accents ni majuscules.
pub fn plain(text: &str) -> String {
    tidy(text).nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase()
}

/// Deux titres pour la même notion : « Dérivée » et « derivee ».
pub fn same(a: &str, b: &str) -> bool {
    plain(a) == plain(b)
}

/// Le même titre, à un article ou une parenthèse près : « La pente » et « Pente (d'une droite) ».
pub fn alike(a: &str, b: &str) -> bool {
    let core = |title: &str| plain(&without_article(split(&tidy(title)).0));
    core(a) == core(b)
}

/// Un titre et ce qu'il dit entre parenthèses, à la fin.
fn split(title: &str) -> (&str, Option<&str>) {
    match title.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) {
        Some((name, aside)) => (name, Some(aside)),
        None => (title, None),
    }
}

/// Les mots qui désignent une notion dans un texte, d'après son titre. « Erreur absolue moyenne (MAE) » se dit « erreur
/// absolue moyenne » ou « MAE » ; « Variable (une lettre à la place d'un nombre) », seulement « variable ».
pub fn terms(title: &str) -> Vec<String> {
    let title = tidy(title);
    let (name, aside) = split(&title);
    let alias = aside.filter(|a| a.chars().count() <= LONGEST_ALIAS && a.split(' ').count() <= 3);
    [Some(name), alias].into_iter().flatten().map(without_article).filter(|t| t.chars().count() > 1).collect()
}

fn without_article(term: &str) -> String {
    for article in ["le ", "la ", "les ", "l'", "l’", "un ", "une ", "the ", "a ", "an "] {
        if let Some(start) = term.get(..article.len())
            && start.to_lowercase() == article
        {
            return term[article.len()..].to_string();
        }
    }
    term.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_titre_se_reconnait_sans_ses_accents_ni_sa_casse() {
        assert!(same("Dérivée", "  derivee "));
        assert!(!same("Dérivée", "Dérivable"));
    }

    #[test]
    fn un_titre_se_retrouve_a_un_article_pres() {
        assert!(alike("La pente", "Pente (d'une droite)") && alike("L'écriture f(x)", "Écriture f(x)"));
        assert!(!alike("La pente", "Le pendule"));
    }

    #[test]
    fn les_mots_d_une_notion() {
        let cases: [(&str, &[&str]); 9] = [
            ("Moyenne", &["Moyenne"]),
            ("La pente", &["pente"]),
            ("L'ordonnée à l'origine", &["ordonnée à l'origine"]),
            ("Erreur absolue moyenne (MAE)", &["Erreur absolue moyenne", "MAE"]),
            ("Nombres à virgule (décimaux)", &["Nombres à virgule", "décimaux"]),
            ("Variable (une lettre à la place d'un nombre)", &["Variable"]),
            // Ici les parenthèses sont le titre lui-même.
            ("Écriture f(x)", &["Écriture f(x)"]),
            ("Признак (feature)", &["Признак", "feature"]),
            ("x", &[]),
        ];
        for (title, expected) in cases {
            assert_eq!(terms(title), expected, "{title}");
        }
    }
}
