import { useEffect, useState } from "react";
import { api } from "../api";
import type { Customer } from "../bindings";
import { Button, Field, Input, Modal, useToast } from "./ui";

export function CustomerForm({
  open,
  onClose,
  customer,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  customer?: Customer | null;
  onSaved: () => void;
}) {
  const notify = useToast();
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setName(customer?.name || "");
    setPhone(customer?.phone || "");
    setNote(customer?.note || "");
    setError("");
  }, [open, customer]);

  const save = async () => {
    if (!name.trim()) {
      setError("Escribe el nombre del cliente.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.saveCustomer({
        id: customer?.id || null,
        name: name.trim(),
        phone: phone.trim(),
        note: note.trim(),
      });
      notify(customer ? "Cliente actualizado" : "Cliente creado");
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
      title={customer ? "Editar cliente" : "Nuevo cliente"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={save} disabled={saving}>
            {saving ? "Guardando…" : "Guardar"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="Nombre">
          <Input
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="MARÍA LÓPEZ"
            autoFocus
          />
        </Field>
        <Field label="Teléfono">
          <Input
            value={phone}
            onChange={(event) => setPhone(event.target.value)}
            placeholder="555 123 4567"
            inputMode="tel"
          />
        </Field>
        <Field label="Nota">
          <Input
            value={note}
            onChange={(event) => setNote(event.target.value)}
            placeholder="Vive en la esquina, paga los sábados"
          />
        </Field>
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
