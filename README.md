# NewPipe fork

Este repositorio mantiene dos líneas de trabajo distintas a partir de un fork de [NewPipe](https://github.com/TeamNewPipe/NewPipe). No deben confundirse: una conserva la aplicación Android; la otra explora un cliente de escritorio independiente.

## Qué contiene cada rama

| Rama | Proyecto | Tecnología y alcance |
|---|---|---|
| `dev` | Fork de NewPipe para Android | Continúa la aplicación Android y su base de código original. La guía de esa aplicación está en [`doc/README.md`](doc/README.md). |
| `rust-desktop` | **VoltTube**, cliente experimental de escritorio | Proyecto separado en Rust, dentro de `desktop-rs/`, con UI egui/eframe, SQLite, extracción propia y reproducción opcional mediante libmpv. |

## VoltTube no es NewPipe Android para PC

VoltTube no es una recompilación del cliente Android ni una versión oficial del equipo NewPipe. Es una aplicación de escritorio independiente que reutiliza parte del formato Room de NewPipe para importar y exportar bibliotecas. La compatibilidad de base de datos no implica que las dos aplicaciones compartan la misma implementación ni todas sus funciones.

Su objetivo es ofrecer una aplicación compilada para Linux y Windows, sin usar un navegador como entorno principal. La rama incluye búsqueda y navegación, biblioteca local, historial, progreso, controles de reproducción y una CLI. Las funciones remotas dependen de YouTube, de las instancias Invidious y de los formatos que esos proveedores entreguen.

**VoltTube sigue siendo experimental.** No hay una release estable publicada ni garantías de compatibilidad universal. La salida de vídeo en Linux usa X11/XWayland; no hay backend de vídeo Wayland puro. La aceleración por hardware debe comprobarse en cada entorno y no se da por supuesta.

Para ver el estado real, los requisitos, las instrucciones y las limitaciones, consulta el [README de VoltTube en la rama `rust-desktop`](https://github.com/kbdfh98uv/NewPipe/blob/rust-desktop/README.md).

## Elegir qué compilar

### Aplicación Android

Quédate en `dev` y sigue la [documentación Android](doc/README.md).

### Cliente de escritorio VoltTube

Cambia a la rama `rust-desktop`:

```bash
git switch rust-desktop
cd desktop-rs
```

La guía de escritorio está en el [README de VoltTube](https://github.com/kbdfh98uv/NewPipe/blob/rust-desktop/README.md). La [documentación técnica](https://github.com/kbdfh98uv/NewPipe/tree/rust-desktop/desktop-rs/docs) cubre arquitectura, uso, dependencias, perfiles, benchmarks y estado de validación.

## Relación con upstream

Este repositorio es un fork de NewPipe. La aplicación Android y sus componentes conservan su propio origen, licencia y documentación. VoltTube es un experimento separado mantenido en este fork; no representa una decisión, una versión ni un producto oficial del proyecto upstream.

Consulta los avisos de licencia y atribución correspondientes antes de distribuir builds o dependencias de terceros.
