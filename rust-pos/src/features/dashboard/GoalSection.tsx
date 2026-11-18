import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { ArrowDownRight, ArrowUpRight } from "lucide-react";
import { api } from "../../api";
import type { SalesAnalysis } from "../../bindings/SalesAnalysis";
import type { SeasonProfile } from "../../bindings/SeasonProfile";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { GoalBar } from "../../components/charts/GoalBar";
import { cn } from "../../components/ui";
import { money } from "../../lib/format";
import { usePhone } from "../../lib/usePhone";
import { Loaded, Notice, dataUntil, shortMonth, useMoney } from "./Bits";
import { Section, Seasons } from "./Overview";

/** Lo que dice la mezcla de ventas y venta promedio entre los dos últimos bloques de doce meses. */
function trendNotice(a: SalesAnalysis) {
  const done = a.years.filter((y) => y.complete);
  const [before, now] = [done[done.length - 2], done[done.length - 1]];
  if (!before || !now || before.tickets === 0 || before.avgTicketCents === 0) return null;
  const tickets = ((now.tickets - before.tickets) / before.tickets) * 100;
  const avg = ((now.avgTicketCents - before.avgTicketCents) / before.avgTicketCents) * 100;
  const pct = (n: number) => `${n >= 0 ? "+" : ""}${n.toFixed(0)}%`;
  const reading =
    tickets < 0 && avg >= 0
      ? "Menos ventas, pero cada una deja más. Revise que los clientes habituales sigan comprando."
      : tickets < 0
        ? "Bajan las ventas y el monto de cada una."
        : avg < 0
          ? "Más ventas, pero de menor monto."
          : "Más ventas y de mayor monto.";
  return (
    <Notice lead="Contra el año anterior:">
      ventas {pct(tickets)}, venta promedio {pct(avg)}. {reading}
    </Notice>
  );
}

function GoalCard({ a }: { a: SalesAnalysis }) {
  const fmt = useMoney();
  const goal = a.goal;
  if (!goal) {
    return (
      <Section title="¿Se cumplió la meta?" note="La meta es lo vendido el mismo mes del año anterior.">
        <p className="text-sm text-muted">Aún no hay un mes completo con su equivalente del año anterior para comparar.</p>
      </Section>
    );
  }
  const diff = goal.actualCents - goal.goalCents;
  const met = goal.pct >= 100;
  return (
    <Section
      title="¿Se cumplió la meta?"
      note={`Últimos ${goal.months} meses completos contra el año anterior`}
      help={
        <p>
          La meta es lo vendido el mismo mes del año anterior; no es un objetivo propuesto. Solo se comparan meses completos: el mes con los datos
          más recientes aún no termina y no se incluye.
        </p>
      }
    >
      <div className="grid gap-4 md:grid-cols-[auto_1fr] md:items-center md:gap-8">
        <div>
          <div className={cn("text-5xl font-semibold tracking-tight", met ? "text-good" : "text-danger")}>{goal.pct.toFixed(0)}%</div>
          <div className="mt-1 flex items-center gap-1 text-[13px] font-semibold">
            {met ? <ArrowUpRight size={15} aria-hidden="true" /> : <ArrowDownRight size={15} aria-hidden="true" />}
            {met ? `Se superó la meta por ${fmt(diff)}` : `Faltaron ${fmt(-diff)} para la meta`}
          </div>
        </div>
        <div className="min-w-0 space-y-3">
          <GoalBar actual={goal.actualCents} goal={goal.goalCents} format={fmt} />
          <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-[13px]">
            <dt className="text-muted">Meta</dt>
            <dd className="text-right font-semibold tabular-nums">{fmt(goal.goalCents)}</dd>
            <dt className="text-muted">Vendido</dt>
            <dd className="text-right font-semibold tabular-nums">{fmt(goal.actualCents)}</dd>
          </dl>
        </div>
      </div>
    </Section>
  );
}

function MonthsChart({ a }: { a: SalesAnalysis }) {
  const anyPartial = a.months.some((m) => !m.complete);
  return (
    <Section
      title="Ventas por mes"
      help={<p>La marca negra es lo vendido el mismo mes del año anterior. Seleccione una columna para ver su cifra.</p>}
    >
      <ColumnChart
        name="Ventas por mes"
        exact={money}
        average={false}
        legend={[
          { kind: "up", text: "Superó al año anterior" },
          { kind: "down", text: "Quedó abajo" },
          { kind: "reference", text: "Año anterior" },
          ...(anyPartial ? [{ kind: "partial" as const, text: "En curso" }] : []),
        ]}
        // Verde si el mes alcanzó lo del año anterior, rojo si no; sin referencia, gris.
        points={a.months.map((m) => ({
          label: shortMonth(m.label),
          value: m.cents,
          reference: m.previousYearCents ?? undefined,
          tone: !m.complete ? "partial" : m.previousYearCents == null ? "main" : m.cents >= m.previousYearCents ? "up" : "down",
        }))}
      />
    </Section>
  );
}

function MonthsTable({ a }: { a: SalesAnalysis }) {
  const fmt = useMoney();
  const rows = a.months.filter((m) => m.complete && m.previousYearCents !== null && m.previousYearCents > 0);
  if (rows.length === 0) return null;
  return (
    <Section title="Mes por mes contra la meta">
      <div className="overflow-x-auto">
        <table className="w-full text-[13px]">
          <thead className="text-left text-xs text-muted">
            <tr>
              <th className="py-1.5 font-normal">Mes</th>
              <th className="py-1.5 text-right font-normal">Vendido</th>
              <th className="hidden py-1.5 text-right font-normal md:table-cell">Meta</th>
              <th className="py-1.5 text-right font-normal">Cumplimiento</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-line-soft">
            {rows.map((m) => {
              const goal = m.previousYearCents ?? 1;
              const pct = (m.cents / goal) * 100;
              const met = pct >= 100;
              return (
                <tr key={m.month}>
                  <td className="py-2">{m.label}</td>
                  <td className="py-2 text-right tabular-nums">{fmt(m.cents)}</td>
                  <td className="hidden py-2 text-right tabular-nums text-muted md:table-cell">{fmt(goal)}</td>
                  <td className={cn("py-2 text-right font-semibold tabular-nums", met ? "text-good" : "text-danger")}>
                    <span className="inline-flex items-center gap-0.5">
                      {met ? <ArrowUpRight size={13} aria-hidden="true" /> : <ArrowDownRight size={13} aria-hidden="true" />}
                      {pct.toFixed(0)}%
                    </span>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </Section>
  );
}

function YearsTable({ a }: { a: SalesAnalysis }) {
  const fmt = useMoney();
  const phone = usePhone();
  if (a.years.length === 0) return null;
  // Teléfono: cuatro columnas no caben a 360 px. Cada año es un renglón con sus tres cifras rotuladas.
  if (phone) {
    return (
      <Section title="Año por año" note="Bloques de doce meses completos">
        <ul className="divide-y divide-line-soft">
          {a.years.map((y) => (
            <li key={y.label} className="py-2 first:pt-0 last:pb-0">
              <div className="text-[13px] font-semibold">
                {y.label.replace(/20(\d\d)/g, "$1")}
                {!y.complete && <span className="ml-2 text-xs font-normal text-muted">{y.months} meses, en curso</span>}
              </div>
              <dl className="mt-1 grid grid-cols-3 gap-2 text-xs">
                {[
                  ["Vendido", fmt(y.cents)],
                  ["Ventas", y.tickets.toLocaleString("es-MX")],
                  ["Promedio", fmt(y.avgTicketCents)],
                ].map(([k, v]) => (
                  <div key={k}>
                    <dt className="text-muted">{k}</dt>
                    <dd className="font-semibold tabular-nums">{v}</dd>
                  </div>
                ))}
              </dl>
            </li>
          ))}
        </ul>
      </Section>
    );
  }
  return (
    <Section
      title="Año por año"
      note="Bloques de doce meses completos"
      help={<p>Separa el número de ventas del monto vendido para distinguir si cambió la cantidad de compras o el monto de cada una.</p>}
    >
      <table className="w-full text-[13px]">
        <thead className="text-left text-xs text-muted">
          <tr>
            <th className="py-1.5 font-normal">Año</th>
            <th className="py-1.5 pl-3 text-right font-normal">Vendido</th>
            <th className="py-1.5 pl-3 text-right font-normal">Ventas</th>
            <th className="py-1.5 pl-3 text-right font-normal">Promedio</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line-soft">
          {a.years.map((y) => (
            <tr key={y.label}>
              <td className="py-2 pr-2">
                {/* «Abr 2023 – Mar 2024» → «Abr 23 – Mar 24»: cabe en una línea en el teléfono. */}
                <span className="whitespace-nowrap">{y.label.replace(/20(\d\d)/g, "$1")}</span>
                {!y.complete && <span className="block text-xs text-muted">{y.months} meses, en curso</span>}
              </td>
              <td className="whitespace-nowrap py-2 pl-3 text-right tabular-nums">{fmt(y.cents)}</td>
              <td className="py-2 pl-3 text-right tabular-nums">{y.tickets.toLocaleString("es-MX")}</td>
              <td className="py-2 pl-3 text-right tabular-nums">{fmt(y.avgTicketCents)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Section>
  );
}

/** Metas y tendencia: ¿se cumplió?, ¿crece o baja?, ¿qué meses son fuertes? */
export function GoalSection({ range, seasons }: { range: [number, number]; seasons: SeasonProfile | null }) {
  const query = useQuery({
    queryKey: ["analysis", "sales", range[0], range[1]],
    queryFn: () => api.analysisSales(range[0], range[1]),
    placeholderData: keepPreviousData,
  });
  return (
    <Loaded query={query}>
      {(a) => (
        <>
          <p className="text-xs text-muted">{dataUntil(a.dataUntil)}</p>
          <GoalCard a={a} />
          <MonthsChart a={a} />
          <div className="grid gap-4 lg:grid-cols-2 lg:items-start">
            <MonthsTable a={a} />
            <YearsTable a={a} />
          </div>
          {trendNotice(a)}
          {seasons && seasons.completeMonths > 0 && <Seasons seasons={seasons} />}
        </>
      )}
    </Loaded>
  );
}
