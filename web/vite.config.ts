import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

// En développement, l'API est celle d'un vrai serveur : `cargo run`, ou celui que désigne LEARNANYTHING_SERVER.
const SERVER = process.env.LEARNANYTHING_SERVER ?? "http://127.0.0.1:8420";

/** KaTeX livre chaque police en trois formats. Tous les navigateurs visés lisent le premier : les autres pèseraient pour rien. */
const katexInWoff2: Plugin = {
  name: "katex-in-woff2",
  enforce: "pre",
  transform: {
    filter: { id: /katex\.min\.css$/ },
    handler: (css) => css.replace(/,url\([^)]+\.(?:woff|ttf)\) format\("\w+"\)/g, ""),
  },
};

export default defineConfig({
  plugins: [katexInWoff2, react(), tailwindcss()],
  server: {
    host: "127.0.0.1",
    proxy: { "/api": SERVER },
  },
  build: {
    // La politique de sécurité du serveur refuse ce qui est écrit dans la page : même un petit fichier reste un fichier.
    assetsInlineLimit: 0,
    // Les bibliothèques à part de l'appli : à chaque mise à jour, une page ouverte ne retélécharge que ce qui a changé.
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: "katex", test: /node_modules\/katex/ },
            { name: "bibliotheques", test: /node_modules/ },
          ],
        },
      },
    },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
    restoreMocks: true,
    // L'heure de la personne : les essais comparent des heures écrites.
    env: { TZ: "Europe/Paris" },
  },
});
