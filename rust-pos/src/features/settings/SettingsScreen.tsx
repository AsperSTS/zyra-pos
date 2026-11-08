import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle, Cpu, Database, Download, HardDrive, Moon, Pencil,
  Plus, RefreshCw, ShieldAlert, Sun, Trash2, Wifi
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../api";
import { dateTime } from "../../lib/format";
import type { SyncStatus } from "../../bindings";
import { RevokeDeviceModal } from "./RevokeDeviceModal";
import { QuarantineModal } from "./QuarantineModal";
import { PairModal } from "./PairModal";
import { CompatModal } from "./CompatModal";
import { BiometricCard } from "./BiometricCard";
import { DriveBackupCard } from "./DriveBackupCard";
import { DemoYearCard } from "./DemoYearCard";
import { ImportTableCard } from "./ImportTableCard";
import { PrinterSettingsCard } from "./PrinterSettingsCard";
import { Button, Card, Field, Input, Modal, useToast } from "../../components/ui";

export function SettingsScreen({ reload }: { reload: () => Promise<void> }) {
  const notify = useToast();
  const [status, setStatus] = useState<SyncStatus | null>(null);
  const [theme, setTheme] = useState<"light" | "dark">("light");
  const [peerOpen, setPeerOpen] = useState(false);
  const [compatOpen, setCompatOpen] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const [quarantineOpen, setQuarantineOpen] = useState(false);
  const [revokePeer, setRevokePeer] = useState<{ id: string; name: string } | null>(null);
  const [removePeerTarget, setRemovePeerTarget] = useState<{ id: string; name: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setStatus(await api.syncStatus());
    } catch (err) {
      notify(String(err), "error");
    }
  }, [notify]);

  useEffect(() => {
    void load();
    const saved = localStorage.getItem("zyra_theme");
    const activeTheme = saved === "dark" ? "dark" : "light";
    setTheme(activeTheme);
    document.documentElement.setAttribute("data-theme", activeTheme);
    document.documentElement.classList.toggle("dark", activeTheme === "dark");
  }, [load]);

  useEffect(() => {
    const unlisten = listen("sync-finished", () => {
      void load();
      void reload();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [load, reload]);

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    setTheme(next);
    localStorage.setItem("zyra_theme", next);
    document.documentElement.setAttribute("data-theme", next);
    document.documentElement.classList.toggle("dark", next === "dark");
    notify(`Tema ${next === "light" ? "claro" : "oscuro"} activado`);
  };

  const handleSync = async (devId: string) => {
    setBusy(devId);
    try {
      const res = await api.syncNow(devId);
      notify(`${res.name}: ${res.received} recibidos, ${res.sent} enviados`);
      await load();
      await reload();
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleRemove = async (devId: string, name: string) => {
    try {
      await api.removePeer(devId);
      notify(`${name} desvinculado`, "info");
      await load();
    } catch (err) {
      notify(String(err), "error");
    }
  };

  const handleBackup = async () => {
    setBusy("backup");
    try {
      const res = await api.exportBackup();
      notify(`Respaldo generado: ${res.path}`, "info");
    } catch (err) {
      notify(String(err), "error");
    } finally {
      setBusy(null);
    }
  };

  const conflictsCount = status?.conflicts ?? 0;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Ajustes del Sistema</h1>
            <p className="text-xs text-muted">Sincronización, equipos, respaldos y tema visual (D4).</p>
          </div>
          <div className="flex items-center gap-2">
            <Button size="sm" variant="secondary" onClick={toggleTheme}>
              {theme === "dark" ? <Sun size={14} /> : <Moon size={14} />}
              {theme === "dark" ? "Tema claro" : "Tema oscuro"}
            </Button>
            <Button size="sm" variant="secondary" onClick={() => setQuarantineOpen(true)}>
              <ShieldAlert size={14} /> Cuarentena
            </Button>
          </div>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6 space-y-4">
        {/* Alerta roja de event_conflicts (T1.11, R76) */}
        {conflictsCount > 0 && (
          <div className="flex items-center justify-between rounded-xl border border-danger/60 bg-danger/15 p-4 text-danger">
            <div className="flex items-center gap-3">
              <AlertTriangle size={20} className="shrink-0" />
              <div>
                <div className="font-bold">Alerta: Hay {conflictsCount} conflicto(s) de secuencia en eventos (R76)</div>
                <div className="text-xs opacity-90">Dos equipos generaron la misma secuencia con datos distintos. Se preservaron ambos logs.</div>
              </div>
            </div>
            <Button size="sm" variant="danger" onClick={load}>Revisar</Button>
          </div>
        )}

        {/* Datos de este equipo */}
        {status?.device && (
          <Card className="p-4 space-y-3">
            <div className="flex items-center justify-between">
              <div>
                <div className="text-xs font-semibold text-muted">Equipo local</div>
                <div className="text-base font-bold text-paper">{status.device.name}</div>
              </div>
              <Button size="sm" variant="secondary" onClick={() => setRenameOpen(true)}>
                <Pencil size={12} /> Renombrar
              </Button>
            </div>
            <div className="grid grid-cols-2 gap-2 text-xs sm:grid-cols-4">
              <div className="rounded-lg bg-ink p-2"><div className="text-muted">Código</div><div className="font-mono font-bold text-lime">{status.device.short_code}</div></div>
              <div className="rounded-lg bg-ink p-2"><div className="text-muted">Eventos</div><div className="font-mono font-bold">{status.device.events}</div></div>
              <div className="rounded-lg bg-ink p-2"><div className="text-muted">IP / Puerto</div><div className="font-mono">{status.ip}:{status.port}</div></div>
              <div className="rounded-lg bg-ink p-2"><div className="text-muted">ID</div><div className="font-mono truncate">{status.device.id.slice(0, 10)}…</div></div>
            </div>
          </Card>
        )}

        {/* Equipos emparejados (peers) */}
        <Card className="p-4 space-y-3">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Wifi size={16} className="text-lime" />
              <span className="text-sm font-semibold">Equipos emparejados ({status?.peers.length || 0})</span>
            </div>
            <Button size="sm" onClick={() => setPeerOpen(true)}>
              <Plus size={14} /> Emparejar equipo
            </Button>
          </div>

          {!status?.peers.length ? (
            <div className="py-4 text-center text-xs text-muted">No hay otros equipos vinculados a este punto de venta.</div>
          ) : (
            <div className="divide-y divide-line">
              {status.peers.map((peer) => (
                <div key={peer.device_id} className="flex items-center justify-between py-2.5 text-xs">
                  <div>
                    <div className="font-bold text-paper">{peer.name}</div>
                    <div className="text-[11px] text-muted">{peer.address} · Visto {peer.last_seen ? dateTime(peer.last_seen) : "nunca"}</div>
                  </div>
                  <div className="flex gap-1.5">
                    <Button size="sm" variant="secondary" onClick={() => handleSync(peer.device_id)} disabled={busy === peer.device_id}>
                      <RefreshCw size={12} className={busy === peer.device_id ? "animate-spin" : ""} /> Sincronizar
                    </Button>
                    <Button size="sm" variant="secondary" onClick={() => setRemovePeerTarget({ id: peer.device_id, name: peer.name })}>
                      <Trash2 size={12} />
                    </Button>
                    <Button size="sm" variant="danger" onClick={() => setRevokePeer({ id: peer.device_id, name: peer.name })}>
                      Revocar
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </Card>

        {/* Configuración de impresora térmica */}
        <BiometricCard />
        <PrinterSettingsCard />
        <DriveBackupCard />
        <ImportTableCard />
        <DemoYearCard />

        {/* Respaldo y Base de Datos */}
        <Card className="p-4 space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold">
            <HardDrive size={16} className="text-lime" />
            <span>Mantenimiento y Respaldo</span>
          </div>
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" onClick={() => setCompatOpen(true)}>
              <Cpu size={14} /> Revisar este equipo
            </Button>
            <Button variant="secondary" onClick={handleBackup} disabled={busy === "backup"}>
              <Download size={14} /> Crear respaldo local
            </Button>
            <Button variant="secondary" onClick={async () => { setBusy("rebuild"); await api.rebuild(); setBusy(null); notify("Proyecciones reconstruidas"); }}>
              <Database size={14} /> Reconstruir proyecciones
            </Button>
          </div>
        </Card>
      </div>

      <RevokeDeviceModal
        open={Boolean(revokePeer)}
        deviceId={revokePeer?.id || null}
        deviceName={revokePeer?.name || ""}
        onClose={() => setRevokePeer(null)}
        onRevoked={() => void load()}
      />

      <QuarantineModal
        open={quarantineOpen}
        onClose={() => setQuarantineOpen(false)}
        onResolved={() => void load()}
      />

      <PairModal
        open={peerOpen}
        onClose={() => setPeerOpen(false)}
        onSaved={async () => {
          setPeerOpen(false);
          await load();
        }}
      />

      <CompatModal
        open={compatOpen}
        onClose={() => setCompatOpen(false)}
      />

      {removePeerTarget && (
        <Modal
          open
          onClose={() => setRemovePeerTarget(null)}
          title="Confirmar desvinculación de equipo (R60)"
          subtitle={removePeerTarget.name}
          footer={
            <div className="flex gap-2">
              <Button variant="secondary" className="flex-1" onClick={() => setRemovePeerTarget(null)}>
                Cancelar
              </Button>
              <Button
                variant="danger"
                className="flex-1"
                onClick={async () => {
                  const target = removePeerTarget;
                  setRemovePeerTarget(null);
                  await handleRemove(target.id, target.name);
                }}
              >
                Desvincular equipo
              </Button>
            </div>
          }
        >
          <div className="rounded-xl border border-line bg-ink p-3 text-xs text-muted">
            Estado antes → después: <span className="font-semibold text-paper">Vinculado ({removePeerTarget.name})</span> → <span className="font-semibold text-danger">Desvinculado</span>. Dejará de sincronizar automáticamente con esta caja hasta que se vuelva a emparejar.
          </div>
        </Modal>
      )}

      {/* Modal para renombrar equipo */}
      {renameOpen && (
        <Modal open onClose={() => setRenameOpen(false)} title="Renombrar este equipo" footer={null}>
          <div className="space-y-3">
            <Field label="Nombre del equipo">
              <Input
                defaultValue={status?.device.name || ""}
                placeholder="Caja Principal"
                onKeyDown={async (e) => {
                  if (e.key === "Enter") {
                    await api.renameDevice((e.target as HTMLInputElement).value.trim());
                    setRenameOpen(false);
                    void load();
                  }
                }}
              />
            </Field>
          </div>
        </Modal>
      )}
    </div>
  );
}
