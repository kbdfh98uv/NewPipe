Usar Rust stable x64 MSVC, Windows SDK y Visual Studio Build Tools con C++.
Desde desktop-rs en PowerShell ejecutar:

```
.\packaging\windows\package.ps1 -MpvDll C:\mpv\libmpv-2.dll
```

El script copia la DLL x64 de confianza suministrada por el usuario. Si su distribución incluye otras DLL necesarias, copiarlas también a target/package. No hace falta .lib. Comprobar las licencias antes de redistribuir. El artefacto de CI excluye estas DLL.
