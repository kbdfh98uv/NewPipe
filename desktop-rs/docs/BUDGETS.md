# Objetivos potato pendientes de medición

- Inicio en frío hasta primer cuadro inferior a 1 s.
- Tras cargar miniaturas, medir RSS inferior a 60 MiB (ideal 50) y CPU cercana a cero durante 60 s sin entrada.
- LRU de texturas 16 MiB, disco 100 MiB, dos trabajadores y tamaño máximo 320×180.
- 1080p con VA-API o D3D11VA sin lectura de cuadros por CPU. Demuxer 20 MiB por delante y 8 MiB por detrás. Registrar el decodificador efectivo.

## Comparación en Xvfb y Mesa

Mismo escritorio virtual de 1024×768, ventana 800×600, procesos nuevos y directorios de datos vacíos. Servidor local compatible con Invidious con imágenes JPEG distintas por URL. Buscar un resultado, después veinte incluyendo el anterior y recorrer la lista completa. Leer VmRSS y VmHWM de /proc/PID/status tras cargar la caché. Para la ventana visible se midió desde el lanzamiento hasta xdotool search --sync --onlyvisible. Una ejecución por versión, sin purgar la caché del sistema.

| Medida | 8336f39 | Fase 12 |
|---|---:|---:|
| Ventana visible | 506 ms | 508 ms |
| Primer cuadro preparado, NP_TIMING=1 | sin instrumentar | 73 ms |
| RSS con una miniatura | 79,0 MiB | 78,7 MiB |
| RSS con veinte | 86,5 MiB | 81,6 MiB |
| Pico observado hasta veinte | 86,5 MiB | 81,6 MiB |
| np-cli, bytes | 4 619 272 | 4 690 824 |
| np-ui, bytes | 9 531 120 | 9 884 144 |

El tiempo de preparación excluye presentación y espera del compositor. No se midió con caché del SO fría. RSS supera el objetivo. No extrapolar a una GPU física.

### Estrés de desarrollo

Con una URL local H.264 de 20 segundos, desde un directorio de prueba, ejecutar el ejemplo stress con --features mpv y NP_TEST_HEADLESS=1. Realiza 20 ciclos de reproducción, 400 llamadas a QuickJS y 400 escrituras y consultas de historial. Requiere /proc en Linux. El perfil de prueba desactiva hwdec y usa audio nulo. En las primeras pruebas crear y destruir el cliente cada vez creció de 80,3 a 383,9 MiB. La prueba posterior de controles con salida persistente dio 145,0, 157,2 y 157,8 MiB en ciclos 1, 10 y 20. Cambiaron las condiciones de salida, por lo que no se puede atribuir todo el ahorro a una optimización. No demuestra ausencia de fugas. Falta estrés largo de pistas adaptativas que recrean el cliente.

En una prueba separada de UI con 241 miniaturas únicas se registraron 78,2, 87,5 y 94,7 MiB al cargar 1, 121 y 241. El aumento incluye texturas residentes. La prueba unitaria de expulsión introduce 500 texturas en una caché de una entrada.

## Nano · primera iteración

Las cifras anteriores corresponden a versiones históricas. Los valores actuales están en README.md. Se mantiene el objetivo de 60 MiB de RSS al navegar y 150 MiB a 360p en el equipo físico de referencia.

Medición Linux con Xvfb, Mesa por software, audio nulo, libmpv API 2, compilación de desarrollo y archivos locales 360p H.264 y AAC separados. Se crea y destruye el reproductor por ciclo. Se mide RSS después de destruirlo, sin interfaz egui. Se comparó e17b8df con Nano de 3c412f3. La espera de 700 ms en el segundo caso admite extensión si todavía no cargó el video.

| RSS en MiB | Ciclo 1 | Ciclo 10 | Ciclo 30 |
|---|---:|---:|---:|
| Inicial | 109,4 | 325,4 | 481,1 |
| Nano | 57,7 | 75,3 | 77,1 |

Una ejecución por variante. En un ensayo intermedio con malloc_trim y sin limitar arenas el ciclo 30 terminó en 174,2 MiB. Nano limita a dos las arenas de glibc si el usuario no fijó MALLOC_ARENA_MAX. Windows no usa estas funciones. El cambio de RSS no demuestra ausencia de fugas ni se puede extrapolar al reproductor completo.

Para repetir, compilar con cargo build --locked -p np-cli --features mpv --example stress. Ejecutar desde un directorio de prueba, con DISPLAY válido, rutas absolutas y material local propio de al menos cinco segundos. Omitir el segundo archivo para probar reutilización del reproductor. El ejemplo escribe stress.db en el directorio de trabajo.

```sh
NP_TEST_HEADLESS=1 NP_STRESS_NANO=1 "$BIN/stress" "$VIDEO" "$AUDIO"
bash benchmarks/memory.sh "$PID" 60 > memoria.csv
```

El segundo comando se ejecuta desde desktop-rs con el PID de la interfaz. La CPU se estima por intervalos de un segundo y el intercambio de páginas es acumulado de todo el sistema. Comparar ventana, controlador y secuencia equivalentes. Registrar RSS, PSS y memoria privada por separado. En un equipo de 1 GB probar una hora sin paginación sostenida, al menos 100 MiB disponibles, menos de 1 % de cuadros perdidos en archivo local y menos de 10 MiB de crecimiento privado entre ciclos 10 y 30. Repetir con aceleración real y sin NP_TEST_HEADLESS.

## Banco de pruebas de VoltTube

Desde desktop-rs, usar una compilación idéntica en cada comparación. En Linux hacen falta libmpv.so.2, ffmpeg con libx264, X11 o Xvfb y un controlador GL. Los vídeos sintéticos y el audio silencioso se generan fuera de la aplicación.

```sh
NP_METRICS=1 NP_BENCH_PROFILE=nano target/release/np-ui --bench-ui
xvfb-run -a -s '-screen 0 1024x600x24' benchmarks/playback.sh | tee playback.log
benchmarks/memory.sh "$PID" 60 > idle.csv
benchmarks/graphics.sh "$PID"
```

En Windows ejecutar desde PowerShell con el PID de np-ui.

```powershell
$env:NP_METRICS='1'
$env:NP_BENCH_PROFILE='nano'
.\np-ui.exe --bench-ui
.\benchmarks\memory.ps1 -ProcessId (Get-Process np-ui).Id -Seconds 60 | Export-Csv idle.csv -NoTypeInformation
```

Los artefactos metrics de Actions contienen instantáneas acumuladas por fase en tres perfiles, con 90 cuadros alternando 1024×600 y 1366×768. El ensayo usa egui sin ventana, sin red y sin GPU. Las diferencias incluyen el asignador, la carga de bibliotecas y el trabajo diferido. Los bytes de textura de egui representan tamaño lógico. GPU dedicada, memoria compartida y RSS pueden solaparse. Datos ausentes indican que el controlador o el sistema no informan el contador.

playback.sh mide avance, descartes y hwdec-current durante diez segundos a cada resolución y compara 30 ciclos con y sin reutilización de mpv. NP_CYCLES=90 prolonga ambos ensayos. Se alternan dos rutas de audio externas y se verifica la ruta cargada. La alerta requiere crecimiento privado superior a 10 MiB desde el ciclo 10 y cuatro medias crecientes de cinco muestras al final. Repetir aislado y revisar Private_Dirty en Linux si cambió el número de procesos que comparten bibliotecas. Una alerta requiere investigación. Un resultado estable no descarta fugas pequeñas.

En la primera ejecución con dos procesadores lógicos o menos se mantiene 480p incluso con mucha RAM, salvo que corresponda Nano. Los ajustes guardados tienen prioridad. En Nano el atlas empieza con un ancho máximo de 2048, las miniaturas pendientes fuera de pantalla se cancelan entre etapas y el demuxer anticipa seis segundos. Durante la reproducción en primer plano, con menos de 256, 128 o 64 MiB disponibles, la caché de texturas se recorta a 2, 1 o 0 MiB respectivamente. Una petición de red ya iniciada puede tardar hasta el timeout. El perfil de VA-API se consulta fuera del hilo gráfico en Linux. En Windows se aprende del decodificador que comunica mpv durante la reproducción. Confirmar siempre hwdec-current y los cuadros descartados en el equipo real.

Para JPEG grandes, el decodificador zune-jpeg ya incluido por image usa la menor escala IDCT nativa que cubra el recuadro. Un JPEG de 1280×720 se convierte a RGB de 160×90 en Nano, 43 200 bytes de salida frente a 2 764 800 bytes de RGB completo. Es una comparación del búfer de salida, no de la memoria total del decodificador. En JPEG incompatibles, PNG y WebP sigue vigente el camino limitado de image. La cancelación se comprueba también entre lecturas de hasta 16 KiB.

## Aperturas repetidas y salida de vídeo

En Linux con DISPLAY, Nano solicita OpenGL si libEGL está disponible. La interfaz ya usa OpenGL. Se mantiene el despachador EGL cargado porque descargarlo y volverlo a cargar interrumpió la imagen al undécimo vídeo con Mesa en Xvfb. NP_MPV_AUTO_GPU=1 conserva la elección automática de mpv. No se impone este cambio a Windows ni a los otros perfiles. En Nano con glibc se limita el número de arenas a una y el umbral mmap a 128 KiB si el usuario no fijó las variables correspondientes. En modo solo audio de Nano los límites de caché son 2 MiB por delante y hasta 1 MiB por detrás.

El cliente de mpv se destruye al terminar. En Linux, a partir de la segunda apertura se conserva una referencia al módulo dinámico. Esto aumenta el RSS tras el segundo cierre porque quedan mapeadas bibliotecas. Su finalidad es evitar acumulación de memoria privada por cargas y descargas sucesivas. Las páginas limpias de archivos se pueden recuperar bajo presión. No se mantiene el decodificador ni una ventana de mpv en segundo plano. La presencia de libmpv en maps ya no indica por sí misma que haya reproducción activa.

Prueba de la ventana X11 desde desktop-rs, con Xvfb, ImageMagick, ffmpeg con libx264, xdotool, util-linux y libmpv API 2.

```sh
cargo build --locked -p np-ui --features mpv
CORES=0,1 NP_CYCLES=75 benchmarks/window.sh target/debug/np-ui >window.csv
```

Ajustar CORES según la afinidad disponible u omitirlo. El script rechaza la modalidad portable para proteger la biblioteca, crea una base temporal, sirve datos sintéticos por loopback y simula clics en una pantalla de 1024×600 con escala 1. Examina los colores del patrón central para detectar vídeo negro y comprueba que al cerrar vuelva la cantidad inicial de hilos. Guarda el CSV en la salida estándar y escribe la ubicación de las muestras adicionales en stderr. El límite de datos de 640 MiB del proceso no equivale a una máquina de 1 GB. Comparar crecimiento tras calentamiento con las demás aplicaciones gráficas cerradas. Private_Dirty es más útil que las páginas privadas totales cuando otros procesos comparten bibliotecas.

## Nano y objetivo de 100 MiB

El criterio es un pico del proceso completo inferior a 102400 KiB, incluyendo páginas compartidas. No se limita artificialmente el espacio de direcciones ni se fuerza al SO a paginar la aplicación. La RAM de la GPU y el servidor gráfico se deben investigar aparte. No hay garantía universal de cumplimiento.

Nano nuevo a 360p usa 4 MiB delante y 1 detrás por demuxer, un hilo de decodificación por software y dos superficies de reserva para hwdec. Los topes por demuxer pueden multiplicarse al usar audio externo. Los perfiles existentes conservan el tamaño de caché elegido. Para aplicar los nuevos valores a uno existente, seleccionar de nuevo Nano y guardar. En conexiones irregulares puede convenir aumentar el búfer. El reproductor descarta las otras miniaturas de búsqueda y deja sus copias de disco disponibles.

Con un np-ui fuera del directorio portable, ejecutar desde desktop-rs:

```bash
NP_CYCLES=30 bash benchmarks/window.sh /ruta/a/np-ui > window.csv
awk -f benchmarks/budget.awk window.csv
```

La segunda orden devuelve 0 bajo el objetivo, 1 al alcanzarlo o superarlo y 2 ante una serie incompleta o incorrecta. Para medir en Windows, benchmarks/memory.ps1 incluye PeakWorkingSet64 acumulado desde el arranque. No comparar el total con la memoria privada de Task Manager. El ensayo de componentes sin ventana tampoco mide el reproductor.

En Linux, la interfaz da 5 segundos de margen en Nano y 30 segundos en los demás perfiles tras cerrar el cliente. Si no arrancó otro vídeo, suelta la referencia al módulo dinámico y pide a glibc que devuelva páginas libres. La caché de EGL se conserva. Solo se programa una reactivación al vencer el plazo, sin mantener un temporizador periódico. No se intenta descargar bibliotecas requeridas por un cliente activo.

Para probar también la liberación y la reapertura en Linux con Nano, añadir NP_REST_EVERY=3 a la orden de window.sh. Después de cada tercer cierre el ensayo deja pasar 17 segundos, añade una muestra a rest.csv en el directorio temporal y verifica que libmpv ya no figure en los mapas del proceso. Las demás muestras siguen en el CSV principal, con la misma comprobación de colores al reproducir.


## Límites de la revisión posterior a bd519ec

| Recurso | Nano | Potato y Normal |
|---|---:|---:|
| Hilos de miniaturas activos como máximo | 1 | 2 |
| Solicitudes en espera como máximo | 4 | 12 |
| Imágenes decodificadas en cola | 1 | 2 |
| Búfer comprimido reutilizable por hilo | 16 KiB | 64 KiB |
| Inactividad para finalizar cada hilo de miniaturas | 5 s | 30 s |
| Plazo para soltar texturas cuando se oculta toda la grilla | 5 s | 30 s |

Al abrir el reproductor, Nano puede descartar de inmediato las portadas cargadas y conservar solo el color de la iluminación ambiental. Las operaciones de red o disco que siguen en curso pueden retrasar la salida de los hilos.

Estos valores configuran límites internos. Las mediciones anteriores corresponden a otras revisiones. Queda pendiente medir el consumo total de esta versión en Linux y Windows.
