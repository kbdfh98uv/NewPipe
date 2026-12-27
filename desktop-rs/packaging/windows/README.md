Desde Developer PowerShell x64, ejecutar en desktop-rs con una DLL de confianza:

```
.\packaging\windows\package.ps1 -MpvDll (Read-Host "Ruta a libmpv-2.dll") -Portable
```

El script verifica la carga real. El error 126 señala un módulo ausente, el 193 indica formato incorrecto. Revisar con dumpbin /dependents y comprobar el runtime Visual C++ x64. CI usa el paquete x64 de shinchiro fijado por SHA-256.
