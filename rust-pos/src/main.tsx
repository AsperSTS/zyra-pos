import React, { useEffect } from "react";
import ReactDOM from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import App from "./App";
import { AuthProvider } from "./features/auth";
import "./index.css";
import { applyTheme, savedTheme } from "./lib/theme";

// El tema elegido se pinta antes del primer cuadro: antes solo se aplicaba al abrir Ajustes
// y la app cambiaba de colores de golpe.
applyTheme(savedTheme());

// En iOS el teclado tapa la parte baja de la pantalla. Se mide la altura que
// queda visible y el campo enfocado se centra para que no quede debajo.
const fitViewport = () => {
  const height = window.visualViewport?.height ?? window.innerHeight;
  document.documentElement.style.setProperty("--app-height", `${height}px`);
};
fitViewport();
window.visualViewport?.addEventListener("resize", fitViewport);
window.addEventListener("resize", fitViewport);

document.addEventListener("focusin", (event) => {
  const target = event.target;
  if (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  ) {
    // Se espera a que termine la animación del teclado.
    window.setTimeout(() => {
      target.scrollIntoView({ block: "center", behavior: "smooth" });
    }, 320);
  }
});

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 1000 * 30,
      refetchOnWindowFocus: false,
    },
  },
});

function Root() {
  useEffect(() => {
    const unlisten = listen("data-changed", () => {
      void queryClient.invalidateQueries();
    });
    return () => {
      void unlisten.then((fn) => fn());
    };
  }, []);

  return (
    <QueryClientProvider client={queryClient}>
      <AuthProvider>
        <App />
      </AuthProvider>
    </QueryClientProvider>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>,
);
