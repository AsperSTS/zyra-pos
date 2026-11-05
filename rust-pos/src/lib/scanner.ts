export interface ScannerOptions {
  onScan: (code: string) => void;
  onSearchSuggest?: (text: string) => void;
  minChars?: number;
  maxIntervalMs?: number;
  suggestDelayMs?: number;
}

export class BarcodeScannerHandler {
  private buffer = "";
  private lastKeyTime = 0;
  private suggestTimer: ReturnType<typeof setTimeout> | null = null;
  private options: Required<ScannerOptions>;

  constructor(options: ScannerOptions) {
    this.options = {
      onScan: options.onScan,
      onSearchSuggest: options.onSearchSuggest || (() => {}),
      minChars: options.minChars ?? 6,
      maxIntervalMs: options.maxIntervalMs ?? 50,
      suggestDelayMs: options.suggestDelayMs ?? 160,
    };
  }

  handleKeyDown(event: { key: string; timeStamp?: number }): boolean {
    const now = event.timeStamp || Date.now();
    const key = event.key;

    // Terminadores comunes de lectores de código de barras USB
    if (key === "Enter" || key === "NumpadEnter" || key === "Tab") {
      if (this.buffer.length >= this.options.minChars) {
        const code = this.buffer.trim();
        this.buffer = "";
        if (this.suggestTimer) clearTimeout(this.suggestTimer);
        this.options.onScan(code);
        return true;
      }
      this.buffer = "";
      return false;
    }

    if (key.length === 1) {
      const interval = now - this.lastKeyTime;
      // Ráfaga: si pasan más de 50ms entre teclas, se reinicia el búfer de escaneo
      if (this.buffer.length > 0 && interval > this.options.maxIntervalMs) {
        this.buffer = "";
      }
      this.buffer += key;
      this.lastKeyTime = now;

      if (this.suggestTimer) clearTimeout(this.suggestTimer);
      this.suggestTimer = setTimeout(() => {
        if (this.buffer.length >= 2) {
          this.options.onSearchSuggest(this.buffer);
        }
      }, this.options.suggestDelayMs);
    }

    return false;
  }

  getBuffer(): string {
    return this.buffer;
  }

  clear(): void {
    this.buffer = "";
    if (this.suggestTimer) clearTimeout(this.suggestTimer);
  }
}
