import { useEffect, useRef, useState } from "react";
import { Camera, ScanLine } from "lucide-react";
import { BrowserMultiFormatReader, type IScannerControls } from "@zxing/browser";
import { Badge, Button, Modal } from "./ui";
import { BarcodeScannerHandler } from "../lib/scanner";

interface NativeBarcodeDetector {
  detect(source: HTMLVideoElement): Promise<{ rawValue: string }[]>;
}

export function Scanner({
  open,
  onClose,
  onScan,
}: {
  open: boolean;
  onClose: () => void;
  onScan: (code: string) => void;
}) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [error, setError] = useState("");
  const [starting, setStarting] = useState(false);

  // Soporte simultáneo para lector USB mientras el modal está abierto
  useEffect(() => {
    if (!open) return;
    const usbHandler = new BarcodeScannerHandler({
      onScan: (code) => {
        onScan(code);
        onClose();
      },
    });

    const handleKeyDown = (e: KeyboardEvent) => {
      usbHandler.handleKeyDown(e);
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [open, onClose, onScan]);

  useEffect(() => {
    if (!open) return;
    let controls: IScannerControls | undefined;
    let animId: number | undefined;
    let mediaStream: MediaStream | undefined;
    let cancelled = false;
    setError("");
    setStarting(true);

    const start = async () => {
      if (!videoRef.current) return;
      try {
        // Intento 1: Usar API nativa acelerada por hardware de Android/iOS (BarcodeDetector)
        if ("BarcodeDetector" in window) {
          const stream = await navigator.mediaDevices.getUserMedia({
            video: { facingMode: "environment" },
          });
          if (cancelled) {
            stream.getTracks().forEach((track) => track.stop());
            return;
          }
          mediaStream = stream;
          if (videoRef.current) {
            videoRef.current.srcObject = stream;
            await videoRef.current.play();
            setStarting(false);
          }

          const detector: NativeBarcodeDetector = new (window as unknown as { BarcodeDetector: new (opts: unknown) => NativeBarcodeDetector }).BarcodeDetector({
            formats: ["qr_code", "ean_13", "ean_8", "code_128", "upc_a", "upc_e"],
          });

          const scanLoop = async () => {
            if (cancelled || !videoRef.current) return;
            try {
              const barcodes = await detector.detect(videoRef.current);
              const first = barcodes[0];
              if (first && !cancelled) {
                cancelled = true;
                onScan(first.rawValue);
                onClose();
                return;
              }
            } catch {
              // Frame sin código
            }
            if (!cancelled) {
              animId = requestAnimationFrame(() => void scanLoop());
            }
          };
          void scanLoop();
          return;
        }

        // Intento 2: Fallback para navegador de escritorio o webview sin BarcodeDetector
        const reader = new BrowserMultiFormatReader();
        controls = await reader.decodeFromVideoDevice(
          undefined,
          videoRef.current,
          (result) => {
            if (!result || cancelled) return;
            cancelled = true;
            controls?.stop();
            onScan(result.getText());
            onClose();
          },
        );
        if (!cancelled) setStarting(false);
      } catch (reason) {
        if (cancelled) return;
        setStarting(false);
        const text = String(reason);
        if (text.includes("NotAllowed") || text.includes("Permission")) {
          setError(
            "No hay permiso para usar la cámara. Revisa los ajustes del sistema o del navegador.",
          );
        } else if (text.includes("NotFound") || text.includes("Devices")) {
          setError("No se encontró una cámara disponible.");
        } else if (text.includes("secure") || text.includes("undefined")) {
          setError(
            "La cámara necesita HTTPS o la app instalada. En el navegador con una IP local, Safari la bloquea.",
          );
        } else {
          setError(`No se pudo abrir la cámara: ${text}`);
        }
      }
    };

    void start();
    return () => {
      cancelled = true;
      if (animId) cancelAnimationFrame(animId);
      controls?.stop();
      if (mediaStream) {
        mediaStream.getTracks().forEach((track) => track.stop());
      }
    };
  }, [open, onClose, onScan]);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Escanear código"
      subtitle="Apunta al código de barras del producto"
    >
      <div className="space-y-3">
        <div className="relative aspect-[4/3] overflow-hidden rounded-2xl border border-line bg-black">
          <video
            ref={videoRef}
            className="h-full w-full object-cover"
            muted
            playsInline
            autoPlay
          />
          <div className="pointer-events-none absolute inset-0 grid place-items-center">
            <div className="h-32 w-56 rounded-xl border-2 border-lime/80 shadow-[0_0_0_999px_rgba(0,0,0,0.35)]" />
          </div>
          {starting && (
            <div className="absolute inset-x-0 bottom-0 flex items-center justify-center gap-2 bg-black/60 py-2 text-xs text-paper">
              <Camera size={14} /> Encendiendo cámara…
            </div>
          )}
        </div>

        {error ? (
          <div className="rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs leading-relaxed text-paper">
            {error}
          </div>
        ) : (
          <div className="flex items-center gap-2 text-xs text-muted">
            <ScanLine size={14} className="text-lime" />
            También puedes usar un lector USB: se comporta como teclado.
          </div>
        )}

        <div className="flex items-center justify-between rounded-xl border border-line bg-ink px-3 py-2.5">
          <span className="text-xs text-muted">
            Si la cámara no funciona en la prueba, escribe el código en Vender.
          </span>
          <Badge tone="lime">LAN</Badge>
        </div>

        <Button variant="secondary" className="w-full" onClick={onClose}>
          Cerrar
        </Button>
      </div>
    </Modal>
  );
}
