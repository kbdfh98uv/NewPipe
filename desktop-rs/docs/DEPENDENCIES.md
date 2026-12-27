# Dependencias

Cargo.lock incluye wgpu por egui-wgpu (opcional de eframe) y tokio por js-sys. Se conserva el lock generado. Ninguno figura en los árboles activos de estos dos destinos. Tampoco aparecen reqwest ni openssl en el lock. La biblioteca multimedia del sistema puede tener sus propias dependencias.

Repetir la auditoría con ambos targets y comprobar que grep no devuelve líneas:

```
for t in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  cargo tree --locked --workspace --all-features --target "$t" -e normal,build --prefix none | grep -E '^(tokio|wgpu|reqwest|openssl) '
done
```
