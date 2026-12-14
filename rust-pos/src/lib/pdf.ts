import { api } from "../api";

/**
 * Convierte una cadena base64 en un Uint8Array de bytes.
 */
export function base64ToUint8Array(base64: string): Uint8Array {
  const binaryString =
    typeof window !== "undefined" && typeof window.atob === "function"
      ? window.atob(base64)
      : atob(base64);
  const len = binaryString.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i++) {
    bytes[i] = binaryString.charCodeAt(i);
  }
  return bytes;
}

/**
 * Guarda un PDF en Descargas y lo muestra en la carpeta del sistema (en Tauri),
 * o dispara una descarga de navegador como respaldo.
 */
export async function downloadPdfFromBase64(base64: string, filename: string): Promise<void> {
  if (typeof window === "undefined" || typeof document === "undefined") {
    return;
  }
  if ("__TAURI_INTERNALS__" in window) {
    await api.saveAndRevealPdf(filename, base64);
    return;
  }
  const bytes = base64ToUint8Array(base64);
  const blob = new Blob([bytes as BlobPart], { type: "application/pdf" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}
