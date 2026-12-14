import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Download, FileText, Minus, Plus } from "lucide-react";
import { api, type GenerateLabelsInput, type LabelLayout } from "../../api";
import type { Product } from "../../bindings";
import { countLabel, includesFolded } from "../../lib/format";
import { downloadPdfFromBase64 } from "../../lib/pdf";
import { Button, Modal, Spinner, useToast } from "../../components/ui";
import { ProductSelectorList } from "./ProductSelectorList";

interface LabelsModalProps {
  open: boolean;
  onClose: () => void;
  products: Product[];
  onReloadRequested: () => Promise<void>;
}

type ProductScope = "manual" | "missing_barcode";

function splitLayoutName(name: string): { title: string; dims: string } {
  const openIdx = name.indexOf("(");
  if (openIdx > 0 && name.endsWith(")")) {
    return {
      title: name.slice(0, openIdx).trim(),
      dims: name.slice(openIdx + 1, -1).trim(),
    };
  }
  return { title: name, dims: "" };
}

export function LabelsModal({
  open,
  onClose,
  products,
  onReloadRequested,
}: LabelsModalProps) {
  const notify = useToast();
  const [layouts, setLayouts] = useState<LabelLayout[]>([]);
  const [selectedLayoutKey, setSelectedLayoutKey] = useState("carta30");
  const [scope, setScope] = useState<ProductScope>("manual");
  const [selectedProductIds, setSelectedProductIds] = useState<Set<string>>(new Set());
  const [copies, setCopies] = useState(1);
  const [showPrice, setShowPrice] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [generating, setGenerating] = useState(false);
  const [assigningEan, setAssigningEan] = useState(false);
  const [errorMessage, setErrorMessage] = useState("");

  useEffect(() => {
    if (!open) return;
    setErrorMessage("");
    api.getAvailableLabelLayouts()
      .then((res) => {
        setLayouts(res);
        if (res.length > 0 && !selectedLayoutKey) {
          setSelectedLayoutKey(res[0]?.key || "carta30");
        }
      })
      .catch((err) => {
        setErrorMessage(err instanceof Error ? err.message : String(err));
      });
  }, [open, selectedLayoutKey]);

  const activeProducts = useMemo(() => products.filter((p) => p.active), [products]);

  const missingBarcodeProducts = useMemo(
    () => activeProducts.filter((p) => !p.barcode || p.barcode.trim() === ""),
    [activeProducts]
  );

  const targetProducts = useMemo(() => {
    if (scope === "missing_barcode") return missingBarcodeProducts;
    return activeProducts.filter((p) => p.id && selectedProductIds.has(p.id));
  }, [scope, activeProducts, missingBarcodeProducts, selectedProductIds]);

  const filteredForManual = useMemo(() => {
    if (scope !== "manual") return [];
    const q = searchQuery.trim().toLowerCase();
    if (!q) return activeProducts;
    return activeProducts.filter(
      (p) =>
        includesFolded(p.name, q) ||
        includesFolded(p.barcode, q) ||
        includesFolded(p.internal_code, q)
    );
  }, [scope, activeProducts, searchQuery]);

  const selectedLayout = useMemo(
    () => layouts.find((l) => l.key === selectedLayoutKey),
    [layouts, selectedLayoutKey]
  );

  const totalLabels = targetProducts.length * copies;
  const labelsPerPage = selectedLayout
    ? selectedLayout.columns * selectedLayout.rows
    : 30;
  const totalSheets = totalLabels > 0 && labelsPerPage > 0 ? Math.ceil(totalLabels / labelsPerPage) : 0;

  const updateCopies = (next: number) => {
    setCopies(Math.min(100, Math.max(0, next)));
  };

  const toggleSelectProduct = (id: string) => {
    const next = new Set(selectedProductIds);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setSelectedProductIds(next);
  };

  const selectAllFiltered = () => {
    const ids = new Set(selectedProductIds);
    for (const p of filteredForManual) {
      if (p.id) ids.add(p.id);
    }
    setSelectedProductIds(ids);
  };

  const clearSelection = () => {
    setSelectedProductIds(new Set());
  };

  const handleAssignAllMissingEan13 = async () => {
    if (missingBarcodeProducts.length === 0) return;
    setAssigningEan(true);
    setErrorMessage("");
    let count = 0;
    try {
      for (const p of missingBarcodeProducts) {
        if (p.id) {
          await api.assignInternalEan13(p.id);
          count++;
        }
      }
      notify(`Se creó código de barras para ${countLabel(count, "producto", "productos")}`);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      // Aun con un fallo a la mitad, lo que ya se asignó tiene que verse en la lista.
      if (count > 0) await onReloadRequested();
      setAssigningEan(false);
    }
  };

  const handleGenerateLabels = async () => {
    const ids = targetProducts.map((p) => p.id).filter((id): id is string => Boolean(id));
    if (ids.length === 0 || copies <= 0) {
      setErrorMessage("Seleccione al menos un producto y una etiqueta por producto.");
      return;
    }
    setGenerating(true);
    setErrorMessage("");
    try {
      const input: GenerateLabelsInput = {
        productIds: ids,
        copies,
        layoutKey: selectedLayoutKey,
        showPrice,
      };
      const res = await api.generateLabelsPdf(input);
      await downloadPdfFromBase64(res.base64, res.filename);
      notify(`PDF guardado: ${res.filename}`);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setGenerating(false);
    }
  };

  const handleGenerateCodeSheet = async () => {
    const ids = targetProducts.map((p) => p.id).filter((id): id is string => Boolean(id));
    if (ids.length === 0) {
      setErrorMessage("Seleccione al menos un producto para la hoja de códigos.");
      return;
    }
    setGenerating(true);
    setErrorMessage("");
    try {
      const res = await api.generateCodeSheetPdf(ids);
      await downloadPdfFromBase64(res.base64, res.filename);
      notify(`PDF guardado: ${res.filename}`);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setGenerating(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      wide
      title="Etiquetas y códigos de barras"
      footer={
        <div className="flex flex-wrap items-center justify-between gap-3 w-full">
          <Button
            variant="secondary"
            size="sm"
            onClick={handleGenerateCodeSheet}
            disabled={generating || assigningEan || targetProducts.length === 0}
          >
            <FileText size={15} /> Hoja de códigos para caja
          </Button>

          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={onClose} disabled={generating || assigningEan}>
              Cerrar
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={handleGenerateLabels}
              disabled={generating || assigningEan || targetProducts.length === 0 || copies <= 0}
            >
              {generating ? <Spinner /> : <Download size={15} />}
              Descargar PDF de etiquetas
            </Button>
          </div>
        </div>
      }
    >
      <div className="space-y-5">
        {errorMessage && (
          <div className="flex items-center gap-2 rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            <AlertCircle size={15} className="shrink-0" />
            <span>{errorMessage}</span>
          </div>
        )}

        <div>
          <label className="mb-2 block text-xs font-semibold text-muted">
            Formato
          </label>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {layouts.map((l) => {
              const selected = selectedLayoutKey === l.key;
              const { title, dims } = splitLayoutName(l.name);
              return (
                <button
                  key={l.key}
                  type="button"
                  aria-pressed={selected}
                  aria-label={`${l.name}, ${l.columns > 1 ? `${l.columns}×${l.rows}, ${l.columns * l.rows} por hoja` : "una columna continua"}, ${l.labelWidthMm}×${l.labelHeightMm} mm`}
                  onClick={() => setSelectedLayoutKey(l.key)}
                  className={`flex flex-col items-start justify-center rounded-xl border px-3 py-2.5 text-left transition-colors ${
                    selected
                      ? "border-paper bg-paper text-ink"
                      : "border-control-line bg-surface text-paper hover:border-muted"
                  }`}
                >
                  <span className="text-xs font-semibold leading-snug">{title}</span>
                  {dims && (
                    <span className={`mt-0.5 text-xs ${selected ? "text-ink" : "text-muted"}`}>
                      {dims}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>

        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <label className="text-xs font-semibold text-muted">Productos</label>
            <div className="flex gap-1.5">
              <button
                type="button"
                aria-pressed={scope === "manual"}
                onClick={() => setScope("manual")}
                className={`rounded-full border px-3 py-1 text-xs font-semibold transition-colors ${
                  scope === "manual"
                    ? "border-paper bg-paper text-ink"
                    : "border-control-line bg-surface text-muted hover:text-paper"
                }`}
              >
                Seleccionar ({selectedProductIds.size})
              </button>
              <button
                type="button"
                aria-pressed={scope === "missing_barcode"}
                onClick={() => setScope("missing_barcode")}
                className={`rounded-full border px-3 py-1 text-xs font-semibold transition-colors ${
                  scope === "missing_barcode"
                    ? "border-paper bg-paper text-ink"
                    : "border-control-line bg-surface text-muted hover:text-paper"
                }`}
              >
                Sin código ({missingBarcodeProducts.length})
              </button>
            </div>
          </div>

          {scope === "missing_barcode" && (
            <div className="flex flex-col justify-between gap-2.5 rounded-xl border border-line bg-ink/40 p-3 sm:flex-row sm:items-center">
              <div className="text-xs font-medium text-paper">
                {missingBarcodeProducts.length === 0
                  ? "Todos los productos ya tienen código de barras"
                  : missingBarcodeProducts.length === 1
                    ? "1 producto no tiene código de barras"
                    : `${missingBarcodeProducts.length} productos no tienen código de barras`}
              </div>
              <Button
                size="sm"
                variant="secondary"
                onClick={handleAssignAllMissingEan13}
                disabled={assigningEan || missingBarcodeProducts.length === 0}
              >
                {assigningEan && <Spinner />}
                Crear códigos de barras
              </Button>
            </div>
          )}

          {scope === "manual" && (
            <ProductSelectorList
              products={filteredForManual}
              selectedIds={selectedProductIds}
              searchQuery={searchQuery}
              onSearchChange={setSearchQuery}
              onToggleProduct={toggleSelectProduct}
              onSelectAll={selectAllFiltered}
              onClear={clearSelection}
            />
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-4 border-t border-line pt-4">
          <div className="flex items-center gap-3">
            <label htmlFor="label-copies-input" className="text-xs font-semibold text-muted">
              Etiquetas por producto
            </label>
            <div className="inline-flex h-10 items-center overflow-hidden rounded-xl border border-control-line bg-surface">
              <button
                type="button"
                aria-label="Reducir etiquetas por producto"
                onClick={() => updateCopies(copies - 1)}
                disabled={copies <= 0}
                className="grid h-full w-9 place-items-center text-paper transition-colors hover:bg-ink/60 disabled:opacity-40"
              >
                <Minus size={14} />
              </button>
              <input
                id="label-copies-input"
                type="number"
                aria-label="Etiquetas por producto"
                min={0}
                max={100}
                value={copies}
                onChange={(e) => {
                  const raw = e.target.value;
                  updateCopies(raw === "" ? 0 : parseInt(raw, 10) || 0);
                }}
                className="h-full w-14 border-x border-control-line bg-transparent text-center text-sm font-semibold tabular-nums text-paper focus:outline-none [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
              />
              <button
                type="button"
                aria-label="Aumentar etiquetas por producto"
                onClick={() => updateCopies(copies + 1)}
                disabled={copies >= 100}
                className="grid h-full w-9 place-items-center text-paper transition-colors hover:bg-ink/60 disabled:opacity-40"
              >
                <Plus size={14} />
              </button>
            </div>
          </div>

          <label className="flex cursor-pointer items-center gap-2 text-xs font-medium text-paper">
            <input
              type="checkbox"
              aria-label="Mostrar precio de venta"
              checked={showPrice}
              onChange={(e) => setShowPrice(e.target.checked)}
              className="h-4 w-4 accent-lime"
            />
            Mostrar precio
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-line pt-3 text-xs text-muted">
          <span className="font-semibold text-paper">
            {targetProducts.length === 1 ? "1 producto seleccionado" : `${targetProducts.length} productos seleccionados`}
          </span>
          <div className="flex items-center gap-3 tabular-nums">
            <span>{countLabel(totalLabels, "etiqueta", "etiquetas")} en total</span>
            <span>
              {totalSheets} {totalSheets === 1 ? "hoja estimada" : "hojas estimadas"}
            </span>
          </div>
        </div>
      </div>
    </Modal>
  );
}
