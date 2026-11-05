import { useState } from "react";
import { AlertTriangle } from "lucide-react";
import { api } from "../../api";
import { Button, Field, Input, Modal, useToast } from "../../components/ui";

interface RevokeDeviceModalProps {
  open: boolean;
  deviceId: string | null;
  deviceName: string;
  onClose: () => void;
  onRevoked: () => void;
}

export function RevokeDeviceModal({
  open,
  deviceId,
  deviceName,
  onClose,
  onRevoked,
}: RevokeDeviceModalProps) {
  const notify = useToast();
  const [reason, setReason] = useState("Robo o extravío");
  const [revoking, setRevoking] = useState(false);
  const [error, setError] = useState("");

  if (!deviceId) return null;

  const handleRevoke = async () => {
    if (!reason.trim()) {
      setError("Indica el motivo de la revocación.");
      return;
    }

    setRevoking(true);
    setError("");
    try {
      await api.revokeDevice(deviceId, reason.trim());
      notify(`Equipo ${deviceName} revocado. Sus ventas pasarán a cuarentena (R62)`);
      onRevoked();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRevoking(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Revocar equipo (R62)"
      subtitle={`Equipo: ${deviceName} (${deviceId.slice(0, 8)}…)`}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={revoking}>
            Cancelar
          </Button>
          <Button variant="danger" className="flex-1" onClick={handleRevoke} disabled={revoking}>
            {revoking ? "Revocando…" : "Revocar equipo"}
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

        <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-danger">
          <div className="flex items-center gap-2 font-semibold">
            <AlertTriangle size={15} /> Advertencia de seguridad
          </div>
          <p className="mt-1">
            Al revocar este equipo, dejará de sincronizar con el negocio. Si vendió sin conexión, sus eventos entrarán a la lista de cuarentena para que decidas si aceptarlos o descartarlos.
          </p>
        </div>

        <Field label="Motivo de la revocación (R62)">
          <Input
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            placeholder="Extravío, baja del empleado, etc."
            autoFocus
          />
        </Field>
      </div>
    </Modal>
  );
}
