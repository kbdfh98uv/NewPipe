# VoltTube — cliente nativo de escritorio

**Un experimento de escritorio en Rust dentro del fork `kbdfh98uv/NewPipe`.**

VoltTube explora una pregunta concreta: ¿se puede construir una experiencia de vídeo de escritorio que sea nativa, útil y cuidadosa con los recursos, sin convertir el navegador en el entorno de ejecución de toda la aplicación?

El proyecto combina una interfaz egui/eframe, extracción de metadatos y pistas, una biblioteca local SQLite compatible con parte del formato de NewPipe para Android y reproducción mediante libmpv. Su objetivo no es prometer consumo cero ni compatibilidad universal: es mantener los costes visibles, acotados cuando sea posible y medibles.

> [!WARNING]
> **Estado experimental.** Hay una aplicación de escritorio y una CLI funcionales en el código, pero todavía no es una versión estable. Las pruebas automáticas no equivalen a una validación completa en equipos físicos. Consulta [Estado y validación](docs/STATUS.md) antes de depender de ella.

> [!IMPORTANT]
> **Relación con NewPipe:** este cliente vive en la rama `rust-desktop`, dentro de `desktop-rs/`. No es una aplicación oficial de NewPipe, no está mantenida por el equipo upstream y no debe confundirse con el cliente Android. El nombre visible del prototipo es VoltTube.

## Qué intenta resolver

Un cliente de escritorio tiene que hacer varias cosas distintas: explorar contenido, obtener datos de reproducción, presentar vídeo, guardar una biblioteca y convivir con el sistema operativo. En lugar de esconder todas esas responsabilidades detrás de una única capa, VoltTube las separa:

- **Rust** para el programa y sus componentes.
- **egui/eframe con Glow** para la interfaz.
- **libmpv API 2** para la reproducción, cargada dinámicamente.
- **SQLite** para la biblioteca local y el historial.
- **YouTube e instancias Invidious compatibles** como fuentes de datos, sujetas a sus cambios y disponibilidad.

La intención y los límites del proyecto están desarrollados en [Propósito y principios](docs/PURPOSE.md). La arquitectura técnica está en [ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Estado por plataforma

| Plataforma | Situación documentada |
|---|---|
| Linux x86_64 | Compilación nativa. La interfaz requiere X11 o XWayland y bibliotecas gráficas del sistema. |
| Windows x64 | Compilación MSVC y empaquetado portable mediante PowerShell. |
| Wayland nativo | No implementado; en sesiones Wayland se utiliza XWayland. |
| macOS | No forma parte de los destinos de CI documentados. |
| Android | No es el objetivo de `desktop-rs`; la aplicación Android original es otro proyecto y otra arquitectura. |

La reproducción necesita compilar con la feature `mpv` y tener disponible la biblioteca libmpv adecuada. Sin esa feature se pueden compilar los componentes de exploración, biblioteca y CLI, pero no se ofrece reproducción local mediante este reproductor.

## Funciones que ya aparecen en el código

- Búsqueda y exploración de vídeos y canales.
- Pestañas de Inicio, Suscripciones, Biblioteca y Reproductor.
- Suscripciones y grupos guardados localmente; no modifican una cuenta de YouTube.
- Historial, listas locales y progreso de reproducción en la base local.
- Reproducción mediante libmpv, con elección de pistas compatibles, calidad limitada por perfil y controles del reproductor.
- Comentarios y determinadas listas remotas mediante Invidious.
- Importación y exportación de respaldos que contienen `newpipe.db`.
- CLI para buscar, consultar vídeos y canales, reproducir y gestionar respaldos.

La disponibilidad real de cada función depende del proveedor, del formato recibido y de la compilación usada. No se promete compatibilidad con todos los vídeos, directos, manifiestos o servidores.

## Arquitectura en una mirada

```text
np-ui ───────────────┐
                     ├── np-core ── ajustes, modelos y perfiles
np-cli ──────────────┤
                     ├── np-extractor ── HTTP + QuickJS + YouTube/Invidious
                     ├── np-db ───────── SQLite + compatibilidad Room
                     └── np-player ───── libmpv API 2 (feature opcional)
```

Los módulos se describen con más detalle en [Arquitectura](docs/ARCHITECTURE.md).

## Compilar en Arch Linux x86_64

Se necesita una sesión X11 o XWayland y una instalación de libmpv del sistema. Instala las herramientas y bibliotecas requeridas:

```bash
sudo pacman -S --needed base-devel git rust cmake mpv libxkbcommon libglvnd libx11 libxext libxcursor libxi libxrandr libva-utils
```

Clona la rama que contiene el experimento:

```bash
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe/desktop-rs
bash packaging/linux/build.sh
cd target/package
./np-ui
```

Para generar el marcador portable junto a los binarios y hacer que la aplicación use la carpeta del paquete como directorio de datos:

```bash
NP_PORTABLE=1 bash packaging/linux/build.sh
```

En una sesión Wayland, asegúrate de que XWayland y la variable `DISPLAY` estén disponibles. Para revisar la aceleración VA-API, usa `vainfo`; que el comando detecte un dispositivo no demuestra por sí solo que mpv esté decodificando por hardware durante la reproducción.

Para crear un paquete Arch, desde `desktop-rs/`:

```bash
cd packaging/linux
makepkg -si
```

## Compilar y empaquetar en Windows x64

Requisitos:

- Git.
- Rust estable instalado con rustup y el target MSVC x64.
- Visual Studio Build Tools con **Desktop development with C++** y Windows SDK.
- CMake.
- Una distribución x64 confiable de `libmpv-2.dll`, junto con sus dependencias.

Desde Developer PowerShell x64:

```powershell
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe\desktop-rs
rustup default stable-x86_64-pc-windows-msvc
.\packaging\windows\package.ps1 -MpvDll C:\mpv\libmpv-2.dll -Portable
Set-Location target\package
.\np-ui.exe
```

El script genera los binarios de release, prepara `target/package/`, incluye la DLL indicada y prueba que Windows pueda cargarla. El empaquetado no convierte la build en una release estable. Consulta [empaquetado Windows](packaging/windows/README.md).

## Ejecutar la CLI

Los ejemplos siguientes se ejecutan desde `desktop-rs/` después de compilar:

```bash
cargo run --locked --release -p np-cli -- --help
cargo run --locked --release -p np-cli -- search "Rust"
cargo run --locked --release -p np-cli -- info VIDEO_ID
cargo run --locked --release -p np-cli -- channel CHANNEL_ID
cargo run --locked --release -p np-cli -- play VIDEO_ID
cargo run --locked --release -p np-cli -- export-backup backup.zip
```

Sustituye los identificadores de ejemplo por valores obtenidos del proveedor. `play` requiere compilar con `--features mpv`. La CLI también admite `playlist ID`, `comments ID` e `import-backup ZIP`; el contrato completo está en [CLI.md](docs/CLI.md).

## Datos locales y respaldos

La aplicación usa archivos relativos al directorio de trabajo, salvo que se distribuya con el marcador `portable` junto al ejecutable:

| Archivo o carpeta | Uso |
|---|---|
| `settings.json` | Preferencias y perfil de recursos. |
| `newpipe.db` | Biblioteca local, suscripciones, listas, historial y progreso. |
| `feed-cache.sqlite` | Último feed almacenado. |
| `thumbnails/` | Caché local de miniaturas. |
| `playback-server.txt` | Preferencia recordada del servidor de reproducción. |

El respaldo ZIP debe contener `newpipe.db` en su raíz. La importación admite bases Room de versiones 2 a 9 y las migra en una copia temporal antes de validar el esquema Room 9. El tamaño descomprimido está limitado a 512 MiB. La exportación incluye la base de datos, no `settings.json`, miniaturas ni preferencias de Android.

**Antes de importar, cierra VoltTube y conserva una copia independiente de tu base actual.** No uses dos instancias sobre el mismo directorio de datos.

## Proveedores, privacidad y límites

El modo predeterminado es híbrido: las búsquedas y parte de la navegación usan datos públicos de YouTube; la resolución de pistas y determinadas funciones auxiliares pueden usar instancias Invidious. Si las instancias públicas no responden, el código dispone de una ruta de respaldo basada en los datos públicos de la página del vídeo. Las instancias pueden cambiar, bloquear solicitudes o desaparecer.

Una instancia externa recibe la dirección IP y los identificadores necesarios para atender la consulta. Usa solo servidores en los que confíes. Una instancia personalizada tiene prioridad sobre el modo automático. La CLI puede fijar una raíz con `NP_INSTANCE`.

El proyecto no incluye un mecanismo de descifrado de firmas ni promete superar restricciones del proveedor. Solo reproduce enlaces directos y manifiestos compatibles que consigue obtener. libmpv administra la reproducción y la selección interna de calidad de los manifiestos; la calidad efectiva depende del flujo, la red y el reproductor.

## Validación antes de contribuir

Desde `desktop-rs/`:

```bash
cargo fmt --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo build --locked --workspace --release --features mpv
```

El workflow de la rama también define comprobaciones para Linux y Windows y una prueba headless de recuperación HTTP con libmpv en Linux. Los paquetes portables se generan solo bajo las condiciones definidas en el workflow. Consulta [Estado y validación](docs/STATUS.md); no interpretes una build verde como prueba de aceleración o estabilidad en todo hardware.

## Documentación

- [Propósito y principios](docs/PURPOSE.md): por qué existe el proyecto, qué prioriza y qué no promete.
- [Guía de uso](docs/USAGE.md): navegación, biblioteca, atajos, controles, subtítulos, comentarios y diagnóstico.
- [Estado y validación](docs/STATUS.md): funciones presentes, cobertura automática y pruebas pendientes.
- [Arquitectura](docs/ARCHITECTURE.md): módulos, flujo de datos, persistencia y vida del reproductor.
- [Presupuestos y benchmarks](docs/BUDGETS.md): medidas, condiciones y objetivos de memoria/rendimiento.
- [CLI y scripts](docs/CLI.md): comandos, variables de entorno y contrato de `youtube.js`.
- [Dependencias](docs/DEPENDENCIES.md): bibliotecas de compilación, runtime y auditoría.
- [Componentes de terceros](THIRD_PARTY.md): licencias y atribuciones incluidas.

## Licencia

El código de `desktop-rs` declara GPL-3.0-or-later. Los componentes externos conservan sus propias licencias; consulta [LICENSE](LICENSE) y [THIRD_PARTY.md](THIRD_PARTY.md). La licencia del código no concede derechos sobre marcas, servicios, vídeos ni contenido de terceros.
