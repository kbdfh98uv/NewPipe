# Arquitectura de VoltTube

Este documento describe la implementación presente en `desktop-rs/`, no una arquitectura futura idealizada.

## Vista general

La aplicación se divide en componentes con responsabilidades diferenciadas:

| Componente | Responsabilidad |
|---|---|
| `np-core` | Modelos, ajustes, normalización de perfiles, rutas portables y métricas. |
| `np-extractor` | Solicitudes HTTP, exploración de contenido, extracción de pistas y mapeo de respuestas. |
| `np-db` | Biblioteca SQLite, historial, progreso, feed cache y respaldos compatibles con Room. |
| `np-player` | Selección de pistas y puente opcional a libmpv API 2. |
| `np-ui` | Interfaz egui/eframe, navegación, miniaturas, controles y ciclo de vida de la sesión. |
| `np-cli` | Acceso por línea de comandos a búsqueda, consultas, reproducción y respaldos. |

La UI y la CLI reutilizan modelos y ajustes. La feature `mpv` incorpora la integración del reproductor; no es necesaria para compilar los componentes de biblioteca y exploración.

## Flujo de una consulta

1. La UI o la CLI recibe una acción, como búsqueda, consulta de vídeo o apertura de canal.
2. `np-extractor` selecciona la ruta de proveedor según los ajustes y, en la CLI, la variable `NP_INSTANCE` si existe.
3. Se realiza la solicitud HTTP mediante `ureq` con TLS basado en Rustls.
4. Las respuestas se convierten a modelos propios, como `StreamInfo`, `ChannelInfo` y `Track`.
5. La UI recibe el resultado y actualiza la vista. El trabajo de red no se debe ejecutar como trabajo de dibujo.
6. Si corresponde, los metadatos y el historial se guardan en SQLite.

El extractor utiliza solicitudes bloqueantes fuera del hilo de dibujo. El trabajo de feed y miniaturas tiene colas y trabajadores acotados. Nano limita el feed a ocho canales (hasta 80 videos); los demás perfiles conservan el límite de 32 canales (hasta 320). El feed se mezcla como modelos `StreamInfo` tipados y conserva solo una clave compacta de fecha por video; evita construir y volver a parsear un árbol JSON completo. La caché se serializa directamente desde los modelos. Los títulos, autores, metadatos y descripciones se truncan durante la conversión a modelos retenidos; las URLs de miniaturas inválidas o mayores de 4 KiB se descartan. Los IDs de video y las URLs firmadas de pistas/subtítulos también tienen límites de tamaño antes de almacenarse en los modelos. Los resultados notifican a la interfaz para solicitar un nuevo repintado.

## Proveedores y extracción

El cliente está orientado a YouTube. El modo híbrido usa datos públicos de YouTube para búsqueda y navegación y puede utilizar Invidious para resolver pistas o consultar funciones auxiliares, como comentarios y listas remotas. La lógica de selección y fallback está en el código del extractor.

El archivo `extractors/youtube.js` aporta las funciones `payload` y `mapResponse`. Debe declarar `globalThis.apiVersion = 1`. El extractor lo puede cargar desde el directorio `extractors/` junto al ejecutable; si no existe una copia externa, se usa la versión embebida. Cada operación que lo necesita lee el archivo externo para aplicar los cambios sin reiniciar.

El motor QuickJS aplica límites de memoria según el tamaño de entrada y un límite de ejecución de 200 ms. Las entradas tienen límites de tamaño y el resultado se valida como JSON antes de convertirse en modelos Rust. Un script externo es código ejecutable: solo debe usarse uno cuya procedencia y contenido se hayan revisado.

La ruta de respaldo basada en YouTube lee datos JSON públicos presentes en la página del vídeo. No evalúa los scripts de la página ni implementa descifrado de firmas. Las respuestas y formatos cambian con el proveedor; una extracción correcta hoy no garantiza compatibilidad futura.

## Reproducción y salida de vídeo

`np-player` enlaza libmpv API 2 mediante carga dinámica. No necesita enlazar contra una biblioteca de importación de mpv para compilar los bindings, pero sí necesita encontrar la biblioteca correcta en ejecución:

- Linux: `libmpv.so.2`.
- Windows x64: `libmpv-2.dll`.

La UI utiliza egui/eframe con Glow. La salida de vídeo se entrega a una ventana nativa hija mediante el identificador de ventana de mpv (`wid`): X11/XWayland en Linux y Win32 en Windows. Rust no descarga los cuadros de vídeo para volver a dibujarlos dentro de egui. Los controles se dibujan como interfaz y se alinean con el área de vídeo.

La selección de pistas considera resolución, bitrate, codec, preferencia de codec y capacidades de hardware detectadas. La configuración de mpv usa `hwdec=auto-safe`, salvo para H.264 hasta 480p, donde pide decodificación por software: en un Intel N100 eso libera unos 16 MiB de memoria privada y unos 33 MiB de memoria compartida de GPU y evita el motor de decodificación de vídeo (cerca de 3,7 puntos porcentuales de GPU) a cambio de unos 3 % de un núcleo de CPU. En cualquiera de los dos casos la petición no es evidencia de que una GPU esté decodificando: para demostrarlo se debe consultar `hwdec-current` durante la reproducción y contrastarlo con herramientas del sistema.

El reproductor se inicializa bajo demanda y se libera al terminar la sesión. libmpv presenta el video de forma independiente. La interfaz solicita una actualización del reloj cada segundo en primer plano, cada medio segundo a velocidades superiores a 1× y cada cinco segundos en segundo plano o con la ventana minimizada. En pausa deja de programar esos repintados. En Linux, la UI libera la referencia al módulo inactivo tras cinco segundos en Nano y treinta en los demás perfiles. Se observan propiedades de mpv para actualizar pausa, volumen, silencio, velocidad y duración. Algunos cambios de pista o de modo requieren volver a abrir el medio. La reanudación depende de que la fuente admita búsqueda.

En Linux se requiere X11 o XWayland. No hay salida de vídeo Wayland pura en esta rama. En Wayland, la variable `DISPLAY` debe apuntar a XWayland.

## Biblioteca y compatibilidad Room

La base local es `newpipe.db`. El código valida la identidad de esquema y la versión Room 9 antes de utilizarla. El esquema de referencia procede de NewPipe para Android, en el commit documentado en el código y los esquemas incluidos en el repositorio.

En el arranque se comprueba el esquema y se usa `PRAGMA quick_check(1)`, evitando repetir el escaneo completo de índices y claves externas en cada apertura. La validación completa (`integrity_check` y `foreign_key_check`) se conserva en importación y exportación de respaldos.

Las tablas relevantes incluyen:

- Suscripciones y grupos.
- Playlists locales y sus elementos ordenados.
- Streams e historial.
- Estado de progreso.

La UI consulta solo los elementos del servicio YouTube (`service_id=0`) en las listas compatibles. Las suscripciones se guardan localmente; no se escriben en una cuenta remota.

El escritorio crea tres índices auxiliares después de validar Room v9: `(service_id, name)` para suscripciones, `(display_index)` para playlists y `(access_date DESC, stream_id)` para el historial reciente. El último evita ordenar todo el historial para mostrar su ventana de 500 entradas. Se administran fuera de `v9.sql`, por lo que no alteran `user_version` ni `identity_hash` del esquema móvil. También se vuelven a crear después de importar un respaldo, ya que la copia SQLite puede sustituir los índices propios del escritorio.

### Importación

El ZIP debe contener `newpipe.db` en la raíz. El importador:

1. Comprueba que el archivo exista y que su tamaño descomprimido no supere 512 MiB.
2. Extrae a un archivo temporal.
3. Acepta Room 2 a 9; las versiones 2 a 8 pasan por migraciones SQL.
4. Valida versión, identidad, integridad y claves externas.
5. Copia la base validada al destino.

Las versiones futuras o los archivos inválidos se rechazan. La copia no sustituye las preferencias, miniaturas ni otros archivos del escritorio. Cierra la aplicación y guarda una copia de la base actual antes de importar.

### Exportación

La exportación toma una instantánea SQLite coherente y crea un ZIP nuevo con `newpipe.db`. No sobrescribe un archivo de respaldo existente. No exporta `settings.json`, `feed-cache.sqlite`, miniaturas ni ajustes de Android.

## Archivos y directorio de datos

Los archivos se resuelven respecto al directorio de trabajo. Si junto al ejecutable existe un archivo vacío llamado `portable`, `np-core` cambia el directorio de trabajo a la carpeta del ejecutable. De este modo, los datos quedan junto al paquete.

| Ruta | Función |
|---|---|
| `settings.json` | Ajustes y selección de perfil. |
| `newpipe.db` | Base de biblioteca y progreso. |
| `feed-cache.sqlite` | Último feed guardado. |
| `thumbnails/` | Caché de miniaturas. |
| `playback-server.txt` | Preferencia recordada del servidor de reproducción. |
| `extractors/youtube.js` | Script externo opcional del extractor. |

No ejecutes dos instancias sobre el mismo directorio de datos. No mezcles bibliotecas de instalaciones distintas sin hacer antes un respaldo.

## Presupuestos y concurrencia

Los límites se aplican a componentes concretos: cola de miniaturas, textura, caché en disco, pool de feed, memoria y tiempo de QuickJS y buffers de demuxer. No son un límite de memoria total del proceso.

La cuadrícula y la cola de reproducción virtualizan filas: la cola admite 256 elementos, pero solo dibuja los visibles dentro de un panel de altura acotada. La caché de miniaturas separa la copia en disco de la textura residente. El perfil Nano reduce tamaños y trabajadores y puede descartar cargas fuera de pantalla. Las peticiones de red que ya comenzaron pueden seguir hasta completar o alcanzar el timeout.

La biblioteca SQLite limita su caché principal, usa temporales en archivo y desactiva mmap. El guardado de ajustes utiliza un archivo temporal y una sustitución para evitar dejar un JSON parcialmente escrito.

Los detalles, mediciones y límites están en [BUDGETS.md](BUDGETS.md).

## Compilación y dependencias

El workspace usa Cargo y Rust Edition 2024. La interfaz se compila con eframe y Glow; la extracción usa ureq/Rustls y QuickJS; SQLite se compila mediante rusqlite con la opción bundled; libmpv se carga dinámicamente y es una dependencia de ejecución opcional.

Linux necesita bibliotecas del sistema para X11, GL y libmpv. Windows necesita una DLL x64 de libmpv y sus dependencias. Consulta [DEPENDENCIES.md](DEPENDENCIES.md) y [empaquetado Windows](../packaging/windows/README.md).
