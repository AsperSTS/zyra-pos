import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, Copy, ShieldAlert, Sparkles } from "lucide-react";
import { api } from "../../api";
import { Button, Card, Modal, Spinner, useToast } from "../../components/ui";

/** Megabytes para mostrar; `null` es un valor que el sistema no dejó medir. */
function megabytes(value: number | null): string {
  return value === null ? "no medido" : `${value} MB`;
}

type ReportType = Awaited<ReturnType<typeof api.checkCompatibility>>;

export function CompatModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const notify = useToast();
  const [report, setReport] = useState<ReportType | null>(null);
  const [loading, setLoading] = useState(false);
  const [lightMode, setLightMode] = useState<boolean>(() => {
    return localStorage.getItem("zyra_light_mode") === "true";
  });

  useEffect(() => {
    if (!open) return;
    setLoading(true);
    api
      .checkCompatibility()
      .then((rep) => {
        setReport(rep);
        // Si no tiene GPU dedicada, activar automáticamente el modo ligero por defecto si no estaba configurado
        if (rep.recommendLightMode && localStorage.getItem("zyra_light_mode") === null) {
          setLightMode(true);
          localStorage.setItem("zyra_light_mode", "true");
          document.documentElement.classList.add("light-mode");
        }
      })
      .catch((err) => notify(String(err), "error"))
      .finally(() => setLoading(false));
  }, [open, notify]);

  const toggleLightMode = (val: boolean) => {
    setLightMode(val);
    localStorage.setItem("zyra_light_mode", String(val));
    document.documentElement.classList.toggle("light-mode", val);
    notify(val ? "Modo ligero activado (sin sombras ni animaciones pesadas)" : "Modo normal activado");
  };

  const copyReport = async () => {
    if (!report) return;
    const lines = [
      "=== REPORTE DE COMPATIBILIDAD (SIN DATOS PERSONALES) ===",
      `Fecha: ${new Date(report.timestamp).toISOString()}`,
      `Plataforma: ${report.osName} (${report.osVersion})`,
      `RAM: ${megabytes(report.ramMb)}`,
      `Disco libre: ${megabytes(report.diskFreeMb)}`,
      `Puerto 47821 libre: ${report.portAvailable ? "Sí" : "En uso"}`,
      `Estado general: ${report.overallStatus.toUpperCase()}`,
      `Modo ligero recomendado: ${report.recommendLightMode ? "Sí" : "No"}`,
      "",
      "--- Puntos de verificación ---",
      ...report.checks.map(
        (c) => `[${c.status.toUpperCase()}] ${c.label}: ${c.value} - ${c.message}`,
      ),
    ];
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      notify("Reporte copiado al portapapeles", "info");
    } catch {
      notify("No se pudo copiar el reporte", "error");
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Diagnóstico y Compatibilidad"
      subtitle="Verificación de requisitos técnicos del equipo (T4.8)"
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <Button variant="secondary" onClick={copyReport} disabled={!report}>
            <Copy size={14} /> Copiar para soporte
          </Button>
          <Button variant="secondary" onClick={onClose}>
            Cerrar
          </Button>
        </div>
      }
    >
      <div className="space-y-4">
        {loading || !report ? (
          <div className="grid place-items-center py-12">
            <Spinner />
          </div>
        ) : (
          <>
            {/* Resumen del estado global */}
            <div
              className={`flex items-center gap-3 rounded-xl p-3 text-xs border ${
                report.overallStatus === "ok"
                  ? "border-lime/30 bg-lime/10 text-paper"
                  : report.overallStatus === "aviso"
                    ? "border-warn/30 bg-warn/10 text-paper"
                    : "border-danger/30 bg-danger/10 text-paper"
              }`}
            >
              {report.overallStatus === "ok" ? (
                <CheckCircle2 size={18} className="text-lime shrink-0" />
              ) : report.overallStatus === "aviso" ? (
                <AlertTriangle size={18} className="text-warn shrink-0" />
              ) : (
                <ShieldAlert size={18} className="text-danger shrink-0" />
              )}
              <div>
                <span className="font-bold">
                  {report.overallStatus === "ok"
                    ? "Este equipo cumple con todos los requisitos."
                    : report.overallStatus === "aviso"
                      ? "Equipo compatible con observaciones técnicas."
                      : "Requisitos no cumplidos. La app puede fallar."}
                </span>
                <div className="text-[11px] text-muted">
                  {report.osName} · RAM {megabytes(report.ramMb)} · {megabytes(report.diskFreeMb)} libres
                </div>
              </div>
            </div>

            {/* Configuración de Modo Ligero */}
            <Card className="p-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Sparkles size={16} className="text-lime" />
                  <div>
                    <div className="text-xs font-semibold text-paper">Modo ligero de interfaz</div>
                    <div className="text-[11px] text-muted">
                      Desactiva desenfoques y animaciones (ideal para PCs con gráficos integrados Intel HD)
                    </div>
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={lightMode}
                  onChange={(e) => toggleLightMode(e.target.checked)}
                  className="rounded border-line bg-card text-lime focus:ring-0"
                />
              </div>
            </Card>

            {/* Listado de verificaciones técnicas */}
            <div className="space-y-2">
              <div className="text-xs font-semibold text-muted">Verificaciones individuales:</div>
              <div className="divide-y divide-line rounded-xl border border-line bg-surface px-3">
                {report.checks.map((chk) => (
                  <div key={chk.id} className="flex items-start gap-2.5 py-2.5 text-xs">
                    {chk.status === "ok" ? (
                      <CheckCircle2 size={14} className="text-lime mt-0.5 shrink-0" />
                    ) : chk.status === "aviso" ? (
                      <AlertTriangle size={14} className="text-warn mt-0.5 shrink-0" />
                    ) : (
                      <ShieldAlert size={14} className="text-danger mt-0.5 shrink-0" />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center justify-between">
                        <span className="font-semibold text-paper">{chk.label}</span>
                        <span className="text-[11px] font-mono text-muted">{chk.value}</span>
                      </div>
                      <div className="text-[11px] text-muted">{chk.message}</div>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}
