import { cn } from "./ui";

/**
 * Bloque gris que ocupa el lugar del contenido mientras carga. Estático: AGENTS.md prohíbe
 * animaciones de más de 200 ms en el i5-2400 sin GPU.
 */
export function Skeleton({ className }: { className?: string }) {
  return <div aria-hidden className={cn("rounded-lg bg-line/60", className)} />;
}

/** Tarjetas de totales (Stat) en espera. */
export function StatSkeletons({ count = 4 }: { count?: number }) {
  return (
    <div className="grid grid-cols-2 gap-2.5 lg:grid-cols-4">
      {Array.from({ length: count }, (_, i) => (
        <div key={i} className="rounded-2xl border border-line bg-card p-4">
          <Skeleton className="h-3 w-20" />
          <Skeleton className="mt-3 h-6 w-28" />
        </div>
      ))}
    </div>
  );
}

/** Renglones de una lista en espera. */
export function RowSkeletons({ rows = 6 }: { rows?: number }) {
  return (
    <div className="space-y-2" aria-busy="true" aria-label="Cargando">
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="flex items-center gap-3 rounded-2xl border border-line bg-card p-3">
          <Skeleton className="h-10 w-10 shrink-0 rounded-xl" />
          <div className="min-w-0 flex-1 space-y-2">
            <Skeleton className="h-3.5 w-1/3" />
            <Skeleton className="h-3 w-1/2" />
          </div>
          <Skeleton className="h-4 w-16" />
        </div>
      ))}
    </div>
  );
}

/** Pantalla completa en espera: encabezado, totales y lista. Se usa mientras llega el código. */
export function ScreenSkeleton() {
  return (
    <div className="flex h-full min-h-0 flex-col" aria-busy="true" aria-label="Cargando pantalla">
      <div className="border-b border-line px-4 pb-4 pt-5 md:px-6">
        <Skeleton className="h-5 w-40" />
        <Skeleton className="mt-2 h-3 w-64" />
        <div className="mt-4">
          <StatSkeletons />
        </div>
      </div>
      <div className="flex-1 overflow-hidden px-4 py-4 md:px-6">
        <RowSkeletons />
      </div>
    </div>
  );
}
