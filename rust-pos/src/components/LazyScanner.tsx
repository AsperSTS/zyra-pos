import { lazy, Suspense } from "react";
import { Modal, Spinner } from "./ui";

// El lector de cámara (zxing) pesa casi la mitad de la app: se baja solo al abrirlo.
const ScannerImpl = lazy(() => import("./Scanner").then((m) => ({ default: m.Scanner })));

export function Scanner(props: { open: boolean; onClose: () => void; onScan: (code: string) => void }) {
  if (!props.open) return null;
  return (
    <Suspense
      fallback={
        <Modal open onClose={props.onClose} title="Escanear con cámara">
          <div className="flex items-center justify-center gap-2 py-10 text-sm text-muted">
            <Spinner /> Preparando cámara…
          </div>
        </Modal>
      }
    >
      <ScannerImpl {...props} />
    </Suspense>
  );
}
