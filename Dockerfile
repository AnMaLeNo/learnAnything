# learnAnything : le programme, sa page dedans, et le Claude Code qu'il lance pour le tuteur.
# L'image ne dépend d'aucun Claude installé sur la machine : sa version est fixée ici, et il se connecte par un jeton donné
# dans l'environnement (CLAUDE_CODE_OAUTH_TOKEN, voir le README).

FROM node:22-bookworm-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
RUN npm run build

FROM rust:1-bookworm AS programme
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY xtask xtask
COPY tuteur tuteur
COPY --from=web /web/dist web/dist
# Sur une petite machine qui sert en même temps, laisser des cœurs libres : --build-arg JOBS=2.
ARG JOBS=default
RUN cargo build --release --locked --jobs "$JOBS" --package learnanything --package bascule

# La reprise des données de la version d'avant : docker build --target bascule. À supprimer une fois la bascule faite.
FROM debian:bookworm-slim AS bascule
COPY --from=programme /src/target/release/bascule /usr/local/bin/bascule
ENTRYPOINT ["bascule"]

FROM debian:bookworm-slim
ARG CLAUDE_CODE=2.1.358

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10420 --create-home apprendre \
    && mkdir /donnees /claude \
    && chown apprendre: /donnees /claude

USER apprendre
RUN curl -fsSL https://claude.ai/install.sh | bash -s -- "$CLAUDE_CODE" \
    && /home/apprendre/.local/bin/claude --version

COPY --from=programme /src/target/release/learnanything /usr/local/bin/learnanything

# /donnees : la base et les voix. /claude : les sessions du tuteur.
ENV PATH=/home/apprendre/.local/bin:$PATH \
    APPRENDRE_ECOUTE=0.0.0.0:8420 \
    APPRENDRE_DONNEES=/donnees \
    CLAUDE_CONFIG_DIR=/claude \
    TZ=Europe/Paris
EXPOSE 8420
VOLUME ["/donnees", "/claude"]
CMD ["learnanything"]
