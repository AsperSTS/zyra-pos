import { useEffect, useState } from "react";
import { Monitor, Smartphone } from "lucide-react";
import { api } from "../../api";
import { dateTime, money } from "../../lib/format";
import { Button, Modal, Spinner } from "../../components/ui";

interface CombinedCashModalProps {
  open: boolean;
  onClose: () => void;
}

export function CombinedCashModal({ open, onClose }: CombinedCashModalProps) {
  const [data, setData] = useState<{
    open_boxes_count: number;
    total_expected_cents: number;
    total_opening_cents: number;
    boxes: any[];
  } | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    setError("");
    api.combinedCashStatus()
      .then((res) => setData(res))
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, [open]);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Vista combinada de cajas (R35)"
      subtitle="Supervisión en tiempo real de todos los equipos del negocio (Solo dueño)"
      footer={
        <Button variant="secondary" className="w-full" onClick={onClose}>
          Cerrar
        </Button>
      }
    >
      <div className="space-y-3.5">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        {loading ? (
          <div className="py-8 text-center"><Spinner /></div>
        ) : !data || data.boxes.length === 0 ? (
          <div className="rounded-xl border border-line p-6 text-center text-xs text-muted">
            No hay cajas abiertas en ningún equipo en este momento.
          </div>
        ) : (
          <>
            <div className="grid grid-cols-2 gap-2 rounded-xl border border-line bg-ink p-3 text-center">
              <div>
                <div className="text-[10px] uppercase text-muted">Cajas activas</div>
                <div className="text-xl font-bold text-lime">{data.open_boxes_count}</div>
              </div>
              <div>
                <div className="text-[10px] uppercase text-muted">Total efectivo global</div>
                <div className="text-xl font-bold text-paper tabular-nums">
                  {money(data.total_expected_cents)}
                </div>
              </div>
            </div>

            <div className="space-y-2">
              <div className="text-xs font-semibold text-muted">Desglose por caja / equipo</div>
              {data.boxes.map((box, idx) => {
                const devId = box.device_id || `Caja ${idx + 1}`;
                const isMobile = devId.toLowerCase().includes("android") || devId.toLowerCase().includes("phone");
                return (
                  <div key={idx} className="rounded-xl border border-line bg-card p-3">
                    <div className="flex items-start justify-between">
                      <div className="flex items-center gap-2">
                        <div className="grid h-8 w-8 place-items-center rounded-lg border border-line bg-ink text-muted">
                          {isMobile ? <Smartphone size={14} /> : <Monitor size={14} />}
                        </div>
                        <div>
                          <div className="text-xs font-bold">{devId}</div>
                          <div className="text-[10px] text-muted">
                            Abrió: {box.opened_at ? dateTime(box.opened_at) : "En turno"}
                          </div>
                        </div>
                      </div>
                      <div className="text-right">
                        <div className="text-sm font-bold text-lime tabular-nums">
                          {money(box.expected_cents || 0)}
                        </div>
                        <div className="text-[10px] text-muted">
                          Fondo: {money(box.opening_cents || 0)}
                        </div>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}
