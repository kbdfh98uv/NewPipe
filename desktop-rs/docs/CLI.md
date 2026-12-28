# Prueba de la CLI

Desde desktop-rs con Rust estable y compilador C (base-devel en Arch o Visual Studio Build Tools con C++ y SDK de Windows para MSVC), ejecutar:

```
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --release -p np-cli
cargo run --locked --release -p np-cli -- search "Rust"
cargo run --locked --release -p np-cli -- channel UCwobzUc3z-0PrFpoRxNszXw
cargo run --locked --release -p np-cli -- info VIDEO_ID
```

Sustituir VIDEO_ID por un identificador devuelto por search. Se necesita acceso HTTPS a YouTube. La CLI devuelve JSON y solo recoge pistas con URL directa y manifiestos. Sin pistas compatibles se devuelve MediaError::Unsupported. No compartir URLs firmadas.

Para modificar los cuerpos de solicitud sin recompilar, copiar extractors/youtube.js a target/release/extractors/youtube.js. El cliente lo vuelve a leer en cada solicitud. Usar únicamente scripts locales de confianza. Rust valida el resultado del mapeo JSON.

El script implementa payload(cmd, arg) y mapResponse(cmd, json). cmd es search, channel o info. arg es la consulta o el ID. Ambas funciones devuelven texto JSON. La primera genera el cuerpo POST y la segunda adapta el texto de respuesta a un objeto con contents (videoRenderer), metadata.channelMetadataRenderer o videoDetails y streamingData según el comando. El límite de ejecución es de 200 ms por llamada.

NP_INSTANCE permite indicar una raíz Invidious opcional, por ejemplo http://localhost:3000. La instancia recibe búsquedas e identificadores. Usar una instancia de confianza. Sin la variable se usa el modo configurado (híbrido por defecto). Definir NP_INSTANCE como cadena vacía fuerza YouTube directo.

Versión obligatoria globalThis.apiVersion = 1. Se recarga el archivo por llamada. Una excepción de sintaxis, versión distinta, JSON inválido o salida que no sea objeto produce error. El cuerpo requiere context y query, videoId o browseId textual según el comando. mapResponse recibe el JSON serializado y devuelve texto JSON. Sin archivo se usa la copia embebida. Un archivo presente e inválido no se sustituye silenciosamente.

En reproducción automática, al agotarse las instancias públicas se consulta la página del video (máximo 8 MiB). La consulta de pistas tiene como respaldo el objeto público ytInitialPlayerResponse. Si falla la preparación del cuerpo de solicitud, se sigue intentando leer ese objeto. El mapeo requiere un script válido. Cada petición Invidious tiene un límite de 4 segundos y cada petición a YouTube, de 8 segundos. Son límites por petición, no por video.
