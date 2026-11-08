import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";
import { api } from "../../api";
import { customerSchema } from "../../schemas";
import type { Customer } from "../../bindings";
import { Button, Field, Input, Modal, useToast } from "../../components/ui";

interface CustomerModalProps {
  open: boolean;
  onClose: () => void;
  customer?: Customer | null;
  onSaved: () => void;
}

export function CustomerModal({ open, onClose, customer, onSaved }: CustomerModalProps) {
  const notify = useToast();
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [note, setNote] = useState("");
  const [taxOpen, setTaxOpen] = useState(false);
  const [taxId, setTaxId] = useState("");
  const [taxName, setTaxName] = useState("");
  const [taxZip, setTaxZip] = useState("");
  const [taxRegime, setTaxRegime] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setName(customer?.name || "");
    setPhone(customer?.phone || "");
    setNote(customer?.note || "");
    setTaxId(customer?.tax_id || "");
    setTaxName(customer?.tax_name || "");
    setTaxZip(customer?.tax_zip || "");
    setTaxRegime(customer?.tax_regime || "");
    setTaxOpen(Boolean(customer?.tax_id || customer?.tax_name));
    setError("");
  }, [open, customer]);

  const save = async () => {
    const validation = customerSchema.safeParse({
      name,
      phone,
      taxId: taxId.trim() || null,
      taxZip: taxZip.trim() || null,
    });
    if (!validation.success) {
      setError(validation.error);
      return;
    }
    setSaving(true);
    setError("");
    try {
      await api.saveCustomer({
        id: customer?.id || null,
        name: name.trim(),
        phone: phone.trim(),
        note: note.trim(),
        taxId: taxId.trim() || null,
        taxName: taxName.trim() || null,
        taxZip: taxZip.trim() || null,
        taxRegime: taxRegime.trim() || null,
      });
      notify(customer ? "Cliente actualizado" : "Cliente creado");
      onSaved();
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={customer ? "Editar cliente" : "Nuevo cliente"}
      subtitle={customer ? customer.name : "Datos de contacto y facturación"}
      footer={
        <div className="flex gap-2">
          <Button variant="secondary" className="flex-1" onClick={onClose} disabled={saving}>
            Cancelar
          </Button>
          <Button className="flex-1" onClick={save} disabled={saving}>
            {saving ? "Guardando…" : customer ? "Guardar cambios" : "Crear cliente"}
          </Button>
        </div>
      }
    >
      <div className="space-y-3">
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </div>
        )}

        <Field label="Nombre completo">
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="MARÍA LÓPEZ"
            autoFocus
          />
        </Field>

        <Field label="Teléfono de contacto">
          <Input
            value={phone}
            onChange={(e) => setPhone(e.target.value)}
            placeholder="555 123 4567"
            inputMode="tel"
          />
        </Field>

        <Field label="Nota / Referencia">
          <Input
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Vive en la esquina, paga los sábados"
          />
        </Field>

        {/* Sección plegada: Datos de facturación (opcional) */}
        <div className="rounded-xl border border-line bg-card">
          <button
            type="button"
            onClick={() => setTaxOpen(!taxOpen)}
            className="flex w-full items-center justify-between p-3 text-left text-xs font-semibold text-muted hover:text-paper"
          >
            <span>Datos de facturación (opcional)</span>
            {taxOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
          </button>

          {taxOpen && (
            <div className="space-y-2.5 border-t border-line p-3">
              <Field label="RFC">
                <Input
                  value={taxId}
                  onChange={(e) => setTaxId(e.target.value.toUpperCase())}
                  placeholder="XAXX010101000"
                />
              </Field>
              <Field label="Razón social fiscal">
                <Input
                  value={taxName}
                  onChange={(e) => setTaxName(e.target.value)}
                  placeholder="Nombre o razón social fiscal"
                />
              </Field>
              <div className="grid grid-cols-2 gap-2">
                <Field label="Código postal fiscal">
                  <Input
                    value={taxZip}
                    onChange={(e) => setTaxZip(e.target.value)}
                    placeholder="06000"
                    inputMode="numeric"
                  />
                </Field>
                <Field label="Régimen fiscal">
                  <Input
                    value={taxRegime}
                    onChange={(e) => setTaxRegime(e.target.value)}
                    placeholder="621 - Incorporación"
                  />
                </Field>
              </div>
            </div>
          )}
        </div>
      </div>
    </Modal>
  );
}
