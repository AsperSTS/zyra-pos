import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";

// @ts-expect-error type error without @types/node package
import { appendFileSync, mkdirSync } from "node:fs";
// @ts-expect-error type error without @types/node package
import { dirname } from "node:path";
import type { Plugin } from "vite";

const host = process.env.TAURI_DEV_HOST;

/**
 * Solo en desarrollo: guarda en un archivo los errores de la interfaz (WKWebView no deja ver
 * su consola desde fuera). La app los manda a `/__zyra_log`; el archivo lo fija `ZYRA_UI_LOG`
 * (ver `scripts/dev-eleventa.sh`). También recibe las órdenes del recorrido (`/__zyra_cmd`).
 * En la app compilada estas rutas no existen.
 */
function uiLog(): Plugin {
  const file: string | undefined = process.env.ZYRA_UI_LOG;
  return {
    name: "zyra-ui-log",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use("/__zyra_log", (req, res) => {
        let body = "";
        req.on("data", (chunk: unknown) => {
          if (body.length < 8000) body += String(chunk);
        });
        req.on("end", () => {
          if (file) {
            mkdirSync(dirname(file), { recursive: true });
            appendFileSync(file, `${new Date().toISOString()} ${body.replace(/\s+/g, " ")}\n`);
          }
          res.statusCode = 204;
          res.end();
        });
      });
      // Órdenes del recorrido automático: `/__zyra_cmd?tab=inventario&theme=dark&period=2026-04`.
      // Llegan a la app por el canal de recarga en caliente; así el recorrido no depende de
      // clics por coordenadas (con dos monitores caían en otro botón).
      server.middlewares.use("/__zyra_cmd", (req, res) => {
        const query = new URLSearchParams((req.url ?? "").split("?")[1] ?? "");
        server.ws.send("zyra:cmd", Object.fromEntries(query));
        res.statusCode = 204;
        res.end();
      });
    },
  };
}

export default defineConfig(() => ({
  plugins: [react(), tailwindcss(), uiLog()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**", "**/graphify-out/**"],
    },
  },
}));
