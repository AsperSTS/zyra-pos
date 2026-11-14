/**
 * Junta las llamadas repetidas a una misma carga. Mientras una corre, las demás esperan esa
 * misma; si alguien la pidió a media carga, al terminar se hace una sola vez más (lo que se
 * leyó pudo ser anterior a su cambio). Así diez avisos seguidos son dos cargas, no diez.
 */
export function coalesce(task: () => Promise<void>): () => Promise<void> {
  let running: Promise<void> | null = null;
  let again = false;
  return () => {
    if (running) {
      again = true;
      return running;
    }
    running = (async () => {
      try {
        do {
          again = false;
          await task();
        } while (again);
      } finally {
        running = null;
      }
    })();
    return running;
  };
}

/**
 * Lista nueva que conserva los objetos de la anterior cuando no cambiaron (mismo `id` y mismo
 * contenido). Si nada cambió devuelve la lista anterior tal cual: React y los efectos que
 * dependen de ella no vuelven a trabajar por una recarga que trajo lo mismo.
 */
export function keepUnchanged<T extends { id: string }>(prev: readonly T[] | undefined, next: T[]): T[] {
  if (!prev) return next;
  const old = new Map(prev.map((item) => [item.id, item]));
  let same = prev.length === next.length;
  const merged = next.map((item, index) => {
    const before = old.get(item.id);
    if (before && JSON.stringify(before) === JSON.stringify(item)) {
      if (prev[index] !== before) same = false;
      return before;
    }
    same = false;
    return item;
  });
  return same ? (prev as T[]) : merged;
}
