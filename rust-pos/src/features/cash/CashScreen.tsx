import { useEffect, useState } from "react";
import { ArrowDownLeft, ArrowUpRight, Banknote, History, Layers, LockKeyhole, UnlockKeyhole, Wallet } from "lucide-react";
import { countLabel, dateTime, money } from "../../lib/format";
import type { CashStatus } from "../../bindings";
import { api, type CashClose } from "../../api";
import { useAuth } from "../auth";
import { OpenCashModal } from "./OpenCashModal";
import { CloseCashModal } from "./CloseCashModal";
import { CashMoveModal } from "./CashMoveModal";
import { CombinedCashModal } from "./CombinedCashModal";
import { Badge, Button, Card, Empty } from "../../components/ui";
import { PhoneAction, StatRow } from "../../components/phone";
import { usePhone } from "../../lib/usePhone";

type ViewMode = "turno" | "historial";

export function CashScreen({ cash, reload }: { cash: CashStatus; reload: () => Promise<void> }) {
  const { user } = useAuth();
  const [view, setView] = useState<ViewMode>("turno");
  const [openModal, setOpenModal] = useState(false);
  const [closeModal, setCloseModal] = useState(false);
  const [moveKind, setMoveKind] = useState<"in" | "out" | null>(null);
  const [combinedModal, setCombinedModal] = useState(false);
  const [history, setHistory] = useState<CashClose[]>([]);
  const [historyError, setHistoryError] = useState("");

  // `Role::as_str` del núcleo: "owner", "admin" o "cajero".
  const isOwner = user?.role === "owner";
  const phone = usePhone();
  // Teléfono: el pulgar derecho cae en Entrada; cerrar caja queda del lado contrario.
  const shiftActions = (
    <>
      <Button variant="secondary" className={phone ? "order-3" : undefined} onClick={() => setMoveKind("in")}><ArrowDownLeft size={16} /> Entrada</Button>
      <Button variant="secondary" className={phone ? "order-2" : undefined} onClick={() => setMoveKind("out")}><ArrowUpRight size={16} /> Retiro</Button>
      <Button className={phone ? "order-1" : undefined} onClick={() => setCloseModal(true)}><LockKeyhole size={16} /> Cerrar caja</Button>
    </>
  );

  const loadHistory = () => {
    setHistoryError("");
    api
      .listCashCloses(25)
      .then(setHistory)
      .catch((err) => {
        // Un fallo no es «sin cortes»: se dice por qué y se puede reintentar.
        setHistory([]);
        setHistoryError(String(err));
      });
  };

  useEffect(() => {
    if (view === "historial") loadHistory();
  }, [view]);

  return (
    <div className="relative flex h-full min-h-0 flex-col">
      <div className="border-b border-line px-4 pb-3 pt-3 md:px-6 md:pb-4 md:pt-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">Caja y arqueo</h1>
            <p className="hidden text-xs text-muted md:block">Control de turno local, corte a ciegas y arqueo.</p>
          </div>
          <div className="flex items-center gap-2">
            {isOwner && (
              <Button size="sm" variant="secondary" onClick={() => setCombinedModal(true)}>
                <Layers size={14} /> Vista combinada
              </Button>
            )}
            {cash.open ? (
              <Badge tone="lime"><UnlockKeyhole size={10} /> Abierta</Badge>
            ) : (
              <Badge><LockKeyhole size={10} /> Cerrada</Badge>
            )}
          </div>
        </div>

        <div className="mt-3 flex gap-1.5 md:mt-4">
          <button
            onClick={() => setView("turno")}
            className={`rounded-lg border px-3 py-1.5 text-xs font-semibold transition-colors ${
              view === "turno" ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper"
            }`}
          >
            Turno actual
          </button>
          <button
            onClick={() => setView("historial")}
            className={`rounded-lg border px-3 py-1.5 text-xs font-semibold transition-colors ${
              view === "historial" ? "border-lime/40 bg-lime/10 text-lime" : "border-line bg-card text-muted hover:text-paper"
            }`}
          >
            <History size={12} className="mr-1 inline" /> Historial de cortes
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto px-4 pb-24 pt-3 md:px-6 md:py-4">
        {view === "historial" ? (
          <div className="space-y-2">
            {historyError ? (
              <div role="alert" className="rounded-2xl border border-danger/30 bg-danger/10 p-4 text-sm text-danger">
                <div className="font-semibold">No se pudo cargar el historial de cortes</div>
                <p className="mt-1 text-xs">{historyError}</p>
                <Button size="sm" variant="secondary" className="mt-3" onClick={loadHistory}>
                  Reintentar
                </Button>
              </div>
            ) : history.length === 0 ? (
              <Empty title="Sin cortes registrados" hint="Los cortes cerrados aparecerán aquí." />
            ) : (
              history.map((c) => {
                const diff = c.difference_cents ?? 0;
                const wasBlindOrSkipped = c.declared_cents == null;
                return (
                  <Card key={c.session_id} className="p-3.5">
                    <div className="flex items-start justify-between">
                      <div>
                        <div className="text-xs font-bold">Corte cerrado {dateTime(c.closed_at)}</div>
                        <div className="mt-1 flex flex-wrap gap-x-3 text-[11px] text-muted">
                          <span>Abrió: {dateTime(c.opened_at)}</span>
                          <span>Fondo: {money(c.opening_cents)}</span>
                          <span>Esperado: {money(c.expected_cents ?? 0)}</span>
                        </div>
                        {c.note && <div className="mt-1 text-[11px] italic text-muted">{c.note}</div>}
                      </div>
                      <div className="text-right">
                        {wasBlindOrSkipped ? (
                          <Badge>Sin conteo</Badge>
                        ) : (
                          <div>
                            <div className="text-[10px] uppercase text-muted">Diferencia</div>
                            <div className={`text-sm font-bold tabular-nums ${diff === 0 ? "text-lime" : diff > 0 ? "text-lime" : "text-danger"}`}>
                              {diff > 0 ? `+${money(diff)}` : money(diff)}
                            </div>
                            <div className="text-[10px] text-muted">Contado: {money(c.declared_cents ?? 0)}</div>
                          </div>
                        )}
                      </div>
                    </div>
                  </Card>
                );
              })
            )}
          </div>
        ) : cash.open ? (
          <div className="space-y-4">
            {/* T3.9 corte a ciegas: el cajero cuenta sin ver el esperado ni las ventas; el dueño sí los ve. */}
            <StatRow
              phone="list"
              className="grid-cols-2 lg:grid-cols-4"
              stats={[
                { label: "Esperado en caja", value: isOwner ? money(cash.expected_cents) : "Oculto", tone: "lime", hint: `abrió ${dateTime(cash.session.opened_at)}` },
                { label: "Fondo inicial", value: money(cash.session.opening_cents) },
                { label: "Ventas en efectivo", value: isOwner ? money(cash.cash_sales_cents) : "Oculto", hint: countLabel(cash.sales_count, "ticket", "tickets") },
                { label: "Entradas / Retiros", value: `${money(cash.moves_in_cents)} / ${money(cash.moves_out_cents)}` },
              ]}
            />

            {!phone && <div className="grid grid-cols-3 gap-2">{shiftActions}</div>}

            <Card className="overflow-hidden">
              <div className="border-b border-line px-4 py-3">
                <div className="text-sm font-semibold">Movimientos del turno</div>
                <div className="text-[11px] text-muted">Ingresos y retiros de efectivo con motivo registrado.</div>
              </div>
              {cash.moves.length === 0 ? (
                <Empty icon={<Wallet size={20} />} title="Sin movimientos de efectivo" hint="Las ventas en efectivo y movimientos se reflejan automáticamente." />
              ) : (
                <div className="divide-y divide-line">
                  {cash.moves.map((m) => (
                    <div key={m.id} className="flex items-center justify-between px-4 py-3 text-xs">
                      <div>
                        <div className="font-semibold text-paper">{m.reason}</div>
                        <div className="text-muted">{dateTime(m.created_at)}</div>
                      </div>
                      <div className={`font-bold tabular-nums ${m.kind === "in" ? "text-lime" : "text-danger"}`}>
                        {m.kind === "in" ? "+" : "-"}{money(m.amount_cents)}
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </Card>
          </div>
        ) : (
          <div className="space-y-4">
            <Card className="px-5 py-8 text-center">
              <div className="mx-auto grid h-14 w-14 place-items-center rounded-2xl border border-line bg-ink text-muted">
                <Banknote size={24} />
              </div>
              <div className="mt-3 text-base font-semibold">Caja cerrada</div>
              <p className="mx-auto mt-1 max-w-sm text-xs text-muted">
                Abre caja para registrar el fondo inicial y habilitar cobros en efectivo con arqueo al final del turno.
              </p>
              {!phone && (
                <Button className="mt-4" onClick={() => setOpenModal(true)}>
                  <UnlockKeyhole size={16} /> Abrir caja
                </Button>
              )}
            </Card>

            {cash.last && (
              <Card className="p-4">
                <div className="text-xs font-semibold uppercase tracking-wider text-muted">Último corte registrado</div>
                <div className="mt-2 grid grid-cols-2 gap-3 text-xs sm:grid-cols-4">
                  <div><div className="text-muted">Abrió</div><div>{dateTime(cash.last.opened_at)}</div></div>
                  <div><div className="text-muted">Cerró</div><div>{cash.last.closed_at ? dateTime(cash.last.closed_at) : "—"}</div></div>
                  <div><div className="text-muted">Esperado</div><div className="font-semibold">{money(cash.last.expected_cents ?? 0)}</div></div>
                  <div>
                    <div className="text-muted">Diferencia</div>
                    <div className={(cash.last.difference_cents ?? 0) === 0 ? "font-semibold text-lime" : "font-semibold text-danger"}>
                      {money(cash.last.difference_cents ?? 0)}
                    </div>
                  </div>
                </div>
              </Card>
            )}
          </div>
        )}
      </div>

      {phone && view === "turno" && cash.open && (
        <div className="grid grid-cols-3 gap-2 border-t border-line bg-surface px-4 py-2.5">{shiftActions}</div>
      )}
      {view === "turno" && !cash.open && (
        <PhoneAction onClick={() => setOpenModal(true)} icon={<UnlockKeyhole size={20} />}>Abrir caja</PhoneAction>
      )}
      <OpenCashModal open={openModal} onClose={() => setOpenModal(false)} onSaved={() => void reload()} />
      {cash.open && (
        <CloseCashModal open={closeModal} expectedCents={cash.expected_cents} onClose={() => setCloseModal(false)} onSaved={() => void reload()} />
      )}
      <CashMoveModal kind={moveKind} onClose={() => setMoveKind(null)} onSaved={() => void reload()} />
      <CombinedCashModal open={combinedModal} onClose={() => setCombinedModal(false)} />
    </div>
  );
}
