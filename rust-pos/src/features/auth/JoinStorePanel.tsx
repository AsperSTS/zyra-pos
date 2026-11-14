import { useEffect, useRef, useState } from "react";
import { Camera, Link2 } from "lucide-react";
import { api } from "../../api";
import { Scanner } from "../../components/LazyScanner";
import { Button, Input, Spinner } from "../../components/ui";

/** Cada cuánto se pregunta si ya llegaron los usuarios de la tienda, y hasta cuándo. */
const POLL_MS = 1500;
const WAIT_MS = 90_000;

/**
 * Tercer camino de inicio: este equipo se une a una tienda que ya existe. No crea negocio ni
 * dueño: se empareja con el equipo principal (código QR o pegado) y recibe por sincronización
 * el catálogo, los clientes y los usuarios. Cuando llegan, se entra con el PIN de siempre.
 */
export function JoinStorePanel({ onJoined }: { onJoined: () => Promise<void> }) {
  const [code, setCode] = useState("");
  const [scanning, setScanning] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  /** Espera a que la sincronización traiga a los usuarios de la tienda. */
  const waitForStore = async (name: string) => {
    const deadline = Date.now() + WAIT_MS;
    while (alive.current && Date.now() < deadline) {
      await api.triggerSyncAll().catch(() => undefined);
      await new Promise((done) => setTimeout(done, POLL_MS));
      if (!(await api.needsInitialSetup())) {
        await onJoined();
        return;
      }
    }
    if (alive.current) {
      setStatus("");
      setError(`Ya está emparejado con ${name}, pero sus datos no han llegado. Revise que los dos equipos estén en la misma red WiFi y vuelva a intentar.`);
    }
  };

  const connect = async (text: string) => {
    const value = text.trim();
    if (!value) {
      setError("Escanee o pegue el código que muestra el equipo principal.");
      return;
    }
    setError("");
    setStatus("Conectando con la tienda…");
    try {
      const host = await api.pairWith(value);
      setStatus(`Conectado con ${host.name}. Recibiendo catálogo y usuarios…`);
      await waitForStore(host.name);
    } catch (reason) {
      setStatus("");
      setError(String(reason));
    }
  };

  return (
    <div className="mt-5 space-y-4">
      <div className="rounded-xl border border-line bg-card p-4 text-xs leading-relaxed text-muted">
        <div className="flex items-center gap-2 font-semibold text-paper">
          <Link2 size={16} className="text-lime" /> Unirse a una tienda que ya usa Zyra
        </div>
        <p className="mt-1">
          En el equipo principal abra <span className="font-semibold text-paper">Ajustes › Equipos › Emparejar equipo</span>. Escanee aquí el código que aparece, o péguelo. Este equipo recibirá el catálogo, los clientes y los usuarios; entrará con su PIN de siempre.
        </p>
      </div>

      <Button type="button" variant="secondary" className="h-12 w-full" disabled={Boolean(status)} onClick={() => setScanning(true)}>
        <Camera size={16} /> Escanear código con la cámara
      </Button>

      <div className="space-y-1.5">
        <label htmlFor="join-code" className="block text-xs font-semibold text-paper">
          O pegue el código
        </label>
        <Input
          id="join-code"
          value={code}
          onChange={(e) => setCode(e.target.value)}
          autoComplete="off"
          autoCorrect="off"
          spellCheck={false}
          placeholder="Código del equipo principal"
          aria-describedby={error ? "join-error" : undefined}
        />
      </div>

      {status && (
        <p role="status" aria-live="polite" className="flex items-center gap-2 text-xs text-paper">
          <Spinner className="h-4 w-4" /> {status}
        </p>
      )}
      {error && (
        <p id="join-error" role="alert" className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-danger">
          {error}
        </p>
      )}

      <Button type="button" className="h-12 w-full text-base" disabled={Boolean(status)} onClick={() => void connect(code)}>
        Unirme a la tienda
      </Button>

      <Scanner
        open={scanning}
        onClose={() => setScanning(false)}
        onScan={(scanned) => {
          setScanning(false);
          setCode(scanned);
          void connect(scanned);
        }}
      />
    </div>
  );
}
