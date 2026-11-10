import { useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { api } from "../../api";
import { money, parseMoney } from "../../lib/format";
import { Button, Field, Input, Modal } from "../../components/ui";

interface CloseCashModalProps {
  open: boolean;
  expectedCents: number;
  onClose: () => void;
  onSaved: () => void;
}

export function CloseCashModal({
  open,
  expectedCents,
  onClose,
  onSaved,
}: CloseCashModalProps) {
  const [counted, setCounted] = useState("");
  const [skipCount, setSkipCount] = useState(false);
  const [showExpected, setShowExpected] = useState(false);
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const countedCents = skipCount ? null : parseMoney(counted);
  const difference = countedCents != null ? countedCents - expectedCents : null;
  // Corte a ciegas (T3.9): el esperado se descubre solo después de escribir lo contado.
  const canReveal = counted.trim() !== "";
  const revealed = showExpected && canReveal;

  const handleSubmit = async () => {
    if (!skipCount && (!counted.trim() || countedCents! < 0)) {
      setError("Introduce el efectivo contado o marca 'Cierre sin conteo'.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      await api.closeCash({
        countedCents: skipCount ? null : countedCents,
        note: note.trim() || (skipCount ? "Cierre sin conteo" : ""),
      });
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
      title="Cierre de turno y corte de caja"
      subtitle="Arqueo del efectivo en cajón"
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={handleSubmit} disabled={saving}>
            {saving ? "Cerrando…" : "Cerrar turno"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3.5">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {/* Modalidad de cierre */}
        <div className="flex gap-2">
          <button
            type="button"
            onClick={() => setSkipCount(false)}
            className={`flex-1 rounded-xl border p-2.5 text-xs font-semibold transition-colors ${
              !skipCount
                ? "border-lime/40 bg-lime/10 text-lime"
                : "border-line bg-card text-muted hover:text-paper"
            }`}
          >
            Con conteo (Corte a ciegas)
          </button>
          <button
            type="button"
            onClick={() => setSkipCount(true)}
            className={`flex-1 rounded-xl border p-2.5 text-xs font-semibold transition-colors ${
              skipCount
                ? "border-lime/40 bg-lime/10 text-lime"
                : "border-line bg-card text-muted hover:text-paper"
            }`}
          >
            Cerrar sin conteo
          </button>
        </div>

        {!skipCount ? (
          <>
            <Field label="Efectivo contado en el cajón ($)" hint="Corte ciego: cuenta monedas y billetes">
              <Input
                value={counted}
                onChange={(e) => setCounted(e.target.value)}
                inputMode="decimal"
                placeholder="0.00"
                className="h-12 text-xl font-bold"
                autoFocus
              />
            </Field>

            <div className="rounded-xl border border-line bg-ink p-3 text-xs">
              <div className="flex items-center justify-between">
                <span className="text-muted">Esperado en sistema:</span>
                <div className="flex items-center gap-2">
                  <span className="font-semibold tabular-nums">
                    {revealed ? money(expectedCents) : "••••••"}
                  </span>
                  <button
                    type="button"
                    onClick={() => setShowExpected(!showExpected)}
                    disabled={!canReveal}
                    className="text-muted hover:text-paper disabled:cursor-not-allowed disabled:opacity-40"
                    title={canReveal ? (revealed ? "Ocultar" : "Mostrar") : "Escriba primero lo contado"}
                    aria-label={revealed ? "Ocultar esperado" : "Mostrar esperado"}
                  >
                    {revealed ? <EyeOff size={14} /> : <Eye size={14} />}
                  </button>
                </div>
              </div>

              {revealed && difference != null && (
                <div className="mt-2 flex items-center justify-between border-t border-line/60 pt-2 font-semibold">
                  <span>Diferencia:</span>
                  <span className={difference === 0 ? "text-lime" : difference > 0 ? "text-lime" : "text-danger"}>
                    {difference > 0 ? `+${money(difference)}` : money(difference)}
                  </span>
                </div>
              )}
            </div>
          </>
        ) : (
          <div className="rounded-xl border border-line bg-card p-4 text-center text-xs text-muted">
            Se registrará el cierre del turno sin arqueo físico. El sistema calculará el esperado automáticamente en el historial.
          </div>
        )}

        <Field label="Nota / Observaciones" hint="Opcional">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Cierre de jornada, sin novedades"
          />
        </Field>
      </div>
    </Modal>
  );
}
