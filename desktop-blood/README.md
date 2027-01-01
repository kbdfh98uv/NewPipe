# VoltTube en Blood

Cliente de escritorio de VoltTube para la rama `blood-port`. El ejecutable `npb` abre la ventana o ejecuta comandos de terminal. Todo el código propio de la aplicación está en archivos `.blood`, incluidos los eventos de GTK, el dibujo vectorial, la sesión de SQLite y el control de mpv. Las pruebas de integración usan Python y el script de compilación usa el shell.

El cliente enlaza bibliotecas nativas del sistema mediante la interfaz de funciones externas de Blood. [GTK](gtk_api.blood), GLib, GDK Pixbuf, Cairo, [SQLite](sqlite.blood) y [libmpv](mpv.blood) siguen siendo dependencias externas. Las declaraciones de la interfaz binaria se probaron en Linux de 64 bits. El programa no necesita un ejecutable ni una biblioteca de VoltTube en Rust.

**Plataforma probada** · Linux x86-64 con X11 virtual. Para usar el reproductor integrado en una sesión Wayland, iniciá la aplicación con `GDK_BACKEND=x11` bajo XWayland. El proyecto Android y la versión Rust se mantienen por separado.

## Arranque rápido

Si descargaste el paquete Linux x86-64, descomprimilo en un directorio con permiso de escritura. En Debian 13 instalá las bibliotecas del sistema y ejecutá el binario desde esa carpeta.

```sh
sudo apt install libgtk-3-0t64 libmpv2 libsqlite3-0 ca-certificates yt-dlp
./npb
```

El reproductor carga `libmpv.so.2` al abrir el primer vídeo y la conserva hasta salir. Se puede explorar la biblioteca o buscar sin esta biblioteca multimedia. Tanto los comandos como la ventana requieren GTK 3 y SQLite.

El binario requiere una CPU x86-64-v3 y glibc 2.34 o posterior. El archivo vacío `portable` indica que la biblioteca va junto al ejecutable. Para abrir otra base sin mover archivos, usá `NP_DB=/ruta/newpipe.db ./npb`.

## Compilar el código fuente

La versión fijada en `package.lock` es **Blood 0.0.29**. Con otra versión prealfa pueden cambiar la sintaxis y el formato de las dependencias. La primera compilación necesita red para obtener los paquetes de Blood y AWS-LC. En Debian 13 o Ubuntu 24.04, con Clang 16 o posterior, ejecutá lo siguiente desde `desktop-blood/`.

```sh
sudo apt install clang libgtk-3-dev libmpv2 libsqlite3-dev git curl ca-certificates
curl -fsSL https://blood-lang.org/install.sh -o /tmp/install-blood.sh
sh /tmp/install-blood.sh --version 0.0.29
export PATH="$HOME/.blood/bin:$PATH"
./build.sh test
./build.sh build
./npb
```

`./build.sh dev` compila sin optimizar. El enlazador tiene que encontrar los paquetes de desarrollo de GTK 3 y SQLite. Para equipos más antiguos, probá `BLOOD_CPU=generic ./build.sh build` desde una máquina que pueda ejecutar el compilador.

## Usar la ventana

- **Ctrl+K** o **Ctrl+L** enfoca el buscador. Escribí texto, una URL de vídeo, un enlace a `/channel/UC…` o `/playlist?list=…`. También podés usar `info:ID`, `channel:ID` y `playlist:ID`.
- Elegí una de las nueve categorías de **Explorar** para buscar ese tema. **☰** expande o contrae el menú. Por debajo de 900 píxeles de ancho la navegación pasa al pie. El logotipo vuelve al inicio. La sección **Canales** reúne las suscripciones, grupos y novedades. **Biblioteca** reúne la cola, las listas y el historial.
- En **Cuadrícula**, pulsá una miniatura o el título para reproducir. El avatar abre el canal cuando el proveedor lo identifica. El botón **⋮** abre la ficha para ver la descripción, consultar comentarios, abrir el canal, guardar el vídeo o pasarlo a la cola. En **Lista**, cada fila abre la ficha. El cambio de vista conserva la página y la consulta.
- En el reproductor, **⋮** despliega acciones adicionales, incluida la opción de detener. Con suficiente ancho, **Más vídeos** y **Comentarios** comparten un lateral. El modo cine amplía el vídeo. El minirreproductor reutiliza la ventana y solicita que permanezca encima de las demás. El gestor de ventanas decide si respeta esa solicitud. Si volvés a los resultados, la reproducción sigue en segundo plano. Entrá en **Reproductor** para regresar. La cola admite 256 vídeos y avanza al terminar la reproducción. Al cerrar el cliente se vacía.
- Hacé clic o arrastrá en la barra de progreso para saltar dentro de un vídeo con duración conocida. Con **⚙** elegí la resolución, la pista de audio o los subtítulos anunciados por el proveedor para ese vídeo. Las pistas de audio externas se combinan con pistas de vídeo sin sonido. Una pista de vídeo con audio incorporado requiere volver a **Audio automático**. El cambio de pista recarga el reproductor e intenta conservar posición, volumen, pausa, velocidad y subtítulos, sin repetir la entrada del historial.
- En **Lista o grupo**, escribí un nombre y pulsá **Guardar** para añadir el vídeo a una lista. Si dejás el campo vacío se usa **Ver más tarde**. Para quitar un elemento, abrí la lista, activá la eliminación y pulsá el vídeo.
- Para agrupar canales, escribí el nombre del grupo y pulsá **Suscribirme**. Al pulsar **Suscrito ✓** con el campo vacío se elimina la suscripción local. Con un nombre se añade el canal a ese grupo. Ninguna de estas acciones modifica una cuenta de YouTube.
- **Actualizar feed** consulta hasta diez vídeos por canal, con un máximo de 60 resultados. **Último feed** recupera los resultados de la sesión. La caché de miniaturas JPEG y PNG conserva hasta 96 entradas y respeta el límite de bytes comprimidos. Las imágenes decodificadas consumen memoria adicional.
- Los botones de perfil, resolución y audio afectan a la próxima reproducción. **Guardar ajustes** conserva los cambios. El progreso se registra durante la reproducción y al detener o cerrar el reproductor.

| Tecla | Acción |
|---|---|
| Ctrl+G | Alternar cuadrícula y lista de vídeos |
| Espacio | Pausa o reanudación |
| ← / → | Retroceder o avanzar cinco segundos |
| ↓ / ↑ / M | Bajar volumen, subirlo o silenciar |
| S | Recorrer siete velocidades entre 0,5× y 2× |
| O | Mostrar u ocultar los selectores de pistas |
| A / C | Cambiar audio disponible en mpv o alternar subtítulos |
| F / F11 | Pantalla completa |
| Esc | Salir del minirreproductor o de pantalla completa, o volver |
| Ctrl+Q | Cerrar la aplicación |

## Fuentes y preferencias

Por defecto se consulta YouTube directamente. Para los comentarios, las respuestas y la paginación remota hace falta una instancia de Invidious. Podés indicar el origen HTTPS con el botón del proveedor o con `NP_INSTANCE`. Las instancias reciben las consultas y los identificadores solicitados. Utilizá servidores de confianza. Se acepta HTTP para una instancia local en `localhost`, `127.0.0.1` o `[::1]` indicada al arrancar.

```sh
NP_INSTANCE=http://127.0.0.1:3000 ./npb
NP_PROFILE=nano NP_AUDIO_ONLY=1 ./npb
```

| Variable | Efecto |
|---|---|
| `NP_DB` | Ruta de SQLite. Por defecto se usa `newpipe.db` en el directorio actual o en la carpeta portable. |
| `NP_INSTANCE` | Origen de Invidious. Un valor vacío selecciona YouTube. |
| `NP_PROFILE` | `nano` (360p y búfer reducido), `potato` (480p) o `normal` (1080p). |
| `NP_HEIGHT` | Límite de resolución para pistas explícitas, entre 144 y 4320. |
| `NP_AUDIO_ONLY` | `1` para solo audio, `0` para vídeo y audio. |
| `NP_HEADLESS` | `1` usa salidas nulas de libmpv para probar la decodificación. |

Las variables tienen prioridad sobre el archivo `<ruta de la base>.settings.json`. Si falta, se leen los campos compatibles de `settings.json` de Rust. VoltTube en Blood escribe su propio archivo al guardar ajustes.

En **Ajustes** elegí Nano, Potato o Normal y la resolución máxima. El códec preferido desempata cuando hay pistas compatibles a la misma altura. La detección de aceleración se delega en la selección automática de mpv al abrir el siguiente vídeo. Su disponibilidad depende del sistema, del códec y de la salida de vídeo.

| Control | Efecto |
|---|---|
| Retroceso | Reserva de mpv para retroceder, entre 0 y 8 MiB. |
| Demux | Datos que puede adelantar el demultiplexor, entre 1 y 24 MiB. |
| Miniaturas | Límite de datos comprimidos en memoria, entre 1 y 24 MiB. Guardá y reiniciá para aplicar un cambio. |

El dibujo 2D utiliza Cairo y la reproducción integrada utiliza la salida X11 de mpv. Para evitar inicializar otro renderizador, el cliente establece `GDK_GL=disable` antes de crear la ventana si la variable está sin definir. Un valor establecido por el usuario tiene prioridad.

## Terminal y respaldos

```sh
./npb --help
./npb search "ciencia y tecnología"
./npb search:2 "ciencia"
./npb info ID
./npb play ID
./npb channel UC_ID
./npb playlist PL_ID
./npb comments ID
./npb subscribe UC_ID "Nombre del canal" "Ciencia"
./npb feed
./npb save ID "Favoritos"
./npb list "Favoritos"
./npb history
./npb export-backup copia.zip
NP_DB=restaurada.db ./npb import-backup copia.zip
```

Las consultas devuelven JSON. Una búsqueda sin comando, por ejemplo `./npb astronomía`, conserva las filas TSV del primer prototipo. Los enlaces directos HTTP(S) que reproduzcas pueden quedar guardados en el historial. No compartas URLs firmadas, tu base ni la salida de `info` sin revisarlas.

**Importar reemplaza el contenido de la base de destino.** Cerrá las demás ventanas y conservá una copia. El ejemplo importa en una base diferente. Se admite un ZIP con `newpipe.db` de Room 2 a 9 y una base de hasta 64 MiB. El programa migra sobre una copia en memoria, verifica la versión, la integridad y las claves foráneas, y usa la API de copia de SQLite para publicar el resultado. La exportación exige un archivo de destino nuevo e incluye únicamente la base Room v9.

## Verificación

```sh
sudo apt install ffmpeg python3 xvfb xauth xdotool fonts-dejavu-core
./build.sh test
./build.sh build
xvfb-run -a python3 tests/integration.py --gui
```

Las pruebas de integración generan vídeo y audio silencioso con FFmpeg, arrancan un servidor local de prueba y trabajan en un directorio temporal. Cubren la CLI, reproducción y recuperación tras un HTTP 404, pistas separadas, solo audio, restauración de respaldos y los ocho esquemas Android del repositorio. La prueba gráfica abre GTK, verifica los colores y las posiciones de las nueve categorías, busca, comprueba que libmpv se carga al pulsar la miniatura y verifica la ventana a 800 × 540. También pausa, salta en la barra, cambia de resolución, carga un subtítulo local, abre los comentarios, activa y restaura el minirreproductor y vuelve a los resultados. Al cerrar, comprueba la posición guardada y que el historial contenga una sola reproducción. Sin `--gui` se omite la ventana. El flujo de [CI para Linux](../.github/workflows/blood-desktop.yml) ejecuta estos pasos.

## Límites conocidos

Esta versión es experimental. Los cambios de YouTube y de cada instancia pueden afectar a la extracción. El reproductor puede recurrir a `yt-dlp` instalado en el sistema para las URL canónicas de YouTube. En manifiestos adaptativos la calidad efectiva depende de libmpv. La verificación local con un proveedor de prueba no garantiza la disponibilidad de una instancia pública, la salida de audio física ni el rendimiento de una GPU concreta.

La referencia visual es [np-ui en la revisión e97315f](../desktop-rs/crates/np-ui/src/browse.rs). La tipografía, el ajuste de texto, las barras de desplazamiento y algunos menús dependen de GTK. Las listas y los grupos se abren como vistas independientes. El lateral del reproductor muestra los demás vídeos de la consulta. La interfaz ofrece opciones propias de memoria y resolución.

Quedan diferencias funcionales con Rust, entre ellas la traducción y personalización avanzada de subtítulos, el temporizador, las estadísticas detalladas, la caché persistente de novedades y miniaturas, los extractores JavaScript personalizados y el empaquetado para Windows. La selección manual se limita a las pistas compatibles recibidas del proveedor. Los manifiestos y las pistas internas se gestionan en libmpv.
