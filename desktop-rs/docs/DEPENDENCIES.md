# Dependencias

Cargo.lock incluye wgpu por egui-wgpu (opcional de eframe) y tokio por js-sys. Se conserva el lock generado. Ninguno figura en los árboles activos de estos dos destinos. Tampoco aparecen reqwest ni openssl en el lock. La biblioteca multimedia del sistema puede tener sus propias dependencias.

Repetir la auditoría con ambos targets y comprobar que grep no devuelve líneas:

```
for t in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  cargo tree --locked --workspace --all-features --target "$t" -e normal,build --prefix none | grep -E '^(tokio|wgpu|reqwest|openssl) '
done
```

Auditoría de fase 12 con --workspace --all-features -e normal,build. Los árboles de Linux GNU y Windows MSVC no incluyen tokio, wgpu, reqwest u openssl. image tiene solo jpeg, png y webp. La lista de licencias Linux se incluye en THIRD_PARTY.md. La DLL Windows se obtiene del archivo mpv-dev-x86_64 de shinchiro, versión 20261210 con SHA-256 en el workflow. No se auditaron todas las bibliotecas internas de esa distribución.
