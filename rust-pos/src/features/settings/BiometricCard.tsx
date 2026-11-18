import { useCallback, useEffect, useState } from "react";
import { Fingerprint } from "lucide-react";
import { api, AppError, sensorName, type BiometricStatus } from "../../api";
import { Button, Card, useToast } from "../../components/ui";
import { useAuth } from "../auth";

/**
 * Huella o rostro de quien tiene la sesión abierta (R59-R61). Solo aparece en un teléfono con sensor.
 * Para activarla se pide el PIN al entrar; aquí solo se puede apagar.
 */
export function BiometricCard() {
  const { user } = useAuth();
  const notify = useToast();
  const [status, setStatus] = useState<BiometricStatus | null>(null);

  const load = useCallback(async () => {
    if (!user) return;
    try {
      setStatus(await api.biometricStatus(user.id));
    } catch {
      setStatus(null);
    }
  }, [user]);

  useEffect(() => {
    void load();
  }, [load]);

  if (!status?.available) return null;

  const turnOff = async () => {
    try {
      await api.disableBiometric();
      notify("Huella desactivada en este teléfono");
      await load();
    } catch (err) {
      notify(err instanceof AppError ? err.message : String(err), "error");
    }
  };

  return (
    <Card className="p-4">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <Fingerprint size={20} className="text-lime" />
          <div>
            <div className="text-sm font-semibold">{status ? sensorName(status.kind) : "Huella"}</div>
            <div className="text-xs text-muted">
              {status.enabled
                ? "Activada en este teléfono. La app no guarda los datos biométricos: los valida el sistema."
                : `Apagada. Se activa al entrar con su PIN y marcar la casilla de ${sensorName(status.kind)}.`}
            </div>
          </div>
        </div>
        {status.enabled && (
          <Button variant="secondary" onClick={() => void turnOff()}>
            Desactivar
          </Button>
        )}
      </div>
    </Card>
  );
}
