import { useEffect, useState } from "react";
import { DollarSign, Printer, Send, Sliders } from "lucide-react";
import { api, type PrinterSettings } from "../../api";
import { Button, Card, Field, Input, Select, useToast } from "../../components/ui";

export function PrinterSettingsCard() {
  const notify = useToast();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [drawing, setDrawing] = useState(false);

  const [settings, setSettings] = useState<PrinterSettings>({
    enabled: false,
    connectionType: "none",
    ip: "192.168.1.200",
    port: 9100,
    paperWidth: "58mm",
    openDrawerOnSale: false,
    autoPrintOnSale: false,
  });

  useEffect(() => {
    let mounted = true;
    void (async () => {
      try {
        const data = await api.getPrinterSettings();
        if (mounted) setSettings(data);
      } catch (err) {
        notify(String(err), "error");
      } finally {
        if (mounted) setLoading(false);
      }
    })();
    return () => {
      mounted = false;
    };
  }, [notify]);

  const handleSave = async () => {
    setSaving(true);
    try {
      const res = await api.savePrinterSettings(settings);
      notify(res.message, res.success ? "success" : "info");
    } catch (err) {
      notify(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async () => {
    setTesting(true);
    try {
      const res = await api.testPrinter(settings);
      notify(res.message, res.success ? "success" : "error");
    } catch (err) {
      notify(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setTesting(false);
    }
  };

  const handleOpenDrawer = async () => {
    setDrawing(true);
    try {
      const res = await api.openCashDrawer();
      notify(res.message, res.success ? "success" : "info");
    } catch (err) {
      notify(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setDrawing(false);
    }
  };

  if (loading) {
    return (
      <Card className="p-4">
        <div className="text-xs text-muted">Cargando configuración de impresora...</div>
      </Card>
    );
  }

  return (
    <Card className="p-4 space-y-4">
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Printer size={18} className="text-lime" />
          <span className="text-sm font-semibold">Impresora de tickets y cajón (ESC/POS)</span>
        </div>
        <span className="text-xs text-muted font-mono">
          {settings.enabled ? "Activa" : "Desactivada"}
        </span>
      </div>

      <p className="text-xs text-muted">
        Conexión directa por red local (Ethernet o Wi-Fi en puerto 9100) para impresoras térmicas de 58 mm o 80 mm.
      </p>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Estado de impresora">
          <Select
            value={settings.enabled ? "enabled" : "disabled"}
            onChange={(e) =>
              setSettings((s) => ({
                ...s,
                enabled: e.target.value === "enabled",
                connectionType: e.target.value === "enabled" ? "network" : "none",
              }))
            }
          >
            <option value="disabled">Desactivada (compartir por pantalla/WhatsApp)</option>
            <option value="enabled">Habilitada (impresión térmica directa)</option>
          </Select>
        </Field>

        <Field label="Ancho de papel">
          <Select
            value={settings.paperWidth}
            onChange={(e) =>
              setSettings((s) => ({
                ...s,
                paperWidth: e.target.value as "58mm" | "80mm",
              }))
            }
            disabled={!settings.enabled}
          >
            <option value="58mm">58 mm (32 columnas estándar)</option>
            <option value="80mm">80 mm (48 columnas)</option>
          </Select>
        </Field>

        <Field label="Dirección IP de impresora">
          <Input
            value={settings.ip}
            placeholder="192.168.1.200"
            onChange={(e) =>
              setSettings((s) => ({ ...s, ip: e.target.value.trim() }))
            }
            disabled={!settings.enabled}
          />
        </Field>

        <Field label="Puerto RAW">
          <Input
            type="number"
            value={settings.port}
            onChange={(e) =>
              setSettings((s) => ({
                ...s,
                port: Number(e.target.value) || 9100,
              }))
            }
            disabled={!settings.enabled}
          />
        </Field>
      </div>

      <div className="space-y-2 border-t border-line pt-3">
        <label className="flex items-center gap-2 text-xs cursor-pointer">
          <input
            type="checkbox"
            checked={settings.openDrawerOnSale}
            onChange={(e) =>
              setSettings((s) => ({ ...s, openDrawerOnSale: e.target.checked }))
            }
            disabled={!settings.enabled}
            className="rounded border-line bg-ink text-lime focus:ring-0"
          />
          <span>Abrir cajón de dinero automáticamente al registrar venta</span>
        </label>

        <label className="flex items-center gap-2 text-xs cursor-pointer">
          <input
            type="checkbox"
            checked={settings.autoPrintOnSale}
            onChange={(e) =>
              setSettings((s) => ({ ...s, autoPrintOnSale: e.target.checked }))
            }
            disabled={!settings.enabled}
            className="rounded border-line bg-ink text-lime focus:ring-0"
          />
          <span>Imprimir ticket automáticamente al completar la venta</span>
        </label>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3">
        <div className="flex gap-2">
          <Button
            size="sm"
            variant="secondary"
            onClick={handleTest}
            disabled={testing || !settings.enabled}
          >
            <Send size={14} /> {testing ? "Enviando..." : "Probar impresora"}
          </Button>

          <Button
            size="sm"
            variant="secondary"
            onClick={handleOpenDrawer}
            disabled={drawing || !settings.enabled}
          >
            <DollarSign size={14} /> {drawing ? "Abriendo..." : "Abrir cajón"}
          </Button>
        </div>

        <Button size="sm" onClick={handleSave} disabled={saving}>
          <Sliders size={14} /> {saving ? "Guardando..." : "Guardar ajustes"}
        </Button>
      </div>
    </Card>
  );
}
