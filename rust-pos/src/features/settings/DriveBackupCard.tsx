import { useCallback, useEffect, useState } from "react";
import { Cloud } from "lucide-react";
import { api, AppError, type DriveFrequency, type DriveStatus } from "../../api";
import { Button, Card, Field, Input, Modal, Select, Spinner, useToast } from "../../components/ui";
import { driveConfigSchema } from "../../schemas";

const FREQUENCY_LABEL: Record<DriveFrequency, string> = {
  daily: "Diaria",
  weekly: "Semanal",
  monthly: "Mensual",
};

function describeLast(ms: number | null): string {
  return ms === null ? "Aún no hay respaldos." : `Último respaldo: ${new Date(ms).toLocaleString("es-MX")}`;
}

/** Respaldo cifrado en Google Drive del dueño (R73). El código de recuperación se muestra una sola vez. */
export function DriveBackupCard() {
  const notify = useToast();
  const [status, setStatus] = useState<DriveStatus | null>(null);
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [frequency, setFrequency] = useState<DriveFrequency>("weekly");
  const [busy, setBusy] = useState(false);
  const [recoveryCode, setRecoveryCode] = useState<string | null>(null);
  const [loadError, setLoadError] = useState("");

  const load = useCallback(async () => {
    try {
      const s = await api.driveStatus();
      setStatus(s);
      setFrequency(s.frequency);
      setLoadError("");
    } catch (err) {
      // Antes la tarjeta desaparecía sin decir nada: no se sabía si faltaba o si había fallado.
      setStatus(null);
      setLoadError(String(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
      await load();
    } catch (err) {
      notify(err instanceof AppError ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  const save = (enabled: boolean) =>
    run(async () => {
      const parsed = driveConfigSchema.safeParse({ clientId, clientSecret, frequency, enabled });
      if (!parsed.success) throw new AppError("validation", parsed.error);
      await api.driveConfigure(parsed.data);
      notify("Configuración guardada");
    });

  const connect = () =>
    run(async () => {
      const res = await api.driveConnect();
      if (res.recoveryCode) setRecoveryCode(res.recoveryCode);
      notify("Google Drive conectado");
    });

  const backupNow = () =>
    run(async () => {
      const res = await api.driveBackupNow();
      notify(`Respaldo subido: ${res.name}`);
    });

  if (!status) {
    if (!loadError) return null; // todavía cargando
    return (
      <Card className="p-4">
        <div role="alert" className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-sm text-danger">
          <div className="font-semibold">No se pudo leer el estado del respaldo en Google Drive</div>
          <p className="mt-1 text-xs">{loadError}</p>
          <Button size="sm" variant="secondary" className="mt-3" onClick={() => void load()}>
            Reintentar
          </Button>
        </div>
      </Card>
    );
  }

  return (
    <Card className="p-4 space-y-4">
      <div className="flex items-center gap-3">
        <Cloud size={20} className="text-lime" />
        <div>
          <div className="text-sm font-semibold">Respaldo en Google Drive</div>
          <div className="text-xs text-muted">
            Se cifra en este equipo antes de subir. Sin el código de recuperación no se puede abrir. {describeLast(status.lastBackupMs)}
          </div>
        </div>
      </div>

      {!status.hasClient && (
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <Field label="ID de cliente de Google">
            <Input className="h-12" value={clientId} onChange={(e) => setClientId(e.target.value)} autoComplete="off" />
          </Field>
          <Field label="Secreto de cliente">
            <Input className="h-12" type="password" value={clientSecret} onChange={(e) => setClientSecret(e.target.value)} autoComplete="off" />
          </Field>
        </div>
      )}

      {busy && (
        <p role="status" className="flex items-center gap-2 text-sm text-muted">
          <Spinner /> Trabajando con Google Drive. Puede tardar unos minutos…
        </p>
      )}
      <Field label="Frecuencia">
        <Select className="h-12" value={frequency} onChange={(e) => setFrequency(e.target.value as DriveFrequency)}>
          {(Object.keys(FREQUENCY_LABEL) as DriveFrequency[]).map((f) => (
            <option key={f} value={f}>
              {FREQUENCY_LABEL[f]}
            </option>
          ))}
        </Select>
      </Field>

      <div className="flex flex-wrap gap-2">
        {!status.hasClient && (
          <Button className="h-12" disabled={busy} onClick={() => void save(true)}>
            Guardar
          </Button>
        )}
        {status.hasClient && !status.connected && (
          <Button className="h-12" disabled={busy} onClick={() => void connect()}>
            Conectar con Google
          </Button>
        )}
        {status.connected && (
          <>
            <Button className="h-12" disabled={busy} onClick={() => void backupNow()}>
              Respaldar ahora
            </Button>
            <Button className="h-12" variant="secondary" disabled={busy} onClick={() => void run(() => api.driveDisconnect())}>
              Desconectar
            </Button>
          </>
        )}
      </div>

      {recoveryCode && (
        <Modal open title="Código de recuperación" onClose={() => setRecoveryCode(null)}>
          <p className="text-sm">
            Anótalo e imprímelo ahora. No se vuelve a mostrar y sin él no se puede abrir un respaldo si pierdes este equipo.
          </p>
          <p className="my-4 break-all font-mono text-lg font-semibold">{recoveryCode}</p>
          <Button className="h-12" onClick={() => setRecoveryCode(null)}>Ya lo guardé</Button>
        </Modal>
      )}
    </Card>
  );
}
