import { describe, expect, it } from "vitest";
import { driveConfigSchema, importTableSchema } from "./index";

describe("esquemas zod de respaldo en Drive e importación (T7.5, T7.8)", () => {
  it("exige el ID y el secreto de Google antes de guardar", () => {
    const base = { clientId: "123456789-abc.apps.googleusercontent.com", clientSecret: "GOCSPX-x", frequency: "weekly" as const, enabled: true };
    expect(driveConfigSchema.safeParse(base).success).toBe(true);
    const r = driveConfigSchema.safeParse({ ...base, clientId: "corto", clientSecret: "  " });
    expect(r.success).toBe(false);
    if (!r.success) {
      expect(r.errors.clientId).toBeDefined();
      expect(r.errors.clientSecret).toBeDefined();
    }
  });

  it("recorta espacios del ID de cliente", () => {
    const r = driveConfigSchema.safeParse({ clientId: "  1234567890-abc  ", clientSecret: " s ", frequency: "daily", enabled: false });
    expect(r.success && r.data.clientId).toBe("1234567890-abc");
  });

  it("acepta solo CSV o XLSX y las columnas obligatorias del mapeo", () => {
    const ok = { fileName: "lista.CSV", fileBase64: "YQ==", kind: "catalog" as const, mapping: { name: 0, price: 2 } };
    expect(importTableSchema.safeParse(ok).success).toBe(true);
    expect(importTableSchema.safeParse({ ...ok, fileName: "lista.pdf" }).success).toBe(false);
    const sinPrecio = importTableSchema.safeParse({ ...ok, mapping: { name: 0 } });
    expect(sinPrecio.success).toBe(false);
    if (!sinPrecio.success) expect(sinPrecio.errors.mapping).toContain("price");
    expect(importTableSchema.safeParse({ ...ok, kind: "customers", mapping: { name: 1 } }).success).toBe(true);
    expect(importTableSchema.safeParse({ ...ok, mapping: { name: -1, price: 1 } }).success).toBe(false);
  });
});
