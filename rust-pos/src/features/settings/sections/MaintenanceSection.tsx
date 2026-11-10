import { useState } from "react";
import { Cpu, Wrench } from "lucide-react";
import { api } from "../../../api";
import { Button, Card, Modal, useToast } from "../../../components/ui";
import { useAuth } from "../../auth";
import { CompatModal } from "../CompatModal";

/** Diagnóstico del equipo y reparación de cifras. */
export function MaintenanceSection({ reload }: { reload: () => Promise<void> }) {
  const notify = useToast();
  const { user } = useAuth();
  const [compatOpen, setCompatOpen] = useState(false);
  const [repairOpen, setRepairOpen] = useState(false);
  const [repairing, setRepairing] = useState(false);
  const canRepair = user?.permissions.includes("gestionar_usuarios") ?? false;

  const repair = async () => {
    setRepairing(true);
    try {
      await api.rebuild();
      await reload();
      setRepairOpen(false);
      notify("Cifras recalculadas");
    } catch (reason) {
      notify(String(reason), "error");
    } finally {
      setRepairing(false);
    }
  };

  return (
    <div className="space-y-4">
      <Card className="space-y-3 p-4">
        <h2 className="flex items-center gap-2 text-sm font-semibold">
          <Cpu size={16} className="text-lime" /> Revisar este equipo
        </h2>
        <p className="text-xs text-muted">Comprueba memoria, disco y red para saber si el equipo aguanta el uso diario.</p>
        <div>
          <Button variant="secondary" onClick={() => setCompatOpen(true)}>
            Revisar ahora
          </Button>
        </div>
      </Card>

      {canRepair && (
        <Card className="space-y-3 p-4">
          <h2 className="flex items-center gap-2 text-sm font-semibold">
            <Wrench size={16} className="text-lime" /> Recalcular cifras
          </h2>
          <p className="text-xs text-muted">
            Vuelve a calcular existencias, saldos y reportes. Úselo solo si nota cifras que no cuadran; no borra ventas ni clientes.
          </p>
          <div>
            <Button variant="secondary" onClick={() => setRepairOpen(true)}>
              Recalcular
            </Button>
          </div>
        </Card>
      )}

      <CompatModal open={compatOpen} onClose={() => setCompatOpen(false)} />

      {repairOpen && (
        <Modal
          open
          onClose={() => (repairing ? undefined : setRepairOpen(false))}
          title="Recalcular cifras"
          subtitle="Puede tardar unos segundos."
          footer={
            <div className="flex gap-2">
              <Button variant="secondary" className="flex-1" onClick={() => setRepairOpen(false)} disabled={repairing}>
                Cancelar
              </Button>
              <Button className="flex-1" onClick={() => void repair()} disabled={repairing}>
                {repairing ? "Recalculando…" : "Recalcular"}
              </Button>
            </div>
          }
        >
          <p className="text-xs text-muted">No cierre la app mientras se recalcula. Las ventas y los clientes no se modifican.</p>
        </Modal>
      )}
    </div>
  );
}
