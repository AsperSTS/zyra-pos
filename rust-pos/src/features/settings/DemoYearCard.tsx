import { useState } from "react";
import { api, AppError } from "../../api";
import { Button, Card, useToast } from "../../components/ui";

/** Datos demo de un año (R54): opcionales y solo para conocer la app. Nunca en una tienda real. */
export function DemoYearCard() {
  const notify = useToast();
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  const run = async () => {
    setBusy(true);
    try {
      const r = await api.seedDemoYear();
      notify(`Listo: ${r.sales} ventas de ejemplo`);
    } catch (err) {
      notify(err instanceof AppError ? err.message : String(err), "error");
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  };

  return (
    <Card className="space-y-3 p-4">
      <div className="text-sm font-semibold">Datos de demostración de un año</div>
      <p className="text-xs text-muted">
        Agrega un año inventado de ventas, gastos y resurtidos para ver el panel con datos. Se mezcla con los datos
        reales: úsalo solo en una instalación de prueba.
      </p>
      {confirming ? (
        <div className="flex gap-2">
          <Button className="h-12" disabled={busy} onClick={() => void run()}>
            Sí, agregar datos de ejemplo
          </Button>
          <Button className="h-12" variant="secondary" disabled={busy} onClick={() => setConfirming(false)}>
            Cancelar
          </Button>
        </div>
      ) : (
        <Button className="h-12" variant="secondary" onClick={() => setConfirming(true)}>
          Agregar datos de ejemplo
        </Button>
      )}
    </Card>
  );
}
