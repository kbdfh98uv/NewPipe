# Presupuestos y benchmarks

La eficiencia de VoltTube se evalúa por separado para interfaz, extracción, biblioteca, reproductor y proceso completo. Una caché pequeña no garantiza un proceso pequeño: también existen memoria del runtime, bibliotecas compartidas, ventanas, controladores, buffers de decodificación y memoria de GPU.

**No se promete 1 MiB de RAM, 0 % de CPU ni 0 % de GPU.** Esos valores no describen de forma útil una aplicación gráfica con reproducción de vídeo. El objetivo es limitar trabajo innecesario, medirlo y poder repetir las pruebas.

## Perfiles disponibles

Los perfiles ajustan varios presupuestos; no son límites duros de memoria total.

| Perfil | Resolución inicial | Texturas en RAM | Miniaturas en disco | Demuxer delante / detrás |
|---|---:|---:|---:|---:|
| Nano | 360p | 4 MiB | 32 MiB | 1 MiB / 128 KiB |
| Potato | 480p | 8 MiB | 64 MiB | 16 / 8 MiB |
| Normal | 720p | 16 MiB | 100 MiB | 20 / 8 MiB |

En una instalación nueva, la detección automática elige Nano con hasta 4 GiB de RAM o menos de 768 MiB disponibles. Elige Normal con más de dos núcleos, al menos 7 GiB de RAM y 2 GiB disponibles; en los demás casos usa Potato. Un `settings.json` existente conserva las preferencias guardadas. Nano también limita las texturas de interfaz a 1024 px por lado y abre una ventana de 800 × 450 px. Su caché de vídeo usa 1 MiB delante y 128 KiB detrás (el modo Solo audio conserva 2 / 1 MiB).

El límite de resolución afecta a las pistas explícitas. Un manifiesto adaptativo puede seleccionar otra calidad a través de libmpv. La selección manual puede tener reglas distintas de la automática. Los buffers de demuxer pueden multiplicarse si se utilizan pistas separadas de audio y vídeo.

Al entrar al reproductor, todos los perfiles liberan las texturas de miniaturas. Si la portada ya estaba cargada, Potato y Normal guardan solo un color para el borde del video. La caché en disco sigue disponible. Mientras el reproductor está en primer plano se suspenden las descargas de portadas y las consultas de presión de memoria de esta caché. Volver a la búsqueda permite cargar las miniaturas visibles incluso con la reproducción en segundo plano.

Nano además reduce tamaño de miniaturas, concurrencia y actividad de caché. El feed consulta como máximo 8 canales y conserva hasta 10 videos por canal (80 elementos); Potato y Normal mantienen un máximo de 32 canales (320 elementos). El primer pedido de navegación inicia un hilo con pila de 1 MiB. Se reutiliza entre solicitudes y termina tras 5 s de inactividad en Nano o 30 s en los demás perfiles.

La cola de trabajos del extractor también se reduce de 8 a 2 entradas en Nano. El cliente HTTP de miniaturas conserva como máximo una conexión inactiva en Nano y dos en los demás perfiles. El extractor mantiene hasta cuatro conexiones HTTP inactivas, con un máximo de dos por servidor, para reutilizar ambas conexiones del feed en paralelo. El feed se mezcla como modelos `StreamInfo` tipados y conserva solo una clave compacta de fecha por video; no se crea un árbol `serde_json::Value` intermedio. La vista del reproductor almacena sus acciones por cuadro en una matriz fija en la pila, sin asignar un `Vec` temporal al dibujar los controles. La caché se serializa directamente desde esos modelos.

La reproducción espera hasta 3 segundos de datos al recuperarse de un underrun en Nano, y hasta 2 segundos en otros perfiles. El transporte HTTP de libmpv puede reintentar desconexiones TCP/TLS y respuestas 429/5xx hasta cinco veces, con un máximo de 30 segundos de espera de reconexión y un timeout de red de 30 segundos. En compilaciones de libmpv con libcurl, YouTube CDN usa opcionalmente solicitudes Range de 8 MiB; Nano reduce el buffer de libcurl a 128 KiB por conexión (con 2 MiB se medían unos 5 MiB adicionales de memoria privada por cada flujo, sin beneficio de amortiguación a 480p). Las opciones se ignoran de forma segura cuando esa versión no las ofrece. Las consultas de Invidious admiten hasta 8 segundos por petición; el cliente conserva límites más cortos de conexión (4 s) y primera respuesta (6 s). En reproducción se permite descartar cuadros antes de decodificarlos cuando la CPU no llega a tiempo, priorizando audio continuo sobre procesar cada cuadro. Nano mantiene el pool extra de superficies de hardware en 2 y la cola de presentación en 1 incluso al elegir manualmente más de 360p; por encima de 360p conserva hasta dos hilos de decodificación en lugar de imponer uno solo. El efecto visual ambiental del reproductor también se omite en Nano. El perfil puede ajustar límites dinámicamente según la memoria que informa el sistema. Los valores de perfil no incluyen la memoria de vídeo, el servidor de ventanas ni otros procesos.

| Recurso | Nano | Potato y Normal |
|---|---:|---:|
| Hilos de miniaturas activos como máximo | 1 | 2 |
| Solicitudes en espera como máximo | 4 | 12 |
| Imágenes decodificadas en cola | 1 | 2 |
| Búfer comprimido reutilizable por hilo | 16 KiB | 64 KiB |
| Inactividad para finalizar los hilos de navegación y miniaturas | 5 s | 30 s |
| Plazo para soltar texturas cuando se oculta toda la grilla | 5 s | 30 s |

## Evidencia disponible

Las cifras siguientes proceden de ejecuciones diferentes. No deben compararse como si fueran una única prueba.

### Interfaz bajo Xvfb/Mesa

Configuración documentada: escritorio virtual de 1024×768, ventana 800×600, procesos nuevos, directorios de datos vacíos, servidor local compatible con Invidious y miniaturas JPEG distintas. Se midió una ejecución por versión, sin vaciar la caché del sistema operativo.

| Medida | Revisión 8336f39 | Fase 12 |
|---|---:|---:|
| Ventana visible | 506 ms | 508 ms |
| Primer cuadro preparado con `NP_TIMING=1` | No instrumentado | 73 ms |
| RSS con una miniatura | 79,0 MiB | 78,7 MiB |
| RSS con veinte miniaturas | 86,5 MiB | 81,6 MiB |
| Pico observado hasta veinte | 86,5 MiB | 81,6 MiB |
| Tamaño de `np-cli` | 4 619 272 bytes | 4 690 824 bytes |
| Tamaño de `np-ui` | 9 531 120 bytes | 9 884 144 bytes |

El tiempo de primer cuadro preparado excluye presentación y espera del compositor. RSS supera el objetivo histórico de 60 MiB de esa prueba. Xvfb y Mesa por software no representan una GPU física y no permiten concluir nada sobre decodificación por hardware.

### Ciclos headless de libmpv

Una prueba antigua creó y destruyó el cliente repetidamente y pasó de 80,3 a 383,9 MiB. Una prueba posterior con una salida persistente registró 145,0, 157,2 y 157,8 MiB en los ciclos 1, 10 y 20. Las condiciones de salida cambiaron; no se puede atribuir todo el cambio a una sola optimización ni afirmar que no existan fugas.

Estas pruebas utilizan `NP_TEST_HEADLESS=1`, que activa audio nulo y desactiva la decodificación por hardware. No representan la reproducción normal en una GPU real.

### Nano: comparación de un ensayo de reproductor aislado

Una ejecución separada comparó el cliente inicial y el perfil Nano, midiendo RSS después de cada ciclo de reproducción. Se usó Linux, Xvfb, Mesa por software, audio nulo, libmpv API 2 y archivos locales 360p H.264/AAC. No se midió la interfaz egui completa.

| RSS | Ciclo 1 | Ciclo 10 | Ciclo 30 |
|---|---:|---:|---:|
| Configuración inicial | 109,4 MiB | 325,4 MiB | 481,1 MiB |
| Nano | 57,7 MiB | 75,3 MiB | 77,1 MiB |

Hubo una ejecución por variante. Los datos no prueban ausencia de fugas ni son una medición del consumo total de VoltTube durante una sesión de escritorio.

### Miniaturas y UI sintética

En una prueba separada con 241 miniaturas únicas, se registraron 78,2 MiB con una miniatura, 87,5 MiB con 121 y 94,7 MiB con 241. El crecimiento incluye texturas residentes.

El banco `np-ui --bench-ui` dibuja cuadros de egui con datos sintéticos. No realiza consultas de red, no reproduce vídeo y no mide la GPU. Sus artefactos sirven para comparar componentes de UI y asignadores, no para afirmar el coste de una sesión completa.

### Sesión completa en Windows con vídeo de YouTube (2026-12-31)

Ventana completa de np-ui (compilación de release empaquetada) en un Intel N100 con 4 GiB de RAM y Windows 11, reproduciendo `dQw4w9WgXcQ` a 480p H.264 con el perfil Nano (decodificación por software) y la resolución de red mediana del momento:

| Métrica | Reproducción (media de 45 s) | UI en reposo |
|---|---:|---:|
| Memoria privada | 96,3-99,0 MiB | 24,6 MiB |
| GPU total | 2,8-3,0 % | 0 % |
| CPU (sobre un núcleo) | 4,9-6,6 % | 0 % |

La serie de 45 segundos se estabiliza sin crecimiento y una sesión de 120 segundos reproduce el vídeo completo (213 s) sin fugas. Los límites Nano de demuxer (1 MiB delante, 128 KiB detrás) y de libcurl (128 KiB por conexión) son los que mantienen el proceso por debajo de 100 MiB: con 4 MiB de demuxer y 2 MiB de buffer por flujo la misma escena alcanzaba 110-112 MiB de memoria privada. La pista de audio y la de vídeo abren dos demuxers y dos conexiones, por eso cada límite se paga dos veces. Estas cifras corresponden a esta máquina y a esta red; no garantizan el mismo consumo en otros equipos.

## Objetivos, no garantías

| Objetivo de ingeniería | Cómo comprobarlo |
|---|---|
| Inicio frío razonable | Medir desde proceso nuevo hasta ventana visible y primer cuadro presentado, por separado. |
| CPU baja en reposo | Medir varios intervalos después de cargar la vista; no inferirlo solo porque la UI no programe un temporizador. |
| Memoria estable | Registrar RSS, PSS, memoria privada y memoria de GPU durante sesiones largas. |
| Cachés acotadas | Verificar los límites de texturas, disco, miniaturas y demuxer por separado. |
| Vídeo acelerado | Confirmar `hwdec-current`, cuadros descartados y el motor de vídeo del sistema. |
| Compatibilidad con equipos modestos | Repetir las mismas pruebas en hardware físico y anotar sistema, RAM, GPU, driver y resolución. |

Existe un criterio experimental de pico de 100 MiB para el perfil Nano en una prueba controlada. No es una garantía universal ni un límite impuesto al espacio de direcciones; la RAM de GPU y el servidor de ventanas se analizan por separado.

## Reproducir los benchmarks

Ejecuta los comandos desde `desktop-rs/` y usa la misma compilación, perfil, ventana, secuencia y fuente de medios en cada comparación.

### Banco sintético de interfaz

Linux:

```sh
NP_METRICS=1 NP_BENCH_PROFILE=nano target/release/np-ui --bench-ui
```

Windows PowerShell:

```powershell
$env:NP_METRICS='1'
$env:NP_BENCH_PROFILE='nano'
.\target\release\np-ui.exe --bench-ui
```

### Memoria y CPU de un proceso

Linux:

```sh
bash benchmarks/memory.sh PID 60 > memory.csv
```

Windows:

```powershell
.\benchmarks\memory.ps1 -ProcessId PID -Seconds 60 | Export-Csv memory.csv -NoTypeInformation
```

En Windows, `PeakWorkingSet64` es acumulado desde el inicio. No lo compares directamente con la memoria privada de Task Manager. En Linux, registra RSS, PSS y memoria privada por separado.

### Galería y arranque con datos locales

Desde `desktop-rs/`, usa un ejecutable sin marcador `portable`. Cada caso crea un perfil y un servidor X independientes. El servidor asigna una URL distinta a cada tarjeta y entrega el mismo JPEG sintético. El script desplaza la galería, comprueba cada archivo de caché y registra memoria del proceso tras seis segundos de reposo. La cantidad de archivos en disco no indica cuántas texturas hay en la GPU. El tiempo de arranque mide hasta preparar el primer cuadro y conserva la caché del sistema operativo.

```sh
cargo build --release --locked -p np-ui --features mpv
LP_NUM_THREADS=1 bash benchmarks/gallery.sh target/release/np-ui > gallery.csv
```

### Reproducción repetida

Las pruebas de `benchmarks/playback.sh` y `benchmarks/window.sh` requieren herramientas del sistema, libmpv y archivos locales de prueba. Usa medios propios o generados para la prueba. `NP_TEST_HEADLESS=1` es útil para aislar rutas de software, pero desactiva hardware decoding y audio real.

```sh
cargo build --locked -p np-ui --features mpv
NP_IDLE_SECONDS=60 NP_REST_EVERY=30 NP_CYCLES=30 bash benchmarks/window.sh target/debug/np-ui > window.csv
awk -f benchmarks/budget.awk window.csv
```

El script imprime la ruta temporal en la salida de error. Allí se guardan `idle.csv` con uso de CPU respecto de un núcleo y `rest.csv` con la memoria tras 17 segundos sin reproducción. Con `NP_REST_EVERY=30` se exige que libmpv se haya descargado tras el ciclo 30. El evaluador devuelve 0 si el pico queda por debajo de 100 MiB, 1 si lo alcanza o supera y 2 si la serie está incompleta o mal formada.

El script de ventana utiliza Xvfb, ImageMagick, FFmpeg con libx264, xdotool y util-linux. Puede comprobar patrones de vídeo, creación y cierre de ventanas e hilos; no representa una sesión de usuario normal. El límite de datos de proceso configurado por la prueba tampoco equivale a una máquina con esa cantidad de RAM física.

### Confirmar hardware decoding

Durante una reproducción normal, consulta el diagnóstico de mpv y confirma `hwdec-current`. En Linux, `vainfo` ayuda a conocer lo que expone VA-API; en Windows hay que confirmar D3D11VA en el reproductor y contrastarlo con herramientas del sistema. Un perfil guardado o `hwdec=auto-safe` no demuestra por sí mismo que el vídeo se esté decodificando en la GPU. Además, hasta 480p con H.264 el reproductor pide decodificación por software a propósito (ahorro de memoria y de GPU), así que `hwdec-current` puede leer `no` sin que haya ningún fallo.

## Cómo interpretar una posible fuga

RSS puede aumentar por bibliotecas compartidas, cachés, asignadores y páginas que el sistema puede recuperar. Para investigar una fuga se debe observar crecimiento de memoria privada después del calentamiento, repetir ciclos idénticos, separar mapas de memoria y controlar el número de procesos que comparten bibliotecas.

Un resultado estable durante treinta ciclos reduce incertidumbre, pero no demuestra que no existan fugas pequeñas o dependientes de otro proveedor. Repetir también con manifiestos adaptativos, pistas de audio externas y sesiones prolongadas.

Las URLs de miniatura se limitan a 4 KiB y cada descarga a 2 MiB; el decodificador limita las imágenes a 1280 × 720 y 4 MiB de asignación antes de reducirlas al tamaño visible. Los textos retenidos se limitan a 300 caracteres por título, 128 por autor, 160 por metadato visible y 4.096 por descripción de canal. Los IDs de video se limitan a 128 bytes, las URLs de pistas a 16 KiB y las de subtítulos a 8 KiB. Para JPEG selecciona una escala IDCT que cubre ambas dimensiones del destino. El progreso de reproducción se persiste cuando cambia al menos cinco segundos y se guarda la posición al cambiar de video o recibir un cierre del reproductor.

## Conclusión

Los datos disponibles muestran mejoras en algunas pruebas aisladas y también muestran que ciertas metas todavía no se cumplen o no están medidas. La documentación no debe convertir una medición puntual en una promesa universal. Toda nueva cifra debería incluir revisión de código, plataforma, perfil, carga, duración, métrica y si se usó hardware real o un entorno sintético.
