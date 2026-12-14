import { useState } from "react";
import { AlertTriangle, Plus, RefreshCw, ShieldAlert, Trash2, Wifi } from "lucide-react";
import { api } from "../../../api";
import type { SyncStatus } from "../../../bindings";
import { Button, Card, Modal, useToast } from "../../../components/ui";
import { PhoneAction } from "../../../components/phone";
import { dateTime } from "../../../lib/format";
import { usePhone } from "../../../lib/usePhone";
import { PairModal } from "../PairModal";
import { QuarantineModal } from "../QuarantineModal";
import { RevokeDeviceModal } from "../RevokeDeviceModal";

type PeerRef = { id: string; name: string };

/** Otros equipos de la tienda: emparejar, sincronizar, desvincular, dar de baja y revisar lo que llegó de equipos dados de baja. */
export function DevicesSection({
  status,
  onChanged,
  reload,
}: {
  status: SyncStatus | undefined;
  onChanged: () => void;
  reload: () => Promise<void>;
}) {
  const notify = useToast();
  const phone = usePhone();
  const [pairOpen, setPairOpen] = useState(false);
  const [reviewOpen, setReviewOpen] = useState(false);
  const [revokePeer, setRevokePeer] = useState<PeerRef | null>(null);
  const [removePeer, setRemovePeer] = useState<PeerRef | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const peers = status?.peers ?? [];
  const mismatches = status?.conflicts ?? 0;

  const sync = async (peer: PeerRef) => {
    setBusy(peer.id);
    try {
      const res = await api.syncNow(peer.id);
      notify(`${res.name}: ${res.received} recibidos, ${res.sent} enviados`);
      onChanged();
      await reload();
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setBusy(null);
    }
  };

  const remove = async (peer: PeerRef) => {
    try {
      await api.removePeer(peer.id);
      notify(`${peer.name} desvinculado`, "info");
      onChanged();
    } catch (reason) {
      notify(String(reason), "error");
    }
  };

  return (
    <div className="space-y-4 pb-24 md:pb-0">
      {mismatches > 0 && (
        <div role="alert" className="flex items-start gap-3 rounded-xl border border-danger/60 bg-danger/15 p-4 text-danger">
          <AlertTriangle size={20} className="mt-0.5 shrink-0" />
          <div>
            <div className="font-bold">Hay datos que no coinciden entre equipos</div>
            <div className="text-xs opacity-90">
              Dos equipos registraron información distinta con el mismo número. Se conservó la de ambos. Avise al dueño para revisarlo.
            </div>
          </div>
        </div>
      )}

      <Card className="space-y-3 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Wifi size={16} className="text-lime" />
            <h2 className="text-sm font-semibold">Equipos emparejados ({peers.length})</h2>
          </div>
          {!phone && (
            <Button size="sm" onClick={() => setPairOpen(true)}>
              <Plus size={14} /> Emparejar equipo
            </Button>
          )}
        </div>

        {peers.length === 0 ? (
          <div className="py-4 text-center text-xs text-muted">No hay otros equipos vinculados a esta tienda.</div>
        ) : (
          <div className="divide-y divide-line">
            {peers.map((peer) => {
              const ref = { id: peer.device_id, name: peer.name };
              return (
                <div key={peer.device_id} className="flex flex-wrap items-center justify-between gap-2 py-2.5 text-xs">
                  <div className="min-w-0">
                    <div className="truncate font-bold">{peer.name}</div>
                    <div className="text-xs text-muted">
                      {peer.last_seen ? `Última conexión ${dateTime(peer.last_seen)}` : "Aún no se ha conectado"}
                    </div>
                  </div>
                  <div className="flex gap-1.5">
                    <Button size="sm" variant="secondary" aria-label={`Sincronizar ${peer.name}`} onClick={() => void sync(ref)} disabled={busy === peer.device_id}>
                      <RefreshCw size={12} className={busy === peer.device_id ? "animate-spin" : ""} /> Sincronizar
                    </Button>
                    <Button size="sm" variant="secondary" onClick={() => setRemovePeer(ref)} title="Desvincular" aria-label={`Desvincular ${peer.name}`}>
                      <Trash2 size={12} />
                    </Button>
                    <Button size="sm" variant="danger" aria-label={`Dar de baja ${peer.name}`} onClick={() => setRevokePeer(ref)}>
                      Dar de baja
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
        {status && (
          <p className="text-xs text-muted">
            Dirección de este equipo en la red: <span className="font-mono">{status.ip || "sin red"}{status.ip ? `:${status.port}` : ""}</span>
          </p>
        )}
      </Card>

      <Card className="flex flex-wrap items-center justify-between gap-3 p-4">
        <div>
          <h2 className="flex items-center gap-2 text-sm font-semibold">
            <ShieldAlert size={16} className="text-warn" /> Ventas por revisar
          </h2>
          <p className="mt-0.5 text-xs text-muted">
            Lo que llegó de un equipo dado de baja. El dueño decide si se acepta o se descarta.
          </p>
        </div>
        <Button size="sm" variant="secondary" onClick={() => setReviewOpen(true)}>
          Revisar
        </Button>
      </Card>

      <PhoneAction onClick={() => setPairOpen(true)} icon={<Plus size={20} />}>
        Emparejar equipo
      </PhoneAction>

      <PairModal
        open={pairOpen}
        onClose={() => setPairOpen(false)}
        onSaved={async () => {
          setPairOpen(false);
          onChanged();
        }}
      />
      <QuarantineModal open={reviewOpen} onClose={() => setReviewOpen(false)} onResolved={onChanged} />
      <RevokeDeviceModal
        open={Boolean(revokePeer)}
        deviceId={revokePeer?.id || null}
        deviceName={revokePeer?.name || ""}
        onClose={() => setRevokePeer(null)}
        onRevoked={onChanged}
      />

      {removePeer && (
        <Modal
          open
          onClose={() => setRemovePeer(null)}
          title="Desvincular equipo"
          subtitle={removePeer.name}
          footer={
            <div className="flex gap-2">
              <Button variant="secondary" className="flex-1" onClick={() => setRemovePeer(null)}>
                Cancelar
              </Button>
              <Button
                variant="danger"
                className="flex-1"
                onClick={() => {
                  const target = removePeer;
                  setRemovePeer(null);
                  void remove(target);
                }}
              >
                Desvincular
              </Button>
            </div>
          }
        >
          <div className="rounded-xl border border-line bg-ink p-3 text-xs text-muted">
            Antes → después: <span className="font-semibold text-paper">Vinculado ({removePeer.name})</span> →{" "}
            <span className="font-semibold text-danger">Desvinculado</span>. Dejará de sincronizar con esta caja hasta que se vuelva a emparejar.
          </div>
        </Modal>
      )}
    </div>
  );
}
