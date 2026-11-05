import { describe, expect, it } from "vitest";
import { validatePin, validateSetup } from "./validation";

describe("validación de PIN (R50, R54)", () => {
  it("acepta PIN numérico válido de 4 a 6 dígitos", () => {
    expect(validatePin("4826").valid).toBe(true);
    expect(validatePin("839201").valid).toBe(true);
  });

  it("rechaza PIN demasiado corto o largo", () => {
    expect(validatePin("123").valid).toBe(false);
    expect(validatePin("1234567").valid).toBe(false);
  });

  it("rechaza caracteres no numéricos", () => {
    expect(validatePin("abcd").valid).toBe(false);
    expect(validatePin("12a4").valid).toBe(false);
  });

  it("rechaza dígitos todos iguales", () => {
    expect(validatePin("1111").valid).toBe(false);
    expect(validatePin("000000").valid).toBe(false);
  });

  it("rechaza secuencias consecutivas ascendentes o descendentes", () => {
    expect(validatePin("1234").valid).toBe(false);
    expect(validatePin("654321").valid).toBe(false);
  });
});

describe("validación de primer arranque (T3.5)", () => {
  it("valida campos requeridos del negocio y dueño", () => {
    const invalid = validateSetup({
      businessName: "",
      ownerName: "",
      pin: "123",
    });
    expect(invalid.success).toBe(false);
    if (!invalid.success) {
      expect(invalid.errors.businessName).toBeDefined();
      expect(invalid.errors.ownerName).toBeDefined();
      expect(invalid.errors.pin).toBeDefined();
    }
  });

  it("acepta configuración inicial válida", () => {
    const valid = validateSetup({
      businessName: "Novedades Demo",
      ownerName: "María López",
      pin: "7492",
    });
    expect(valid.success).toBe(true);
    if (valid.success) {
      expect(valid.data.businessName).toBe("Novedades Demo");
      expect(valid.data.ownerName).toBe("María López");
      expect(valid.data.pin).toBe("7492");
    }
  });
});
