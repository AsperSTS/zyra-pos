import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "node",
    // La prueba de contraste lee los colores de index.css como texto.
    css: { include: [/index\.css/] },
  },
});
