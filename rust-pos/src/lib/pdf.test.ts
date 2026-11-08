import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { base64ToUint8Array, downloadPdfFromBase64 } from "./pdf";

describe("pdf utils", () => {
  it("base64ToUint8Array convierte correctamente una cadena a bytes", () => {
    const raw = "Hola mundo PDF";
    const b64 = btoa(raw);
    const bytes = base64ToUint8Array(b64);
    const decoded = Array.from(bytes)
      .map((b) => String.fromCharCode(b))
      .join("");
    expect(decoded).toBe(raw);
  });

  describe("downloadPdfFromBase64", () => {
    const origWindow = globalThis.window;
    const origDoc = globalThis.document;

    beforeEach(() => {
      // Mock de window y document para ambiente node
      const clickMock = vi.fn();
      const mockElement = {
        href: "",
        download: "",
        click: clickMock,
      };

      const docMock = {
        createElement: vi.fn().mockReturnValue(mockElement),
        body: {
          appendChild: vi.fn(),
          removeChild: vi.fn(),
        },
      };

      const urlMock = {
        createObjectURL: vi.fn().mockReturnValue("blob:mock-url"),
        revokeObjectURL: vi.fn(),
      };

      // @ts-expect-error mock para vitest
      globalThis.document = docMock;
      // @ts-expect-error mock para vitest
      globalThis.window = { URL: urlMock, atob: globalThis.atob };
    });

    afterEach(() => {
      globalThis.window = origWindow;
      globalThis.document = origDoc;
    });

    it("descarga el PDF creando y clickeando un enlace temporal", () => {
      const b64 = btoa("%PDF-1.4");
      downloadPdfFromBase64(b64, "etiquetas.pdf");

      expect(globalThis.document.createElement).toHaveBeenCalledWith("a");
      expect(globalThis.document.body.appendChild).toHaveBeenCalled();
      expect(globalThis.document.body.removeChild).toHaveBeenCalled();
    });
  });
});
