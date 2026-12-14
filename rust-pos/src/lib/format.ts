export const money = (cents: number) =>
  new Intl.NumberFormat("es-MX", {
    style: "currency",
    currency: "MXN",
    minimumFractionDigits: 2,
  }).format((cents || 0) / 100);

export const moneyShort = (cents: number) =>
  new Intl.NumberFormat("es-MX", {
    style: "currency",
    currency: "MXN",
    maximumFractionDigits: 0,
  }).format((cents || 0) / 100);

export const qty = (milli: number) =>
  (milli / 1000).toLocaleString("es-MX", {
    maximumFractionDigits: 3,
  });

export const unitPrice = (cents: number, milli: number) => {
  if (!milli) return 0;
  return Math.round((cents * milli) / 1000);
};

/**
 * Convierte texto decimal a un entero con `scale` decimales, sin flotantes (R1, R2).
 * Acepta "$1,234.50", "1234,5" y "12.". Con punto y coma juntos, la coma es de miles.
 * Las cifras de más se redondean a la mitad hacia arriba. Texto inválido da 0.
 */
export const parseScaled = (value: string, scale: number): number => {
  let text = value.replace(/[^0-9.,-]/g, "");
  const negative = text.startsWith("-");
  text = text.replace(/-/g, "");
  // "1,234" en pesos son mil doscientos: con 2 decimales, tres cifras tras la coma son miles.
  const thousandsOnly = scale === 2 && /^\d{1,3}(,\d{3})+$/.test(text);
  if (thousandsOnly || (text.includes(".") && text.includes(","))) {
    text = text.replace(/,/g, "");
  } else {
    text = text.replace(/,/g, ".");
  }
  const parts = text.split(".");
  if (parts.length > 2) return 0;
  const whole = parts[0] ?? "";
  const frac = parts[1] ?? "";
  if (whole === "" && frac === "") return 0;
  const kept = frac.slice(0, scale).padEnd(scale, "0");
  const roundUp = (frac.charAt(scale) || "0") >= "5";
  const units = Number(whole || "0") * 10 ** scale + Number(kept || "0") + (roundUp ? 1 : 0);
  if (!Number.isSafeInteger(units)) return 0;
  return negative ? -units : units;
};

export const parseMoney = (value: string) => parseScaled(value, 2);

export const parseQty = (value: string) => parseScaled(value, 3);

export const dateTime = (ms: number) =>
  new Date(ms).toLocaleString("es-MX", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });

export const shortDate = (ms: number) =>
  new Date(ms).toLocaleDateString("es-MX", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });

export const timeOnly = (ms: number) =>
  new Date(ms).toLocaleTimeString("es-MX", {
    hour: "2-digit",
    minute: "2-digit",
  });

export const dayStart = (date = new Date()) =>
  new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();

export const dayEnd = (date = new Date()) =>
  dayStart(date) + 24 * 60 * 60 * 1000 - 1;

export const daysAgo = (days: number) => {
  const now = new Date();
  now.setDate(now.getDate() - days);
  return dayStart(now);
};

export const monthStart = () => {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), 1).getTime();
};

export const paymentLabel = (method: string) =>
  ({
    efectivo: "Efectivo",
    tarjeta: "Tarjeta",
    transferencia: "Transferencia",
    fiado: "Fiado",
    anticipo: "Anticipo",
    mixto: "Pago mixto",
  })[method] || method;

/** Por qué una venta quedó por revisar, dicho como lo entiende el dueño (no la clave del núcleo). */
export const quarantineReasonLabel = (reason: string) =>
  ({
    device_revoked: "Llegó de un equipo dado de baja",
    hash_chain_broken: "Los datos de ese equipo no coinciden con los anteriores",
  })[reason] || "Pendiente de revisión";

/** Severidad de un aviso del Panel, con acentos y mayúscula inicial. */
export const severityLabel = (severity: string) =>
  ({
    urgente: "Urgente",
    atencion: "Atención",
    info: "Información",
    bueno: "Bien",
  })[severity] || severity;

/** Nombre en español del rol que manda el núcleo (`Role::as_str`). */
export const roleLabel = (role: string) =>
  ({
    owner: "Dueño",
    admin: "Administrador",
    cajero: "Cajero",
  })[role] || role;

export const initials = (name: string) =>
  name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase())
    .join("");

/** "1 ticket", "3 tickets": cantidad con la palabra en singular o plural. */
export const countLabel = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

const MONTHS = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];

/** "2026-11-10" → "10 nov": día primero, como se lee en México. Sin interpretar zonas horarias. */
export const dayLabel = (iso: string) => {
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
  if (!match) return iso;
  const month = MONTHS[Number(match[2]) - 1];
  return month ? `${Number(match[3])} ${month}` : iso;
};

const MONTH_NAMES = ["Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio", "Agosto", "Septiembre", "Octubre", "Noviembre", "Diciembre"];

/** "2026-04" → "Abril 2026"; "2026" → "2026". */
export const periodLabel = (key: string) => {
  const [year, month] = key.split("-");
  const name = month ? MONTH_NAMES[Number(month) - 1] : undefined;
  return name ? `${name} ${year}` : (year ?? key);
};

/** Inicio y fin (hora local, en ms) de un mes "2026-04" o de un año "2026". */
export const periodBounds = (key: string): [number, number] => {
  const [year, month] = key.split("-").map(Number);
  const y = year ?? new Date().getFullYear();
  const start = month ? new Date(y, month - 1, 1) : new Date(y, 0, 1);
  const next = month ? new Date(y, month, 1) : new Date(y + 1, 0, 1);
  return [start.getTime(), next.getTime() - 1];
};

/**
 * Etiquetas de un eje de fechas. Si el periodo cruza de año, cada fecha lleva su año
 * ("6 abr 2025 … 9 abr 2026"): sin él, un año completo de ventas parecía ir de abril a abril
 * del mismo año.
 */
export const dayAxisLabels = (days: string[]): string[] => {
  const years = new Set(days.map((iso) => iso.slice(0, 4)));
  return days.map((iso) => (years.size > 1 ? `${dayLabel(iso)} ${iso.slice(0, 4)}` : dayLabel(iso)));
};

/** Texto sin acentos ni mayúsculas, para comparar búsquedas ("José" = "jose", "Piñata" = "pinata"). */
export const foldText = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** `true` si `haystack` contiene `needle` sin importar acentos ni mayúsculas. */
export const includesFolded = (haystack: string | null | undefined, needle: string) =>
  foldText(haystack ?? "").includes(foldText(needle));
