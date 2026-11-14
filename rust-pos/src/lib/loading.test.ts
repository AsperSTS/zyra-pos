import { describe, expect, it } from "vitest";
import { coalesce, keepUnchanged } from "./loading";

const deferred = () => {
  let resolve: () => void = () => undefined;
  const promise = new Promise<void>((done) => {
    resolve = done;
  });
  return { promise, resolve };
};

describe("coalesce", () => {
  it("junta las llamadas hechas a media carga en una sola carga más", async () => {
    const gates = [deferred(), deferred(), deferred()];
    let runs = 0;
    const load = coalesce(() => gates[runs++]!.promise);

    const first = load();
    const second = load();
    const third = load();
    expect(runs).toBe(1);

    gates[0]!.resolve();
    await Promise.resolve();
    await Promise.resolve();
    expect(runs).toBe(2);

    gates[1]!.resolve();
    await Promise.all([first, second, third]);
    expect(runs).toBe(2);
  });

  it("quien llama a media carga espera a la carga que sí ve su cambio", async () => {
    const gates = [deferred(), deferred()];
    let finished = 0;
    let runs = 0;
    const load = coalesce(async () => {
      await gates[runs++]!.promise;
      finished += 1;
    });
    void load();
    let seenByCaller = -1;
    const caller = load().then(() => {
      seenByCaller = finished;
    });
    gates[0]!.resolve();
    gates[1]!.resolve();
    await caller;
    expect(seenByCaller).toBe(2);
  });

  it("vuelve a cargar en una llamada posterior y no se queda trabado si la carga falla", async () => {
    let runs = 0;
    const load = coalesce(async () => {
      runs += 1;
      if (runs === 1) throw new Error("sin base");
    });
    await expect(load()).rejects.toThrow("sin base");
    await load();
    expect(runs).toBe(2);
  });
});

describe("keepUnchanged", () => {
  const a = { id: "a", price: 100 };
  const b = { id: "b", price: 200 };

  it("devuelve la misma lista si nada cambió", () => {
    const prev = [a, b];
    expect(keepUnchanged(prev, [{ ...a }, { ...b }])).toBe(prev);
  });

  it("conserva los objetos iguales y cambia solo el que cambió", () => {
    const prev = [a, b];
    const next = keepUnchanged(prev, [{ ...a }, { id: "b", price: 250 }]);
    expect(next).not.toBe(prev);
    expect(next[0]).toBe(a);
    expect(next[1]).toEqual({ id: "b", price: 250 });
  });

  it("nota altas, bajas y cambios de orden", () => {
    const prev = [a, b];
    expect(keepUnchanged(prev, [{ ...a }])).toEqual([a]);
    expect(keepUnchanged(prev, [{ ...a }])).not.toBe(prev);
    const swapped = keepUnchanged(prev, [{ ...b }, { ...a }]);
    expect(swapped).not.toBe(prev);
    expect(swapped[0]).toBe(b);
    expect(keepUnchanged(undefined, [a])).toEqual([a]);
  });
});
