# Diseño previsto

CLI y UI comparten modelos y ajustes de np-core. El extractor usa HTTP bloqueante en un pool acotado. La UI recibe resultados por eventos. libmpv mantiene las superficies de vídeo en GPU y egui dibuja controles con glow.

## Compatibilidad Android

Referencia da0f329, app/schemas/org.schabi.newpipe.database.AppDatabase/9.json.
subscriptions.uid enlaza con feed_group.uid por feed_group_subscription_join.
playlist_stream_join une playlists y streams por uid en orden join_index.
stream_history.stream_id apunta a streams.uid y conserva access_date y repeat_count.
remote_playlists es independiente. Preservar las demás tablas y la identidad Room.
BackupFileLocator requiere newpipe.db en la raíz del ZIP. NewPipeDatabase consolida WAL antes de copiar. Validar en copia temporal antes de sustituir datos.

## Escritorio

El reproductor carga libmpv API 2 dinámicamente. Se usa wid con una ventana hija X11 (también XWayland) o Win32 para dejar la presentación en manos de mpv, sin leer fotogramas en Rust ni mezclar estados OpenGL con egui. El controlador y hwdec=auto-safe determinan si la ruta efectiva evita copias. Confirmarlo con diagnóstico y herramientas de GPU.

El hilo de UI consume eventos de eframe. Las respuestas despiertan la UI con request_repaint. Dos trabajadores de miniaturas comparten una cola de 12 solicitudes y una salida de dos imágenes. La caché de texturas usa bytes RGBA y la de disco fecha de modificación. Los límites excluyen buffers transitorios y sobrecarga del driver.

## Persistencia y recursos

Los respaldos 2–8 se migran en una copia temporal mediante la secuencia SQL de Migrations.kt antes de validar Room 9 y copiar con la API backup. Los esquemas de prueba se leen del checkout Android sin modificarlo. Las versiones futuras se rechazan. La caché del feed usa un archivo aparte y conserva la última actualización manual, hasta 32 canales y diez elementos por canal. No mezclar proveedores en el mismo directorio de datos. El cliente es solo para YouTube, directo o a través de Invidious.

SQLite usa 512 KiB como objetivo de caché por conexión principal, temporales en archivo y mmap desactivado. QuickJS se crea por operación con 24 MiB y 200 ms. Las texturas se reducen a 320×180 y se conservan como TextureHandle. La interfaz usa las fuentes integradas de egui y Open Sans Bold para títulos.

## Reproducción

Usar XWayland con DISPLAY en Wayland. No hay backend de vídeo Wayland puro. Los controles se sitúan encima del rectángulo hijo escalado con pixels_per_point. El reproductor se inicializa bajo demanda y reutiliza el contexto de vídeo para cambios directos compatibles. Las pistas de audio externas o los cambios de modo pueden necesitar otra apertura. Los eventos de mpv despiertan la UI y durante reproducción se guarda periódicamente la posición. Reintentos de red a 1, 2 y 4 segundos con el último tiempo conocido. El retorno al punto exacto depende de la búsqueda en el servidor. Linux permite consultar vainfo desde Ajustes. Windows aprende la capacidad de D3D11VA observando hwdec-current durante la reproducción. La detección positiva de AV1 habilita su preferencia. El botón de Windows borra la caché para volver a aprender al reproducir.

La UI aplica la posición guardada antes de abrir cada vídeo y reinicia el punto inicial al elegir otro. Ante un fallo definitivo intenta una pista alternativa compatible una vez si está disponible. El historial y la cola usan la instancia seleccionada actualmente.

## Modo híbrido

La ruta por defecto mantiene búsquedas, canales y feed en YouTube. Solo la resolución de pistas y las solicitudes explícitas de comentarios o playlists van a Invidious. El proceso conserva un agente HTTP perezoso con un máximo de tres conexiones ociosas, una por servidor. Las consultas individuales se ejecutan en un único trabajador temporal. Solo el feed necesita el pool de dos trabajadores. La preferencia de servidor se valida contra la lista integrada y se escribe únicamente al cambiar después de observar avance de time-pos. No se guardan enlaces de reproducción en el archivo de preferencia.

La cuadrícula virtualiza las filas visibles. El tamaño de textura se calcula de modo que 60 imágenes RGBA quepan en el presupuesto elegido, incluso con 1 MiB. Las miniaturas se recortan al centro en GPU mediante coordenadas UV. El contador de disco se inicializa al abrir la aplicación y se actualiza al escribir. En el límite se purga un lote del 5 % para evitar recorrer el directorio en cada descarga. El diagnóstico consulta el contador sin bloquear la interfaz. El presupuesto presupone una sola instancia por directorio.

La cola admite 256 videos. Al llenarse rechaza adiciones manuales y conserva la selección. Abrir un video nuevo desplaza el elemento más antiguo. Los saltos se confirman al abrir el video.

Los cambios de pausa, volumen, silencio, velocidad y duración se reciben mediante mpv_observe_property. El reloj actualiza la interfaz cada 500 ms al reproducir en primer plano y cada 2 s en las demás vistas. En pausa no se programa un temporizador de reproducción. Al finalizar se libera el reproductor.

Las etiquetas de audio se interpretan según [xtags.proto](https://github.com/TeamNewPipe/NewPipeExtractor/blob/dev/extractor/src/main/proto/youtube/video/xtags.proto) y [YoutubeParsingHelper](https://github.com/TeamNewPipe/NewPipeExtractor/blob/dev/extractor/src/main/java/org/schabi/newpipe/extractor/services/youtube/YoutubeParsingHelper.java). Se usa el par acont del metadato, no el idioma de interfaz ni la marca audioIsDefault. [YouTube documenta la selección por idioma preferido](https://support.google.com/youtube/answer/13339776?hl=es). Las entradas de Invidious conservan audioTrack y xtags cuando se reciben. El enlace con libmpv comprueba las pistas del contenedor al recibir FILE_LOADED.
