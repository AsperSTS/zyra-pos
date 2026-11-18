import { FilterChips, ScreenHeader } from "../../components/ScreenHeader";
import { useToast } from "../../components/ui";
import { useEffect, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Database, Monitor, Printer, SlidersHorizontal, Wrench, type LucideIcon } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../api";
import { RowSkeletons } from "../../components/Skeleton";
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
      <ScreenHeader title="Ajustes" subtitle={current?.hint}>
        <FilterChips
          tabs
          label="Secciones de ajustes"
          value={section}
          onChange={choose}
          className="mt-3"
          items={SECTIONS.map(({ id, label, icon }) => ({ id, label, icon }))}
        />
      </ScreenHeader>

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
