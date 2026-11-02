import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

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

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
