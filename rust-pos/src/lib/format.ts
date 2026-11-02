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

export const parseMoney = (value: string) => {
  const cleaned = value.replace(/[^0-9.,-]/g, "").replace(",", ".");
  const parsed = Number.parseFloat(cleaned);
  return Number.isFinite(parsed) ? Math.round(parsed * 100) : 0;
};

export const parseQty = (value: string) => {
  const cleaned = value.replace(/[^0-9.,-]/g, "").replace(",", ".");
  const parsed = Number.parseFloat(cleaned);
  return Number.isFinite(parsed) ? Math.round(parsed * 1000) : 0;
};

export const dateTime = (ms: number) =>
  new Date(ms).toLocaleString("es-MX", {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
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
  })[method] || method;

export const initials = (name: string) =>
  name
    .split(/\s+/)
    .filter(Boolean)
    .slice(0, 2)
    .map((part) => part[0]?.toUpperCase())
    .join("");
