// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Button, Input, Modal } from "./ui";

afterEach(cleanup);

function Ventana({ onSave, onClose = () => undefined }: { onSave: () => void; onClose?: () => void }) {
  return (
    <Modal
      open
      onClose={onClose}
      title="Abrir caja"
      footer={
        <>
          <Button variant="secondary">Cancelar</Button>
          <Button onClick={onSave}>Abrir caja</Button>
        </>
      }
    >
      <Input aria-label="Fondo" defaultValue="500" />
      <Input aria-label="Buscar" data-enter="none" />
      <input type="checkbox" aria-label="Recordar" />
    </Modal>
  );
}

describe("Ventana modal", () => {
  it("es un diálogo con nombre y el foco entra al primer campo", () => {
    render(<Ventana onSave={() => undefined} />);
    const dialogo = screen.getByRole("dialog", { name: "Abrir caja" });
    expect(dialogo.getAttribute("aria-modal")).toBe("true");
    expect(document.activeElement).toBe(screen.getByLabelText("Fondo"));
  });

  it("Enter en un campo confirma con el botón principal del pie", async () => {
    const user = userEvent.setup();
    const guardar = vi.fn();
    render(<Ventana onSave={guardar} />);
    await user.type(screen.getByLabelText("Fondo"), "{Enter}");
    expect(guardar).toHaveBeenCalledTimes(1);
  });

  it("Enter no confirma desde un buscador, una casilla ni un botón", async () => {
    const user = userEvent.setup();
    const guardar = vi.fn();
    render(<Ventana onSave={guardar} />);
    await user.type(screen.getByLabelText("Buscar"), "{Enter}");
    screen.getByLabelText("Recordar").focus();
    await user.keyboard("{Enter}");
    screen.getByRole("button", { name: "Cancelar" }).focus();
    await user.keyboard("{Enter}");
    expect(guardar).not.toHaveBeenCalled();
  });

  it("Esc cierra y Tab no sale de la ventana", async () => {
    const user = userEvent.setup();
    const cerrar = vi.fn();
    render(<Ventana onSave={() => undefined} onClose={cerrar} />);
    const dialogo = screen.getByRole("dialog");
    for (let i = 0; i < 12; i += 1) {
      await user.tab();
      expect(dialogo.contains(document.activeElement)).toBe(true);
    }
    await user.keyboard("{Escape}");
    expect(cerrar).toHaveBeenCalledTimes(1);
  });

  it("al cerrar devuelve el foco al botón que la abrió", async () => {
    const user = userEvent.setup();
    function Host() {
      const [abierta, setAbierta] = useState(false);
      return (
        <>
          <button onClick={() => setAbierta(true)}>Abrir</button>
          <Modal open={abierta} onClose={() => setAbierta(false)} title="Ventana">
            <Input aria-label="Campo" />
          </Modal>
        </>
      );
    }
    render(<Host />);
    await user.click(screen.getByRole("button", { name: "Abrir" }));
    expect(document.activeElement).toBe(screen.getByLabelText("Campo"));
    await user.keyboard("{Escape}");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Abrir" }));
  });
});
