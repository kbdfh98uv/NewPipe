# Estado y validación

Este documento separa tres niveles que no deben confundirse:

1. **Presente en el código:** existe una implementación en la rama `rust-desktop`.
2. **Cubierto por automatización:** el workflow define una prueba o compilación para ese componente.
3. **Validado en hardware:** se ejecutó en una máquina física con GPU, audio, ventanas y condiciones reales.

La presencia de código no implica por sí sola que la función esté lista para distribución.

## Presente en el código

| Área | Implementación encontrada |
|---|---|
| Interfaz | Aplicación egui/eframe con renderizador Glow, navegación y vistas de búsqueda, suscripciones, biblioteca y reproductor. |
| Extracción | Módulo Rust con solicitudes HTTP, mapeo JSON y un script JavaScript local `extractors/youtube.js`. |
| Reproducción | Integración opcional con libmpv API 2 mediante carga dinámica. |
| Persistencia | SQLite, ajustes JSON, caché de feed y caché de miniaturas. |
| Compatibilidad de biblioteca | Lectura y validación de Room 9; migración de respaldos Room 2–8 a Room 9. |
| CLI | Búsqueda, información de vídeos, canales, listas/comentarios según proveedor, reproducción opcional y respaldos. |
| Perfiles | Nano, Potato y Normal, con presupuestos diferentes de resolución, texturas y búferes. |
| Portabilidad | Marcador `portable` para resolver los datos en la carpeta del paquete. |

## Qué comprueba el workflow

El archivo [`.github/workflows/rust-desktop.yml`](../../.github/workflows/rust-desktop.yml) define, para la rama `rust-desktop`:

- `cargo fmt --check`.
- Clippy del workspace con los targets y features predeterminados.
- Clippy del workspace con todas las features.
- `cargo test --locked --workspace --all-features`.
- En Linux, una prueba de recuperación HTTP real con libmpv en modo headless.
- Cuando se solicita el empaquetado, builds portables Linux y Windows, comprobación de la DLL de Windows, smoke tests de CLI y round-trip de respaldos.

Los paquetes se solicitan mediante `workflow_dispatch` o, en un push, incluyendo `[desktop-release]` en el mensaje del commit. El workflow sube artefactos; eso no equivale a publicar una release estable.

**Este documento describe lo que el workflow está configurado para ejecutar. No afirma que el último run esté verde ni sustituye la consulta de sus resultados.**

## Qué no debe darse por validado todavía

| Tema | Qué falta demostrar |
|---|---|
| Decodificación por hardware | Confirmar `hwdec-current` y el motor de vídeo en GPUs AMD, Intel y NVIDIA reales. |
| Reproducción Windows | Pruebas físicas de salida de vídeo, audio, cambios de pista, suspensión y recuperación de errores. |
| Reproducción Linux | Pruebas en X11 y XWayland, con diferentes controladores y dispositivos de audio. |
| Reproducción de larga duración | Sesiones prolongadas con manifiestos adaptativos, cambios de pista y aperturas repetidas. |
| Fugas de memoria | Ensayos largos que separen RSS, PSS, memoria privada, páginas compartidas y memoria de GPU. |
| Compatibilidad de proveedores | Verificar en el momento de la prueba cada instancia Invidious y cada formato de YouTube utilizado. |
| Datos personales | Ensayos de restauración con copias reales, preservando una copia original y comprobando después la biblioteca completa. |
| Hardware de muy baja memoria | Probar la aplicación completa, no solo la interfaz sintética o un reproductor aislado. |
| Wayland nativo | No existe backend de vídeo Wayland puro en esta rama. |

## Interpretación de los números

Las mediciones de [BUDGETS.md](BUDGETS.md) no son intercambiables. Algunas corresponden a una interfaz bajo Xvfb, otras a ciclos headless de libmpv y otras a una prueba sintética de widgets. No se deben usar para afirmar que el programa completo tiene ese consumo en cualquier PC.

El objetivo de memoria de un perfil tampoco debe confundirse con la memoria total del sistema. El proceso puede compartir bibliotecas, el controlador puede reservar memoria y la GPU puede usar memoria dedicada o compartida.

## Criterio para llamar estable a una versión

Antes de etiquetar una versión como estable, debería existir evidencia reproducible de:

1. Build limpia en Linux x86_64 y Windows x64.
2. Búsqueda, navegación, suscripciones y biblioteca funcionales.
3. Importación y exportación de respaldos con verificación posterior.
4. Reproducción de archivos locales y fuentes remotas compatibles.
5. Audio, subtítulos, cambio de calidad, pausa, búsqueda y cierre correctos.
6. Recuperación razonable ante fallos de red y proveedor.
7. Uso prolongado sin crecimiento privado anómalo.
8. Aceleración por hardware confirmada cuando se anuncia.
9. Documentación de dependencias, licencias y limitaciones del paquete.

Hasta completar esas comprobaciones, el término correcto es **prototipo experimental**.
