# Dependencias y entorno de ejecución

VoltTube no intenta eliminar todas las dependencias. Intenta que cada dependencia tenga una función reconocible y que las bibliotecas de ejecución no se confundan con herramientas de compilación.

## Dependencias principales

| Componente | Uso | Momento |
|---|---|---|
| Rust estable, Edition 2024 | Lenguaje y toolchain del workspace | Compilación |
| egui / eframe | Interfaz de usuario | Compilación y runtime |
| Glow / OpenGL | Renderizado de la interfaz | Runtime |
| ureq + Rustls | Solicitudes HTTP con TLS | Compilación y runtime |
| QuickJS mediante rquickjs | Ejecución acotada del mapeo de respuestas | Compilación y runtime |
| rusqlite + SQLite bundled | Biblioteca y operaciones de respaldo | Compilación y runtime |
| libmpv API 2 | Reproducción de vídeo/audio | Runtime, opcional por feature |
| image / zune-jpeg | Decodificación y escalado de miniaturas | Compilación y runtime |

La interfaz selecciona explícitamente eframe con Glow y X11; no activa el backend wgpu de eframe. El lockfile puede incluir paquetes opcionales que no forman parte del árbol de dependencias efectivo del target compilado.

## Linux x86_64

Necesitas:

- Rust estable y Cargo.
- Compilador C/C++ y herramientas habituales de build (por ejemplo, `base-devel`).
- CMake.
- X11 o XWayland, incluyendo las bibliotecas de desarrollo usadas por eframe.
- Bibliotecas GL/GLVND y libxkbcommon.
- libmpv API 2 (`libmpv.so.2`) para reproducir.
- Controlador VA-API apropiado si quieres probar esa ruta de decodificación.

En una sesión Wayland, la aplicación necesita XWayland y `DISPLAY`; no existe un backend de vídeo Wayland puro.

## Windows x64

Necesitas:

- Rust estable con target `x86_64-pc-windows-msvc`.
- Visual Studio Build Tools con C++ y Windows SDK.
- CMake.
- `libmpv-2.dll` x64 y todas sus DLL dependientes.
- Runtime de Visual C++ x64 compatible con la distribución de libmpv.

El empaquetador valida la carga real de la DLL con Windows. El error 126 suele indicar que falta un módulo o una dependencia; el error 193 indica una arquitectura o formato incompatible. Para inspeccionar dependencias usa `dumpbin /dependents`.

El workflow descarga una distribución mpv x64 concreta y verifica su SHA-256 antes de empaquetarla. La procedencia de esa DLL y sus avisos deben revisarse antes de redistribuir el paquete.

## libmpv y reproducción opcional

La feature Cargo `mpv` activa el puente de `np-player` y la reproducción dentro de `np-ui` y `np-cli`. La biblioteca se carga dinámicamente; por eso se puede compilar parte del workspace sin instalar libmpv. Para reproducir, la biblioteca y sus dependencias sí deben estar disponibles en runtime.

La instalación de libmpv puede traer FFmpeg y otros componentes con sus propias licencias. Esos componentes no quedan cubiertos automáticamente por la licencia GPL del código de VoltTube.

## Auditoría de Cargo

El lockfile conserva algunos paquetes opcionales o que pertenecen a otros targets. No concluyas que una biblioteca se carga solo por ver su nombre en `Cargo.lock`. Revisa el árbol efectivo de cada target y feature:

Linux:

```sh
cargo tree --locked --workspace --all-features --target x86_64-unknown-linux-gnu -e normal,build
```

Windows:

```powershell
cargo tree --locked --workspace --all-features --target x86_64-pc-windows-msvc -e normal,build
```

La auditoría documentada en esta rama encontró que `tokio`, `wgpu`, `reqwest` y `openssl` no aparecen en los árboles activos de esos dos destinos con la combinación revisada. Repite la comprobación después de actualizar dependencias o features; es una observación de esa revisión, no una garantía permanente.

Para filtrar nombres concretos en Linux:

```sh
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  cargo tree --locked --workspace --all-features --target "$target" -e normal,build --prefix none |
    grep -E '^(tokio|wgpu|reqwest|openssl) ' || true
done
```

## Licencias y atribuciones

- El código de `desktop-rs` declara GPL-3.0-or-later.
- Las crates y recursos integrados mantienen sus licencias propias.
- libmpv y FFmpeg conservan las condiciones de la distribución que se instale.
- Las fuentes y recursos gráficos incluidos deben conservar sus avisos.

Consulta [THIRD_PARTY.md](../THIRD_PARTY.md) para la lista y los textos de licencia incluidos. La lista no sustituye una auditoría completa de las DLL y bibliotecas internas de una distribución externa de mpv.
