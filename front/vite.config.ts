import { defineConfig } from "vite";

// Deux pages : l'appli, et la gestion (pour le propriétaire). Les adresses sont relatives : le back
// sert le tout à la racine, quel que soit le nom d'hôte.
export default defineConfig({
  base: "./",
  build: {
    rollupOptions: { input: { index: "index.html", gestion: "gestion.html" } },
  },
  // En développement, l'API est celle d'un back lancé à côté (`cargo run`).
  server: { proxy: { "/api": "http://127.0.0.1:8420" } },
});
