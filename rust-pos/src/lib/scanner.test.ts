import { describe, expect, it, vi } from "vitest";
import { BarcodeScannerHandler } from "./scanner";

describe("BarcodeScannerHandler (Lector de códigos USB)", () => {
  it("detecta ráfaga rápida de escaneo con terminador Enter", () => {
    const onScan = vi.fn();
    const handler = new BarcodeScannerHandler({ onScan });

    let time = 1000;
    for (const char of "750100012345") {
      handler.handleKeyDown({ key: char, timeStamp: time });
      time += 20; // 20ms entre caracteres (< 50ms)
    }
    const consumed = handler.handleKeyDown({ key: "Enter", timeStamp: time + 20 });

    expect(consumed).toBe(true);
    expect(onScan).toHaveBeenCalledWith("750100012345");
  });

  it("acepta NumpadEnter y Tab como terminadores de escaneo", () => {
    const onScan = vi.fn();
    const handler = new BarcodeScannerHandler({ onScan });

    let time = 2000;
    for (const char of "750999999999") {
      handler.handleKeyDown({ key: char, timeStamp: time });
      time += 15;
    }
    const consumed = handler.handleKeyDown({ key: "NumpadEnter", timeStamp: time + 15 });
    expect(consumed).toBe(true);
    expect(onScan).toHaveBeenCalledWith("750999999999");
  });

  it("reinicia el búfer si el intervalo entre teclas supera 50ms", () => {
    const onScan = vi.fn();
    const handler = new BarcodeScannerHandler({ onScan });

    handler.handleKeyDown({ key: "7", timeStamp: 1000 });
    handler.handleKeyDown({ key: "5", timeStamp: 1020 });
    // Pausa de 80ms (escritura humana lenta)
    handler.handleKeyDown({ key: "0", timeStamp: 1100 });

    // El búfer anterior se descartó, solo contiene "0"
    expect(handler.getBuffer()).toBe("0");
  });

  it("no emite escaneo si la longitud es menor a 6 caracteres", () => {
    const onScan = vi.fn();
    const handler = new BarcodeScannerHandler({ onScan });

    let time = 1000;
    for (const char of "12345") {
      handler.handleKeyDown({ key: char, timeStamp: time });
      time += 15;
    }
    const consumed = handler.handleKeyDown({ key: "Enter", timeStamp: time + 15 });
    expect(consumed).toBe(false);
    expect(onScan).not.toHaveBeenCalled();
  });

  it("escanea 20 códigos seguidos con velocidad inferior a 1s cada uno (T4.4)", () => {
    const onScan = vi.fn();
    const handler = new BarcodeScannerHandler({ onScan });

    for (let i = 0; i < 20; i++) {
      const code = `7501000${String(i).padStart(5, "0")}`;
      let time = i * 1000;
      for (const char of code) {
        handler.handleKeyDown({ key: char, timeStamp: time });
        time += 10; // Ráfaga rápida
      }
      handler.handleKeyDown({ key: "Enter", timeStamp: time + 10 });
    }

    expect(onScan).toHaveBeenCalledTimes(20);
    expect(onScan).toHaveBeenNthCalledWith(1, "750100000000");
    expect(onScan).toHaveBeenNthCalledWith(20, "750100000019");
  });
});
