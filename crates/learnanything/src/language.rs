//! Les langues d'un parcours : leur nom pour le tuteur, leur code pour la dictée.

use crate::api::Language;

impl Language {
    pub const ALL: [Self; 14] = [
        Self::Fr,
        Self::En,
        Self::Es,
        Self::De,
        Self::It,
        Self::Pt,
        Self::Nl,
        Self::Pl,
        Self::Ru,
        Self::Uk,
        Self::Ar,
        Self::Tr,
        Self::Zh,
        Self::Ja,
    ];

    pub fn code(self) -> &'static str {
        self.about().0
    }

    /// Son nom en français, comme le lit le tuteur.
    pub fn name(self) -> &'static str {
        self.about().1
    }

    /// Le code que Gemini attend. Il n'a pas l'espagnol d'Espagne ni d'arabe autre qu'égyptien.
    pub fn spoken(self) -> &'static str {
        self.about().2
    }

    fn about(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Fr => ("fr", "français", "fr-FR"),
            Self::En => ("en", "anglais", "en-US"),
            Self::Es => ("es", "espagnol", "es-419"),
            Self::De => ("de", "allemand", "de-DE"),
            Self::It => ("it", "italien", "it-IT"),
            Self::Pt => ("pt", "portugais", "pt-PT"),
            Self::Nl => ("nl", "néerlandais", "nl-NL"),
            Self::Pl => ("pl", "polonais", "pl-PL"),
            Self::Ru => ("ru", "russe", "ru-RU"),
            Self::Uk => ("uk", "ukrainien", "uk-UA"),
            Self::Ar => ("ar", "arabe", "ar-EG"),
            Self::Tr => ("tr", "turc", "tr-TR"),
            Self::Zh => ("zh", "chinois", "cmn-Hans-CN"),
            Self::Ja => ("ja", "japonais", "ja-JP"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_code_garde_dans_la_base_est_celui_de_l_api() {
        for language in Language::ALL {
            assert_eq!(serde_json::to_value(language).unwrap(), language.code());
        }
    }
}
