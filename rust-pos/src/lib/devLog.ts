/**
 * Solo en desarrollo: manda los errores de la interfaz al servidor de Vite, que los guarda en
 * un archivo (ver `uiLog` en `vite.config.ts`). Así un recorrido automático puede revisar si
 * alguna pantalla falló sin abrir el inspector. No se incluye en la app compilada.
 */
import { setTheme } from "./theme";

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

/** Orden del recorrido automático (`scripts/recorrido-visual.sh`), enviada a `/__zyra_cmd`. */
export type DevCommand = { tab?: string; theme?: string; period?: string; section?: string; scroll?: string };

/** Nombre del evento con el que las órdenes llegan a las pantallas. */
export const DEV_COMMAND = "zyra-dev";

/**
 * Escucha las órdenes del recorrido: el tema se aplica aquí; pantalla y periodo se reenvían
 * como evento del navegador para quien los maneja (`App`, `PeriodPicker`).
 */
export function startDevCommands(): void {
  import.meta.hot?.on("zyra:cmd", (data: DevCommand) => {
    if (data.theme === "light" || data.theme === "dark") setTheme(data.theme);
    if (data.scroll !== undefined) {
      // La pantalla se desplaza dentro de su propio contenedor: se mueve el más alto.
      const boxes = [...document.querySelectorAll<HTMLElement>("main .overflow-y-auto")];
      const box = boxes.sort((a, b) => b.scrollHeight - a.scrollHeight)[0];
      box?.scrollTo({ top: Number(data.scroll) * box.clientHeight * 0.92 });
    }
    window.dispatchEvent(new CustomEvent<DevCommand>(DEV_COMMAND, { detail: data }));
  });
}
