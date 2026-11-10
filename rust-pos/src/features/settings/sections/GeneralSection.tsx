import { useState } from "react";
import { Moon, Pencil, Sun } from "lucide-react";
import type { SyncStatus } from "../../../bindings";
import { Button, Card, useToast } from "../../../components/ui";
import { savedTheme, setTheme, type Theme } from "../../../lib/theme";
import { BiometricCard } from "../BiometricCard";
import { RenameDeviceModal } from "../RenameDeviceModal";

/** Este equipo, apariencia y acceso con huella o rostro. */
export function GeneralSection({ status, onChanged }: { status: SyncStatus | undefined; onChanged: () => void }) {
  const notify = useToast();
  const [theme, setThemeState] = useState<Theme>(savedTheme);
  const [renameOpen, setRenameOpen] = useState(false);

  const choose = (next: Theme) => {
    if (next === theme) return;
    setThemeState(next);
    setTheme(next);
    notify(`Tema ${next === "light" ? "claro" : "oscuro"} activado`);
  };

  return (
    <div className="space-y-4">
      <Card className="space-y-3 p-4">
        <h2 className="text-sm font-semibold">Este equipo</h2>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Nombre</div>
            <div className="text-base font-bold">{status?.device.name ?? "…"}</div>
          </div>
          <Button size="sm" variant="secondary" onClick={() => setRenameOpen(true)} disabled={!status}>
            <Pencil size={12} /> Cambiar nombre
          </Button>
        </div>
        {status && (
          <div>
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">Código</div>
            <div className="font-mono text-sm font-bold text-lime">{status.device.short_code}</div>
            <p className="mt-0.5 text-[11px] text-muted">Va al inicio del número de cada ticket de este equipo.</p>
          </div>
        )}
      </Card>

      <Card className="space-y-3 p-4">
        <h2 className="text-sm font-semibold">Apariencia</h2>
        <div role="group" aria-label="Tema" className="inline-flex gap-1.5">
          {(
            [
              ["light", "Claro", Sun],
              ["dark", "Oscuro", Moon],
            ] as const
          ).map(([id, label, Icon]) => (
            <button
              key={id}
              type="button"
              aria-pressed={theme === id}
              onClick={() => choose(id)}
              className={
                "inline-flex min-h-10 items-center gap-1.5 rounded-lg border px-3 text-[13px] font-semibold transition-colors " +
                (theme === id ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper")
              }
            >
              <Icon size={14} /> {label}
            </button>
          ))}
        </div>
      </Card>

      <BiometricCard />

      {renameOpen && status && (
        <RenameDeviceModal
          open
          currentName={status.device.name}
          onClose={() => setRenameOpen(false)}
          onSaved={() => {
            notify("Nombre actualizado");
            onChanged();
          }}
        />
      )}
    </div>
  );
}
