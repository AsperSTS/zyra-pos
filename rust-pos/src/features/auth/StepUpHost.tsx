import { useCallback, useEffect, useRef, useState } from "react";
import { Fingerprint, ShieldCheck } from "lucide-react";
import { api, AppError, sensorName, type BiometricStatus } from "../../api";
import { setStepUpHandler } from "../../api/client";
import { Button, Field, Input, Modal, Spinner } from "../../components/ui";
import { useAuth } from "./AuthContext";

/**
 * Pide el PIN (o la huella en el teléfono) cuando el backend exige reautenticación para una acción
 * riesgosa (R60). Se monta una vez; `call()` espera su respuesta y reintenta la acción.
 */
export function StepUpHost() {
  const { user } = useAuth();
  const [open, setOpen] = useState(false);
  const [pin, setPin] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [bio, setBio] = useState<BiometricStatus | null>(null);
  const pending = useRef<((ok: boolean) => void) | null>(null);

  const close = useCallback((ok: boolean) => {
    pending.current?.(ok);
    pending.current = null;
    setOpen(false);
    setPin("");
    setError("");
    setBusy(false);
  }, []);

  useEffect(() => {
    setStepUpHandler(
      () =>
        new Promise<boolean>((resolve) => {
          // Si ya hay una petición esperando, esa se rechaza: solo se atiende una a la vez.
          pending.current?.(false);
          pending.current = resolve;
          setOpen(true);
        }),
    );
    return () => setStepUpHandler(null);
  }, []);

  useEffect(() => {
    if (!open || !user) return;
    api.biometricStatus(user.id).then(setBio).catch(() => setBio(null));
  }, [open, user]);

  const confirmWith = async (action: () => Promise<void>) => {
    setBusy(true);
    setError("");
    await new Promise<void>((resolve) =>
      window.requestAnimationFrame(() => window.requestAnimationFrame(() => resolve())),
    );
    try {
      await action();
      close(true);
    } catch (err) {
      setError(err instanceof AppError ? err.message : "No se pudo confirmar.");
      setPin("");
      setBusy(false);
    }
  };

  const canUseSensor = bio?.available === true && bio.enabled && !bio.locked;

  return (
    <Modal
      open={open}
      onClose={() => close(false)}
      title="Confirme su identidad"
      subtitle="Esta operación es delicada y pide su PIN otra vez."
      footer={
        <div className="flex w-full gap-2">
          <Button variant="secondary" className="flex-1" onClick={() => close(false)} disabled={busy}>
            Cancelar
          </Button>
          <Button
            className="flex-1"
            disabled={busy || pin.length < 4}
            onClick={() => void confirmWith(() => api.reauthStepUp(pin))}
          >
            {busy ? <Spinner /> : <ShieldCheck size={16} />} Confirmar
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        <Field label="PIN">
          <Input
            type="password"
            inputMode="numeric"
            autoComplete="off"
            autoFocus
            maxLength={4}
            value={pin}
            onChange={(e) => {
              const next = e.target.value.replace(/\D/g, "").slice(0, 4);
              setPin(next);
              // R50: con el cuarto dígito se confirma solo, igual que al iniciar sesión.
              if (next.length === 4 && !busy) void confirmWith(() => api.reauthStepUp(next));
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && pin.length >= 4 && !busy) {
                void confirmWith(() => api.reauthStepUp(pin));
              }
            }}
          />
        </Field>
        {canUseSensor && (
          <Button
            variant="secondary"
            className="h-12 w-full"
            disabled={busy}
            onClick={() => void confirmWith(() => api.reauthBiometric())}
          >
            <Fingerprint size={16} className="text-lime" /> Usar {bio ? sensorName(bio.kind) : "huella"}
          </Button>
        )}
        {error && <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">{error}</div>}
      </div>
    </Modal>
  );
}
