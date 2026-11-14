/**
 * Solo en desarrollo: manda los errores de la interfaz al servidor de Vite, que los guarda en
 * un archivo (ver `uiLog` en `vite.config.ts`). Así un recorrido automático puede revisar si
 * alguna pantalla falló sin abrir el inspector. No se incluye en la app compilada.
 */
function send(kind: string, detail: unknown): void {
  const text = detail instanceof Error ? `${detail.message} ${detail.stack ?? ""}` : String(detail);
  void fetch("/__zyra_log", { method: "POST", body: `${kind}: ${text}`.slice(0, 4000) }).catch(() => undefined);
}

export function startDevLog(): void {
  window.addEventListener("error", (event) => send("error", event.error ?? event.message));
  window.addEventListener("unhandledrejection", (event) => send("promesa sin atrapar", event.reason));
  const original = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    send("console.error", args.map(String).join(" "));
    original(...args);
  };
}
