import { describe, expect, it } from "vitest";

const sources = import.meta.glob(["../**/*.tsx", "!../**/*.test.*"], {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/** Fin de la etiqueta de apertura que empieza en `start`: el primer `>` fuera de llaves y comillas. */
function openingTagEnd(source: string, start: number): number {
  let depth = 0;
  let quote = "";
  for (let i = start; i < source.length; i++) {
    const c = source[i]!;
    if (quote) {
      if (c === quote) quote = "";
    } else if (c === '"' || c === "'" || (c === "`" && depth > 0)) {
      quote = c;
    } else if (c === "{") {
      depth++;
    } else if (c === "}") {
      depth--;
    } else if (c === ">" && depth === 0) {
      return i;
    }
  }
  return -1;
}

/**
 * Botones (`<button>` y `<Button>`) cuyo contenido es solo un ícono y que no tienen
 * `aria-label` ni `title`: un lector de pantalla los anuncia como "botón" sin decir qué hacen.
 * Devuelve la línea de cada uno.
 */
export function iconOnlyButtons(source: string): number[] {
  const found: number[] = [];
  const open = /<(button|Button)\b/g;
  for (let m = open.exec(source); m; m = open.exec(source)) {
    const tag = m[1]!;
    const end = openingTagEnd(source, m.index);
    if (end < 0 || source[end - 1] === "/") continue;
    const close = source.indexOf(`</${tag}>`, end);
    if (close < 0) continue;
    const attrs = source.slice(m.index, end);
    const inner = source.slice(end + 1, close);
    if (/aria-label|aria-labelledby|title=/.test(attrs)) continue;
    const hasIcon = /<[A-Z][A-Za-z0-9]*\b[^>]*\/>/.test(inner) || /<svg/.test(inner);
    // Sin etiquetas, ¿queda texto visible o una expresión (`{etiqueta}`) que lo produzca?
    const text = inner
      .replace(/<[A-Z][A-Za-z0-9]*\b[^>]*\/>/g, " ")
      .replace(/<[^>]+>/g, " ")
      .replace(/\s+/g, "");
    if (hasIcon && text === "") found.push(source.slice(0, m.index).split("\n").length);
  }
  return found;
}

describe("accesibilidad", () => {
  it("la guarda detecta un botón de solo ícono y respeta el que tiene nombre", () => {
    expect(iconOnlyButtons(`<button onClick={() => x()}><Trash2 size={15} /></button>`)).toEqual([1]);
    expect(iconOnlyButtons(`<button aria-label="Quitar" onClick={() => x()}><Trash2 size={15} /></button>`)).toEqual([]);
    expect(iconOnlyButtons(`<button title="Quitar"><Trash2 /></button>`)).toEqual([]);
    expect(iconOnlyButtons(`<button><Plus size={14} /> Agregar</button>`)).toEqual([]);
    expect(iconOnlyButtons(`<Button onClick={go}>\n  <Plus size={14} /> {label}\n</Button>`)).toEqual([]);
    expect(iconOnlyButtons(`<Button onClick={go}><X size={14} /></Button>`)).toEqual([1]);
  });

  it("todo botón de solo ícono tiene nombre accesible", () => {
    const found: string[] = [];
    for (const [path, raw] of Object.entries(sources)) {
      for (const line of iconOnlyButtons(raw)) found.push(`${path.replace("../", "src/")}:${line}`);
    }
    expect(found, `sin nombre accesible: ${found.join(", ")}`).toEqual([]);
  });
});
