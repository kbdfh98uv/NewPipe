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
