# VoltTube

**Cliente de vídeo nativo para escritorio, escrito en Rust.**

VoltTube es el proyecto experimental de escritorio de este fork de NewPipe. Vive en la rama `rust-desktop`, dentro de `desktop-rs/`. No es el cliente Android recompilado para PC, no es una versión oficial de NewPipe y no está mantenido por el equipo upstream.

## Qué hay en este repositorio

| Rama o ruta | Contenido |
|---|---|
| `dev` | La aplicación Android derivada de NewPipe. La documentación de esa aplicación está en [`doc/README.md`](doc/README.md). |
| `rust-desktop` → `desktop-rs/` | **VoltTube:** un cliente de escritorio independiente, implementado en Rust. Usa esta rama para compilarlo. |

VoltTube reutiliza parte del formato de base de datos Room de NewPipe para importar y exportar bibliotecas. Esa compatibilidad de datos no significa que comparta la implementación Android ni que todas las funciones móviles existan en el escritorio.

## Qué es VoltTube

Es una aplicación compilada para el sistema operativo, no una web dentro de un wrapper. Su workspace Rust separa la interfaz, la extracción de contenido, la biblioteca local y la reproducción:

- **UI — `np-ui`:** egui/eframe con Glow (OpenGL).
- **Extractor — `np-extractor`:** solicitudes HTTP con Rustls, extracción de datos de YouTube e integración con instancias Invidious. Un script JavaScript local adapta ciertas respuestas mediante QuickJS.
- **Reproductor — `np-player`:** integración opcional con libmpv API 2, cargada dinámicamente.
- **Biblioteca — `np-db`:** SQLite local y operaciones de respaldo compatibles con determinadas versiones de Room.
- **Modelos y ajustes — `np-core`:** estructuras compartidas, perfiles y rutas de datos.
- **CLI — `np-cli`:** consultas, reproducción opcional y gestión de respaldos desde terminal.

El código incluye búsqueda y navegación, canales, suscripciones y listas locales, historial, progreso de reproducción, comentarios y listas remotas cuando el proveedor los admite, además de controles de vídeo, pistas y subtítulos. La disponibilidad depende de la fuente, el formato recibido y la compilación.

## Estado actual y límites

VoltTube es **experimental**, no una versión estable. Hay una aplicación de escritorio y una CLI implementadas, además de pruebas y automatización de compilación. Eso no demuestra que todas las funciones sean fiables en cualquier equipo.

- **Linux x86_64:** destino de compilación para X11 o XWayland. No hay backend de vídeo Wayland puro.
- **Windows x64:** destino de compilación MSVC y empaquetado portable mediante PowerShell.
- **macOS y Android:** no son destinos de `desktop-rs`.
- **Aceleración por hardware:** depende de libmpv, la GPU, el controlador y el flujo. Debe comprobarse durante la reproducción; no se presume.
- **Publicación:** todavía no hay una release estable publicada. Los artefactos de CI son paquetes de desarrollo.

No se promete consumo nulo, 1 MiB de RAM ni compatibilidad universal. Los perfiles Nano, Potato y Normal ajustan límites de componentes concretos; no son topes de memoria total del proceso. Consulta [Presupuestos y benchmarks](desktop-rs/docs/BUDGETS.md) para ver las mediciones y sus condiciones.

## Obtener el código

Clona la rama de escritorio explícitamente:

```bash
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe/desktop-rs
```

## Compilar

### Linux x86_64 — Arch Linux

Se necesita Rust estable, CMake, X11/XWayland, bibliotecas GL y libmpv:

```bash
sudo pacman -S --needed base-devel git rust cmake mpv libxkbcommon libglvnd libx11 libxext libxcursor libxi libxrandr
bash packaging/linux/build.sh
./target/package/np-ui
```

Para generar el paquete con datos almacenados junto a los ejecutables:

```bash
NP_PORTABLE=1 bash packaging/linux/build.sh
./target/package/np-ui
```

En Wayland, VoltTube necesita XWayland y una variable `DISPLAY` válida. Para crear el paquete de Arch desde `desktop-rs/`:

```bash
cd packaging/linux
makepkg -si
```

### Windows x64

Usa Developer PowerShell x64 con Rust MSVC, Visual Studio Build Tools (C++ y Windows SDK), CMake y una distribución x64 de libmpv con sus dependencias:

```powershell
.\packaging\windows\package.ps1 -MpvDll "C:\mpv\libmpv-2.dll" -Portable
.\target\package\np-ui.exe
```

El paquete incluye libmpv y los archivos requeridos por el proyecto. El origen y las dependencias de esa DLL importan; sigue la [guía de empaquetado Windows](desktop-rs/packaging/windows/README.md).

## Comprobar el código

Desde `desktop-rs/`:

```bash
cargo fmt --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --locked --workspace --release --features mpv
```

La compilación y las pruebas automáticas no sustituyen las pruebas de reproducción con ventanas, audio, vídeo y GPU reales. Consulta [Estado y validación](desktop-rs/docs/STATUS.md) antes de interpretar un resultado de CI.

## Documentación

- [README de VoltTube](desktop-rs/README.md) — instalación, compilación y resumen funcional.
- [Propósito y principios](desktop-rs/docs/PURPOSE.md) — objetivos y alcance.
- [Guía de uso](desktop-rs/docs/USAGE.md) — navegación, biblioteca, reproductor y diagnóstico.
- [Arquitectura](desktop-rs/docs/ARCHITECTURE.md) — módulos, flujos de datos y ciclo de vida.
- [Estado y validación](desktop-rs/docs/STATUS.md) — qué existe, qué automatiza CI y qué falta probar.
- [Presupuestos y benchmarks](desktop-rs/docs/BUDGETS.md) — perfiles, mediciones y límites.
- [CLI y scripts](desktop-rs/docs/CLI.md) — comandos, variables de entorno y extractor.
- [Dependencias](desktop-rs/docs/DEPENDENCIES.md) — toolchain y bibliotecas de ejecución.
- [Componentes de terceros](desktop-rs/THIRD_PARTY.md) — atribuciones y licencias.

## Proveedores, datos y privacidad

VoltTube consulta servicios externos. YouTube o una instancia Invidious puede recibir tu dirección IP y los identificadores necesarios para responder. Usa instancias en las que confíes.

La extracción solo puede utilizar enlaces directos y manifiestos compatibles que consiga obtener. El proyecto no implementa descifrado de firmas ni elusión de DRM. Los cambios de YouTube, la disponibilidad de instancias, los formatos, las restricciones regionales y la conexión pueden impedir una búsqueda o reproducción.

La importación y exportación trabajan con `newpipe.db`; no sincronizan una cuenta de YouTube. Antes de importar un respaldo, cierra la aplicación y conserva una copia de tu base actual.

## Licencia

El código de `desktop-rs` declara GPL-3.0-or-later. Las bibliotecas, recursos y distribuciones externas de libmpv conservan sus propias licencias y avisos. Consulta [LICENSE](desktop-rs/LICENSE) y [THIRD_PARTY.md](desktop-rs/THIRD_PARTY.md).
