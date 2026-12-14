<div align="center">

<img src="rust-pos/src-tauri/icons/128x128.png" width="96" alt="Zyra">

# Zyra POS

**Punto de venta para negocios de mostrador que no se detiene sin internet.**

Rápido en equipos viejos, exacto con el dinero y sincronizado entre PC y teléfonos por la red local.

[![Rust](https://img.shields.io/badge/Rust-núcleo-000000?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app)
[![React](https://img.shields.io/badge/React-19-61DAFB?logo=react&logoColor=black)](https://react.dev)
[![SQLite](https://img.shields.io/badge/SQLite-WAL-003B57?logo=sqlite&logoColor=white)](https://sqlite.org)
![Offline first](https://img.shields.io/badge/offline--first-sí-2ea44f)
![Plataformas](https://img.shields.io/badge/Windows%20·%20macOS%20·%20Android%20·%20iOS-555)

<img src="screenshots/vender-claro.png" width="92%" alt="Pantalla de venta de Zyra">

</div>

---

## Por qué Zyra

| | |
|---|---|
| **La venta no espera** | Cada tecla o escaneo responde en menos de 50 ms, incluso en un Core i5-2400 sin tarjeta gráfica. |
| **Sin internet, sin problema** | Todo vive en SQLite. Un apagón a media venta no corrompe la caja. |
| **Dinero exacto** | Importes en centavos enteros (`i64`) y cantidades en milésimas. Cero decimales flotantes. |
| **PC y teléfono sincronizados** | Réplica entre equipos por la red local mediante un registro de eventos inmutable. |
| **Pensado para el mostrador** | Teclado, lector de códigos y cámara. Diseño de teléfono aparte, con la zona del pulgar en mente. |

## Qué incluye

- **Venta rápida:** hasta 4 carritos abiertos (F1–F4), búsqueda por nombre o código, escaneo con lector o con la cámara y cobro con pagos mixtos (F5).
- **Inventario:** existencias, costos, precios, alertas de poco inventario y etiquetas con códigos de barras.
- **Pedidos y clientes:** fiados, calendario de abonos y saldo a favor.
- **Promociones:** 2×1, 3×2, mayoreo por volumen y precios preferenciales.
- **Caja:** corte a ciegas, arqueo e historial de cortes.
- **Panel y reportes:** qué conviene atender, ventas por periodo, metas y finanzas.
- **Permisos por PIN:** el cajero no ve costos ni auditoría; las acciones riesgosas piden confirmación con «antes → después».
- **Migración desde Eleventa:** importa catálogo, clientes e historial.
- **Tema claro y oscuro.**

<table>
  <tr>
    <td width="50%"><img src="screenshots/vender-oscuro.png" alt="Venta en tema oscuro"></td>
    <td width="50%"><img src="screenshots/caja.png" alt="Caja y arqueo"></td>
  </tr>
  <tr>
    <td><img src="screenshots/promociones.png" alt="Promociones"></td>
    <td><img src="screenshots/clientes-oscuro.png" alt="Clientes y créditos"></td>
  </tr>
</table>

<div align="center">
<img src="screenshots/vender-movil.png" width="260" alt="Venta en teléfono">
</div>

## Arquitectura

```
rust-pos/
├── crates/
│   ├── pos-core/     reglas de negocio, registro de eventos y SQLite (sin UI ni red)
│   ├── pos-import/   importador de Eleventa
│   └── pos-print/    tickets e impresión
├── src-tauri/        shell de escritorio y móvil, comandos delgados
└── src/              interfaz React 19 + Tailwind 4 + TanStack Query + zod
```

- `ops/` valida y emite eventos; `queries/` solo lee; `projections/` aplica cada evento de forma idempotente, así el resultado no depende del orden de llegada.
- El registro usa versiones de evento y relojes lógicos híbridos (HLC).
- La interfaz solo muestra datos: nunca calcula dinero que se guarda.

## Empezar

Requiere Rust estable, Node 22+ y [pnpm](https://pnpm.io).

```bash
cd rust-pos
pnpm install --frozen-lockfile
pnpm tauri dev
```

Verificación completa:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm typecheck && pnpm test && pnpm build
```

## Licencia

Software propietario, ver [LICENSE](LICENSE). No se permite copiarlo, distribuirlo ni usarlo sin autorización escrita del autor.
