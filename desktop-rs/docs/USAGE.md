# Guía de uso

Esta guía describe los flujos visibles en el código de `desktop-rs/`. VoltTube sigue siendo experimental: los nombres de botones, las fuentes disponibles y algunos resultados pueden variar según la revisión y el proveedor.

## 1. Primer inicio

Compila y ejecuta `np-ui` siguiendo las instrucciones del [README principal](../README.md). Para reproducir, la build debe incluir la feature `mpv` y el sistema debe poder cargar libmpv.

La aplicación guarda su configuración y biblioteca localmente. Para conservar los datos junto al ejecutable, usa un paquete con el marcador `portable`. Antes de mover o reemplazar una carpeta de datos, cierra el programa y copia `newpipe.db` y `settings.json`.

## 2. Buscar y explorar

La pestaña **Inicio** muestra los accesos de exploración. Usa `Ctrl+K` para enfocar el buscador, escribe una consulta y confirma con Enter. Los resultados y canales se consultan cuando se solicita la navegación; la disponibilidad depende del proveedor.

Al abrir un canal, se consulta su contenido bajo demanda. Desde los resultados se puede abrir un vídeo, guardarlo en Favoritos o añadirlo a la cola, según el control ofrecido por esa vista.

## 3. Biblioteca local

La pestaña **Suscripciones** muestra los canales guardados en la base local. Al guardarlos se puede asignar un grupo; esto organiza la biblioteca de VoltTube y **no cambia las suscripciones de tu cuenta de YouTube**.

La pestaña **Biblioteca** permite consultar listas locales e historial. El historial se registra cuando se inicia la reproducción mediante mpv. El progreso se guarda en la base de datos para intentar reanudar el contenido más adelante; la posición exacta depende de que la fuente permita buscar.

La cola de reproducción admite hasta 256 elementos. Las adiciones manuales se rechazan al alcanzar el límite. El avance automático, cuando se activa, intenta continuar con el siguiente elemento disponible; no implica que el proveedor vaya a ofrecer siempre un siguiente vídeo.

## 4. Atajos de teclado

Los atajos del reproductor se aplican cuando el reproductor está activo y la interfaz no está usando el teclado para editar un campo.

| Tecla | Acción |
|---|---|
| `Ctrl + K` | Enfocar el buscador. |
| `Espacio` | Pausar o reanudar. |
| `←` / `→` | Retroceder o avanzar 5 segundos. |
| `↓` / `↑` | Bajar o subir el volumen en pasos de 5. |
| `M` | Silenciar o restaurar el volumen. |
| `S` | Alternar la velocidad entre 1× y 1,5×. |
| `A` | Cambiar el modo de pista de audio. |
| `F` | Alternar pantalla completa. |
| `Esc` | Salir de pantalla completa o cerrar determinados paneles. |
| `I` | Alternar el reproductor compacto. |
| `T` | Alternar la vista de cine, que oculta las sugerencias. |

Los atajos de reproducción requieren un vídeo activo. Si un campo de texto tiene el foco, la interfaz puede reservar las teclas para ese campo.

## 5. Opciones del reproductor

El panel de opciones se abre desde el control del reproductor. Según la fuente y las pistas que haya entregado el proveedor, pueden aparecer estas opciones:

### Calidad

**Automática** permite que el selector elija una pista hasta el límite del perfil configurado. La selección manual permite escoger una altura disponible para el vídeo actual. Las pistas explícitas y los manifiestos adaptativos no se comportan igual: libmpv puede escoger internamente la calidad de un manifiesto. Por eso el límite de perfil no garantiza que todos los flujos respeten exactamente la misma resolución.

Si el vídeo no ofrece una pista compatible, prueba otra calidad o el modo Solo audio cuando esté disponible.

### Audio

El selector muestra las pistas de audio que expone la fuente. El programa intenta priorizar el audio original cuando los metadatos permiten identificarlo. Si el proveedor no identifica correctamente los idiomas o roles, la elección puede ser ambigua. No se garantiza que todos los vídeos ofrezcan pistas alternativas.

### Subtítulos

Puedes seleccionar subtítulos expuestos por el contenedor o por el proveedor. Cuando la fuente permite traducción, el panel puede ofrecer idiomas de destino. La opción de traducción no crea traducciones por sí sola: depende de que el proveedor publique esa pista y sus idiomas disponibles.

El panel de apariencia permite ajustar tamaño, fuente, color y fondo. La disponibilidad y el resultado dependen del formato de subtítulo y de libmpv.

### Velocidad y temporizador

La velocidad admite valores entre 0,25× y 2× en incrementos de 0,05×. También hay valores predefinidos.

El temporizador permite programar una pausa tras 1, 5, 10, 15, 20, 30, 45, 60 o 90 minutos. Al vencer, pausa la reproducción; no apaga el equipo.

### Otras opciones

El panel incluye controles para:

- **Reproducción automática:** avanzar al siguiente elemento disponible cuando termina el actual.
- **Volumen estable:** activar o desactivar el filtro de normalización de audio de mpv.
- **Iluminación cinemática:** mostrar un halo de color asociado a la miniatura; no es un análisis continuo de cada fotograma.
- **Anotaciones:** mostrar tarjetas temporizadas que entregue el proveedor.
- **Repetir en bucle:** repetir el archivo actual.
- **Más opciones:** acciones contextuales, como copiar la URL, copiar la URL en el segundo actual, copiar un código de inserción, consultar información de reproducción o volver a cargar el vídeo.

Estas opciones no garantizan que el proveedor disponga de todos los datos necesarios. Por ejemplo, una pista ausente no se puede crear desde el panel.

## 6. Comentarios

Los comentarios se consultan bajo demanda; no se cargan simplemente por mantener la aplicación abierta. Cuando el proveedor ofrece un identificador de continuación, puedes abrir respuestas o solicitar la página siguiente. Los enlaces de tiempo reconocidos en los comentarios pueden saltar al instante correspondiente del vídeo.

La disponibilidad, el orden y la cantidad de respuestas dependen del proveedor. Un hilo sin token de continuación puede mostrar el recuento de respuestas sin poder abrirlas.

Los nombres o iniciales de autores pueden abrir el canal cuando se dispone de un identificador. Las suscripciones añadidas desde la interfaz quedan guardadas localmente y no modifican una cuenta remota.

## 7. Perfiles para distintos equipos

Los perfiles reúnen límites de calidad, cachés y buffers. Son presupuestos para componentes concretos, no topes de memoria total del proceso.

| Perfil | Límite inicial | Caché de texturas | Demuxer delante / detrás |
|---|---:|---:|---:|
| Nano | 360p | 4 MiB | 1 MiB / 128 KiB |
| Potato | 480p | 8 MiB | 16 / 8 MiB |
| Normal | 720p | 16 MiB | 20 / 8 MiB |

El límite de altura se aplica principalmente a pistas explícitas. Un manifiesto adaptativo puede seleccionar otras calidades mediante libmpv. También pueden existir superficies de decodificación, memoria de las bibliotecas, buffers transitorios y memoria reservada por el controlador que no están incluidas en estos valores.

Empieza con el perfil que resulte más estable para tu equipo. Si hay pausas por red, una calidad menor o un buffer delantero mayor puede ayudar, aunque también puede aumentar la memoria usada. Para comparar resultados, registra la plataforma, el perfil, la fuente, la resolución y el método de decodificación.

Hasta 480p con H.264 el reproductor pide decodificación por software a propósito: medido en un Intel N100 con Windows 11, libera unos 16 MiB de memoria privada y unos 33 MiB de memoria compartida de GPU frente a D3D11VA y evita el motor de decodificación de vídeo (de 7,4 % a 3,9 % de GPU en total) a cambio de unos 3 puntos porcentuales más de CPU (10 % de un núcleo reproduciendo 480p30). Por encima de 480p, o con VP9/AV1, vuelve a pedirse `hwdec=auto-safe`.

## 8. Proveedores y privacidad

El modo híbrido consulta YouTube para determinadas operaciones de búsqueda y navegación y puede consultar Invidious para resolver pistas u obtener funciones auxiliares. Una instancia personalizada tiene prioridad sobre el modo automático.

Un servidor externo que procese una consulta recibe la dirección IP y los identificadores que necesita para responder. Elige instancias en las que confíes. Las instancias públicas pueden dejar de funcionar, bloquear solicitudes o cambiar sus API.

No compartas en reportes públicos URLs firmadas de reproducción, cookies, tokens ni datos privados de tu biblioteca. La extracción no descifra firmas y solo puede reproducir enlaces directos y manifiestos compatibles que consiga obtener.

Consulta [CLI.md](CLI.md) para la variable `NP_INSTANCE` y la configuración de scripts.

## 9. Copias de seguridad

El respaldo contiene `newpipe.db` dentro de un ZIP; no incluye `settings.json`, miniaturas ni caché del feed. La importación reemplaza la base local después de validarla y migrarla cuando sea necesario.

Antes de importar:

1. Cierra VoltTube.
2. Copia el archivo actual `newpipe.db` a un lugar separado.
3. Comprueba que el ZIP que vas a importar contiene `newpipe.db` en la raíz.
4. Ejecuta la importación desde la CLI y verifica después la biblioteca.

Los comandos y límites exactos están en [CLI.md](CLI.md).

## 10. Diagnóstico rápido

| Problema | Qué revisar |
|---|---|
| La ventana no abre en Wayland | Comprueba que XWayland y `DISPLAY` estén disponibles. No hay backend de vídeo Wayland puro. |
| Falta libmpv | En Linux revisa `libmpv.so.2`; en Windows x64, `libmpv-2.dll` y sus dependencias. |
| Un vídeo no reproduce | Puede no ofrecer pistas o manifiestos compatibles, o el proveedor puede haber cambiado. Prueba otra fuente o calidad. |
| Hay cortes | Revisa conexión, calidad y buffers. Un perfil de bajo consumo no corrige un servidor remoto lento. |
| La GPU no parece decodificar | Consulta el diagnóstico de mpv y confirma `hwdec-current`; `hwdec=auto-safe` por sí solo no demuestra aceleración. |
| No aparecen comentarios, subtítulos o respuestas | El proveedor puede no ofrecer esos datos para ese contenido. |
| Un respaldo no importa | Confirma que contiene `newpipe.db` en la raíz, que no supera 512 MiB descomprimidos y que su versión puede migrarse. |

Para reportar un fallo incluye el sistema operativo, la versión del commit, el perfil, el proveedor, el paso para reproducirlo y el mensaje de error. Oculta URLs firmadas, identificadores privados y cualquier dato personal.
