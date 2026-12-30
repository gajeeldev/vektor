# Vektor: informe de Fase 0

> **Decisión posterior:** Blood está demasiado verde en Windows, así que Vektor se hace en **Rust con Rune**. El resto de este informe describe la opción descartada. Rune dibuja con Direct3D 12 y reproduce video con Media Foundation, por lo que no hacen falta `libmpv` ni `ffmpeg`. La captura usa Win32 desde Rust.

Fecha: 2026-12-29. Análisis hecho leyendo el código de BloodUI (`abb49de`) y de Blood (`c816a99`).
**Nada se ha compilado todavía**: esta máquina no tiene Blood ni Clang.

## Conclusión

Es viable en Windows 11, con riesgo medio. BloodUI solo anuncia macOS y Linux, pero dibuja a través
de `pkg/ui` de Blood, que sí tiene un host nativo de Windows (Win32, Direct3D 12, DirectWrite).
Blood califica su soporte de Windows como experimental.

## Entorno

| Pieza | Estado |
|---|---|
| Blood | No instalado. Hay binario oficial de Windows x64 |
| BloodUI / `blood-ui` | Sin checkout local ni CLI |
| Visual Studio Build Tools 18 (MSVC 14.52) y Windows SDK 10.0.26100 | Instalados |
| Clang >= 16 y `lld-link` | **Faltan**. Blood los exige en Windows |
| ffmpeg / libmpv | No encontrados en `PATH` |

Versión recomendada: **Blood 0.0.25**, la que fija el `package.lock` de BloodUI. La última es la 0.0.26.

## Módulos de BloodUI en Windows (por lectura del código)

| Módulo | Previsión | Detalle |
|---|---|---|
| `scene.blood` | Sin código de plataforma | Rectángulos, sprites, texto y triángulos |
| `text_editing.blood` | Sin código de plataforma | |
| `keymap.blood` | Sin código de plataforma | |
| `assets.blood` | Sin código de plataforma | PNG, JPG, WebP, GIF (primer cuadro) y BMP. Máximo 67 Mpx |
| `native_host.blood` | Debería compilar | Depende del host Win32 de `pkg/ui` |
| `os_integration.blood` | Parcial | `NativePlatform` solo tiene `MacOS` y `Linux`: los diálogos usan `osascript`/`zenity` |
| `crates/gpui-compat` | No sirve | `build.rs` aborta fuera de Linux y macOS. Vektor no lo necesita |

## Huecos y solución

| Necesidad | Hueco | Solución |
|---|---|---|
| Soltar archivos | El host Win32 no registra *drop* y BloodUI nunca emite `ExternalDrop` | *Bridge* C: `WM_DROPFILES` sobre la ventana |
| Abrir / guardar | BloodUI no cubre Windows | `ui.desktop` de Blood, que ya lo implementa en Win32 |
| Copiar imagen | BloodUI solo copia texto | `ui.desktop.clipboard_write_png` |
| Flechas, líneas, elipses | No hay primitivas directas | Triángulos con `Path`; elipse con esquinas redondeadas |
| Guardar anotaciones | Lo dibujado en la GPU no está en la imagen | Rasterizar sobre la imagen original; el texto, con DirectWrite/GDI en el *bridge* |
| Pantalla completa | BloodUI no la expone | `ui.WindowHost.toggle_fullscreen` |

## Estrategia

- **Captura:** *bridge* C/Win32 pequeño. GDI `BitBlt` para pantalla completa y región;
  `DwmGetWindowAttribute` para los límites de la ventana activa. La región se elige sobre la captura ya hecha.
- **Video:** `libmpv` cargado en tiempo de ejecución, con render por software a RGBA y subida a una
  textura. Da audio, *seek* y volumen ya resueltos. Con `ffmpeg` por CLI habría que construir el audio
  y la sincronización. Riesgo: el coste de copiar cada cuadro en 4K; se mide antes de seguir.
  Sin la DLL, Vektor funciona igual pero sin video.

## Riesgos

1. Que BloodUI no compile en Windows tal cual. Es lo primero que hay que probar.
2. Blood 0.x cambia rápido: se fijan versiones.
3. `ui`: una app abierta desde el Explorador puede dejar una consola vacía (anomalyco/blood, issue 4796).
4. `ui`: Imprimir Pantalla no se puede asignar con `View.key` (issue 6454). Haría falta `RegisterHotKey`.

## Orden propuesto

1. Instalar Blood 0.0.25 y LLVM; ejecutar `blood check` y `blood test` en BloodUI.
2. Ventana mínima con una imagen. **Punto de decisión**: si falla, usar `pkg/ui` directamente.
3. Visor, anotación, captura y video, compilando en cada paso.
