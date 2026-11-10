import { useEffect, useState } from "react";
import { Copy, QrCode } from "lucide-react";
import { api } from "../../api";
import { Scanner } from "../../components/LazyScanner";
import { Button, Field, Input, Modal, Spinner, useToast } from "../../components/ui";

export function PairModal({
  open,
  onClose,
  onSaved,
}: {
  open: boolean;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const notify = useToast();
  const [mode, setMode] = useState<"show" | "scan">("show");
  const [pairing, setPairing] = useState<{ svg: string; code: string } | null>(null);
  const [scanning, setScanning] = useState(false);
  const [pasted, setPasted] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setMode("show");
    setScanning(false);
    setPasted("");
    setError("");
    setPairing(null);
    api
      .startPairing()
      .then(setPairing)
      .catch((reason) => setError(String(reason)));
  }, [open]);

  const connect = async (code: string) => {
    if (!code.trim()) {
      setError("Escanea o pega el código del otro equipo.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      const result = await api.pairWith(code.trim());
      notify(`Conectado con ${result.name}`);
      await onSaved();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  const copyCode = async () => {
    if (!pairing) return;
    try {
      await navigator.clipboard.writeText(pairing.code);
      notify("Código copiado", "info");
    } catch {
      notify("No se pudo copiar", "error");
    }
  };

  const tab = (id: "show" | "scan", label: string) => (
    <button
      type="button"
      role="tab"
      aria-selected={mode === id}
      onClick={() => {
        setMode(id);
        setError("");
        setScanning(id === "scan");
      }}
      className={
        mode === id
          ? "flex-1 rounded-xl bg-lime/15 px-3 py-2 text-[12px] font-semibold text-lime"
          : "flex-1 rounded-xl border border-line px-3 py-2 text-[12px] font-semibold text-muted"
      }
    >
      {label}
    </button>
  );

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Emparejar equipo"
      subtitle="Se hace una sola vez. Después se sincronizan solos."
      footer={
        <Button variant="secondary" className="w-full" onClick={onClose}>
          Cerrar
        </Button>
      }
    >
      <div className="space-y-3">
        <div role="tablist" aria-label="Forma de emparejar" className="flex gap-2">
          {tab("show", "Mostrar código")}
          {tab("scan", "Escanear código")}
        </div>

        {mode === "show" ? (
          pairing ? (
            <div className="space-y-3 text-center">
              <div
                role="img"
                aria-label="Código QR para emparejar este equipo con otro"
                className="mx-auto w-fit rounded-2xl bg-white p-3 [&_svg]:h-56 [&_svg]:w-56"
                dangerouslySetInnerHTML={{ __html: pairing.svg }}
              />
              <div className="text-[11px] text-muted">
                Escanéalo desde el otro equipo. Vence en 5 minutos.
              </div>
              <Button variant="ghost" size="sm" onClick={copyCode}>
                <Copy size={13} /> Copiar código
              </Button>
            </div>
          ) : (
            <div className="grid place-items-center py-10">
              {error ? null : <Spinner />}
            </div>
          )
        ) : (
          <div className="space-y-3">
            <Button
              className="w-full"
              onClick={() => setScanning(true)}
              disabled={saving}
            >
              <QrCode size={14} /> Abrir cámara
            </Button>
            <Field label="O pega el código">
              <Input
                value={pasted}
                onChange={(event) => setPasted(event.target.value)}
                placeholder="ZYRA1:…"
              />
            </Field>
            <Button
              variant="secondary"
              className="w-full"
              onClick={() => void connect(pasted)}
              disabled={saving}
            >
              {saving ? "Conectando…" : "Conectar"}
            </Button>
          </div>
        )}

        <Scanner
          open={scanning && mode === "scan"}
          onClose={() => setScanning(false)}
          onScan={(text) => void connect(text)}
        />

        <div className="rounded-xl border border-line bg-ink px-3 py-2.5 text-[11px] text-muted">
          Ambos equipos deben estar en la misma WiFi. No hace falta internet.
        </div>
        {error && (
          <div role="alert" className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}
