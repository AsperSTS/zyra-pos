import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Database,
  Download,
  HardDrive,
  Loader2,
  Pencil,
  Plus,
  QrCode,
  Radio,
  RefreshCw,
  Server,
  ShieldCheck,
  Smartphone,
  Trash2,
  Wifi,
} from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { dateTime } from "../lib/format";
import type { SyncStatus } from "../bindings";
import { Scanner } from "../components/Scanner";
import {
  Button,
  Card,
  Field,
  Input,
  Modal,
  Spinner,
  useToast,
} from "../components/ui";

export function Settings({ reload }: { reload: () => Promise<void> }) {
  const notify = useToast();
  const [status, setStatus] = useState<SyncStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [peerOpen, setPeerOpen] = useState(false);
  const [renameOpen, setRenameOpen] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [syncingAll, setSyncingAll] = useState(false);

  const load = useCallback(async () => {
    try {
      setStatus(await api.syncStatus());
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setLoading(false);
    }
  }, [notify]);

  useEffect(() => {
    void load();
  }, [load]);

  // El hilo de sincronización avisa cuando termina una ronda automática.
  useEffect(() => {
    const unlisten = listen("sync-finished", () => {
      void load();
      void reload();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [load, reload]);

  const syncPeer = async (deviceId: string) => {
    setBusy(deviceId);
    try {
      const result = await api.syncNow(deviceId);
      notify(
        `${result.name}: ${result.received} recibidos, ${result.sent} enviados`,
      );
      await load();
      await reload();
    } catch (reason) {
      notify(String(reason), "error");
      await load();
    } finally {
      setBusy(null);
    }
  };

  const syncAll = async () => {
    if (!status?.peers.length) return;
    setSyncingAll(true);
    let ok = 0;
    for (const peer of status.peers) {
      try {
        await api.syncNow(peer.device_id);
        ok += 1;
      } catch {
        // Se reporta el resumen abajo.
      }
    }
    setSyncingAll(false);
    notify(`Sincronizados ${ok} de ${status.peers.length} equipos`);
    await load();
    await reload();
  };

  // Sin confirmación nativa: window.confirm no es fiable en WKWebView de iOS.
  // Para volver a conectarlo basta escanear un QR nuevo.
  const forgetPeer = async (peer: { device_id: string; name: string }) => {
    try {
      await api.removePeer(peer.device_id);
      notify(`${peer.name} quitado`, "info");
      await load();
    } catch (reason) {
      notify(String(reason), "error");
    }
  };

  const backup = async () => {
    setBusy("backup");
    try {
      const result = await api.exportBackup();
      notify(`Respaldo creado: ${result.path}`, "info");
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setBusy(null);
    }
  };

  const rebuild = async () => {
    setBusy("rebuild");
    try {
      const result = await api.rebuild();
      notify(`Proyecciones reconstruidas · ${result.hash.slice(0, 12)}`);
      await load();
      await reload();
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setBusy(null);
    }
  };

  const seed = async () => {
    setBusy("seed");
    try {
      const result = await api.seedDemo();
      notify(
        result.created > 0
          ? `${result.created} productos de prueba creados`
          : "Ya hay productos; no se agregó nada",
        "info",
      );
      await reload();
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setBusy(null);
    }
  };


  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <h1 className="text-lg font-semibold tracking-tight">Ajustes</h1>
        <p className="text-xs text-muted">
          Dispositivo, red local y respaldo. Nada sale a internet.
        </p>
      </div>

      <div className="flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {loading ? (
          <div className="flex items-center justify-center py-20 text-muted">
            <Spinner /> <span className="ml-2 text-sm">Leyendo estado…</span>
          </div>
        ) : !status ? null : (
          <div className="mx-auto max-w-3xl space-y-4">
            {status.conflicts && status.conflicts > 0 ? (
              <div className="flex items-center gap-3 rounded-lg border border-red-500/30 bg-red-500/10 p-3 text-red-400">
                <AlertTriangle size={18} className="shrink-0" />
                <div className="text-xs">
                  <span className="font-semibold">
                    {status.conflicts} conflicto{status.conflicts > 1 ? "s" : ""} de eventos detectado{status.conflicts > 1 ? "s" : ""}.
                  </span>{" "}
                  Se aplicaron las reglas de convergencia automática. Revisa el historial si observas inconsistencias.
                </div>
              </div>
            ) : null}
            <Card className="px-4 py-4">
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-3">
                  <div className="grid h-11 w-11 place-items-center rounded-xl border border-line bg-ink text-lime">
                    <Smartphone size={18} />
                  </div>
                  <div>
                    <div className="text-sm font-semibold">
                      {status.device.name}
                    </div>
                    <div className="text-[11px] text-muted">
                      Este dispositivo · código{" "}
                      <span className="font-mono font-semibold text-paper">
                        {status.device.short_code}
                      </span>
                    </div>
                  </div>
                </div>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setRenameOpen(true)}
                >
                  <Pencil size={14} /> Renombrar
                </Button>
              </div>

              <div className="mt-3 grid grid-cols-2 gap-2">
                <div className="rounded-xl border border-line bg-ink px-3 py-2.5">
                  <div className="text-[10px] uppercase tracking-wider text-muted">
                    Eventos en el log
                  </div>
                  <div className="text-base font-semibold tabular-nums">
                    {status.device.events.toLocaleString("es-MX")}
                  </div>
                </div>
                <div className="rounded-xl border border-line bg-ink px-3 py-2.5">
                  <div className="text-[10px] uppercase tracking-wider text-muted">
                    Dispositivos conocidos
                  </div>
                  <div className="text-base font-semibold tabular-nums">
                    {status.heads.length}
                  </div>
                </div>
              </div>

              <div className="mt-2 flex items-center gap-1.5 text-[11px] text-muted">
                <HardDrive size={12} />
                <span className="truncate font-mono">
                  {status.device.data_dir}
                </span>
              </div>
            </Card>

            <Card className="overflow-hidden">
              <div className="flex items-start justify-between gap-3 border-b border-line px-4 py-3">
                <div>
                  <div className="flex items-center gap-2 text-sm font-semibold">
                    <Wifi size={16} className="text-lime" /> Red local
                  </div>
                  <div className="mt-0.5 text-[11px] text-muted">
                    Los equipos se encuentran solos en tu WiFi. Cada cambio se
                    envía en cuanto ambos están abiertos.
                  </div>
                </div>
                {status.peers.length > 0 && (
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={syncAll}
                    disabled={syncingAll}
                  >
                    {syncingAll ? (
                      <Loader2 size={14} className="animate-spin" />
                    ) : (
                      <RefreshCw size={14} />
                    )}
                    Sincronizar todo
                  </Button>
                )}
              </div>

              <div className="px-4 py-3">
                <div className="flex items-center gap-1.5 text-[11px] text-muted">
                  <ShieldCheck size={12} className="text-lime" />
                  Sin nube, sin cuentas, sin permisos externos. Solo tu WiFi.
                </div>
              </div>

              <div className="border-t border-line px-4 py-3">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                    Equipos
                  </span>
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => setPeerOpen(true)}
                  >
                    <QrCode size={14} /> Emparejar
                  </Button>
                </div>

                {status.peers.length === 0 ? (
                  <div className="rounded-xl border border-dashed border-line px-3 py-5 text-center">
                    <Radio size={18} className="mx-auto text-muted" />
                    <div className="mt-1.5 text-[13px] font-medium">
                      Ningún equipo aún
                    </div>
                    <div className="mt-0.5 text-[11px] text-muted">
                      Toca Emparejar: muestra un código aquí o escanea el del
                      otro equipo. Solo se hace una vez.
                    </div>
                  </div>
                ) : (
                  <div className="space-y-2">
                    {status.peers.map((peer) => (
                      <div
                        key={peer.device_id}
                        className="flex items-center gap-3 rounded-xl border border-line bg-ink px-3 py-2.5"
                      >
                        <div className="grid h-8 w-8 shrink-0 place-items-center rounded-lg border border-line bg-card text-muted">
                          <Server size={14} />
                        </div>
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[13px] font-semibold">
                            {peer.name}
                          </div>
                          <div className="truncate text-[10px] text-muted">
                            {peer.last_seen
                              ? `Último sync ${dateTime(peer.last_seen)}`
                              : "Sin sincronizar"}
                          </div>
                          {peer.last_result && (
                            <div className="text-[10px] text-muted/70">
                              {peer.last_result}
                            </div>
                          )}
                        </div>
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => void syncPeer(peer.device_id)}
                          disabled={busy === peer.device_id}
                        >
                          {busy === peer.device_id ? (
                            <Loader2 size={13} className="animate-spin" />
                          ) : (
                            <RefreshCw size={13} />
                          )}
                          Sync
                        </Button>
                        <button
                          onClick={() => void forgetPeer(peer)}
                          className="grid h-8 w-8 shrink-0 place-items-center rounded-lg text-muted hover:bg-card hover:text-danger"
                          aria-label={`Quitar ${peer.name}`}
                        >
                          <Trash2 size={14} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </Card>

            <Card className="px-4 py-4">
              <div className="flex items-center gap-2 text-sm font-semibold">
                <Database size={16} className="text-info" /> Datos
              </div>
              <p className="mt-1 text-[11px] text-muted">
                El log de eventos es la fuente de verdad. Las tablas de ventas y
                stock se reconstruyen desde él en cualquier momento.
              </p>
              <div className="mt-3 flex flex-wrap gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={backup}
                  disabled={busy === "backup"}
                >
                  {busy === "backup" ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : (
                    <Download size={14} />
                  )}
                  Crear respaldo
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={rebuild}
                  disabled={busy === "rebuild"}
                >
                  {busy === "rebuild" ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : (
                    <RefreshCw size={14} />
                  )}
                  Reconstruir desde el log
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={seed}
                  disabled={busy === "seed"}
                >
                  {busy === "seed" ? (
                    <Loader2 size={14} className="animate-spin" />
                  ) : (
                    <Plus size={14} />
                  )}
                  Datos de demostración
                </Button>
              </div>

              <div className="mt-3 space-y-1.5">
                {status.heads.map((head) => (
                  <div
                    key={head.device_id}
                    className="flex items-center justify-between gap-2 rounded-lg border border-line bg-ink px-3 py-2 text-[11px]"
                  >
                    <span className="inline-flex items-center gap-1.5 text-muted">
                      <Check size={12} className="text-lime" />
                      {head.device_id === status.device.id
                        ? "este equipo"
                        : head.device_id.slice(0, 8)}
                    </span>
                    <span className="tabular-nums text-muted">
                      {head.seq} eventos
                    </span>
                    <span className="font-mono text-[10px] text-muted/60">
                      {head.hash.slice(0, 8)}
                    </span>
                  </div>
                ))}
              </div>
            </Card>

            <div className="rounded-2xl border border-line bg-card px-4 py-3 text-[11px] leading-relaxed text-muted">
              <div className="mb-1 font-semibold text-paper">
                Cómo probar sin internet
              </div>
              Apaga el WiFi de ambos equipos y vende. Cuando vuelvas a encender
              la misma red, pulsa Sincronizar. Las ventas de cada equipo se
              suman; si ambos venden el último artículo, el stock queda negativo
              (sobregiro) y ninguna venta se pierde.
            </div>
          </div>
        )}
      </div>

      <PairDialog
        open={peerOpen}
        onClose={() => setPeerOpen(false)}
        onSaved={async () => {
          setPeerOpen(false);
          await load();
        }}
      />
      <RenameDialog
        open={renameOpen}
        current={status?.device.name || ""}
        onClose={() => setRenameOpen(false)}
        onSaved={async () => {
          setRenameOpen(false);
          await load();
          await reload();
        }}
      />
    </div>
  );
}

function PairDialog({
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
  const [pairing, setPairing] = useState<{ svg: string; code: string } | null>(
    null,
  );
  const [scanning, setScanning] = useState(false);
  const [pasted, setPasted] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  // Cada vez que se abre, se genera un código nuevo de un solo uso.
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
        <div className="flex gap-2">
          {tab("show", "Mostrar código")}
          {tab("scan", "Escanear código")}
        </div>

        {mode === "show" ? (
          pairing ? (
            <div className="space-y-3 text-center">
              <div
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
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
            {error}
          </div>
        )}
      </div>
    </Modal>
  );
}

function RenameDialog({
  open,
  current,
  onClose,
  onSaved,
}: {
  open: boolean;
  current: string;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const notify = useToast();
  const [name, setName] = useState(current);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setName(current);
    setError("");
  }, [open, current]);

  const submit = async () => {
    if (!name.trim()) {
      setError("El nombre no puede quedar vacío.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.renameDevice(name.trim());
      notify("Nombre actualizado");
      await onSaved();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Renombrar equipo"
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={submit} disabled={saving}>
            {saving ? "Guardando…" : "Guardar"}
          </Button>
        </div>
      }
    >
      <Field label="Nombre del dispositivo">
        <Input
          value={name}
          onChange={(event) => setName(event.target.value)}
          placeholder="Caja mostrador"
          autoFocus
        />
      </Field>
      {error && (
        <div className="mt-3 rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-paper">
          {error}
        </div>
      )}
    </Modal>
  );
}
