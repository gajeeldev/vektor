# Vektor

Visor de imágenes y video, anotación rápida y capturas de pantalla para Windows. Un solo ejecutable, hecho en Rust con [Rune](https://github.com/anomalyco/rune).

## Instalar

Descarga `VektorSetup-x.y.z.exe` de la [última versión](https://github.com/gajeeldev/vektor/releases/latest) y ábrelo. Se instala para tu usuario, sin permisos de administrador, y puedes marcar que arranque con Windows para tener siempre los atajos de captura. Necesita Windows 10 (1809) o posterior de 64 bits.

El instalador no lleva firma digital, así que Windows puede mostrar «Windows protegió su PC». Pulsa **Más información** y **Ejecutar de todas formas**.

Se desinstala desde **Configuración > Aplicaciones > Aplicaciones instaladas**. Para abrir tus imágenes con Vektor de forma predeterminada, elígelo en **Configuración > Aplicaciones > Aplicaciones predeterminadas**.

### Actualizaciones

Vektor busca una versión nueva al abrirse y cada seis horas, la descarga de GitHub y comprueba su suma SHA-256. Con la ventana abierta pregunta antes de instalar, y con **Más tarde** lo hace al cerrarla. En la bandeja se instala sola y vuelve a la bandeja. Para buscarla al momento, abre **Configuración** (`Ctrl+,`, o clic derecho en su icono), donde también se ve la versión instalada.

Solo se actualizan las copias puestas por el instalador, desde la 0.2.0. La suma detecta descargas dañadas, no sustituye a una firma digital.

## Compilar

Necesitas Rust (MSVC, x64) y Visual Studio Build Tools con las bibliotecas de C++ y el SDK de Windows. En PowerShell 7, desde esta carpeta:

```powershell
./cargo.ps1 build --release
```

El resultado queda en `target\release\vektor.exe`. La primera vez descarga y compila Rune, y tarda varios minutos.

`cargo.ps1` localiza las bibliotecas de Windows y llama a `cargo`. Se usa el enlazador incluido en Rust, así que no hace falta el `link.exe` de Visual Studio.

## Ejecutar

```powershell
./target/release/vektor.exe
./target/release/vektor.exe "C:\ruta\foto.png"
./target/release/vektor.exe --capture select
```

`--capture` admite `select` (el selector), `window` y `full`. También puedes arrastrar un archivo a la ventana.

Solo hay un Vektor a la vez: si ya está abierto, el archivo o la captura se abren en él. Al cerrar la ventana sigue en la bandeja, junto al reloj, para atender los atajos de captura. Para cerrarlo del todo, clic derecho en ese icono y **Salir**.

## Capturar

`Ctrl+Impr Pant` congela la pantalla y resalta lo que hay bajo el ratón: la ventana o, sobre el escritorio, la pantalla entera.

- **Clic** captura lo resaltado.
- **Arrastrar** captura la zona que traces.

Los botones de arriba, o las teclas `1`, `2` y `3`, lo limitan a pantallas, ventanas o zonas. Con una sola pantalla, **Pantalla** captura al momento. Pulsar otra vez el mismo botón vuelve al modo automático.

`Esc` o clic derecho cancelan. Al capturar suena un obturador, al volumen del sistema. La captura aparece en miniatura en la esquina inferior derecha:

- **Copiar** la lleva al portapapeles y cierra la miniatura.
- **Editar** la abre con la flecha lista para anotar.
- **Clic en la imagen** la abre en el visor.
- **×** la descarta.

La miniatura se queda hasta que elijas algo. Una captura nueva sustituye a la anterior, que se pierde si no la habías copiado o abierto, salvo que actives **Guardar automáticamente**.

Al guardarla, Vektor propone un nombre con la fecha y la hora, y de qué es:

| Captura | Ejemplo |
| --- | --- |
| Ventana | `2026-12-30 10-15-42 Paint` |
| Carpeta del Explorador | `2026-12-30 10-15-42 Fotos` |
| Zona | `2026-12-30 10-15-42 zorro-azul`, con dos palabras al azar |
| Pantalla | `2026-12-30 10-15-42 Pantalla` |

## Configuración

Se abre con `Ctrl+,`, desde la barra o desde la bandeja. Lo elegido se conserva al actualizar.

- **Iniciar con Windows:** Vektor arranca en la bandeja.
- **Guardar automáticamente:** cada captura se guarda en PNG en una carpeta, de serie `Imágenes\Vektor`. Está desactivado de serie.
- **Sonido al capturar.**
- **Versión** y búsqueda de actualizaciones.

## Probar

```powershell
./cargo.ps1 test
```

Las que usan la pantalla real o suenan se piden aparte: `./cargo.ps1 test '--' --ignored --test-threads=1`. Las comillas de `'--'` hacen falta en PowerShell.

Las pruebas de video reproducen los archivos de `tests/media` y son sensibles al tiempo: pueden fallar si el equipo está muy cargado.

## Atajos

| Tecla | Acción |
| --- | --- |
| `Ctrl+O` | Abrir |
| `←` / `→`, `RePág` / `AvPág` | Archivo anterior / siguiente |
| Rueda, `Ctrl++`, `Ctrl+-` | Zoom |
| `Ctrl+0` / `Ctrl+1` | Ajustar / tamaño real |
| Arrastrar, o botón central con cualquier herramienta | Mover la imagen |
| `F`, `F11` o doble clic | Pantalla completa |
| `V` `C` `T` `R` `E` `A` `L` | Mover, recortar, texto, rectángulo, elipse, flecha, línea |
| `Mayús` al dibujar | Cuadrado, círculo o línea cada 45° |
| `Intro` / `Esc` | Aplicar recorte o texto / cancelar |
| `Ctrl+Z` / `Ctrl+Y` | Deshacer / rehacer |
| `Ctrl+C` | Copiar la imagen con sus anotaciones |
| `Ctrl+S` / `Ctrl+Mayús+S` | Guardar / guardar como |
| `Ctrl+,` | Configuración |

En un video:

| Tecla | Acción |
| --- | --- |
| `Espacio` o clic | Reproducir o pausar |
| `←` / `→` | Retroceder / avanzar 5 s |
| `Mayús+←` / `Mayús+→`, `RePág` / `AvPág` | Archivo anterior / siguiente |
| `↑` / `↓`, `M` | Volumen, silenciar |

Con Vektor abierto o en la bandeja, estos funcionan desde cualquier aplicación. Son los que ShareX trae de serie, así que ShareX tiene que estar cerrado **antes** de abrir Vektor:

| Tecla | Acción |
| --- | --- |
| `Ctrl+Impr Pant` | Elegir pantalla, ventana o zona |
| `Alt+Impr Pant` | Capturar la ventana activa |
| `Impr Pant` | Capturar todas las pantallas |

## Publicar una versión

1. Cambia `version` en `Cargo.toml`, ejecuta `./cargo.ps1 check` para actualizar `Cargo.lock` y añade la versión a `CHANGELOG.md`.
2. Confirma los cambios y sube la etiqueta: `git tag vX.Y.Z` y `git push origin main vX.Y.Z`.

GitHub Actions compila, prueba el instalador y la actualización, y publica la versión. Los Vektor instalados la recibirán solos. Para firmarla con Azure Artifact Signing, define en el repositorio las variables `SIGNING_ENDPOINT`, `SIGNING_ACCOUNT` y `SIGNING_PROFILE` y los secretos `AZURE_TENANT_ID`, `AZURE_CLIENT_ID` y `AZURE_CLIENT_SECRET`. Este paso aún no se ha probado.

## Límites

- **Imágenes grandes:** por encima de 8192 píxeles de lado se abren reducidas. En ese caso `Ctrl+S` pide otro nombre, para no sustituir el original.
- **GIF:** se muestra el primer fotograma. Al guardar hay que elegir PNG, JPG, WebP o BMP.
- **Video:** usa los códecs de Windows. Un MKV o WebM con un códec que Windows no tenga instalado no se reproduce.
- **MP4 fragmentado:** en los que graban algunos navegadores puede faltar el último trozo. Los MP4 normales se reproducen completos.
- **Metadatos:** al guardar se pierden los datos EXIF.

## Estructura

| Carpeta | Contenido |
| --- | --- |
| `src/core` | Imagen, formatos, carpeta e historial |
| `src/viewer` | Zoom y desplazamiento |
| `src/annotate` | Herramientas y dibujo |
| `src/capture` | Captura, selector y vista previa con Win32 |
| `src/video` | Reproductor |
| `src/prefs` | Preferencias, en el registro de Windows |
| `src/update` | Búsqueda, descarga e instalación de versiones nuevas |
| `src/ui` | Vista e iconos |
| `assets` | Icono y sonido, con los scripts que los generan (`icon.py` y `sound.py`) |
| `installer` | Instalador (Inno Setup) y su prueba |
| `src/app.rs` | Estado, acciones y atajos |

Las bibliotecas incluidas y sus licencias están en [LICENCIAS-TERCEROS.txt](LICENCIAS-TERCEROS.txt).
