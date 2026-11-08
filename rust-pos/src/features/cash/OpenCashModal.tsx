import { useState } from "react";
import { api } from "../../api";
import { parseMoney } from "../../lib/format";
import { openCashSchema } from "../../schemas";
import { Button, Field, Input, Modal } from "../../components/ui";

interface OpenCashModalProps {
  open: boolean;
  onClose: () => void;
  onSaved: () => void;
}

export function OpenCashModal({ open, onClose, onSaved }: OpenCashModalProps) {
  const [amount, setAmount] = useState("500.00");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const submit = async () => {
    const validation = openCashSchema.safeParse({
      openingCents: parseMoney(amount),
      note: note.trim(),
    });
    if (!validation.success) {
      setError(validation.error);
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.openCash({ openingCents: validation.data.openingCents, note: validation.data.note ?? "" });
      onSaved();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Abrir caja"
      subtitle="Fondo inicial en efectivo para el turno"
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Abriendo…" : "Abrir caja"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}
        <Field label="Fondo inicial ($)">
          <Input
            value={amount}
            onChange={(e) => setAmount(e.target.value)}
            inputMode="decimal"
            className="h-12 text-xl font-bold"
            autoFocus
          />
        </Field>
        <Field label="Nota / Turno" hint="Opcional">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Turno mañana / fondo regular"
          />
        </Field>
      </div>
    </Modal>
  );
}
