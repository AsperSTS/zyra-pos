import { Component, type ErrorInfo, type ReactNode } from "react";
import { AlertTriangle, RefreshCw } from "lucide-react";
import { Button } from "./ui";

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

/**
 * Si una pantalla falla al pintarse, la falla se queda en esa pantalla: la barra lateral y el
 * resto de la app siguen funcionando y el cajero puede reintentar o cambiar de pestaña.
 */
export class ScreenErrorBoundary extends Component<Props, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("Falla al mostrar la pantalla", error, info.componentStack);
  }

  override render(): ReactNode {
    if (!this.state.error) return this.props.children;
    return (
      <div role="alert" className="grid h-full place-items-center px-6">
        <div className="w-full max-w-md rounded-2xl border border-line bg-surface p-6 text-center">
          <div className="mx-auto grid h-12 w-12 place-items-center rounded-2xl border border-danger/30 bg-danger/10 text-danger">
            <AlertTriangle size={22} />
          </div>
          <h2 className="mt-3 text-base font-semibold">Esta pantalla no se pudo mostrar</h2>
          <p className="mt-1 text-xs leading-relaxed text-muted">
            Los datos están a salvo. Reintente o cambie de pestaña. Detalle: {this.state.error.message}
          </p>
          <Button className="mt-4" onClick={() => this.setState({ error: null })}>
            <RefreshCw size={16} /> Reintentar
          </Button>
        </div>
      </div>
    );
  }
}
