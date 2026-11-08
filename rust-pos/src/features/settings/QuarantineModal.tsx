import { useEffect, useState } from "react";
import { Check, ShieldAlert, X } from "lucide-react";
import { api, type QuarantineItem } from "../../api";
import { dateTime } from "../../lib/format";
import { Badge, Button, Modal, Spinner, useToast } from "../../components/ui";

interface QuarantineModalProps {
  open: boolean;
  onClose: () => void;
  onResolved: () => void;
}

export function QuarantineModal({ open, onClose, onResolved }: QuarantineModalProps) {
  const notify = useToast();
  const [items, setItems] = useState<QuarantineItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState("");

  const load = () => {
    setLoading(true);
    setError("");
    api.listQuarantine()
      .then(setItems)
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  };

  useEffect(() => {
    if (open) load();
  }, [open]);

  const handleResolve = async (quarantineId: string, accept: boolean) => {
    setBusyId(quarantineId);
    try {
      await api.resolveQuarantine(quarantineId, accept, accept ? "Aprobado por el dueño" : "Rechazado");
      notify(accept ? "Evento de cuarentena aceptado en el log" : "Evento de cuarentena descartado");
      load();
      onResolved();
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Eventos en cuarentena (R62)"
      subtitle="Operaciones recibidas de equipos que fueron revocados"
      footer={
        <Button variant="secondary" className="w-full" onClick={onClose}>
          Cerrar
        </Button>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {loading ? (
          <div className="py-8 text-center"><Spinner /></div>
        ) : items.length === 0 ? (
          <div className="rounded-xl border border-line p-6 text-center text-xs text-muted">
            No hay eventos pendientes en cuarentena.
          </div>
        ) : (
          <div className="space-y-2">
            {items.map((item) => {
              const isPending = item.status === "quarantined";
              return (
                <div key={item.quarantine_id} className="rounded-xl border border-line bg-card p-3 text-xs">
                  <div className="flex items-start justify-between">
                    <div>
                      <div className="flex items-center gap-1.5 font-semibold text-paper">
                        <ShieldAlert size={14} className="text-warn" />
                        <span>Equipo: {item.device_id.slice(0, 10)}…</span>
                      </div>
                      <div className="mt-0.5 text-[11px] text-muted">
                        {dateTime(item.quarantined_at)} · {item.reason}
                      </div>
                    </div>
                    <Badge tone={isPending ? "warn" : item.status === "accepted" ? "lime" : "danger"}>
                      {item.status}
                    </Badge>
                  </div>

                  {isPending && (
                    <div className="mt-2.5 flex items-center justify-end gap-2 border-t border-line/60 pt-2">
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => handleResolve(item.quarantine_id, false)}
                        disabled={busyId === item.quarantine_id}
                      >
                        <X size={12} /> Descartar
                      </Button>
                      <Button
                        size="sm"
                        onClick={() => handleResolve(item.quarantine_id, true)}
                        disabled={busyId === item.quarantine_id}
                      >
                        <Check size={12} /> Aceptar en log
                      </Button>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </Modal>
  );
}
