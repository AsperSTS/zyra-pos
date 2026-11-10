export type Theme = "light" | "dark";

const KEY = "zyra_theme";

/** Tema guardado en este equipo; claro por defecto (D4). Sin almacenamiento, claro. */
export function savedTheme(): Theme {
  try {
    return localStorage.getItem(KEY) === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

/** Pinta el tema en la raíz del documento. */
export function applyTheme(theme: Theme): void {
  document.documentElement.setAttribute("data-theme", theme);
  document.documentElement.classList.toggle("dark", theme === "dark");
}

/** Guarda y aplica el tema elegido. */
export function setTheme(theme: Theme): void {
  try {
    localStorage.setItem(KEY, theme);
  } catch {
    // Sin almacenamiento el tema dura hasta cerrar la app.
  }
  applyTheme(theme);
}
