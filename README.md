# VoltTube

**Cliente de vídeo nativo para escritorio, escrito en Rust.**

VoltTube es el proyecto de escritorio experimental que vive en la rama `rust-desktop`, dentro de este fork de NewPipe. Su aplicación está en `desktop-rs/`. No es el cliente Android recompilado para PC, no es una versión oficial de NewPipe y no está mantenido por el equipo upstream.

## Este repositorio contiene dos proyectos distintos

| Rama / ruta | Qué contiene |
|---|---|
| `dev` | La aplicación Android derivada de NewPipe. Su documentación original está en [`doc/README.md`](doc/README.md). |
| `rust-desktop` → `desktop-rs/` | **VoltTube:** un cliente de escritorio independiente, implementado en Rust. Esta es la rama que debes usar para compilar la aplicación de escritorio. |

VoltTube reutiliza parte del formato de base de datos Room de NewPipe para importar y exportar bibliotecas. Esa compatibilidad de datos no significa que comparta la implementación Android ni que todas las funciones móviles existan en el escritorio.

## Qué es VoltTube

Es una aplicación de escritorio compilada para el sistema operativo, no un sitio web dentro de un wrapper. Separa la interfaz, la extracción de contenido, la biblioteca local y la reproducción en componentes Rust.

- **Interfaz:** egui/eframe con Glow (OpenGL).
- **Extracción:** solicitudes HTTP con Rustls, respuestas de YouTube y soporte de instancias Invidious; el mapeo de respuestas usa un script JavaScript local ejecutado con QuickJS.
- **Reproducción:** libmpv API 2, cargada dinámicamente y activada mediante la feature Cargo `mpv`.
- **Biblioteca:** SQLite local, con compatibilidad explícita para bases Room de NewPipe.
- **CLI:** una interfaz de línea de comandos que reutiliza los mismos componentes de extracción, datos y reproducción.

El código incluye búsqueda y navegación, suscripciones y listas locales, historial, progreso de reproducción, comentarios y listas remotas cuando el proveedor los admite, subtítulos y controles de reproducción. La disponibilidad de cada función depende de la respuesta de la fuente, del formato multimedia y de la compilación.

## Estado real

VoltTube es **experimental**. Hay una interfaz de escritorio y una CLI en el código, además de compilación y pruebas automatizadas. Eso no demuestra todavía que todas las funciones sean fiables en cualquier equipo.

- **Linux x86_64:** compilación prevista para X11 o XWayland. No hay backend de vídeo Wayland puro.
- **Windows x64:** compilación MSVC y empaquetado portable con PowerShell.
- **macOS y Android:** no son destinos de `desktop-rs`.
- **Aceleración por hardware:** depende de libmpv, la GPU, el controlador y el flujo. Debe verificarse durante la reproducción; no se presume.
- **Publicación:** no hay una versión estable publicada. Los artefactos de CI son paquetes de desarrollo, no releases estables.

No promete consumo nulo, 1 MiB de RAM ni compatibilidad universal. Los perfiles Nano, Potato y Normal ajustan límites de componentes concretos; no son topes de memoria total del proceso. Las mediciones y sus condiciones están en [Presupuestos y benchmarks](desktop-rs/docs/BUDGETS.md).

## Empezar

Clona directamente la rama que contiene el proyecto de escritorio:

```bash
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe/desktop-rs
```

### Linux x86_64 (Arch Linux)

Se necesita Rust estable, CMake, X11/XWayland, bibliotecas GL y libmpv:

```bash
sudo pacman -S --needed base-devel git rust cmake mpv libxkbcommon libglvnd libx11 libxext libxcursor libxi libxrandr
bash packaging/linux/build.sh
cd target/package
./np-ui
```

Para crear un paquete portable con los datos junto a los ejecutables:

```bash
cd .. 
NP_PORTABLE=1 bash packaging/linux/build.sh
```

### Windows x64

Usa Developer PowerShell x64 con Rust MSVC, Visual Studio Build Tools (C++ y Windows SDK), CMake y una distribución x64 de libmpv con sus dependencias:

```powershell
.`packaging\windows\package.ps1 -MpvDll C:\mpv\libmpv-2.dll -Portable
Set-Location target\package
.\np-ui.exe
```

Los pasos completos y el diagnóstico de DLL están en [Empaquetado Windows](desktop-rs/packaging/windows/README.md).

## Compilar y comprobar

Desde `desktop-rs/`:

```bash
cargo fmt --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --locked --workspace --release --features mpv
```

Las pruebas automáticas no sustituyen las pruebas de reproducción con audio, vídeo, ventanas y GPU reales. Consulta [Estado y validación](desktop-rs/docs/STATUS.md) antes de interpretar un resultado de CI.

## Documentación del proyecto

- [README de VoltTube](desktop-rs/README.md) — instalación, compilación y resumen funcional.
- [Propósito y principios](desktop-rs/docs/PURPOSE.md) — objetivos y límites del proyecto.
- [Guía de uso](desktop-rs/docs/USAGE.md) — navegación, biblioteca, reproductor y diagnóstico.
- [Arquitectura](desktop-rs/docs/ARCHITECTURE.md) — componentes, flujos de datos y ciclo de vida.
- [Estado y validación](desktop-rs/docs/STATUS.md) — qué existe, qué automatiza CI y qué falta probar en hardware.
- [Presupuestos y benchmarks](desktop-rs/docs/BUDGETS.md) — perfiles, mediciones y límites.
- [CLI y scripts](desktop-rs/docs/CLI.md) — comandos, variables de entorno y extractor.
- [Dependencias](desktop-rs/docs/DEPENDENCIES.md) — toolchain y bibliotecas de ejecución.
- [Componentes de terceros](desktop-rs/THIRD_PARTY.md) — atribuciones y licencias.

## Proveedores y límites

VoltTube consulta servicios externos. YouTube o una instancia Invidious puede recibir tu dirección IP y los identificadores necesarios para responder. Usa instancias en las que confíes.

La extracción solo puede usar enlaces directos y manifiestos compatibles que consiga obtener. El proyecto no implementa descifrado de firmas ni elusión de DRM. Los cambios de YouTube, la disponibilidad de instancias, los formatos, las restricciones regionales y la red pueden impedir una búsqueda o reproducción.

La importación y exportación trabajan con `newpipe.db`; no sincronizan una cuenta de YouTube. Antes de importar un respaldo, cierra la aplicación y conserva una copia de tu base actual.

## Licencia

El código de `desktop-rs` declara GPL-3.0-or-later. Las bibliotecas, recursos y distribuciones externas de libmpv conservan sus propias licencias y avisos. Consulta [LICENSE](desktop-rs/LICENSE) y [THIRD_PARTY.md](desktop-rs/THIRD_PARTY.md).
