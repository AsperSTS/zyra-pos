export type SettingsSection = "general" | "equipos" | "impresion" | "datos" | "mantenimiento";

const KEY = "zyra_settings_section";
const SECTIONS: SettingsSection[] = ["general", "equipos", "impresion", "datos", "mantenimiento"];

/** Última sección abierta en esta sesión; "general" si no hay o el almacenamiento falla. */
export function savedSection(): SettingsSection {
  try {
    const value = sessionStorage.getItem(KEY);
    return SECTIONS.find((s) => s === value) ?? "general";
  } catch {
    return "general";
  }
}

/** Recuerda la sección para que Ajustes se abra ahí (por ejemplo, desde la barra de conexión). */
export function rememberSection(section: SettingsSection): void {
  try {
    sessionStorage.setItem(KEY, section);
  } catch {
    // Sin almacenamiento, Ajustes abre en General.
  }
}
