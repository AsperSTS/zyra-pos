import { useEffect, useMemo, useState } from "react";
import { AlertCircle, Barcode, Download, FileText, Sparkles } from "lucide-react";
import { api, type GenerateLabelsInput, type LabelLayout } from "../../api";
import type { Product } from "../../bindings";
import { includesFolded } from "../../lib/format";
import { downloadPdfFromBase64 } from "../../lib/pdf";
import { Badge, Button, Card, Input, Modal, Spinner, useToast } from "../../components/ui";
import { ProductSelectorList } from "./ProductSelectorList";

interface LabelsModalProps {
  open: boolean;
  onClose: () => void;
  products: Product[];
  onReloadRequested: () => Promise<void>;
}

type ProductScope = "all" | "missing_barcode" | "manual";

export function LabelsModal({
  open,
  onClose,
  products,
  onReloadRequested,
}: LabelsModalProps) {
  const notify = useToast();
  const [layouts, setLayouts] = useState<LabelLayout[]>([]);
  const [selectedLayoutKey, setSelectedLayoutKey] = useState("carta30");
  const [scope, setScope] = useState<ProductScope>("all");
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
    if (scope === "manual") {
      return activeProducts.filter((p) => p.id && selectedProductIds.has(p.id));
    }
    return activeProducts;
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

  const totalLabels = targetProducts.length * Math.max(1, copies);
  const labelsPerPage = selectedLayout
    ? selectedLayout.columns * selectedLayout.rows
    : 30;
  const totalSheets = labelsPerPage > 0 ? Math.ceil(totalLabels / labelsPerPage) : 1;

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
      notify(`Se asignó EAN-13 interno a ${count} producto(s)`);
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
    if (ids.length === 0) {
      setErrorMessage("No hay productos seleccionados para imprimir etiquetas.");
      return;
    }
    setGenerating(true);
    setErrorMessage("");
    try {
      const input: GenerateLabelsInput = {
        productIds: ids,
        copies: Math.max(1, copies),
        layoutKey: selectedLayoutKey,
        showPrice,
      };
      const res = await api.generateLabelsPdf(input);
      downloadPdfFromBase64(res.base64, res.filename);
      notify(`PDF generado: ${res.summary}`);
    } catch (err) {
      setErrorMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setGenerating(false);
    }
  };

  const handleGenerateCodeSheet = async () => {
    setGenerating(true);
    setErrorMessage("");
    try {
      const res = await api.generateCodeSheetPdf();
      downloadPdfFromBase64(res.base64, res.filename);
      notify("Hoja de códigos para caja descargada con éxito");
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
      subtitle="Genera PDF vectorial nítido para hojas adhesivas o rollo térmico"
      footer={
        <div className="flex flex-wrap items-center justify-between gap-3 w-full">
          <Button
            variant="secondary"
            size="sm"
            onClick={handleGenerateCodeSheet}
            disabled={generating || assigningEan}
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
              disabled={generating || assigningEan || targetProducts.length === 0}
            >
              {generating ? <Spinner /> : <Download size={15} />}
              Descargar PDF de etiquetas
            </Button>
          </div>
        </div>
      }
    >
      <div className="space-y-4">
        {errorMessage && (
          <div className="flex items-center gap-2 rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            <AlertCircle size={15} className="shrink-0" />
            <span>{errorMessage}</span>
          </div>
        )}

        <div>
          <label className="text-xs font-semibold text-muted block mb-1.5">
            1. Formato de etiqueta / papel
          </label>
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
            {layouts.map((l) => (
              <button
                key={l.key}
                type="button"
                aria-pressed={selectedLayoutKey === l.key}
                aria-label={`${l.name}, ${l.columns > 1 ? `${l.columns}×${l.rows}, ${l.columns * l.rows} por hoja` : "una columna continua"}, ${l.labelWidthMm}×${l.labelHeightMm} mm`}
                onClick={() => setSelectedLayoutKey(l.key)}
                className={`flex flex-col items-start p-2.5 rounded-xl border text-left transition-colors ${
                  selectedLayoutKey === l.key
                    ? "border-lime/50 bg-lime/10 text-lime"
                    : "border-control-line bg-surface text-paper hover:border-line-soft"
                }`}
              >
                <span className="text-xs font-semibold">{l.name}</span>
                <span className="text-xs text-muted mt-0.5">
                  {l.columns > 1 ? `${l.columns}×${l.rows} (${l.columns * l.rows}/hoja)` : "1 col continuo"}
                </span>
                <span className="text-xs text-muted">
                  {l.labelWidthMm}×{l.labelHeightMm} mm
                </span>
              </button>
            ))}
          </div>
        </div>

        <div>
          <div className="flex items-center justify-between mb-1.5">
            <label className="text-xs font-semibold text-muted">
              2. Productos a incluir
            </label>
            <div className="flex gap-1">
              <button
                type="button"
                aria-pressed={scope === "all"}
                onClick={() => setScope("all")}
                className={`px-2.5 py-1 text-xs rounded-lg font-medium border ${
                  scope === "all"
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-control-line bg-surface text-muted hover:text-paper"
                }`}
              >
                Todos ({activeProducts.length})
              </button>
              <button
                type="button"
                aria-pressed={scope === "missing_barcode"}
                onClick={() => setScope("missing_barcode")}
                className={`px-2.5 py-1 text-xs rounded-lg font-medium border ${
                  scope === "missing_barcode"
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-control-line bg-surface text-muted hover:text-paper"
                }`}
              >
                Sin código ({missingBarcodeProducts.length})
              </button>
              <button
                type="button"
                aria-pressed={scope === "manual"}
                onClick={() => setScope("manual")}
                className={`px-2.5 py-1 text-xs rounded-lg font-medium border ${
                  scope === "manual"
                    ? "border-lime/40 bg-lime/10 text-lime"
                    : "border-control-line bg-surface text-muted hover:text-paper"
                }`}
              >
                Manual ({selectedProductIds.size})
              </button>
            </div>
          </div>

          {scope === "missing_barcode" && (
            <div className="rounded-xl border border-line bg-ink/40 p-3">
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5">
                <div>
                  <div className="text-xs font-semibold">
                    {missingBarcodeProducts.length} producto(s) no tienen código de barras
                  </div>
                  <div className="text-xs text-muted">
                    Asigna automáticamente un código EAN-13 privado (prefijo 2) con dígito verificador GS1.
                  </div>
                </div>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={handleAssignAllMissingEan13}
                  disabled={assigningEan || missingBarcodeProducts.length === 0}
                >
                  {assigningEan ? <Spinner /> : <Sparkles size={14} />}
                  Asignar EAN-13 a todos
                </Button>
              </div>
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

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
          <div className="rounded-xl border border-line bg-card p-3 flex items-center justify-between">
            <div>
              <div className="text-xs font-semibold">Copias por producto</div>
              <div className="text-xs text-muted">Repeticiones en la hoja</div>
            </div>
            <div className="flex items-center gap-1.5">
              {[1, 2, 5].map((num) => (
                <button
                  key={num}
                  type="button"
                  aria-label={`Copias: ${num}`}
                  aria-pressed={copies === num}
                  onClick={() => setCopies(num)}
                  className={`w-7 h-7 rounded text-xs font-semibold border ${
                    copies === num
                      ? "border-lime/50 bg-lime/10 text-lime"
                      : "border-line bg-surface text-muted"
                  }`}
                >
                  {num}
                </button>
              ))}
              <Input
                type="number"
                aria-label="Copias por producto"
                min={1}
                max={100}
                value={copies}
                onChange={(e) => setCopies(Math.max(1, parseInt(e.target.value, 10) || 1))}
                className="w-14 h-7 text-xs text-center tabular-nums"
              />
            </div>
          </div>

          <div className="rounded-xl border border-line bg-card p-3 flex items-center justify-between">
            <div>
              <div className="text-xs font-semibold">Mostrar precio de venta</div>
              <div className="text-xs text-muted">Imprime $ en la parte inferior</div>
            </div>
            <label className="relative inline-flex items-center cursor-pointer">
              <input
                type="checkbox"
                aria-label="Mostrar precio de venta"
                checked={showPrice}
                onChange={(e) => setShowPrice(e.target.checked)}
                className="sr-only peer"
              />
              <div className="w-9 h-5 bg-surface peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-gray-300 after:border after:rounded-full after:h-4 after:w-4 after:transition-all peer-checked:bg-lime"></div>
            </label>
          </div>
        </div>

        <Card className="p-3 bg-ink/60 border-line">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <div className="flex items-center gap-2">
              <Barcode size={16} className="text-lime" />
              <span className="font-semibold text-paper">
                {targetProducts.length} producto(s) seleccionados
              </span>
              <span className="text-muted">·</span>
              <span className="text-muted">
                {totalLabels} etiqueta(s) en total
              </span>
            </div>
            <Badge tone="lime">
              {totalSheets} {totalSheets === 1 ? "hoja estimada" : "hojas estimadas"}
            </Badge>
          </div>
        </Card>
      </div>
    </Modal>
  );
}
