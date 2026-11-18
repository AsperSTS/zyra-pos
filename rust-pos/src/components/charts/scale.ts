/** Escalas y formatos de las gráficas. Todo en centavos enteros; aquí no se calcula dinero que se guarde. */

/** Pasos del tope del eje: su mitad también es un número que se lee bien. */
const STEPS = [1, 2, 3, 4, 5, 6, 8, 10];

/** Tope "redondo" del eje para un máximo dado, sin dejar la gráfica a media altura. */
export function niceMax(max: number): number {
  if (max <= 0) return 1;
  const power = 10 ** Math.floor(Math.log10(max));
  const lead = max / power;
  return (STEPS.find((step) => lead <= step) ?? 10) * power;
}

/** Marcas del eje: 0, mitad y tope. */
export function axisTicks(max: number): number[] {
  const top = niceMax(max);
  return [0, top / 2, top];
}

/** Dinero compacto para ejes y etiquetas: $850, $1.2 mil, $12 mil, $1.3 M. */
export function moneyCompact(cents: number): string {
  const pesos = (cents || 0) / 100;
  const abs = Math.abs(pesos);
  const trim = (n: number) => (Number.isInteger(n) ? String(n) : n.toFixed(1));
  if (abs >= 1_000_000) return `$${trim(Math.round(pesos / 100_000) / 10)} M`;
  if (abs >= 1_000) return `$${trim(Math.round(pesos / 100) / 10)} mil`;
  return `$${Math.round(pesos)}`;
}

/** Índices de las etiquetas que caben bajo el eje: todas si son pocas; si no, repartidas. */
export function labelIndexes(count: number, room: number): number[] {
  if (count <= room) return Array.from({ length: count }, (_, i) => i);
  // Paso redondo (1, 2, 5, 10, 20…) para que las etiquetas queden a la misma distancia.
  const need = (count - 1) / Math.max(1, room - 1);
  let step = 1;
  for (let base = 1; step < need; base *= 10) step = [base, base * 2, base * 5, base * 10].find((s) => s >= need) ?? base * 10;
  const picks: number[] = [];
  for (let i = 0; i < count; i += step) picks.push(i);
  const last = count - 1;
  const prev = picks[picks.length - 1] ?? 0;
  // La última se agrega si no queda pegada a la anterior; si queda pegada, la reemplaza.
  if (prev !== last) {
    if (last - prev >= step * 0.6) picks.push(last);
    else picks[picks.length - 1] = last;
  }
  return picks;
}
