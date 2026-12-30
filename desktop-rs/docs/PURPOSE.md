# Propósito y principios

## La pregunta que guía el proyecto

VoltTube nace de una pregunta de ingeniería, no de la idea de que haga falta otra plataforma de vídeo:

**¿Podemos ofrecer una forma de explorar y reproducir contenido desde un programa de escritorio nativo, con costes conocidos, una biblioteca local y menos capas de ejecución de las estrictamente necesarias?**

La respuesta que intenta construir este repositorio es un prototipo en Rust. No pretende sustituir a todos los reproductores, duplicar la aplicación Android ni convertirse en una copia de la web de YouTube. Explora una combinación concreta: interfaz nativa, extracción separada, reproducción delegada a libmpv y datos personales guardados localmente.

## Por qué existe una versión de escritorio

El escritorio tiene un contexto distinto al teléfono. Puede tener pantallas grandes, teclado, ratón, ventanas redimensionables, equipos modestos y bibliotecas que el usuario quiere conservar bajo su propio control. Un cliente de escritorio puede ser útil si integra esas realidades sin arrastrar un navegador completo como entorno principal.

"Nativo" no significa "sin dependencias". VoltTube depende de Rust, egui/eframe, bibliotecas gráficas del sistema, SQLite y libmpv. La decisión nativa significa que la aplicación se compila como un programa para el sistema operativo y delega la salida multimedia a una biblioteca especializada, en lugar de empaquetar una aplicación web dentro de un contenedor.

## Lo que significa ser cuidadoso con los recursos

La eficiencia no se demuestra con adjetivos como "ultraligero", ni con promesas de 1 MiB de RAM, 0 % de CPU o 0 % de GPU. Una aplicación gráfica que muestra miniaturas, mantiene una base de datos y reproduce vídeo necesita memoria, tiempo de CPU y recursos gráficos.

La meta razonable es otra:

- No hacer trabajo de red cuando el usuario no lo pidió.
- No mantener el reproductor activo cuando no hay una reproducción.
- Limitar cachés, colas, tamaños de entrada y trabajo concurrente.
- Evitar copias de cuadros de vídeo innecesarias.
- Medir RSS, memoria privada, CPU, cuadros perdidos y tiempos de inicio por separado.
- Explicar qué queda fuera de cada presupuesto: controlador gráfico, bibliotecas compartidas, servidor de ventanas, memoria de GPU y otros procesos.

Un límite de caché no equivale a un límite de memoria total. Una prueba estable tampoco demuestra que no existan fugas pequeñas. Por eso las cifras siempre necesitan el contexto de la prueba.

## La biblioteca local como parte del producto

Una biblioteca no debería ser un detalle accidental de la interfaz. Sus suscripciones, grupos, listas, historial y progreso representan organización acumulada por el usuario.

VoltTube conserva esos datos en SQLite y reconoce una parte del formato Room usado por NewPipe para Android. La compatibilidad es deliberadamente explícita: el escritorio valida el esquema Room 9, migra respaldos de las versiones 2 a 8 y rechaza versiones futuras o bases inválidas. No afirma que todas las funciones ni todos los datos de Android tengan una equivalencia de escritorio.

La importación y exportación son operaciones sobre la base de datos, no una sincronización de cuentas. Las suscripciones locales no crean ni modifican suscripciones en YouTube.

## Principios de diseño

### 1. Decir la verdad sobre el estado

Una función experimental debe llamarse experimental. Una prueba headless no es una prueba en una GPU física. Una build exitosa no demuestra una reproducción estable. La documentación debe distinguir código presente, pruebas automatizadas y comportamiento validado en hardware.

### 2. Preferir límites explícitos a optimizaciones mágicas

Los límites de tamaño, memoria, concurrencia, tiempo de ejecución y reintentos deben ser visibles y revisables. Los perfiles Nano, Potato y Normal son conjuntos de presupuestos, no garantías de que el proceso completo quepa en una cantidad fija de RAM.

### 3. Separar responsabilidades

La interfaz no debería implementar protocolos de vídeo; el reproductor no debería ser propietario de la biblioteca; el extractor no debería decidir cómo se dibuja la pantalla. La separación permite probar partes aisladas y sustituir componentes sin reescribirlo todo.

### 4. Mantener los datos bajo control local

La biblioteca se guarda en archivos locales. Los respaldos deben poder validarse antes de usarse y la documentación debe explicar exactamente qué incluyen. No se debe sugerir que una copia de seguridad contiene ajustes o miniaturas si no los contiene.

### 5. Hacer visible el coste de la red

No existe privacidad total en un cliente que consulta proveedores remotos. YouTube o una instancia Invidious pueden recibir IP, identificadores y solicitudes. La aplicación debe explicar el modo elegido y evitar comprobaciones periódicas que no aporten valor al usuario.

### 6. Respetar límites técnicos y legales

El cliente procesa datos y enlaces que los proveedores hacen disponibles mediante formatos compatibles. No incorpora descifrado de firmas ni mecanismos para eludir DRM. El código, las marcas y el contenido audiovisual de terceros tienen derechos y licencias distintos; una licencia de software libre no concede derechos sobre ese contenido.

## Lo que el proyecto no intenta ser

- No es el cliente Android de NewPipe recompilado para Windows.
- No es una aplicación oficial ni una release del equipo NewPipe.
- No garantiza todos los vídeos, directos, idiomas, subtítulos o servidores.
- No promete 1 MiB de RAM, consumo cero o aceleración por hardware universal.
- No pretende reemplazar libmpv por un decodificador propio.
- No es un sistema de sincronización con una cuenta de YouTube.
- No debe distribuir vídeos, claves, credenciales ni otros materiales que el usuario no tenga derecho a redistribuir.

## Cuándo sería un éxito

El proyecto habrá avanzado de verdad cuando una persona pueda instalarlo en Linux o Windows, entender qué hace, abrir su biblioteca, buscar contenido, reproducir fuentes compatibles, recuperar sus datos y diagnosticar un fallo sin tener que adivinar.

Y desde el punto de vista técnico, cuando esas acciones estén cubiertas por pruebas reproducibles, mediciones comparables y validación en máquinas reales, incluyendo equipos modestos. La meta no es ganar una discusión sobre qué lenguaje o framework es más rápido: es ofrecer un programa que haga bien su trabajo y que pueda explicar sus propios límites.

## En una frase

**VoltTube busca ser un cliente de escritorio honesto: nativo en su implementación, local en la gestión de la biblioteca, cuidadoso con los recursos y transparente respecto de la red, las dependencias y lo que todavía no está probado.**
