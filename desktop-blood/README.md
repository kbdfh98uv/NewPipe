# VoltTube en Blood

Port de escritorio del [cliente Rust de VoltTube](../desktop-rs/README.md), en la rama `blood-port`. Un solo ejecutable, `npb`, abre la ventana o ejecuta comandos de terminal. La navegación, las peticiones HTTP, el análisis de metadatos, la selección de pistas y las operaciones de biblioteca están escritos en Blood. Los tres archivos de [native/](native/) conectan el programa con GTK 3, libmpv y SQLite mediante la interfaz C de Blood.

**Plataforma probada** · Linux x86-64 con X11 virtual. Para usar el reproductor integrado en una sesión Wayland, iniciá la aplicación con `GDK_BACKEND=x11` bajo XWayland. El proyecto Android y la versión Rust se mantienen por separado.

## Arranque rápido

Si descargaste el paquete Linux x86-64, descomprimilo en un directorio con permiso de escritura. En Debian 13 instalá las bibliotecas del sistema y ejecutá el binario desde esa carpeta.

```sh
sudo apt install libgtk-3-0t64 libmpv2 libsqlite3-0 ca-certificates yt-dlp
./npb
```

El binario requiere una CPU x86-64-v3 y glibc 2.34 o posterior. El archivo vacío `portable` indica que la biblioteca va junto al ejecutable. Para abrir otra base sin mover archivos, usá `NP_DB=/ruta/newpipe.db ./npb`.

## Compilar el código fuente

La versión fijada en `package.lock` es **Blood 0.0.29**. Con otra versión prealfa pueden cambiar la sintaxis y el formato de las dependencias. La primera compilación necesita red para obtener los paquetes de Blood y AWS-LC. En Debian 13 o Ubuntu 24.04, con Clang 16 o posterior, ejecutá lo siguiente desde `desktop-blood/`.

```sh
sudo apt install clang pkg-config libgtk-3-dev libmpv-dev libsqlite3-dev git curl ca-certificates
curl -fsSL https://blood-lang.org/install.sh -o /tmp/install-blood.sh
sh /tmp/install-blood.sh --version 0.0.29
export PATH="$HOME/.blood/bin:$PATH"
./build.sh test
./build.sh build
./npb
```

`./build.sh dev` compila sin optimizar. El script usa `tools/gtk-clang` para pasar las rutas de cabeceras de GTK que informa `pkg-config`. Si ya exportaste `BLOOD_CC`, tu compilador debe incluir esas rutas. Para equipos más antiguos, probá `BLOOD_CPU=generic ./build.sh build` desde una máquina que pueda ejecutar el compilador.

## Usar la ventana

- **Ctrl+K** o **Ctrl+L** enfoca el buscador. Escribí texto, una URL de vídeo, un enlace a `/channel/UC…` o `/playlist?list=…`. También podés usar `info:ID`, `channel:ID` y `playlist:ID`.
- Abrí un resultado para ver su descripción, reproducirlo, consultar comentarios, abrir su canal o pasarlo a la cola. La cola admite 256 vídeos y avanza al terminar la reproducción. Al cerrar el cliente se vacía.
- En **Lista o grupo**, escribí un nombre y pulsá **Guardar** para añadir el vídeo a una lista. Si dejás el campo vacío se usa **Ver más tarde**. Para quitar un elemento, abrí la lista, activá la eliminación y pulsá el vídeo.
- Para agrupar canales, escribí el nombre del grupo y pulsá **Suscribirme**. Al pulsar **Suscrito ✓** con el campo vacío se elimina la suscripción local. Con un nombre se añade el canal a ese grupo. Ninguna de estas acciones modifica una cuenta de YouTube.
- **Novedades** consulta hasta diez vídeos por canal, con un máximo de 60 resultados. Las miniaturas JPEG y PNG se reutilizan en una caché de memoria de hasta 2 MiB por sesión.
- Los botones de perfil, resolución y audio afectan a la próxima reproducción. **Guardar ajustes** conserva los cambios. El progreso se registra durante la reproducción y al detener o cerrar el reproductor.

| Tecla | Acción |
|---|---|
| Espacio | Pausa o reanudación |
| ← / → | Retroceder o avanzar cinco segundos |
| ↓ / ↑ / M | Bajar volumen, subirlo o silenciar |
| S | Alternar velocidad entre 1× y 1,5× |
| A / C | Cambiar audio disponible en mpv o alternar subtítulos |
| F / F11 | Pantalla completa |
| Esc | Salir de pantalla completa o volver |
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

Las pruebas de integración generan vídeo y audio silencioso con FFmpeg, arrancan un servidor local de prueba y trabajan en un directorio temporal. Cubren la CLI, reproducción y recuperación tras un HTTP 404, pistas separadas, solo audio, restauración de respaldos y los ocho esquemas Android del repositorio. La prueba gráfica abre GTK, busca, carga una miniatura, reproduce, pausa, cierra y comprueba el progreso guardado. Sin `--gui` se omite la ventana. El flujo de [CI para Linux](../.github/workflows/blood-desktop.yml) ejecuta estos pasos.

## Límites conocidos

Esta versión es experimental. Los cambios de YouTube y de cada instancia pueden afectar a la extracción. El reproductor puede recurrir a `yt-dlp` instalado en el sistema para las URL canónicas de YouTube. En manifiestos adaptativos la calidad efectiva depende de libmpv. La verificación local con un proveedor de prueba no garantiza la disponibilidad de una instancia pública, la salida de audio física ni el rendimiento de una GPU concreta.

Quedan fuera de esta versión el empaquetado para Windows, la carga de extractores JavaScript personalizados, la selección manual de todas las pistas externas, la traducción de subtítulos y la caché persistente de novedades del cliente Rust.
