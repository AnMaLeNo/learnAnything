# learnAnything dans un conteneur : le back, et le Claude Code qu'il lance pour le tuteur.
# L'image ne dépend d'aucun Claude installé sur la machine : sa version est fixée ici, et il se
# connecte par un jeton donné dans l'environnement (CLAUDE_CODE_OAUTH_TOKEN, voir le README).
FROM python:3.13-slim

ARG CLAUDE_CODE=2.1.337

# /donnees : les parcours, les personnes, les dépenses. /claude : ce que Claude Code garde (ses sessions).
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10420 --create-home apprendre \
    && mkdir /donnees /claude \
    && chown apprendre: /donnees /claude

USER apprendre
RUN curl -fsSL https://claude.ai/install.sh | bash -s -- "$CLAUDE_CODE" \
    && /home/apprendre/.local/bin/claude --version

COPY back /app/back
COPY front /app/front
COPY tuteur /app/tuteur

ENV PATH=/home/apprendre/.local/bin:$PATH \
    APPRENDRE_DONNEES=/donnees \
    APPRENDRE_ECOUTE=0.0.0.0 \
    APPRENDRE_PORT=8420 \
    CLAUDE_CONFIG_DIR=/claude \
    DISABLE_AUTOUPDATER=1 \
    PYTHONDONTWRITEBYTECODE=1 \
    PYTHONUNBUFFERED=1
WORKDIR /app
EXPOSE 8420
VOLUME ["/donnees", "/claude"]
CMD ["python3", "back/serveur.py"]
