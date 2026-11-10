import { useEffect, useState } from "react";
import { Check, ShieldAlert, X } from "lucide-react";
import { api, type QuarantineItem } from "../../api";
import { dateTime, quarantineReasonLabel } from "../../lib/format";
import { Badge, Button, Modal, Spinner, useToast } from "../../components/ui";

interface QuarantineModalProps {
  open: boolean;
  onClose: () => void;
  onResolved: () => void;
}

const STATUS_LABEL: Record<string, string> = {
  quarantined: "Pendiente",
  accepted: "Aceptado",
  rejected: "Descartado",
};

export function QuarantineModal({ open, onClose, onResolved }: QuarantineModalProps) {
  const notify = useToast();
  const [items, setItems] = useState<QuarantineItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState("");
  // Aceptar hace que lo de un equipo dado de baja cuente en el negocio: pide confirmar.
  const [confirmingId, setConfirmingId] = useState<string | null>(null);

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
    setConfirmingId(null);
    try {
      await api.resolveQuarantine(quarantineId, accept, accept ? "Aprobado por el dueño" : "Rechazado");
      notify(accept ? "Aceptado: ya cuenta en el negocio" : "Descartado");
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
      title="Ventas por revisar"
      subtitle="Lo que llegó de equipos dados de baja"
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
        ) : items.length === 0 && error ? null : items.length === 0 ? (
          <div className="rounded-xl border border-line p-6 text-center text-xs text-muted">
            No hay nada pendiente por revisar.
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
                        <span>Equipo: {item.device_name}</span>
                      </div>
                      <div className="mt-0.5 text-[11px] text-muted">
                        {dateTime(item.quarantined_at)} · {quarantineReasonLabel(item.reason)}
                      </div>
                    </div>
                    <Badge tone={isPending ? "warn" : item.status === "accepted" ? "lime" : "danger"}>
                      {STATUS_LABEL[item.status] ?? "En revisión"}
                    </Badge>
                  </div>

                  {isPending && (
                    <div className="mt-2.5 flex items-center justify-end gap-2 border-t border-line/60 pt-2">
                      {confirmingId === item.quarantine_id ? (
                        <>
                          <p className="mr-auto text-[11px] text-warn">Lo de este equipo ya contará en el negocio. ¿Seguro?</p>
                          <Button size="sm" variant="secondary" onClick={() => setConfirmingId(null)}>
                            No aceptar
                          </Button>
                          <Button size="sm" onClick={() => handleResolve(item.quarantine_id, true)} disabled={busyId === item.quarantine_id}>
                            Confirmar y aceptar
                          </Button>
                        </>
                      ) : (
                        <>
                          <Button
                            size="sm"
                            variant="secondary"
                            aria-label={`Descartar lo de ${item.device_name}`}
                            onClick={() => handleResolve(item.quarantine_id, false)}
                            disabled={busyId === item.quarantine_id}
                          >
                            <X size={12} /> Descartar
                          </Button>
                          <Button
                            size="sm"
                            aria-label={`Aceptar lo de ${item.device_name}`}
                            onClick={() => setConfirmingId(item.quarantine_id)}
                            disabled={busyId === item.quarantine_id}
                          >
                            <Check size={12} /> Aceptar
                          </Button>
                        </>
                      )}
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
