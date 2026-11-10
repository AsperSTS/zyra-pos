import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Database, Monitor, Printer, SlidersHorizontal, Wrench, type LucideIcon } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../api";
import { RowSkeletons } from "../../components/Skeleton";
import { cn, useToast } from "../../components/ui";
import { rememberSection, savedSection, type SettingsSection } from "../../lib/settingsSection";
import { DataSection } from "./sections/DataSection";
import { DevicesSection } from "./sections/DevicesSection";
import { GeneralSection } from "./sections/GeneralSection";
import { MaintenanceSection } from "./sections/MaintenanceSection";
import { PrinterSettingsCard } from "./PrinterSettingsCard";

const SECTIONS: { id: SettingsSection; label: string; hint: string; icon: LucideIcon }[] = [
  { id: "general", label: "General", hint: "Este equipo, apariencia y acceso", icon: SlidersHorizontal },
  { id: "equipos", label: "Equipos", hint: "Otras cajas y celulares de la tienda", icon: Monitor },
  { id: "impresion", label: "Impresión", hint: "Impresora de tickets y cajón", icon: Printer },
  { id: "datos", label: "Datos y respaldo", hint: "Copias, importar y demostración", icon: Database },
  { id: "mantenimiento", label: "Mantenimiento", hint: "Revisión del equipo y cifras", icon: Wrench },
];

export function SettingsScreen({ reload }: { reload: () => Promise<void> }) {
  const notify = useToast();
  const queryClient = useQueryClient();
  const [section, setSection] = useState<SettingsSection>(savedSection);

  // El estado de este equipo y de los emparejados queda en caché: volver a Ajustes no espera.
  const statusQuery = useQuery({ queryKey: ["sync-status"], queryFn: () => api.syncStatus() });
  const { refetch, error } = statusQuery;

  useEffect(() => {
    if (error) notify(String(error), "error");
  }, [error, notify]);

  useEffect(() => {
    const unlisten = listen("sync-finished", () => {
      void refetch();
      void reload();
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [refetch, reload]);

  const choose = (next: SettingsSection) => {
    setSection(next);
    rememberSection(next);
  };
  const changed = () => {
    void queryClient.invalidateQueries({ queryKey: ["sync-status"] });
    void reload();
  };

  const current = SECTIONS.find((s) => s.id === section) ?? SECTIONS[0];
  const status = statusQuery.data;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-3 pt-5 md:px-6">
        <h1 className="text-lg font-semibold tracking-tight">Ajustes</h1>
        <p className="text-xs text-muted">{current?.hint}</p>
        <div role="tablist" aria-label="Secciones de ajustes" className="no-scrollbar -mx-1 mt-3 flex gap-1.5 overflow-x-auto px-1">
          {SECTIONS.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              role="tab"
              type="button"
              aria-selected={section === id}
              onClick={() => choose(id)}
              className={cn(
                "inline-flex min-h-10 shrink-0 items-center gap-1.5 rounded-lg border px-3 text-[13px] font-semibold transition-colors",
                section === id ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper",
              )}
            >
              <Icon size={14} /> {label}
            </button>
          ))}
        </div>
      </div>

      <div role="tabpanel" className="min-h-0 flex-1 overflow-y-auto px-4 py-4 md:px-6">
        {section === "general" && <GeneralSection status={status} onChanged={changed} />}
        {section === "equipos" &&
          (statusQuery.isPending ? (
            <RowSkeletons rows={3} />
          ) : (
            <DevicesSection status={status} onChanged={changed} reload={reload} />
          ))}
        {section === "impresion" && <PrinterSettingsCard />}
        {section === "datos" && <DataSection />}
        {section === "mantenimiento" && <MaintenanceSection reload={reload} />}
      </div>
    </div>
  );
}
