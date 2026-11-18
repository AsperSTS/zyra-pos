import { useId, useState } from "react";
import { ArrowRight, Database, Link2, Sparkles, Store, Upload } from "lucide-react";
import { api } from "../../api";
import { validateSetup } from "../../lib/validation";
import { isPhone } from "../../lib/usePhone";
import { Button, Input, Spinner, cn } from "../../components/ui";
import { useAuth } from "./AuthContext";
import { JoinStorePanel } from "./JoinStorePanel";

type PathChoice = "zero" | "eleventa" | "join";

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

export function SetupWizard() {
  const { completeSetup, enterAfterSetup, refreshSession } = useAuth();
  const uid = useId();
  const [choice, setChoice] = useState<PathChoice>("zero");
  const [businessName, setBusinessName] = useState("");
  const [ownerName, setOwnerName] = useState("");
  const [pin, setPin] = useState("");
  const [requireCash, setRequireCash] = useState(true);
  const [seedDemo, setSeedDemo] = useState(false);
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [submitting, setSubmitting] = useState(false);
  const [progress, setProgress] = useState<string | null>(null);
  const [importFailed, setImportFailed] = useState(false);
  const [reading, setReading] = useState(false);
  const [eleventaFile, setEleventaFile] = useState<string | null>(null);
  const [eleventaBase64, setEleventaBase64] = useState<string | null>(null);

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) {
      setEleventaFile(null);
      setEleventaBase64(null);
      return;
    }
    setEleventaFile(file.name);
    setReading(true);
    try {
      const buf = await file.arrayBuffer();
      setEleventaBase64(arrayBufferToBase64(buf));
    } finally {
      setReading(false);
    }
  };

  const message = (err: unknown) => (err instanceof Error ? err.message : String(err));

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const fromEleventa = choice === "eleventa";
    if (fromEleventa && !eleventaBase64) {
      setErrors({ eleventaFile: "Seleccione un archivo .fdb de Eleventa." });
      return;
    }
    const val = validateSetup({
      businessName: fromEleventa ? businessName || "Mi Tienda" : businessName,
      ownerName: fromEleventa ? ownerName || "Dueño" : ownerName,
      pin,
    });
    if (!val.success) {
      setErrors(val.errors);
      return;
    }
    setSubmitting(true);
    setErrors({});
    setProgress(fromEleventa ? "Preparando el negocio…" : "Creando el negocio…");
    try {
      await completeSetup(
        {
          businessName: val.data.businessName,
          ownerName: val.data.ownerName,
          ownerUsername: "dueno",
          pin: val.data.pin,
          requireOpenRegister: requireCash,
          seedDemoData: fromEleventa ? false : seedDemo,
        },
        fromEleventa
          ? async () => {
              setProgress("Importando datos de Eleventa. Puede tardar varios minutos: no cierres la app.");
              await api.importEleventa({ fdbBase64: eleventaBase64 });
            }
          : undefined,
      );
    } catch (err) {
      setErrors({ [fromEleventa ? "eleventaFile" : "form"]: message(err) });
      setImportFailed(fromEleventa);
      setSubmitting(false);
      setProgress(null);
    }
  };

  return (
    // El contenedor se desplaza: en pantallas bajas (1366×768, teléfono con teclado) la tarjeta
    // centrada quedaba cortada por arriba y el título no se alcanzaba.
    <div className="h-full overflow-y-auto bg-ink text-paper">
    <div className="grid min-h-full place-items-center p-4">
      {progress && (
        <div role="status" aria-live="polite" className="fixed inset-0 z-50 grid place-items-center bg-ink/95 p-6 text-center">
          <div className="space-y-4">
            <Spinner className="h-8 w-8" />
            <p className="mx-auto max-w-sm text-sm text-paper">{progress}</p>
          </div>
        </div>
      )}
      <div className="w-full max-w-lg rounded-2xl border border-line bg-surface p-6 shadow-2xl">
        <div className="flex items-center gap-3">
          <div className="grid h-10 w-10 place-items-center rounded-xl bg-lime text-ink">
            <Store size={20} strokeWidth={2.5} />
          </div>
          <div>
            <h1 className="text-base font-bold tracking-tight">Bienvenido a Zyra</h1>
            <p className="text-xs text-muted">Configuración inicial del negocio</p>
          </div>
        </div>

        {/* Selector de camino (T3.5) */}
        <div className="mt-5 grid grid-cols-1 gap-2 sm:grid-cols-3">
          <button
            type="button"
            aria-pressed={choice === "zero"}
            onClick={() => setChoice("zero")}
            className={cn(
              "flex items-center gap-3 rounded-xl border p-3 text-left transition-colors sm:flex-col sm:items-start sm:gap-2 sm:p-3.5",
              choice === "zero"
                ? "border-lime/50 bg-lime/10"
                : "border-control-line bg-surface text-muted hover:border-line hover:text-paper",
            )}
          >
            <div className={cn("grid h-7 w-7 shrink-0 place-items-center rounded-lg", choice === "zero" ? "bg-lime text-ink" : "bg-surface text-muted")}>
              <Sparkles size={16} />
            </div>
            <div>
              <div className="text-xs font-bold text-paper">Empezar de cero</div>
              <div className="mt-0.5 text-xs text-muted">Nuevo negocio o catálogo limpio</div>
            </div>
          </button>

          <button
            type="button"
            aria-pressed={choice === "eleventa"}
            onClick={() => setChoice("eleventa")}
            className={cn(
              "flex items-center gap-3 rounded-xl border p-3 text-left transition-colors sm:flex-col sm:items-start sm:gap-2 sm:p-3.5",
              choice === "eleventa"
                ? "border-lime/50 bg-lime/10"
                : "border-control-line bg-surface text-muted hover:border-line hover:text-paper",
            )}
          >
            <div className={cn("grid h-7 w-7 shrink-0 place-items-center rounded-lg", choice === "eleventa" ? "bg-lime text-ink" : "bg-surface text-muted")}>
              <Database size={16} />
            </div>
            <div>
              <div className="text-xs font-bold text-paper">Traer datos de Eleventa</div>
              <div className="mt-0.5 text-xs text-muted">Importar catálogo, ventas y cortes</div>
            </div>
          </button>

          <button
            type="button"
            aria-pressed={choice === "join"}
            onClick={() => setChoice("join")}
            className={cn(
              "flex items-center gap-3 rounded-xl border p-3 text-left transition-colors sm:flex-col sm:items-start sm:gap-2 sm:p-3.5",
              choice === "join"
                ? "border-lime/50 bg-lime/10"
                : "border-control-line bg-surface text-muted hover:border-line hover:text-paper",
            )}
          >
            <div className={cn("grid h-7 w-7 shrink-0 place-items-center rounded-lg", choice === "join" ? "bg-lime text-ink" : "bg-surface text-muted")}>
              <Link2 size={16} />
            </div>
            <div>
              <div className="text-xs font-bold text-paper">Unirme a una tienda</div>
              <div className="mt-0.5 text-xs text-muted">Otro equipo ya usa Zyra</div>
            </div>
          </button>
        </div>

        {choice === "join" && <JoinStorePanel onJoined={refreshSession} />}

        <form onSubmit={handleSubmit} className={cn("mt-5 space-y-4", choice === "join" && "hidden")}>
          {choice === "eleventa" ? (
            <div className="rounded-xl border border-line bg-card p-4 text-xs text-muted">
              <div className="flex items-center gap-2 font-semibold text-paper">
                <Upload size={16} className="text-lime" /> Respaldo de Eleventa
              </div>
              <p className="mt-1 leading-relaxed">
                Seleccione el archivo de base de datos de Eleventa (<span className="font-mono text-paper">.fdb</span> o copia <span className="font-mono text-paper">.db</span>) para traer catálogo, existencias, ventas y cortes.
              </p>
              <div className="mt-3 flex items-center gap-3">
                <input
                  type="file"
                  accept=".fdb,.db"
                  id="eleventa-file"
                  className="peer sr-only"
                  onChange={(e) => {
                    void handleFileChange(e);
                  }}
                />
                <label
                  htmlFor="eleventa-file"
                  className="cursor-pointer rounded-lg border border-line bg-surface px-3 py-1.5 font-semibold text-paper hover:bg-line-soft peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-lime"
                >
                  Examinar archivo…
                </label>
                <span className="truncate text-xs text-paper">
                  {eleventaFile ?? "Ningún archivo seleccionado"}
                </span>
              </div>
              {reading && (
                <p role="status" className="mt-2 flex items-center gap-2 text-xs text-muted">
                  <Spinner /> Leyendo el archivo…
                </p>
              )}
              {errors.eleventaFile && (
                <p role="alert" className="mt-2 text-xs text-danger">{errors.eleventaFile}</p>
              )}
            </div>
          ) : null}

          <div>
            <label htmlFor={`${uid}-negocio`} className="text-xs font-semibold text-paper">Nombre de su negocio</label>
            <Input
              id={`${uid}-negocio`}
              aria-invalid={Boolean(errors.businessName)}
              aria-describedby={errors.businessName ? `${uid}-negocio-error` : undefined}
              value={businessName}
              onChange={(e) => setBusinessName(e.target.value)}
              placeholder="Ej. Abarrotes La Tiendita"
              // En escritorio se escribe de inmediato; en teléfono el teclado taparía las opciones.
              autoFocus={!isPhone()}
              className="mt-1.5"
            />
            {errors.businessName && <p id={`${uid}-negocio-error`} className="mt-1 text-xs text-danger">{errors.businessName}</p>}
          </div>

          <div>
            <label htmlFor={`${uid}-dueno`} className="text-xs font-semibold text-paper">Nombre del dueño</label>
            <Input
              id={`${uid}-dueno`}
              aria-invalid={Boolean(errors.ownerName)}
              aria-describedby={errors.ownerName ? `${uid}-dueno-error` : undefined}
              value={ownerName}
              onChange={(e) => setOwnerName(e.target.value)}
              placeholder="Ej. María López"
              className="mt-1.5"
            />
            {errors.ownerName && <p id={`${uid}-dueno-error`} className="mt-1 text-xs text-danger">{errors.ownerName}</p>}
          </div>

          <div>
            <label htmlFor={`${uid}-pin`} className="text-xs font-semibold text-paper">PIN de seguridad (4 dígitos)</label>
            <Input
              id={`${uid}-pin`}
              aria-invalid={Boolean(errors.pin)}
              aria-describedby={errors.pin ? `${uid}-pin-error` : undefined}
              type="password"
              maxLength={4}
              inputMode="numeric"
              autoComplete="off"
              value={pin}
              onChange={(e) => setPin(e.target.value.replace(/\D/g, ""))}
              placeholder="••••"
              className="mt-1.5"
            />
            {errors.pin && <p id={`${uid}-pin-error`} className="mt-1 text-xs text-danger">{errors.pin}</p>}
          </div>

          <div className="space-y-2 pt-2 border-t border-line">
            <label className="flex items-center gap-2.5 text-xs text-paper cursor-pointer">
              <input
                type="checkbox"
                checked={requireCash}
                onChange={(e) => setRequireCash(e.target.checked)}
                className="rounded border-line bg-card text-lime accent-lime"
              />
              Exigir apertura de caja antes de registrar ventas
            </label>
            {choice === "zero" && (
              <label className="flex items-center gap-2.5 text-xs text-paper cursor-pointer">
                <input
                  type="checkbox"
                  checked={seedDemo}
                  onChange={(e) => setSeedDemo(e.target.checked)}
                  className="rounded border-line bg-card text-lime accent-lime"
                />
                Cargar productos de prueba para demostración
              </label>
            )}
          </div>

          {errors.form && (
            <p role="alert" className="mt-4 text-sm text-danger">
              {errors.form}
            </p>
          )}
          <Button type="submit" disabled={submitting || reading} className="mt-5 h-12 w-full">
            {submitting ? <Spinner /> : <ArrowRight size={18} />}
            {importFailed ? "Reintentar importación" : "Completar inicio"}
          </Button>
          {importFailed && (
            <Button type="button" variant="secondary" className="mt-3 h-12 w-full" onClick={enterAfterSetup}>
              Entrar sin importar
            </Button>
          )}
        </form>
      </div>
    </div>
    </div>
  );
}
