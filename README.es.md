# FileForge Reforged

Encuentra lo que sobra en tu equipo y limpia solo lo que confirmes. Una app de escritorio y una herramienta de línea de comandos para Linux, Windows y macOS.

[English](README.md)

![La pantalla Limpiar con los hallazgos agrupados por zona, cada uno con su nivel y tamaño](docs/images/clean-es.png)

La captura muestra datos de prueba.

## Qué hace

- Encuentra cachés, temporales, logs, carpetas de compilación, papelera y restos, y dice qué es cada cosa, quién la creó y qué pasa si se quita.
- Muestra un mapa del disco y los archivos más grandes, con filtros por nombre, extensión, categoría, tamaño, antigüedad, nivel y etiqueta.
- Encuentra archivos idénticos, confirmados byte a byte antes de mover nada.
- Organiza carpetas con reglas, muestra cada movimiento antes de hacerlo y puede deshacerlo. Puede vigilar una carpeta.
- Desactiva y reactiva programas de inicio y lista los instalados.

## Qué toca y qué no

Nada cambia sin un plan que hayas visto y confirmado. Cada hallazgo tiene un nivel:

| Nivel | Significado |
|---|---|
| Seguro | Regla conocida y contenido que se vuelve a crear. Viene marcado |
| Revisar | Puede sobrar, pero solo tú lo sabes. Nunca viene marcado |
| Protegido | Carpetas del sistema, claves, credenciales, perfiles de navegador, repositorios, bases de datos, máquinas virtuales. No se puede marcar |

Las cachés seguras se borran. Los archivos personales, los duplicados y lo marcado para revisar van 30 días a una cuarentena desde la que se pueden restaurar. Restaurar nunca sobrescribe un archivo.

La app no limpia el registro de Windows, no es un antivirus, no actualiza drivers, no "libera" memoria y no hace borrado seguro. Microsoft [no da soporte](https://support.microsoft.com/en-us/topic/microsoft-support-policy-for-the-use-of-registry-cleaning-utilities-0485f4df-9520-3691-2461-7b0fd54e8b3a) a los limpiadores de registro: borrar mal puede obligar a reinstalar Windows y no se gana espacio ni velocidad medibles.

## Instalar

Descarga el instalador de tu sistema desde la [última versión](https://github.com/lukatedev/fileforge-reforged/releases/latest) y verifícalo antes.

| Sistema | Archivo |
|---|---|
| Debian, Ubuntu | `FileForge-Reforged_0.1.0_amd64.deb` |
| Fedora | `FileForge-Reforged-0.1.0-1.x86_64.rpm` |
| Otros Linux x86_64, incluido Arch | `FileForge-Reforged_0.1.0_amd64.AppImage` |
| Windows x86_64 | `FileForge-Reforged_0.1.0_x64-setup.exe` |
| macOS, Apple silicon | `FileForge-Reforged_0.1.0_aarch64.dmg` |
| macOS, Intel | `FileForge-Reforged_0.1.0_x64.dmg` |

### Verificar la descarga

```console
$ sha256sum --check --ignore-missing SHA256SUMS      # Linux
$ shasum -a 256 --check --ignore-missing SHA256SUMS  # macOS
PS> Get-FileHash FileForge-Reforged_0.1.0_x64-setup.exe   # Windows, compara con SHA256SUMS
$ gh attestation verify <archivo> --repo lukatedev/fileforge-reforged   # opcional, con GitHub CLI
```

### El aviso del primer arranque

Los instaladores no están firmados con un certificado de pago.

- Windows muestra un aviso de SmartScreen. Después de verificar el archivo, elige "Más información" y luego "Ejecutar de todas formas".
- macOS bloquea el primer arranque. Después de verificar el archivo, intenta abrir la app, ve a Ajustes del Sistema, Privacidad y seguridad, y elige "Abrir igualmente".

Deja esas protecciones activadas; los pasos anteriores permiten solo este programa.

## Primer uso

1. Abre **Limpiar** y pulsa **Analizar**. El análisis solo lee.
2. Abre **Detalles** en lo que no reconozcas.
3. Pulsa **Revisar plan**, léelo y confirma.
4. **Historial** muestra lo hecho y restaura desde la cuarentena.

## IA y privacidad

Sin cuenta, sin telemetría y sin anuncios. Funciona sin conexión.

Un modelo local pequeño opina sobre carpetas que el catálogo no conoce. Se equivoca a menudo con carpetas nuevas; la [ficha del modelo](docs/MODEL_CARD.md) dice cuánto.

También puedes conectar una IA externa: Anthropic o cualquier servidor compatible con la API de OpenAI, como Ollama o LM Studio. Está desactivada por defecto. Antes de enviar ves la petición exacta: rutas anonimizadas, tipo, tamaño y fecha, nunca el contenido de los archivos. La IA solo puede explicar o volver más prudente un hallazgo.

## Límites de la 0.1.0

- La limpieza de paquetes cubre Arch, Debian, Ubuntu y Fedora. En otras distribuciones se desactiva.
- Las acciones de administrador necesitan el .deb, el .rpm o el instalador de Windows; el AppImage no puede ejecutarlas.
- Las acciones de Docker, Flatpak, Homebrew y Papelera de Windows se confirman por el tipo de datos que quitan, no uno por uno, y no tienen vuelta atrás.
- Desinstalar desde la app solo funciona en Windows. En los demás se muestra la orden.
- No ejecutes la app como administrador. Nunca lo pide.
- Las pruebas automáticas corren en máquinas virtuales de CI. No se ha probado en una gran variedad de equipos reales.

## Compilar

Las instrucciones están en la [versión en inglés](README.md#build-from-source).

## Agradecimientos

La interfaz se diseñó con [Unslop](https://github.com/heydamir/unslop), de Damir Sokolovsky, bajo CC BY 4.0.

## Licencia

[GPL-3.0-only](LICENSE).
