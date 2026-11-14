// Se ejecuta antes del primer cuadro: pinta el tema guardado (claro por defecto, D4) para que
// la pantalla de carga y la app no cambien de colores al arrancar. Va en archivo aparte porque
// la política de contenido no permite scripts dentro de la página.
(function () {
  var theme = "light";
  try {
    if (localStorage.getItem("zyra_theme") === "dark") theme = "dark";
  } catch (error) {
    theme = "light";
  }
  document.documentElement.setAttribute("data-theme", theme);
  if (theme === "dark") document.documentElement.classList.add("dark");
})();
