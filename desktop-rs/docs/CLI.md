# CLI, automatización y scripts del extractor

`np-cli` comparte modelos, ajustes, proveedor y base de datos con `np-ui`. Su salida normal para consultas es JSON; comandos de reproducción y respaldo realizan acciones y pueden no producir JSON.

Ejecuta los ejemplos desde `desktop-rs/`.

## Compilar

Para compilar la CLI sin reproducción:

```sh
cargo build --locked --release -p np-cli
```

Para incluir reproducción con libmpv:

```sh
cargo build --locked --release -p np-cli --features mpv
```

Para compilar el workspace de escritorio:

```sh
cargo test --locked --workspace --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo build --locked --workspace --release --features mpv
```

## Comandos

| Comando | Resultado |
|---|---|
| `search TEXTO` | Busca vídeos y devuelve resultados JSON. |
| `search:N TEXTO` | Solicita una página de búsqueda concreta cuando el proveedor lo admite. |
| `info VIDEO_ID` | Obtiene información y pistas compatibles. |
| `channel CHANNEL_ID` | Consulta un canal y sus vídeos. |
| `playlist PLAYLIST_ID` | Consulta una playlist remota cuando el proveedor configurado la admite. |
| `comments VIDEO_ID` | Consulta comentarios cuando el proveedor configurado los admite. |
| `play VIDEO_ID` | Resuelve y reproduce un vídeo; requiere `mpv`. |
| `play URL` | Reproduce una URL HTTP(S) directa; requiere `mpv`. |
| `export-backup ARCHIVO.zip` | Exporta la base local a un ZIP nuevo. |
| `import-backup ARCHIVO.zip` | Importa un respaldo compatible a la base local. |
| `--help` | Muestra el resumen de sintaxis. |

Ejemplos:

```sh
cargo run --locked --release -p np-cli -- search "Rust"
cargo run --locked --release -p np-cli -- channel CHANNEL_ID
cargo run --locked --release -p np-cli -- info VIDEO_ID
cargo run --locked --release -p np-cli -- play VIDEO_ID
cargo run --locked --release -p np-cli -- export-backup backup.zip
```

Los identificadores son valores de ejemplo. Para obtener uno válido, ejecuta primero una búsqueda. No publiques URLs de reproducción firmadas ni las incluyas en reportes públicos.

## Selección de proveedor

La CLI usa los ajustes compartidos en `settings.json`. La variable de entorno `NP_INSTANCE`, cuando está definida, fija una raíz Invidious para esa ejecución:

Bash:

```sh
export NP_INSTANCE="https://tu-instancia.example"
./target/release/np-cli search "Rust"
```

PowerShell:

```powershell
$env:NP_INSTANCE = "https://tu-instancia.example"
.\target\release\np-cli.exe search "Rust"
```

Usa una instancia de confianza: recibe tu IP y los identificadores consultados. Definir `NP_INSTANCE` como cadena vacía fuerza la ruta directa a YouTube en la CLI. Si la variable no está definida, se usan los ajustes guardados y el modo híbrido configurado.

## Contrato de `extractors/youtube.js`

El archivo puede modificarse sin recompilar el binario. La copia externa se busca en la carpeta `extractors/` junto al ejecutable; en ausencia de esa copia se utiliza el script embebido. Un script externo presente pero inválido produce un error; no se reemplaza silenciosamente por el script embebido.

El contrato requiere:

- `globalThis.apiVersion = 1`.
- `payload(cmd, arg)`, que devuelve texto JSON para construir la solicitud.
- `mapResponse(cmd, json)`, que devuelve texto JSON con la respuesta adaptada.
- `cmd` es `search`, `channel` o `info`.
- `arg` es el texto de búsqueda o identificador correspondiente.

Estructura conceptual:

```javascript
globalThis.apiVersion = 1;

function payload(cmd, arg) {
    // Devuelve JSON con context y query, videoId o browseId.
}

function mapResponse(cmd, json) {
    // Devuelve JSON compatible con los modelos del extractor.
    return json;
}
```

Para `payload`, el resultado debe contener `context` y el campo requerido para el comando: `query`, `videoId` o `browseId`. `mapResponse` recibe la respuesta serializada y debe devolver un objeto JSON con la forma que consume el extractor. El mapeo predeterminado es identidad.

El script se ejecuta en QuickJS con un límite de tiempo de 200 ms y límites de memoria y tamaño de entrada. El código externo se recarga para las operaciones correspondientes. No descargues ni ejecutes scripts de terceros sin revisarlos: el archivo tiene capacidad de ejecutar JavaScript dentro del proceso.

La respuesta normal de YouTube se analiza como JSON. En la ruta de respaldo de la página del vídeo, el cliente extrae el objeto público `ytInitialPlayerResponse`; no ejecuta JavaScript de la página.

## Límites de red

Los tiempos de espera documentados son por solicitud, no por vídeo completo. En el código actual, las solicitudes a Invidious tienen un límite de 4 segundos y las solicitudes a YouTube de 8 segundos en la ruta descrita. La lectura de la página del vídeo tiene un límite de tamaño. Los proveedores pueden fallar por bloqueo, cambios de formato, región o disponibilidad.

La extracción solo devuelve enlaces directos y manifiestos compatibles. El reproductor gestiona internamente la selección adaptativa de manifiestos. No existe descifrado de firmas en este proyecto.

## Respaldos

La importación requiere:

- Un ZIP válido.
- `newpipe.db` en la raíz del archivo.
- Tamaño descomprimido no superior a 512 MiB.
- Una base Room de versión 2 a 9 que pueda migrarse y validarse.

Las versiones 2 a 8 se migran en una copia temporal; Room 9 se valida directamente. El esquema debe superar las comprobaciones de identidad, integridad y claves externas.

La exportación crea un ZIP nuevo que contiene únicamente `newpipe.db`. No sobrescribe archivos existentes y no incluye preferencias ni miniaturas.

**Cierra la UI antes de importar y haz una copia manual de tu base actual.** La importación modifica la base usada por la aplicación.

## Variables de entorno de prueba

| Variable | Función |
|---|---|
| `NP_INSTANCE` | Fija una instancia para la CLI; cadena vacía fuerza YouTube directo. |
| `NP_TEST_HEADLESS=1` | Configura mpv para pruebas: audio nulo y sin decodificación por hardware. |
| `NP_PORTABLE=1` | En el script de empaquetado Linux, crea el marcador portable junto a los binarios. |
| `NP_PGO=1` | En los scripts de empaquetado, solicita una compilación guiada por perfiles (PGO). |
| `NP_METRICS=1` | Activa métricas del banco sintético cuando esa ruta se usa. |
| `NP_BENCH_PROFILE=nano` | Selecciona el perfil de la prueba sintética de UI. |

Las variables de pruebas no deben confundirse con ajustes de usuario. Evita activar `NP_TEST_HEADLESS` durante una prueba de audio o aceleración real.
