# Empaquetado Windows x64

El empaquetado genera una carpeta portable de VoltTube. No crea un instalador MSI ni publica por sí mismo una release.

## Requisitos

- Windows x64.
- Git.
- Rust estable mediante rustup, con el target `x86_64-pc-windows-msvc`.
- Visual Studio Build Tools con el workload **Desktop development with C++** y Windows SDK.
- CMake.
- Una distribución confiable de `libmpv-2.dll` x64, con todas sus dependencias.

La feature `mpv` es necesaria para reproducir. La DLL debe corresponder a x64 y a la API libmpv esperada por el cliente.

## Compilar y empaquetar

Abre **Developer PowerShell for VS** de 64 bits. Desde la raíz de `desktop-rs/`:

```powershell
rustup default stable-x86_64-pc-windows-msvc
.\packaging\windows\package.ps1 -MpvDll "C:\mpv\libmpv-2.dll" -Portable
```

El script:

1. Compila el workspace en release con Cargo y la feature `mpv`, salvo que se indique que la compilación ya existe mediante `-Built`.
2. Prepara `target/package/`.
3. Copia `np-ui.exe`, `np-cli.exe`, `LICENSE`, `README.md`, `THIRD_PARTY.md` y `extractors/youtube.js`.
4. Copia la DLL indicada como `libmpv-2.dll`.
5. Si se especifica `-Portable`, crea el archivo marcador `portable`.
6. Intenta cargar la DLL con Windows para detectar errores básicos de arquitectura o dependencias.

El marcador `portable` hace que la aplicación use su carpeta como directorio de trabajo. Sin él, los datos se resuelven respecto al directorio de trabajo desde el que se inicia el programa.

## Ejecutar

```powershell
Set-Location .\target\package
.\np-ui.exe
```

Para consultar la CLI:

```powershell
.\np-cli.exe --help
.\np-cli.exe search "Rust"
```

Con el marcador portable activo, los archivos de datos se crearán junto al paquete. Mantén esa carpeta en una ubicación escribible y no ejecutes dos instancias sobre la misma biblioteca.

## Diagnóstico de libmpv

El empaquetador falla si Windows no puede cargar la DLL indicada.

La distribución de shinchiro del 10 de diciembre de 2026 fijada en el workflow importa `vulkan-1.dll` de 64 bits. Windows la necesita al cargar libmpv, incluso si se elige D3D11VA para decodificar. Si falta, actualizá el controlador oficial de la GPU. La necesidad de esta biblioteca depende de cómo se compiló libmpv.

- **Error 126:** falta la DLL solicitada o una de sus dependencias.
- **Error 193:** arquitectura o formato incorrecto; comprueba que sea x64.
- Si la carga falla, inspecciona dependencias con `dumpbin /dependents` y verifica el runtime Visual C++ x64 requerido por esa distribución.

No copies DLL sueltas desde sitios no confiables. Usa una distribución de procedencia verificable, conserva sus avisos de licencia y registra el SHA-256 del archivo utilizado. El workflow de CI fija una distribución concreta y comprueba su hash antes de usarla; eso no significa que cualquier DLL de mpv sea intercambiable.

## PGO

El empaquetado admite una build PGO mediante los scripts del proyecto. Instala `llvm-tools-preview` de la misma versión de Rust estable antes de ejecutar el flujo de PGO. PGO es una optimización de compilación, no una validación de rendimiento ni una garantía de menor consumo.

## Qué incluye y qué no

La carpeta incluye los ejecutables, el extractor JavaScript y los avisos de licencia, además de libmpv. No contiene vídeos, credenciales ni la biblioteca personal del usuario. La base y los ajustes se crean al ejecutar la aplicación.

El resultado es un paquete de pruebas portable. Antes de distribuirlo públicamente, verifica la licencia de cada componente, el origen de libmpv, los avisos de terceros y el estado de validación del proyecto.
