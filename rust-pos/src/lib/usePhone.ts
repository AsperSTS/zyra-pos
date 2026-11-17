import { useSyncExternalStore } from "react";

/** Ancho a partir del cual se usa el diseño de escritorio (igual que `md:` de Tailwind). */
const QUERY = "(max-width: 767px)";

function media(): MediaQueryList | null {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(QUERY) : null;
}

function subscribe(onChange: () => void): () => void {
  const list = media();
  if (!list) return () => {};
  list.addEventListener("change", onChange);
  return () => list.removeEventListener("change", onChange);
}

/** `true` en teléfono. Sin `matchMedia` (pruebas) se asume escritorio. */
export function isPhone(): boolean {
  return media()?.matches ?? false;
}

/**
 * Teléfono y escritorio son diseños distintos (DESIGN.md, «Teléfono»): con este gancho una
 * pantalla dibuja solo el que toca, en vez de dibujar los dos y ocultar uno con CSS.
 */
export function usePhone(): boolean {
  return useSyncExternalStore(subscribe, isPhone, () => false);
}
