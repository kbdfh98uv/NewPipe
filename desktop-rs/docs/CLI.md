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

Sustituir VIDEO_ID por un identificador devuelto por search. Se necesita acceso HTTPS a YouTube. La CLI devuelve JSON y solo recoge pistas con URL directa y manifiestos. Una lista vacía puede indicar un formato incompatible. No compartir URLs firmadas.

Para modificar los cuerpos de solicitud sin recompilar, copiar extractors/youtube.js a target/release/extractors/youtube.js. El cliente lo vuelve a leer en cada solicitud. Usar únicamente scripts locales de confianza. El análisis de respuestas permanece en Rust.
