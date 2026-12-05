"""La dictée : un enregistrement de la voix devient du texte.

C'est Gemini qui transcrit, par son modèle fait pour ça (`gemini-3.5-transcribe`,
API « interactions »). Le tuteur n'en sait rien : il ne reçoit que le texte, que
la personne a relu dans la zone de saisie avant de l'envoyer.

Réglages, par l'environnement :
    APPRENDRE_GEMINI_CLE             la clé d'API Gemini ; sans elle, pas de micro dans le front
    APPRENDRE_TRANSCRIPTION_MODELE   défaut : gemini-3.5-transcribe
    APPRENDRE_TRANSCRIPTION_LANGUE   défaut : fr-FR ; vide pour laisser le modèle détecter la langue
    APPRENDRE_TRANSCRIPTION_MODE     smart (défaut : sans les « euh » ni les faux départs, ponctué)
                                     ou verbatim (mot pour mot)
"""

import base64
import json
import os
import urllib.error
import urllib.request

ADRESSE = "https://generativelanguage.googleapis.com/v1beta/interactions"
TAILLE_MAX = 12_000_000  # octets d'audio : une demi-heure de parole et plus, sous les 20 Mo d'une requête
DELAI = 90  # secondes
VOCABULAIRE_MAX = 100  # au-delà, d'après la documentation, le vocabulaire aide moins
# Ce que Gemini compte pour une seconde de voix : son tarif dit 2 $ le million de jetons audio,
# « soit 0,003 $ la minute », donc 1 500 jetons la minute.
JETONS_PAR_SECONDE = 25

# Ce qu'un navigateur enregistre, et le nom sous lequel Gemini le connaît.
GENRES = {
    "audio/webm": "audio/webm",
    "audio/ogg": "audio/ogg",
    "audio/mp4": "audio/m4a",  # Safari
    "audio/m4a": "audio/m4a",
    "audio/x-m4a": "audio/m4a",
    "audio/aac": "audio/aac",
    "audio/mpeg": "audio/mpeg",
    "audio/wav": "audio/wav",
}


class Echec(Exception):
    """La transcription n'a pas abouti ; le message est fait pour être montré."""


def configuree():
    return bool(os.environ.get("APPRENDRE_GEMINI_CLE"))


def genre_connu(genre):
    """Le type de l'enregistrement tel que Gemini l'attend, ou None s'il n'est pas accepté."""
    return GENRES.get((genre or "").split(";")[0].strip().lower())


def requete(audio, genre, vocabulaire=()):
    """Le corps de la demande de transcription."""
    reglages = {"mode": os.environ.get("APPRENDRE_TRANSCRIPTION_MODE", "smart")}
    langue = os.environ.get("APPRENDRE_TRANSCRIPTION_LANGUE", "fr-FR").strip()
    if langue:
        reglages["language_codes"] = [langue]
    termes = [t for t in dict.fromkeys(" ".join(str(t).split()) for t in vocabulaire) if t][-VOCABULAIRE_MAX:]
    if termes:
        reglages["custom_vocabulary"] = termes
    return {
        "model": os.environ.get("APPRENDRE_TRANSCRIPTION_MODELE", "gemini-3.5-transcribe"),
        "input": [{"type": "audio", "data": base64.b64encode(audio).decode(), "mime_type": genre}],
        "generation_config": {"transcription_config": reglages},
    }


def texte_de(reponse):
    """Le texte transcrit, dans la réponse de l'API."""
    morceaux = []
    for etape in reponse.get("steps") or reponse.get("outputs") or []:
        contenus = etape.get("content") if isinstance(etape.get("content"), list) else [etape]
        morceaux += [c["text"] for c in contenus if isinstance(c, dict) and isinstance(c.get("text"), str)]
    return " ".join(m.strip() for m in morceaux if m.strip())


def duree_de(reponse):
    """La durée de l'enregistrement, en secondes, d'après les jetons audio que l'API dit avoir lus.

    None si la réponse ne les donne pas.
    """
    for lu in (reponse.get("usage") or {}).get("input_tokens_by_modality") or []:
        jetons = lu.get("tokens") if isinstance(lu, dict) and lu.get("modality") == "audio" else None
        if isinstance(jetons, (int, float)) and not isinstance(jetons, bool):
            return jetons / JETONS_PAR_SECONDE
    return None


def transcrire(audio, genre, vocabulaire=()):
    """Rend le texte dit dans l'enregistrement, et sa durée en secondes (None si Gemini ne la donne pas).

    `vocabulaire` : des termes attendus (les titres des nœuds).
    """
    demande = urllib.request.Request(
        ADRESSE,
        data=json.dumps(requete(audio, genre, vocabulaire)).encode(),
        headers={"Content-Type": "application/json", "x-goog-api-key": os.environ.get("APPRENDRE_GEMINI_CLE", "")},
    )
    try:
        with urllib.request.urlopen(demande, timeout=DELAI) as r:
            reponse = json.load(r)
    except urllib.error.HTTPError as e:
        try:
            detail = json.load(e)["error"]["message"]
        except Exception:
            detail = e.reason
        raise Echec(f"Gemini a refusé la transcription ({e.code}) : {detail}") from None
    except (OSError, ValueError) as e:
        raise Echec(f"Gemini ne répond pas : {e}") from None
    if reponse.get("status") not in (None, "completed"):
        raise Echec(f"La transcription n'a pas abouti ({reponse.get('status')}).")
    return texte_de(reponse), duree_de(reponse)
