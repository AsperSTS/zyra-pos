// @vitest-environment jsdom
/**
 * El color de las gráficas dice algo (DESIGN.md, «Gráficas»): verde lo que va bien o sube, rojo lo
 * que va mal o es pérdida. Estas pruebas fijan ese significado y que cada cifra se compare contra
 * el periodo correcto; un color cambiado haría leer al revés una meta o una pérdida.
 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import type { ForecastAnalysis } from "../../bindings/ForecastAnalysis";
import type { SalesAnalysis } from "../../bindings/SalesAnalysis";
import { Delta } from "../../components/charts/Delta";
import { Waterfall } from "../../components/charts/Waterfall";
import { money } from "../../lib/format";
import { GoalSection } from "./GoalSection";
import { PlanSection } from "./PlanSection";
import { WhenSection } from "./WhenSection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

afterEach(cleanup);

const conConsultas = (hijo: ReactElement) =>
  render(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{hijo}</QueryClientProvider>);

const ventas = (parcial: Partial<SalesAnalysis>): SalesAnalysis => ({
  dataUntil: null,
  months: [],
  years: [],
  goal: null,
  weekdays: [],
  heat: [],
  payDays: null,
  bestDays: [],
  ...parcial,
});

/** Columnas de una gráfica de columnas, en orden (las marcas de color de la leyenda no cuentan). */
const columnas = (raiz: HTMLElement) => [...raiz.querySelectorAll<HTMLElement>("span.rounded-t-\\[4px\\]")];

describe("color con significado", () => {
  beforeEach(() => vi.mocked(invoke).mockReset());

  it("un cambio que sube se pinta verde y uno que baja, rojo", () => {
    render(
      <>
        <Delta pct={12} against="el mes anterior" />
        <Delta pct={-12} against="el mes anterior" />
      </>,
    );
    expect(screen.getByText("+12%").className).toContain("text-good");
    expect(screen.getByText("-12%").className).toContain("text-danger");
  });

  it("en la cascada la pérdida es roja y la utilidad verde", () => {
    const { container } = render(
      <Waterfall
        format={money}
        steps={[
          { label: "Ventas netas", value: 10_000, kind: "total" },
          { label: "Costo de la mercancía", value: 6_000, kind: "down" },
          { label: "Utilidad", value: 4_000, kind: "total" },
          { label: "Gastos de la tienda", value: 9_000, kind: "down" },
          { label: "Resultado", value: -5_000, kind: "total" },
        ]}
      />,
    );
    const marca = (renglon: string) => within(container).getByText(renglon).closest("li")!.querySelector("span[style]")!;
    expect(marca("Utilidad").className).toContain("bg-viz-pos");
    expect(marca("Resultado").className).toContain("bg-viz-neg");
    // Restar el costo es normal: no se pinta como alarma.
    expect(marca("Costo de la mercancía").className).not.toContain("bg-viz-neg");
  });

  it("en Metas cada mes es verde si superó al mismo mes del año anterior y rojo si no", async () => {
    vi.mocked(invoke).mockResolvedValue(
      ventas({
        months: [
          { month: "2026-02", label: "Feb 2026", cents: 30_000, tickets: 10, previousYearCents: 20_000, complete: true },
          { month: "2026-03", label: "Mar 2026", cents: 10_000, tickets: 5, previousYearCents: 25_000, complete: true },
        ],
      }),
    );
    conConsultas(<GoalSection range={[0, 1]} seasons={null} />);
    const tarjeta = (await screen.findByText("Ventas por mes")).closest("div")!;
    const [febrero, marzo] = columnas(tarjeta);
    expect(febrero!.className).toContain("bg-viz-pos");
    expect(marzo!.className).toContain("bg-viz-neg");
  });

  it("si en quincena se vende menos, su barra es roja; si se vende más, verde", async () => {
    const quincena = async (pay: number, other: number) => {
      vi.mocked(invoke).mockResolvedValue(ventas({ payDays: { payAvgCents: pay, otherAvgCents: other, payDays: 10, otherDays: 20, diffPct: null } }));
      const vista = conConsultas(<WhenSection range={[0, 1]} />);
      const tarjeta = (await screen.findByText("¿Se vende más en la quincena?")).closest("div")!;
      const barra = within(tarjeta).getByText("Días de quincena").closest("li")!.querySelector("div[style]")!;
      const clase = barra.className;
      vista.unmount();
      return clase;
    };
    expect(await quincena(5_000, 9_000)).toContain("bg-viz-neg");
    expect(await quincena(9_000, 5_000)).toContain("bg-viz-pos");
  });
});

describe("Plan contra el año anterior", () => {
  it("cada mes estimado se compara con ese mismo mes del año anterior, no del mismo año", async () => {
    const plan: ForecastAnalysis = {
      history: [
        { month: "2025-04", label: "Abr 2025", cents: 12_300 },
        { month: "2026-03", label: "Mar 2026", cents: 99_900 },
      ],
      months: [{ month: "2026-04", label: "Abr 2026", cents: 15_000, lowCents: 10_000, highCents: 20_000 }],
      method: "Igual que el año pasado",
      errorPct: 30,
      backtest: [],
      notes: [],
    };
    vi.mocked(invoke).mockResolvedValue(plan);
    const user = userEvent.setup();
    conConsultas(<PlanSection />);
    await user.click(await screen.findByRole("button", { name: "Ver tabla" }));
    const fila = screen.getByRole("rowheader", { name: /Abr 26/ }).closest("tr")!;
    // Estimado $150.00 y, al lado, lo vendido en abril de 2025 ($123.00).
    expect(fila.textContent).toContain("$150.00");
    expect(fila.textContent).toContain("$123.00");
  });
});
