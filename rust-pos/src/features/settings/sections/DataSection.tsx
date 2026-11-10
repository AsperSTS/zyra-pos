import { useState } from "react";
import { Download, HardDrive } from "lucide-react";
import { api } from "../../../api";
import { Button, Card, useToast } from "../../../components/ui";
import { DemoYearCard } from "../DemoYearCard";
import { DriveBackupCard } from "../DriveBackupCard";
import { ImportTableCard } from "../ImportTableCard";

/** Respaldos, importación de catálogo o clientes y datos de demostración. */
export function DataSection() {
  const notify = useToast();
  const [busy, setBusy] = useState(false);

  const backup = async () => {
    setBusy(true);
    try {
      const res = await api.exportBackup();
      notify(`Respaldo guardado en ${res.path}`, "info");
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <DriveBackupCard />
      <Card className="space-y-3 p-4">
        <h2 className="flex items-center gap-2 text-sm font-semibold">
          <HardDrive size={16} className="text-lime" /> Copia en este equipo
        </h2>
        <p className="text-xs text-muted">Guarda una copia de toda la tienda en una carpeta de esta computadora.</p>
        <div>
          <Button variant="secondary" onClick={() => void backup()} disabled={busy}>
            <Download size={14} /> {busy ? "Guardando…" : "Crear copia ahora"}
          </Button>
        </div>
      </Card>
      <ImportTableCard />
      <DemoYearCard />
    </div>
  );
}
