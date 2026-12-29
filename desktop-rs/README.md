# VoltTube · Cliente nativo de YouTube

Prototipo nativo GPL-3.0-or-later. egui/eframe con glow y libmpv API 2 por carga dinámica. El perfil potato limita el demuxer a 16 MiB delante y 8 detrás, las texturas a 8 MiB y el disco a 100 MiB. Se respetan los ajustes guardados. La reproducción automática empieza desactivada.

## Arch Linux x86_64

Usar una sesión X11 o XWayland. Instalar también el controlador VA-API adecuado para la GPU.

```bash
sudo pacman -S --needed base-devel git rust cmake mpv libxkbcommon libglvnd libx11 libxext libxcursor libxi libxrandr libva-utils
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe/desktop-rs
bash packaging/linux/build.sh
vainfo
cd target/package
./np-ui
```

Para crear un paquete local ejecutar desde desktop-rs
`(cd packaging/linux && makepkg -si)`. Ejecutar los programas desde un directorio de datos privado y escribible.

## Windows x64 MSVC

Instalar Git, Rust estable con rustup, CMake y Visual Studio Build Tools con C++ y Windows SDK. En Developer PowerShell:

```powershell
git clone --single-branch -b rust-desktop https://github.com/kbdfh98uv/NewPipe.git
cd NewPipe/desktop-rs
rustup default stable-x86_64-pc-windows-msvc
.\packaging\windows\package.ps1 -MpvDll C:\mpv\libmpv-2.dll
cd target\package
.\np-ui.exe
```

El ZIP Windows de CI incluye libmpv-2.dll x64. Ver [empaquetado](packaging/windows/README.md). En Linux se busca libmpv.so.2 del sistema. No se necesita biblioteca de importación ni cabeceras para los bindings declarados en Rust. Sin el feature mpv se puede compilar y usar la biblioteca y el buscador sin reproducción.

## Uso

Los datos locales son settings.json, newpipe.db y thumbnails/ en el directorio de trabajo. El modo automático funciona con el campo de servidor vacío. La CLI comparte los ajustes salvo que se defina NP_INSTANCE (Bash `export NP_INSTANCE=http://localhost:3000`, PowerShell `$env:NP_INSTANCE='http://localhost:3000'`). La instancia recibe consultas e identificadores. Consultar el [contrato de scripts](docs/CLI.md).

- Ctrl+K activa la búsqueda. Pulsar un resultado para reproducirlo o añadirlo a Favoritos.
- Suscripciones acepta un ID de canal y un grupo. Pulsar un canal consulta sus vídeos bajo demanda. Biblioteca muestra playlists locales e historial.
- Espacio pausa, izquierda/derecha saltan cinco segundos, arriba/abajo ajustan volumen, F alterna pantalla completa y A cambia el vídeo. Si se abrió una pista exclusivamente de audio, volver a abrir el vídeo con solo audio desactivado.
- Abrir Diagnóstico para consultar RSS, texturas y propiedades de mpv. La vista se actualiza con eventos.

Desde el paquete, sustituir los identificadores por valores reales:

```bash
./np-cli search Rust
./np-cli info VIDEO_ID
./np-cli channel CHANNEL_ID
./np-cli play VIDEO_ID
./np-cli play https://example.org/video.mp4
./np-cli export-backup copia.zip
./np-cli import-backup copia.zip
```

La URL de ejemplo es ilustrativa. Cerrar la UI y conservar una copia antes de importar. La importación reemplaza la base completa después de validar Room v9, integridad y claves externas. Límite descomprimido de 512 MiB. La exportación crea un ZIP nuevo con newpipe.db, sin preferencias Android. Acepta versiones 2 a 9 y migra sobre copia temporal. El historial se registra al enviar la reproducción a mpv.

## Validación

Desde desktop-rs:

```bash
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo build --locked --workspace --release --features mpv
```

[Arquitectura](docs/ARCHITECTURE.md) · [Presupuestos](docs/BUDGETS.md) · [Dependencias](docs/DEPENDENCIES.md)

Solo se procesan enlaces directos y manifiestos compatibles. La disponibilidad depende del proveedor. El selector limita pistas explícitas, mientras que libmpv gestiona la calidad interna de manifiestos adaptativos. El cliente no realiza descifrado de firmas. La detección y los límites de reconexión se describen en docs/ARCHITECTURE.md.

Ver docs/BUDGETS.md para mediciones comparables. El RSS de 81,6 MiB con veinte miniaturas excede el objetivo. NP_TEST_HEADLESS=1 se reserva para pruebas con audio nulo. Falta validar aceleración, audio físico, restauración de respaldos personales, servidores externos y comportamiento de ventanas en Windows.

## Mediciones en equipos reales

Registrar desde el inicio hasta el primer cuadro, luego dejar 60 s sin interacción con miniaturas cargadas. Medir RSS o working set, tiempo de CPU dividido por el intervalo y tamaños de release. En 1080p confirmar hwdec-current y uso del motor de vídeo del sistema.

| Equipo / SO | RSS MiB | CPU % | Inicio ms | CLI MiB | UI MiB | hwdec 1080p |
|---|---:|---:|---:|---:|---:|---|
| Arch | | | | | | |
| Windows | | | | | | |

## Uso portátil y proveedores

Descomprimir en una carpeta escribible. El marcador portable junto al binario hace que ambos programas usen su directorio para datos, cachés y rutas relativas. Sin marcador usan el directorio de trabajo. En Linux crear el paquete portátil con NP_PORTABLE=1 bash packaging/linux/build.sh. Los paquetes requieren las bibliotecas gráficas de su plataforma.

En Ajustes o NP_INSTANCE usar una URL Invidious, hasta tres separadas por comas para conmutación. Cada instancia configurada puede recibir las consultas al fallar la anterior. Usar servidores de confianza. CLI admite search:2 TEXTO, playlist ID y comments ID con Invidious. El feed se actualiza desde Suscripciones. La cola dura la sesión. M silencia y S alterna velocidad. La importación reemplaza la biblioteca y requiere confirmación en UI.

La interfaz conserva el último punto de reproducción de forma aproximada. El tiempo exacto de reanudación y la recuperación de red en servidores no buscables no están garantizados. Las pruebas sintéticas no garantizan disponibilidad ni compatibilidad actual con cada instancia.

### Reproducción automática

Con la configuración inicial, YouTube proporciona los resultados y las miniaturas. Al elegir un video, la app solicita las pistas directamente a Invidious. Los comentarios y las playlists externas también usan Invidious. No hay consultas de disponibilidad en reposo. Los servidores públicos consultados reciben la IP y el identificador solicitado. Se usan invidious.nerdvpn.de, yt.chocolatemoo53.com e invidious.tiekoetter.com, de la [lista oficial](https://github.com/iv-org/documentation/blob/master/docs/instances.md). Su disponibilidad puede variar.

La interfaz recuerda en playback-server.txt el servidor que permitió iniciar la reproducción y lo prioriza la próxima vez. Si falla la consulta, prueba los demás en orden, sin peticiones en paralelo. Una URL de reproducción con error de red antes de avanzar también permite pasar al siguiente servidor. Si se agotan las instancias públicas, el modo automático envía el ID a YouTube una sola vez para solicitar pistas directas o manifiestos compatibles. Las instancias personalizadas y NP_INSTANCE quedan fuera de esta conmutación. No se descifran firmas.

En Ajustes se puede activar **YouTube directo (experimental)** y guardar. Si falla, se puede probar Invidious manualmente. Una instancia personalizada tiene prioridad sobre ambos modos. Si ya usabas una, vaciá el campo en Servidores y privacidad para recuperar el modo automático.

### Navegación

Elegí un tema en Inicio o buscá con Ctrl+K y Enter. La portada se dibuja localmente y las consultas empiezan al elegir un tema o enviar una búsqueda. Abrí el video con su miniatura o título. El menú de tres puntos permite guardarlo en Favoritos o añadirlo a la cola. El logotipo vuelve a la portada. Ajustes está a la derecha del buscador.

### Actualización y verificación

El cliente se centra en YouTube. Si una configuración anterior contiene entradas `pt+`, se descartan al cargar. Se conservan las instancias Invidious restantes. Si solo había PeerTube, se selecciona YouTube directo para evitar activar servidores públicos sin que el usuario lo elija. Se puede volver al modo automático en Ajustes. Guardar aplica la migración al archivo. La biblioteca original se conserva.

Los cambios de escritorio en `rust-desktop` ejecutan formato, Clippy y pruebas de Linux y Windows automáticamente. Para solicitar los paquetes portátiles, incluí `[desktop-release]` en el mensaje del último commit del push. El flujo también admite `workflow_dispatch` si GitHub lo habilita en la rama predeterminada.

### Compilación optimizada con PGO

Los paquetes de distribución usan LLVM PGO. Requieren Rust estable con el componente `llvm-tools-preview` de la misma versión del compilador. En Linux usar `rustup component add llvm-tools-preview` y `NP_PGO=1 NP_PORTABLE=1 bash packaging/linux/build.sh`. En Windows MSVC usar el mismo componente, ejecutar `bash packaging/pgo.sh` desde Git Bash y después `./packaging/windows/package.ps1 -MpvDll <ruta> -Portable -Built` en PowerShell. Los builds normales con Cargo siguen disponibles.

El entrenamiento local no usa credenciales ni la biblioteca personal. `np-ui --bench-ui` ejecuta 90 cuadros de egui en memoria, con datos sintéticos de búsqueda, selección de pistas, biblioteca y comentarios. La CLI importa y vuelve a exportar una copia de prueba. El perfil de cada plataforma se usa solo para su segunda compilación. No instrumenta libmpv ni mide la GPU.

### Opciones del reproductor

- **Engranaje** abre el panel junto al video. En ventanas estrechas ocupa el área del reproductor hasta que lo cierres. La velocidad admite pasos de 0,05× entre 0,25× y 2×. El temporizador pausa la reproducción sin apagar la PC.
- **Calidad automática** usa el perfil de bajo consumo y el límite de Ajustes. La selección manual permite superar ese límite para el video actual, hasta 4320p si está disponible. Cambiar una pista externa vuelve a abrir el medio en la posición actual si la fuente admite saltos. Los directos pueden volver al punto en vivo.
- **Pista de audio** permite optar por otro idioma cuando está disponible. El siguiente video vuelve a priorizar el original. **Subtítulos** permite elegir pista, fuente, tamaño, color y fondo. La traducción solo aparece al seleccionar una pista traducible cuyo proveedor publique idiomas de destino. La solicitud se envía a ese proveedor.
- **Volumen estable** usa el filtro de normalización de FFmpeg en mpv. **Iluminación cinemática** genera un halo estático con el color de la miniatura o un tono de reserva, sin leer los cuadros. Ambos están desactivados inicialmente. **Anotaciones** muestra el texto de las tarjetas temporizadas que entrega el proveedor, sin abrir enlaces.
- **Clic derecho** sobre el video o **tres puntos** abre el bucle, las opciones para copiar el enlace, el segundo actual o el código de inserción, las estadísticas y la ayuda para recargar el video o bajar la calidad.
- **I** alterna la ventana compacta siempre visible, **T** oculta las sugerencias y **F** alterna pantalla completa. El botón de reproducción automática en rojo activa el avance por la cola y luego por los resultados posteriores de la búsqueda. Al terminar la lista se detiene. Las preferencias del panel se mantienen durante la sesión.

### Reproducción y comentarios

La selección de audio usa la etiqueta de contenido de YouTube antes del bitrate. Una pista predeterminada puede estar doblada. Si solo hay una pista sin identificar, se permite reproducirla y se muestra «Audio sin identificar». Ante varias pistas ambiguas del manifiesto se silencia el audio. No se garantiza el idioma cuando el proveedor omite esos datos.

La caché del reproductor espera dos segundos de contenido para recuperarse. Si el búfer sigue vacío ocho segundos y hay otra calidad menor disponible, se permite una bajada automática por video. No afecta a la preferencia guardada. Las fuentes sin calidad alternativa y las interrupciones prolongadas pueden detener la reproducción.

Los comentarios se consultan bajo demanda mediante Invidious. «Ver respuestas» carga el hilo en la misma instancia cuando proporciona una continuación. Solo se conserva una página de respuestas a la vez. Pulsá una marca como 4:11 o 1:04:11 para saltar al instante indicado. Los emojis son monocromos y algunos compuestos se muestran por separado.

Pulsá el nombre o la inicial de un autor para ver su canal cuando haya un identificador disponible. Podés suscribirte en el perfil, debajo del video, desde los tres puntos del resultado o con clic derecho sobre el nombre en comentarios. La suscripción se guarda localmente en newpipe.db. No modifica tu cuenta de YouTube. Las iniciales sustituyen a las fotos para evitar descargas adicionales.

### Equipos con poca memoria

Para usar **Nano** en una instalación existente, abrí Ajustes, elegí Nano, guardá y reiniciá VoltTube. Podés conservar tu base de datos. El perfil mantiene el proveedor, la preferencia de solo audio y la aceleración detectada. Al elegir un perfil se restablece la preferencia por H.264. El tamaño de la ventana y las cachés se aplican al reiniciar.

| Perfil | Límite inicial | Texturas | Búfer delante / detrás |
|---|---:|---:|---:|
| Nano | 360p | 4 MiB | 4 / 1 MiB |
| Potato | 480p | 8 MiB | 16 / 8 MiB |
| Normal | 720p | 16 MiB | 20 / 8 MiB |

Si falta settings.json se elige Nano hasta 1536 MiB de RAM total o con menos de 384 MiB disponibles. Normal se selecciona desde 7168 MiB totales y 2048 MiB disponibles. En los demás casos se usa Potato. Se usa la memoria informada por el SO, sin interpretar cuotas de contenedores.

Nano abre una ventana de 960 × 540, limita las miniaturas a 160 × 90 y emplea un trabajador de imágenes y uno para el feed. Prioriza pistas de hasta 30 fps cuando conoce la frecuencia. El límite de resolución es para pistas explícitas. Los manifiestos pueden seleccionar otras calidades. Si hay pausas con una conexión irregular, aumentá el búfer delantero a 12 o 16 MiB. Si falta la calidad elegida, podés subir el límite o activar solo audio.

La meta de 1 GB total sigue pendiente de verificación en equipos reales. El presupuesto de texturas y el del demuxer no limitan la memoria total del proceso. Ver docs/BUDGETS.md.
