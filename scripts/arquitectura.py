#!/usr/bin/env python3
"""Genera docs/ARQUITECTURA.html: negocio, mapa del código y estado de la auditoría en UN solo archivo.

Uso (desde cualquier carpeta):  python3 scripts/arquitectura.py [--abrir]

Las cifras, las dependencias entre módulos, los ciclos y el avance por fase se RECALCULAN del código y de
docs/BITACORA.md cada vez que se corre. Solo lo que no se puede deducir del código vive aquí, en las listas
NEGOCIO y AUDITORIA de abajo: si cambia, se edita ahí. Solo usa la biblioteca estándar de Python.
"""

import collections
import html
import os
import re
import subprocess
import sys
from datetime import date

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(RAIZ, "rust-pos")
SALIDA = os.path.join(RAIZ, "docs", "ARQUITECTURA.html")
SKIP = {"target", "node_modules", "bindings", "graphify-out", "dist", "gen", ".git"}

# ── Lo que no se deduce del código ───────────────────────────────────────────────────────────
# (módulo, descripción, estado)  estado: hecho | parcial | pendiente
NEGOCIO = {
    "Vender y cobrar": [
        ("Venta con 4 carritos y pagos mixtos", "Pestañas de cliente en espera.", "hecho"),
        ("Cancelación de venta", "Con motivo y reconfirmación del dueño.", "hecho"),
        ("Devoluciones parciales", "Por línea, con reembolso proporcional.", "hecho"),
        ("Descuentos y promociones", "Porcentaje, monto y 2x1 con reparto exacto.", "hecho"),
        ("Apartados y encargos", "Anticipo a caja y entrega atómica.", "hecho"),
        ("Tickets impresos", "ESC/POS para 58 y 80 mm.", "hecho"),
    ],
    "Inventario y precios": [
        ("Catálogo y códigos", "Códigos alternos y resolución de conflictos.", "hecho"),
        ("Entradas, mermas y ajustes", "Con motivo; costo desconocido, nunca cero.", "hecho"),
        ("Precios con historial", "Cambio inmediato o programado.", "hecho"),
        ("Unidades de medida", "Piezas, kilos, litros y personalizadas.", "hecho"),
        ("Etiquetas con código", "Code 128, EAN-13 interno y QR.", "hecho"),
    ],
    "Dinero: caja, fiados y gastos": [
        ("Caja por turno", "Apertura, movimientos y corte a ciegas.", "hecho"),
        ("Clientes y fiados", "Abonos, calendario de pagos, saldo a favor.", "hecho"),
        ("Préstamos a plazos", "Calendario y enganche.", "hecho"),
        ("Gastos del negocio", "Categorías y borrado con rastro.", "hecho"),
    ],
    "Reportes y control": [
        ("Reportes y utilidad", "Con costo congelado al vender.", "hecho"),
        ("Usuarios, roles y PIN", "Bloqueo por intentos y reautenticación.", "hecho"),
        ("Huella y rostro (teléfono)", "Código listo y probado con un sensor falso; falta probarlo en el A55 real.", "parcial"),
        ("Dashboard y análisis", "Comparaciones justas y temporadas (v1.1).", "pendiente"),
        ("Revertir y ver el pasado", "Vista histórica por fecha (v1.1).", "pendiente"),
    ],
    "Datos y continuidad": [
        ("Respaldo verificado", "Copia atómica, manifiesto y retención.", "hecho"),
        ("Equipos revocados y cuarentena", "Un equipo robado no sigue vendiendo.", "hecho"),
        ("Migración desde Eleventa", "Catálogo, ventas y caja con paridad exacta.", "hecho"),
        ("Diagnóstico del equipo", "Mide RAM y disco; Windows sin probar en la PC real.", "parcial"),
        ("Respaldo en Google Drive", "Copia automática (v1.1).", "pendiente"),
        ("Importar CSV o Excel", "Para otros programas (v1.1).", "pendiente"),
    ],
}

# (estado, hallazgo, detalle)  estado: corregido | pendiente | parcial
AUDITORIA = [
    ("corregido", "Sesión vencida daba rol de dueño", "Ahora devuelve sesión vencida y renueva la ventana en cada acción (R59)."),
    ("corregido", "Lecturas y comandos sin sesión", "Todo comando exige sesión; una prueba falla si se agrega uno sin validar."),
    ("corregido", "Cajero editaba productos importados", "El permiso se decide por si el producto existe, no por su código interno."),
    ("corregido", "Administrador podía tomar la cuenta del dueño", "Solo el dueño cambia su PIN, crea dueños o lo desactiva (R47, R60)."),
    ("corregido", "Descuento por porcentaje con flotantes", "Calculado en enteros, redondeo mitad arriba (R3)."),
    ("corregido", "unwrap/expect en producción", "Eliminados; cifrado y candados devuelven error o se recuperan."),
    ("corregido", "Ciclos ops ⇄ queries y dto ⇄ queries", "Claves de ajustes en un módulo neutral; dto ya no re-exporta queries."),
    ("corregido", "lib.rs del shell con 1 973 líneas", "177 líneas; 87 comandos en commands/ por dominio."),
    ("corregido", "Código muerto en la UI", "Carpeta screens y 4 componentes sin uso eliminados (~4 150 líneas)."),
    ("corregido", "Diagnóstico de compatibilidad con valores fijos", "Antes decía siempre 8 GB y 25 GB; ahora mide."),
    ("parcial", "Huella y rostro (T4.6)", "Implementada: el sistema valida el sensor desde Rust, atajo por usuario y equipo, 3 fallos y PIN. Falta probarla en el A55 real."),
    ("corregido", "Confirmar acciones riesgosas (R60) no tenía pantalla", "Cancelar, cambiar precio o cerrar caja fallaban pasado el primer minuto. Ahora un modal pide PIN o huella y reintenta."),
    ("corregido", "El inicio de sesión no dejaba el evento de sesión (R64)", "El comando repetía la lógica del núcleo sin emitir auth.session_started; ahora usa ops::login."),
    ("pendiente", "Funciones largas y archivos largos", "Ver cifras arriba; la lista de comandos register es declarativa."),
    ("pendiente", "Eventos armados con json!", "La app emite product.upsert; el importador, product.created."),
    ("pendiente", "Un solo Mutex<Store>", "Comandos y servidor LAN comparten el mismo candado."),
]

PARCIALES = {"T4.6"}  # tareas que la bitácora marca como hechas pero no lo están del todo

# ── Utilidades ───────────────────────────────────────────────────────────────────────────────


def archivos(raiz, exts):
    for dp, dn, fn in os.walk(raiz):
        dn[:] = [d for d in dn if d not in SKIP]
        for f in fn:
            if f.endswith(exts):
                yield os.path.join(dp, f)


def leer(p):
    return open(p, encoding="utf8", errors="ignore").read()


def lineas_codigo(texto):
    """Líneas con código: sin vacías ni comentarios."""
    n, en_bloque = 0, False
    for l in texto.split("\n"):
        t = l.strip()
        if not t:
            continue
        if en_bloque:
            en_bloque = "*/" not in t
            continue
        if t.startswith("//"):
            continue
        if t.startswith("/*"):
            en_bloque = "*/" not in t
            continue
        n += 1
    return n


def produccion(texto):
    """Rust sin el bloque `#[cfg(test)]`."""
    return texto.split("#[cfg(test)]")[0]


def es_prueba(p):
    return "/tests/" in p or p.endswith(("tests.rs", "e2e.rs")) or ".test." in p


# ── Métricas ─────────────────────────────────────────────────────────────────────────────────


def metricas():
    m = collections.OrderedDict()
    total = pruebas = 0
    por_area = collections.Counter()
    largos = []
    for p in archivos(APP, (".rs", ".ts", ".tsx", ".css")):
        t = leer(p)
        n = lineas_codigo(t)
        rel = os.path.relpath(p, APP)
        total += n
        area = rel.split(os.sep)[0] if not rel.startswith("crates") else "/".join(rel.split(os.sep)[:2])
        por_area[area] += n
        if es_prueba(rel):
            pruebas += n
        elif p.endswith((".rs", ".ts", ".tsx")) and len(t.split("\n")) > 400:
            largos.append((len(t.split("\n")), rel))
    m["total"], m["pruebas"], m["areas"] = total, pruebas, por_area
    m["largos"] = sorted(largos, reverse=True)

    funciones, unwrap = [], 0
    for p in archivos(APP, (".rs",)):
        rel = os.path.relpath(p, APP)
        if es_prueba(rel) or "/examples/" in rel:
            continue
        L = produccion(leer(p)).split("\n")
        unwrap += len(re.findall(r"\.unwrap\(\)|\.expect\(", "\n".join(L)))
        i = 0
        while i < len(L):
            f = re.match(r"^\s*(pub(\([^)]*\))?\s+)?(async\s+)?fn\s+(\w+)", L[i])
            if not f:
                i += 1
                continue
            prof, ini, j = 0, False, i
            while j < len(L):
                prof += L[j].count("{") - L[j].count("}")
                ini = ini or "{" in L[j]
                if ini and prof == 0:
                    break
                j += 1
            if j - i + 1 > 60:
                funciones.append((j - i + 1, rel, f.group(4)))
            i = j + 1
    m["funciones_largas"] = sorted(funciones, reverse=True)
    m["unwrap"] = unwrap

    ts = [p for p in archivos(os.path.join(APP, "src"), (".ts", ".tsx")) if ".test." not in p]
    m["any"] = sum(len(re.findall(r":\s*any\b|as any\b|<any\b", leer(p))) for p in ts)
    m["comandos"] = sum(leer(p).count("#[tauri::command]") for p in archivos(os.path.join(APP, "src-tauri", "src", "commands"), (".rs",))
                        if not p.endswith("mod.rs"))
    return m


# ── Grafo de dependencias ────────────────────────────────────────────────────────────────────

# id: (etiqueta, x, y, grupo, detalle)
NODOS = collections.OrderedDict([
    ("features", ("features", 40, 90, "ui", "módulos por dominio")),
    ("components", ("components", 40, 200, "ui", "piezas compartidas")),
    ("lib", ("lib / hooks", 40, 310, "ui", "utilidades")),
    ("api", ("api/client.ts", 40, 420, "ui", "único invoke")),
    ("bindings", ("bindings", 40, 530, "ui", "tipos de ts-rs")),
    ("commands", ("commands/", 380, 90, "shell", "comandos Tauri")),
    ("state", ("state.rs", 380, 200, "shell", "AppState y candados")),
    ("server", ("server", 380, 310, "shell", "servidor LAN")),
    ("sync", ("sync", 380, 420, "shell", "sincronización")),
    ("link", ("link / peers", 380, 530, "shell", "semáforo y equipos")),
    ("security", ("security", 380, 640, "shell", "cifrado")),
    ("ops", ("ops", 740, 90, "core", "escribe: emite eventos")),
    ("queries", ("queries", 740, 200, "core", "solo lee")),
    ("projections", ("projections", 740, 310, "core", "evento → tabla")),
    ("store", ("store", 740, 420, "core", "log, HLC, importación")),
    ("events", ("events", 740, 530, "core", "catálogo de eventos")),
    ("auth", ("auth", 1070, 90, "core", "roles y permisos")),
    ("money", ("money", 1070, 200, "core", "Cents · Milli")),
    ("dto", ("dto", 1070, 310, "core", "respuestas")),
    ("db", ("db", 1070, 420, "core", "migraciones")),
    ("settings_keys", ("settings_keys", 1070, 530, "core", "claves neutrales")),
    ("import", ("pos-import", 1070, 640, "otro", "Eleventa → eventos")),
])
CORE = ["ops", "queries", "projections", "store", "events", "auth", "money", "dto", "db", "settings_keys"]


def aristas():
    n = collections.Counter()
    # núcleo: `crate::modulo`
    base = os.path.join(APP, "crates", "pos-core", "src")
    for p in archivos(base, (".rs",)):
        rel = os.path.relpath(p, base)[:-3].split(os.sep)
        if rel[-1] in ("tests", "mod") and len(rel) > 1:
            rel = rel[:-1]
        origen = rel[0]
        if origen not in CORE or es_prueba(p):
            continue
        for destino in re.findall(r"crate::(\w+)", produccion(leer(p))):
            if destino in CORE and destino != origen:
                n[(origen, destino)] += 1
    # shell: módulos propios y hacia el núcleo
    shell = os.path.join(APP, "src-tauri", "src")
    mapa = {"commands": "commands", "server.rs": "server", "link.rs": "link", "peers.rs": "link", "security.rs": "security",
            "state.rs": "state"}
    for p in archivos(shell, (".rs",)):
        rel = os.path.relpath(p, shell)
        origen = mapa.get(rel.split(os.sep)[0]) or ("sync" if rel.startswith("sync") else None)
        if not origen or es_prueba(rel):
            continue
        t = produccion(leer(p))
        for destino in ("state", "server", "link", "security", "sync"):
            c = len(re.findall(r"crate::" + destino + r"\b|use crate::\{[^}]*\b" + destino + r"\b", t)) + t.count("super::" + destino)
            if c and destino != origen:
                n[(origen, destino)] += c
        if origen == "commands":
            n[("commands", "state")] += t.count("AppState") // 5
        for nombre, dest in (("ops::", "ops"), ("queries::", "queries"), ("dto::", "dto")):
            c = t.count(nombre)
            if c:
                n[(origen, dest)] += c
        c = len(re.findall(r"\bstore\b", t))
        if c:
            n[(origen, "store")] += c
    # interfaz: imports relativos
    src = os.path.join(APP, "src")
    for p in archivos(src, (".ts", ".tsx")):
        if ".test." in p:
            continue
        rel = os.path.relpath(p, src).split(os.sep)
        origen = "features" if rel[0] == "features" else rel[0] if rel[0] in ("components", "api", "hooks", "lib") else None
        if rel[0] == "api" or rel[0] == "api.ts":
            origen = "api"
        origen = {"hooks": "lib"}.get(origen, origen)
        if rel[0] == "api.ts":
            origen = "api"
        if not origen:
            continue
        for imp in re.findall(r"from\s+['\"](\.{1,2}/[^'\"]+)['\"]", leer(p)):
            dest = os.path.normpath(os.path.join(os.path.dirname(p), imp))
            partes = os.path.relpath(dest, src).split(os.sep)
            d = {"features": "features", "components": "components", "lib": "lib", "hooks": "lib", "bindings": "bindings",
                 "api": "api", "api.ts": "api"}.get(partes[0])
            if d and d != origen:
                n[(origen, d)] += 1
    # puente interfaz → shell
    n[("api", "commands")] += 1
    # importador → núcleo
    imp = os.path.join(APP, "crates", "pos-import", "src")
    for p in archivos(imp, (".rs",)):
        t = produccion(leer(p))
        if "pos_core::store" in t or "Store" in t:
            n[("import", "store")] += t.count("Store")
        if "pos_core::ops" in t:
            n[("import", "ops")] += t.count("pos_core::ops")
    return n


SHELL = ["commands", "state", "server", "sync", "link", "security"]


def es_malo(origen, destino, aristas_):
    mismo_grupo = (origen in CORE and destino in CORE) or (origen in SHELL and destino in SHELL)
    if mismo_grupo and (destino, origen) in aristas_:
        return True  # dos módulos que se necesitan entre sí
    return (origen, destino) == ("components", "api")  # un componente no habla con el backend


NW, NH = 230, 74
COLOR = {"ui": "#2f9e5b", "shell": "#d97706", "core": "#2563eb", "otro": "#7c3aed"}
FONDO = {"ui": "#e9f8ef", "shell": "#fff4e5", "core": "#e8f0ff", "otro": "#f3e8ff"}


def svg(ar):
    centro = lambda i: (NODOS[i][1] + NW / 2, NODOS[i][2] + NH / 2)

    def borde(a, b):
        ax, ay = centro(a)
        bx, by = centro(b)
        dx, dy = bx - ax, by - ay
        if abs(dx) > abs(dy):
            s = NW / 2 if dx > 0 else -NW / 2
            return ax + s, ay, bx - s, by
        s = NH / 2 if dy > 0 else -NH / 2
        return ax, ay + s, bx, by - s

    o = ['<svg viewBox="0 0 1330 760" class="mapa" xmlns="http://www.w3.org/2000/svg">',
         '<defs><marker id="ok" markerWidth="9" markerHeight="9" refX="8" refY="4" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#94a3b8"/></marker>'
         '<marker id="mal" markerWidth="9" markerHeight="9" refX="8" refY="4" orient="auto"><path d="M0,0 L8,4 L0,8 z" fill="#dc2626"/></marker></defs>']
    for g, x, y, w, h, t in (("ui", 20, 60, 300, 560, "Interfaz (React)"), ("shell", 360, 60, 300, 710, "Shell (Tauri)"),
                              ("core", 720, 60, 290, 560, "Núcleo (pos-core)"), ("core", 1050, 60, 265, 560, "Reglas base"),
                              ("otro", 1050, 620, 265, 110, "Apoyo")):
        o.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="14" fill="{FONDO[g]}" stroke="{COLOR[g]}" stroke-dasharray="4 4" opacity=".7"/>')
        o.append(f'<text x="{x+12}" y="{y+22}" font-size="13" font-weight="700" fill="{COLOR[g]}">{t}</text>')
    for (a, b), c in sorted(ar.items()):
        if a not in NODOS or b not in NODOS or c <= 0:
            continue
        malo = es_malo(a, b, ar)
        x1, y1, x2, y2 = borde(a, b)
        col = "#dc2626" if malo else "#94a3b8"
        grosor = 2.6 if malo else 1 + min(c, 40) / 25
        o.append(f'<line x1="{x1:.0f}" y1="{y1:.0f}" x2="{x2:.0f}" y2="{y2:.0f}" stroke="{col}" stroke-width="{grosor:.1f}" marker-end="url(#{"mal" if malo else "ok"})" opacity=".9"/>')
        if malo:
            o.append(f'<text x="{(x1+x2)/2:.0f}" y="{(y1+y2)/2-4:.0f}" font-size="11" text-anchor="middle" fill="#dc2626" font-weight="700">{c}</text>')
    for i, (et, x, y, g, det) in NODOS.items():
        o.append(f'<rect x="{x}" y="{y}" width="{NW}" height="{NH}" rx="10" fill="#fff" stroke="{COLOR[g]}" stroke-width="2"/>')
        o.append(f'<text x="{x+12}" y="{y+30}" font-size="15" font-weight="700" fill="#1d2330">{html.escape(et)}</text>')
        o.append(f'<text x="{x+12}" y="{y+52}" font-size="12" fill="#5b6476">{html.escape(det)}</text>')
    o.append("</svg>")
    return "\n".join(o)


# ── Avance por fase ──────────────────────────────────────────────────────────────────────────


def avance():
    plan = leer(os.path.join(RAIZ, "docs", "PLAN_MIGRACION.md"))
    ids = set(re.findall(r"^#### (T\d+\.\d+[a-z]?)\b", plan, re.M)) | set(re.findall(r"^\| (T\d+\.\d+[a-z]?) \|", plan, re.M))
    ids.discard("T5.1")  # cancelada
    bit = leer(os.path.join(RAIZ, "docs", "BITACORA.md"))
    hechas = set(re.findall(r"· (T\d+\.\d+[a-z]?) · hecho", bit)) - PARCIALES
    ids |= set(re.findall(r"· (T\d+\.\d+[a-z]?) · hecho", bit))  # tareas que solo existen en la bitácora
    fases = collections.OrderedDict()
    for t in sorted(ids, key=lambda s: (int(s[1:].split(".")[0]), int(re.sub(r"\D", "", s.split(".")[1])), s)):
        f = int(t[1:].split(".")[0])
        d = fases.setdefault(f, [0, 0])
        d[1] += 1
        d[0] += t in hechas
    return fases, len(hechas & ids), len(ids)


NOMBRE_FASE = {0: "Preparación", 1: "Núcleo sólido", 2: "Dominio de Zyra", 3: "Pantallas", 4: "Plataformas", 5: "Migración Eleventa",
               6: "Piloto en tienda", 7: "v1.1", 8: "Comercial"}

# ── HTML ─────────────────────────────────────────────────────────────────────────────────────


def esc(x):
    return html.escape(str(x))


def seccion_negocio(fases, hechas, total):
    out = ['<section id="negocio" class="panel">',
           "<h2>Cómo funciona el negocio</h2>",
           '<p class="mute">Qué hace el sistema, quién lo usa y qué ya está hecho. Sin términos técnicos.</p>',
           '<div class="grid4">']
    for t, d in (("Dueño", "Reportes y utilidades, precios, usuarios y cierres de caja. Confirma con PIN o huella lo delicado."),
                 ("Cajero", "Cobra con varios métodos de pago, devuelve y abre o cierra caja. Solo ve lo que su rol permite."),
                 ("Encargado de piso", "Recibe mercancía, ajusta inventario y da de alta productos desde el teléfono."),
                 ("Clientes", "Compran a fiado, abonan, apartan y encargan productos.")):
        out.append(f'<div class="card"><b>{t}</b><p>{d}</p></div>')
    out.append("</div>")
    out.append('<div class="grid4" style="margin-top:12px">')
    for t, d in (("PC del mostrador", "Windows 10, i5-2400, 8 GB, pantalla 1366×768. Guarda la base de datos."),
                 ("Teléfonos A35 y A55", "Inventario, alta de productos y consultas; funcionan fuera de la tienda."),
                 ("Impresora térmica", "Tickets de 58 o 80 mm y etiquetas con código de barras."),
                 ("Lector de código", "Entra como teclado USB.")):
        out.append(f'<div class="card"><b>{t}</b><p>{d}</p></div>')
    out.append("</div>")
    out.append('<div class="nota"><b>Sin internet ni nube.</b> Los equipos se hablan por la red local con cifrado y emparejamiento por QR. '
               "Cada venta queda en un registro que no se borra; si algo se cancela o se devuelve, se guarda otro hecho que lo compensa.</div>")
    for grupo, mods in NEGOCIO.items():
        out.append(f'<h3>{esc(grupo)}</h3><div class="grid3">')
        for n, d, e in mods:
            etiqueta = {"hecho": "Hecho", "parcial": "Parcial", "pendiente": "Pendiente"}[e]
            out.append(f'<div class="mod"><b>{esc(n)}</b><small>{esc(d)}</small><span class="tag {e}">{etiqueta}</span></div>')
        out.append("</div>")
    out.append("<h3>Cómo fluye una venta</h3><div class='flujo'>")
    pasos = [("Cajero escanea", "código de barras"), ("Cobra", "efectivo, tarjeta o fiado"), ("Se guarda el hecho", "un evento que no se borra"),
             ("Se actualizan", "existencias, caja y saldo del cliente"), ("Aparece en reportes", "utilidad con costo congelado")]
    out.append("<span class='flecha'>→</span>".join(f"<div class='paso'>{a}<small>{b}</small></div>" for a, b in pasos))
    out.append("</div>")
    out.append(f"<h3>Avance por fase <span class='mute'>({hechas} de {total} tareas)</span></h3><div class='card'>")
    for f, (h, t) in fases.items():
        pct = round(100 * h / t) if t else 0
        out.append(f'<div class="fase"><b>F{f} {esc(NOMBRE_FASE.get(f, ""))}</b><div class="barra"><i style="width:{pct}%"></i></div><span>{h} de {t}</span></div>')
    out.append("</div></section>")
    return "\n".join(out)


def seccion_codigo(m, ar):
    out = ['<section id="codigo" class="panel" hidden>', "<h2>Mapa del código</h2>",
           '<p class="mute">Quién depende de quién. Cada flecha sale de un <code>use</code> o <code>import</code> real, recalculado al generar este archivo. '
           "Rojo: dependencia que rompe el diseño (dos módulos que se necesitan entre sí, o un componente que llama al backend).</p>"]
    out.append(svg(ar))
    malos = [(a, b, c) for (a, b), c in ar.items() if a in NODOS and b in NODOS and es_malo(a, b, ar)]
    out.append("<h3>Dependencias que rompen el diseño</h3>")
    if malos:
        out.append("<ul>" + "".join(f"<li><code>{a}</code> → <code>{b}</code> ({c} usos)</li>" for a, b, c in sorted(malos)) + "</ul>")
    else:
        out.append('<div class="nota ok">Ninguna. No hay ciclos entre módulos ni componentes que llamen al backend.</div>')
    out.append("<h3>Capas y reglas</h3><table><tr><th>Capa</th><th>Qué hace</th><th>Regla</th></tr>"
               "<tr><td><code>ops</code></td><td>Valida y emite eventos</td><td>Nunca lee para mostrar</td></tr>"
               "<tr><td><code>queries</code></td><td>Lee las tablas derivadas</td><td>Nunca escribe</td></tr>"
               "<tr><td><code>projections</code></td><td>Aplica un evento a su tabla</td><td>El orden de llegada no importa</td></tr>"
               "<tr><td><code>commands/</code></td><td>Recibe de la UI, llama al núcleo</td><td>Sin reglas de negocio; exige sesión</td></tr>"
               "<tr><td>UI</td><td>Muestra datos</td><td>No calcula dinero que se guarda</td></tr></table>")
    out.append("</section>")
    return "\n".join(out)


def seccion_estado(m):
    k = lambda n: f"{n:,}".replace(",", " ")
    prod = m["total"] - m["pruebas"]
    out = ['<section id="estado" class="panel" hidden>', "<h2>Estado del código y de la auditoría</h2>",
           '<div class="kpis">',
           f'<div class="kpi"><b>{k(m["total"])}</b><span>líneas de código funcional</span></div>',
           f'<div class="kpi"><b>{k(prod)}</b><span>de producción</span></div>',
           f'<div class="kpi"><b>{k(m["pruebas"])}</b><span>de pruebas</span></div>',
           f'<div class="kpi"><b>{m["comandos"]}</b><span>comandos Tauri</span></div>',
           f'<div class="kpi {"mal" if m["unwrap"] else ""}"><b>{m["unwrap"]}</b><span>unwrap/expect en producción</span></div>',
           f'<div class="kpi {"mal" if m["any"] else ""}"><b>{m["any"]}</b><span>any en TypeScript</span></div>',
           f'<div class="kpi {"mal" if m["largos"] else ""}"><b>{len(m["largos"])}</b><span>archivos &gt; 400 líneas</span></div>',
           f'<div class="kpi {"mal" if m["funciones_largas"] else ""}"><b>{len(m["funciones_largas"])}</b><span>funciones Rust &gt; 60 líneas</span></div>',
           "</div>",
           '<p class="mute">Funcional = sin líneas vacías ni comentarios. Los límites de 400 y 60 líneas vienen de <code>AGENTS.md</code>.</p>']
    out.append("<h3>Dónde está el código</h3><table><tr><th>Carpeta</th><th class='n'>Líneas funcionales</th></tr>")
    for a, n in sorted(m["areas"].items(), key=lambda kv: -kv[1]):
        out.append(f"<tr><td><code>{esc(a)}</code></td><td class='n'>{k(n)}</td></tr>")
    out.append("</table>")
    out.append("<h3>Hallazgos de la auditoría</h3><table><tr><th>Estado</th><th>Hallazgo</th><th>Detalle</th></tr>")
    for e, h, d in AUDITORIA:
        out.append(f'<tr><td><span class="tag {e}">{e.capitalize()}</span></td><td>{esc(h)}</td><td>{esc(d)}</td></tr>')
    out.append("</table>")
    out.append("<h3>Archivos de más de 400 líneas</h3>")
    out.append("<table><tr><th>Archivo</th><th class='n'>Líneas</th></tr>" +
               "".join(f"<tr><td><code>{esc(p)}</code></td><td class='n'>{n}</td></tr>" for n, p in m["largos"]) + "</table>")
    out.append("<h3>Funciones de más de 60 líneas (las 15 mayores)</h3>")
    out.append("<table><tr><th>Función</th><th>Archivo</th><th class='n'>Líneas</th></tr>" +
               "".join(f"<tr><td><code>{esc(f)}</code></td><td><code>{esc(p)}</code></td><td class='n'>{n}</td></tr>"
                       for n, p, f in m["funciones_largas"][:15]) + "</table></section>")
    return "\n".join(out)


CSS = """
:root{--ink:#1d2330;--mute:#5b6476;--line:#d9dee8;--bg:#f6f7fa;--card:#fff;--ok:#1f7a45;--okbg:#e7f7ec;--warn:#8a4b00;--warnbg:#fff4e5;--bad:#9b1c1c;--badbg:#fdecec}
*{box-sizing:border-box}body{margin:0;font:15px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif;color:var(--ink);background:var(--bg)}
header{background:#fff;border-bottom:1px solid var(--line);position:sticky;top:0;z-index:5}
.top{max-width:1340px;margin:0 auto;padding:14px 20px 0}h1{font-size:22px;margin:0}.sub{color:var(--mute);margin:2px 0 10px;font-size:13px}
nav{display:flex;gap:4px}nav button{border:0;background:none;padding:10px 16px;font:inherit;font-weight:600;color:var(--mute);cursor:pointer;border-bottom:3px solid transparent}
nav button.on{color:var(--ink);border-bottom-color:#2563eb}
main{max-width:1340px;margin:0 auto;padding:22px 20px 60px}h2{font-size:20px;margin:0 0 4px}h3{font-size:16px;margin:26px 0 10px}
.mute{color:var(--mute)}.card{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:14px}.card p{margin:4px 0 0;color:var(--mute);font-size:13px}
.grid4{display:grid;grid-template-columns:repeat(auto-fit,minmax(230px,1fr));gap:12px;margin-top:14px}
.grid3{display:grid;grid-template-columns:repeat(auto-fill,minmax(250px,1fr));gap:10px}
.mod{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:11px 12px;display:flex;flex-direction:column;gap:4px}.mod small{color:var(--mute);font-size:12px}
.tag{display:inline-block;font-size:11px;font-weight:700;padding:2px 9px;border-radius:999px;align-self:flex-start}
.hecho,.corregido{background:var(--okbg);color:var(--ok)}.pendiente{background:var(--warnbg);color:var(--warn)}.parcial{background:var(--badbg);color:var(--bad)}
.nota{background:#e8f0ff;border:1px solid #bcd0ff;border-radius:12px;padding:12px 14px;margin-top:14px;font-size:14px}.nota.ok{background:var(--okbg);border-color:#b8e3c6}
.flujo{display:flex;flex-wrap:wrap;align-items:center;gap:8px;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:14px}
.paso{background:#eef1f6;border-radius:10px;padding:10px 12px;min-width:150px}.paso small{display:block;color:var(--mute);font-size:12px}.flecha{color:var(--mute);font-size:20px}
.fase{display:grid;grid-template-columns:230px 1fr 90px;gap:10px;align-items:center;padding:7px 0;border-bottom:1px solid var(--line)}.fase:last-child{border:0}
.barra{height:14px;background:#eef1f6;border-radius:999px;overflow:hidden}.barra i{display:block;height:100%;background:var(--ok)}
.kpis{display:grid;grid-template-columns:repeat(auto-fit,minmax(170px,1fr));gap:12px;margin-top:14px}.kpi{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:14px}
.kpi b{display:block;font-size:24px}.kpi span{color:var(--mute);font-size:13px}.kpi.mal b{color:var(--bad)}
table{width:100%;border-collapse:collapse;background:var(--card);border:1px solid var(--line);border-radius:10px;overflow:hidden;font-size:14px}
th,td{text-align:left;padding:8px 12px;border-bottom:1px solid var(--line);vertical-align:top}th{background:#eef1f6;color:var(--mute);font-size:13px}td.n,th.n{text-align:right;font-variant-numeric:tabular-nums}
tr:last-child td{border:0}code{background:#eef1f6;padding:1px 5px;border-radius:4px;font-size:13px}
.mapa{width:100%;height:auto;background:#fff;border:1px solid var(--line);border-radius:12px;margin-top:12px}
"""

JS = """
const tabs=document.querySelectorAll('nav button');
function ir(id){document.querySelectorAll('.panel').forEach(p=>p.hidden=p.id!==id);tabs.forEach(b=>b.classList.toggle('on',b.dataset.id===id));history.replaceState(null,'','#'+id);}
tabs.forEach(b=>b.onclick=()=>ir(b.dataset.id));
ir(['negocio','codigo','estado'].includes(location.hash.slice(1))?location.hash.slice(1):'negocio');
"""


def main():
    m = metricas()
    ar = aristas()
    fases, hechas, total = avance()
    pagina = f"""<!DOCTYPE html>
<html lang="es"><head><meta charset="utf-8"><title>Arquitectura · Zyra POS</title><style>{CSS}</style></head><body>
<header><div class="top"><h1>Arquitectura de Zyra POS</h1>
<p class="sub">Generado el {date.today().isoformat()} por <code>scripts/arquitectura.py</code> · se recalcula del código y de la bitácora</p>
<nav><button data-id="negocio">Negocio</button><button data-id="codigo">Mapa del código</button><button data-id="estado">Estado y auditoría</button></nav></div></header>
<main>
{seccion_negocio(fases, hechas, total)}
{seccion_codigo(m, ar)}
{seccion_estado(m)}
</main><script>{JS}</script></body></html>"""
    os.makedirs(os.path.dirname(SALIDA), exist_ok=True)
    open(SALIDA, "w", encoding="utf8").write(pagina)
    print(f"Escrito {os.path.relpath(SALIDA, RAIZ)}  ({m['total']} líneas, {hechas}/{total} tareas, "
          f"{len(m['largos'])} archivos largos, {len(m['funciones_largas'])} funciones largas)")
    if "--abrir" in sys.argv:
        subprocess.run(["open", SALIDA], check=False)


if __name__ == "__main__":
    main()
