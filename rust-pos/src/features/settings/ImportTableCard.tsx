import { useRef, useState } from "react";
import { FileSpreadsheet } from "lucide-react";
import { api, AppError, type ImportKind, type ImportTableInput, type ImportTablePreview, type ImportTableReport } from "../../api";
import { Badge, Button, Card, Field, Modal, Select, Spinner, useToast } from "../../components/ui";
import { countLabel } from "../../lib/format";
import { importTableSchema } from "../../schemas";

const FIELD_LABELS: Record<ImportKind, Record<string, string>> = {
  catalog: {
    name: "Nombre",
    price: "Precio de venta",
    barcode: "Código de barras",
    internal_code: "Código interno",
    category: "Categoría",
    cost: "Costo",
    stock: "Existencia",
    min_stock: "Existencia mínima",
    unit: "Unidad",
  },
  customers: { name: "Nombre", phone: "Teléfono", note: "Nota" },
};
const REQUIRED: Record<ImportKind, string[]> = { catalog: ["name", "price"], customers: ["name"] };

function toBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(new Error("No se pudo leer el archivo."));
    reader.readAsDataURL(file);
  });
}

/** Asistente: archivo → columnas → vista previa → importar. Solo el dueño (el backend lo valida). */
export function ImportTableCard() {
  const notify = useToast();
  const fileRef = useRef<HTMLInputElement>(null);
  const [kind, setKind] = useState<ImportKind>("catalog");
  const [file, setFile] = useState<{ name: string; base64: string } | null>(null);
  const [data, setData] = useState<ImportTablePreview | null>(null);
  const [mapping, setMapping] = useState<Record<string, number>>({});
  const [report, setReport] = useState<ImportTableReport | null>(null);
  const [busy, setBusy] = useState(false);

  const close = () => {
    setFile(null);
    setData(null);
    setReport(null);
    if (fileRef.current) fileRef.current.value = "";
  };

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    try {
      await action();
    } catch (err) {
      notify(err instanceof AppError ? err.message : String(err), "error");
    } finally {
      setBusy(false);
    }
  };

  /** Valida con zod antes de llamar a Rust. */
  const request = (f: { name: string; base64: string }, m?: Record<string, number>): ImportTableInput => {
    const parsed = importTableSchema.safeParse({ fileBase64: f.base64, fileName: f.name, kind, mapping: m });
    if (!parsed.success) throw new AppError("validation", parsed.error);
    return parsed.data;
  };

  const pick = (selected: File | undefined) =>
    selected &&
    run(async () => {
      const f = { name: selected.name, base64: await toBase64(selected) };
      const res = await api.importTablePreview(request(f));
      setFile(f);
      setData(res);
      setMapping(res.mapping);
    });

  const refresh = (next: Record<string, number>) =>
    file &&
    run(async () => {
      setMapping(next);
      setData(await api.importTablePreview(request(file, next)));
    });

  const apply = () =>
    file &&
    run(async () => {
      setReport(await api.importTableApply(request(file, mapping)));
    });

  const labels = FIELD_LABELS[kind];
  const missing = REQUIRED[kind].filter((f) => mapping[f] === undefined);

  return (
    <Card className="space-y-3 p-4">
      <div className="flex items-center gap-3">
        <FileSpreadsheet size={20} className="text-lime" />
        <div>
          <div className="text-sm font-semibold">Importar desde CSV o Excel</div>
          <div className="text-xs text-muted">Catálogo o clientes de otro sistema. Los que ya existen se actualizan.</div>
        </div>
      </div>
      {busy && (
        <p role="status" className="flex items-center gap-2 text-sm text-muted">
          <Spinner /> Leyendo el archivo…
        </p>
      )}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Qué importar">
          <Select className="h-12" value={kind} onChange={(e) => setKind(e.target.value as ImportKind)}>
            <option value="catalog">Catálogo de productos</option>
            <option value="customers">Clientes</option>
          </Select>
        </Field>
        <Field label="Archivo (.csv o .xlsx)">
          <input
            ref={fileRef}
            type="file"
            accept=".csv,.txt,.tsv,.xlsx"
            disabled={busy}
            onChange={(e) => void pick(e.target.files?.[0])}
            className="w-full text-sm file:mr-3 file:h-12 file:cursor-pointer file:rounded-xl file:border file:border-line file:bg-card file:px-4 file:font-semibold file:text-paper"
          />
        </Field>
      </div>

      <Modal open={data !== null} onClose={close} title="Revisar importación" subtitle={file?.name} wide>
        {report ? (
          <div className="space-y-2 text-sm">
            <p>
              Creados: {report.created}. Actualizados: {report.updated}. Con error: {report.failed.length}.
            </p>
            {report.failed.slice(0, 10).map((e) => (
              <p key={e.line} className="text-danger">
                Renglón {e.line}: {e.message}
              </p>
            ))}
            <Button className="h-12" onClick={close}>Listo</Button>
          </div>
        ) : (
          data && (
            <div className="space-y-4">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                {Object.entries(labels).map(([field, label]) => (
                  <Field key={field} label={REQUIRED[kind].includes(field) ? `${label} *` : label}>
                    <Select className="h-12"
                      value={mapping[field] ?? ""}
                      onChange={(e) => {
                        const next = { ...mapping };
                        if (e.target.value === "") delete next[field];
                        else next[field] = Number(e.target.value);
                        void refresh(next);
                      }}
                    >
                      <option value="">No importar</option>
                      {data.headers.map((h, i) => (
                        <option key={`${h}-${i}`} value={i}>
                          {h || `Columna ${i + 1}`}
                        </option>
                      ))}
                    </Select>
                  </Field>
                ))}
              </div>
              <p className="text-sm">
                <Badge tone="lime">{data.preview.valid.length} listos</Badge>{" "}
                {data.preview.errors.length > 0 && <Badge tone="danger">{data.preview.errors.length} con error</Badge>}{" "}
                de {data.preview.total} renglones
              </p>
              <ul className="max-h-40 space-y-1 overflow-auto text-xs text-danger">
                {data.preview.errors.slice(0, 20).map((e) => (
                  <li key={e.line}>
                    Renglón {e.line}: {e.message}
                  </li>
                ))}
              </ul>
              {missing.length > 0 && <p className="text-xs text-danger">Falta indicar: {missing.map((f) => labels[f]).join(", ")}.</p>}
              <div className="flex gap-2">
                <Button className="h-12" disabled={busy || missing.length > 0 || data.preview.valid.length === 0} onClick={() => void apply()}>
                  Importar {countLabel(data.preview.valid.length, "renglón", "renglones")}
                </Button>
                <Button className="h-12" variant="secondary" disabled={busy} onClick={close}>
                  Cancelar
                </Button>
              </div>
            </div>
          )
        )}
      </Modal>
    </Card>
  );
}
