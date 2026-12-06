# learnAnything dans un conteneur : le back, le front, et le Claude Code que le back lance pour le tuteur.
# L'image ne dépend d'aucun Claude installé sur la machine : sa version est fixée ici, et il se
# connecte par un jeton donné dans l'environnement (CLAUDE_CODE_OAUTH_TOKEN, voir le README).

# Le front : TypeScript, assemblé par Vite.
FROM node:22-bookworm-slim AS front
WORKDIR /front
COPY front/package.json front/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY front ./
RUN npm run build

# Le back : un seul programme, qui sert aussi les nœuds au tuteur.
FROM rust:1-bookworm AS back
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
COPY tuteur tuteur
# Sur une petite machine qui sert en même temps, on peut laisser des cœurs libres : --build-arg CARGO_BUILD_JOBS=2.
ARG CARGO_BUILD_JOBS
RUN cargo build --release --locked

FROM debian:bookworm-slim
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

COPY --from=back /src/target/release/learnanything /usr/local/bin/learnanything
COPY --from=front /front/dist /app/front

ENV PATH=/home/apprendre/.local/bin:$PATH \
    APPRENDRE_DONNEES=/donnees \
    APPRENDRE_FRONT=/app/front \
    APPRENDRE_ECOUTE=0.0.0.0 \
    APPRENDRE_PORT=8420 \
    CLAUDE_CONFIG_DIR=/claude \
    DISABLE_AUTOUPDATER=1
EXPOSE 8420
VOLUME ["/donnees", "/claude"]
CMD ["learnanything"]
