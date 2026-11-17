// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ColumnChart } from "../../components/charts/ColumnChart";
import { Heatmap } from "../../components/charts/Heatmap";
import { RankedBars } from "../../components/charts/RankedBars";
import { Waterfall } from "../../components/charts/Waterfall";
import { money } from "../../lib/format";
import { DashboardScreen } from "./DashboardScreen";
import { rangeFor, rangeLabel } from "./range";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

afterEach(cleanup);

describe("rango de los análisis", () => {
  const meses = [{ month: "2025-04" }, { month: "2026-04" }, { month: "2025-12" }];

  it("por omisión son los 12 meses que terminan en el último mes con ventas", () => {
    const [desde, hasta] = rangeFor("", meses)!;
    expect(new Date(desde).getFullYear()).toBe(2025);
    expect(new Date(desde).getMonth()).toBe(4); // mayo de 2025: abril de 2026 y los 11 anteriores
    expect(new Date(hasta - 1).getMonth()).toBe(3);
    expect(new Date(hasta - 1).getFullYear()).toBe(2026);
  });

  it("toda la historia empieza en cero y un mes o un año se acotan a sí mismos", () => {
    expect(rangeFor("todo", meses)![0]).toBe(0);
    const [desde, hasta] = rangeFor("2025-12", meses)!;
    expect(new Date(desde).getDate()).toBe(1);
    expect(new Date(hasta).getMonth()).toBe(0); // fin exclusivo: 1 de enero de 2026
    expect(rangeFor("", [])).toBeNull();
    expect(rangeLabel("")).toBe("los últimos 12 meses");
    expect(rangeLabel("2025-12")).toBe("Diciembre 2025");
  });
});

describe("gráficas del análisis", () => {
  it("la cascada resta de donde terminó el renglón anterior y marca la pérdida con palabras", () => {
    render(
      <Waterfall
        format={money}
        steps={[
          { label: "Ventas", value: 10_000, kind: "total" },
          { label: "Costo", value: 6_000, kind: "down" },
          { label: "Gastos", value: 5_000, kind: "down" },
          { label: "Queda", value: -1_000, kind: "total" },
        ]}
      />,
    );
    const filas = screen.getAllByRole("listitem");
    expect(within(filas[1]!).getByText("−$60.00")).toBeTruthy();
    expect(within(filas[3]!).getByText(/\$10\.00 \(pérdida\)/)).toBeTruthy();
  });

  it("una columna con estimación se dice «estimado» en la tabla y lleva su leyenda", async () => {
    const user = userEvent.setup();
    render(
      <ColumnChart
        name="Ventas y estimación"
        exact={money}
        legend={[{ kind: "forecast", text: "Estimado, con su rango" }]}
        points={[
          { label: "Mar 26", value: 20_000, reference: 18_000 },
          { label: "Abr 26", value: 22_000, tone: "forecast", range: [18_000, 26_000] },
        ]}
      />,
    );
    expect(screen.getByText("Estimado, con su rango")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Ver tabla" }));
    expect(screen.getByText("Abr 26 (estimado)")).toBeTruthy();
    expect(screen.getByText("$180.00")).toBeTruthy(); // la referencia del año anterior
  });

  it("pocas columnas llevan todas su etiqueta", () => {
    const dias = ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"];
    const { container } = render(<ColumnChart name="Días" average={false} points={dias.map((label, i) => ({ label, value: (i + 1) * 100 }))} />);
    for (const d of dias) expect(container.textContent).toContain(d);
  });

  it("el mapa de calor dice en texto las tres franjas más fuertes y la cifra al tocar un cuadro", () => {
    const heat = new Array<number>(168).fill(0);
    heat[5 * 24 + 16] = 8_000; // sábado 16:00
    heat[6 * 24 + 7] = 5_000; // domingo 07:00
    heat[0 * 24 + 9] = 1_000; // lunes 09:00
    const { container } = render(<Heatmap heat={heat} exact={money} />);
    const lista = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(lista[0]).toContain("Sábado 16:00 a 17:00");
    expect(lista[0]).toContain("$80.00");
    expect(container.querySelector("figure")?.getAttribute("aria-label")).toContain("Domingo 07:00");
    fireEvent.pointerDown(container.querySelectorAll("span.rounded-\\[3px\\]")[0]!);
    expect(container.querySelector('[aria-live="polite"]')?.textContent).toContain("Lunes 07:00 a 08:00");
  });

  it("un detalle largo va en su renglón y uno corto junto al nombre", () => {
    render(
      <RankedBars
        empty=""
        rows={[
          { key: "a", name: "Producto A", value: 2, figure: "$2", detail: "34%" },
          { key: "b", name: "Producto B", value: 1, figure: "$1", detail: "11 PIEZA · sin venderse hace 9 meses" },
        ]}
      />,
    );
    const [a, b] = screen.getAllByRole("listitem");
    expect(a!.querySelector("div.truncate")).toBeNull();
    expect(b!.querySelector("div.truncate")?.textContent).toContain("sin venderse hace 9 meses");
  });
});

describe("Panel por secciones", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "sales_months") return [{ month: "2026-03", tickets: 40 }, { month: "2026-04", tickets: 17 }];
      if (cmd === "insights") return [];
      if (cmd === "seasons") return { months: [], completeMonths: 0, normalMonthCents: 0, notes: [] };
      if (cmd === "analysis_stock") return { asOf: null, buckets: [], parkedTotalCents: 0, parked: [], reorder: [], uncostedProducts: 0 };
      if (cmd === "analysis_finance")
        return {
          waterfall: { grossCents: 100_000, refundsCents: 0, netSalesCents: 100_000, unknownCostSalesCents: 0, costCents: 60_000, profitCents: 40_000, costCoveragePct: 100, expensesCents: 0, resultCents: 40_000 },
          expenses: [], monthlyExpensesCents: 0, monthlySalesCents: 50_000, marginPct: 40, breakevenCents: null, shortfalls: [], uncountedCloses: 0,
        };
      throw new Error(`comando sin simular: ${cmd}`);
    });
  });

  const pantalla = () =>
    render(
      <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
        <DashboardScreen />
      </QueryClientProvider>,
    );

  it("cada sección pide su análisis con el rango de los últimos 12 meses y solo al abrirla", async () => {
    const user = userEvent.setup();
    pantalla();
    await user.click(screen.getByRole("tab", { name: "Finanzas" }));
    expect(await screen.findByText("De la venta al resultado")).toBeTruthy();
    const llamada = vi.mocked(invoke).mock.calls.find(([cmd]) => cmd === "analysis_finance");
    const { from, to } = llamada![1] as { from: number; to: number };
    expect(new Date(from).getMonth()).toBe(4); // mayo
    expect(to).toBeGreaterThan(from);
    expect(vi.mocked(invoke).mock.calls.some(([cmd]) => cmd === "analysis_sales")).toBe(false);
    expect(screen.getByRole("tab", { name: "Finanzas" }).getAttribute("aria-selected")).toBe("true");
  });

  it("sin gastos registrados no inventa un punto de equilibrio y dice qué hacer", async () => {
    const user = userEvent.setup();
    pantalla();
    await user.click(screen.getByRole("tab", { name: "Finanzas" }));
    expect(await screen.findByText(/No hay gastos registrados en este periodo/)).toBeTruthy();
  });

  it("Inventario no usa selector de rango", async () => {
    const user = userEvent.setup();
    pantalla();
    await user.click(screen.getByRole("tab", { name: "Inventario" }));
    await screen.findByText("Dinero parado por antigüedad");
    expect(screen.queryByLabelText("Mes o año a consultar")).toBeNull();
  });
});
