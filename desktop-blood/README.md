# NewPipe en Blood (port en curso)

Primer módulo del port de `desktop-rs`: búsqueda de YouTube por línea de comandos.
Requiere Blood 0.0.28 y Clang 16+. La compilación descarga AWS-LC desde `anoma.ly`.

```sh
blood test
blood build npb.main -o npb
./npb lofi
```

Todavía no está portado: canal, reproducción, comentarios, base de datos, miniaturas ni interfaz.
