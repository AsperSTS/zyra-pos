import { useState } from "react";
import { api } from "../../api";
import { Button, Field, Input, Modal } from "../../components/ui";

const MAX_LENGTH = 40;

/** Cambia el nombre con el que este equipo aparece en la tienda (cajas, tickets y otros equipos). */
export function RenameDeviceModal({
  open,
  currentName,
  onClose,
  onSaved,
}: {
  open: boolean;
  currentName: string;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [name, setName] = useState(currentName);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const clean = name.trim().replace(/\s+/g, " ");
  const problem = clean === "" ? "Escriba un nombre." : clean.length > MAX_LENGTH ? `Máximo ${MAX_LENGTH} caracteres.` : "";

  const save = async () => {
    if (problem || saving) return;
    if (clean === currentName) {
      onClose();
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.renameDevice(clean);
      onSaved();
      onClose();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Nombre de este equipo"
      subtitle="Así se verá en la vista de cajas y en los demás equipos."
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={() => void save()} disabled={Boolean(problem) || saving}>
            {saving ? "Guardando…" : "Guardar"}
          </Button>
        </div>
      }
    >
      <Field label="Nombre del equipo" hint={problem || undefined}>
        <Input
          value={name}
          maxLength={MAX_LENGTH + 10}
          autoFocus
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void save();
          }}
          placeholder="Caja principal"
        />
      </Field>
      {error && <p role="alert" className="mt-2 text-xs text-danger">{error}</p>}
    </Modal>
  );
}
