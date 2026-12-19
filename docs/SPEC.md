# FileForge Reforged: specification

Written in Spanish. Target: version 0.1.0, GPL-3.0-only, Linux, Windows and macOS.

## 2. Producto

FileForge Reforged analiza el equipo completo, encuentra lo que sobra, explica cada hallazgo y limpia solo lo que la persona confirma. También conserva lo que ya hacía FileForge: organizar carpetas, buscar duplicados y vigilar carpetas.

Promesas que el código debe cumplir:

1. Nada se borra sin un plan visible y una confirmación.
2. Cada hallazgo dice qué es, quién lo creó, qué pasa al borrarlo y si se puede recuperar.
3. Funciona sin cuenta y sin conexión. Cero telemetría, anuncios y software adicional.
4. La IA aconseja. Nunca borra y nunca puede saltarse una protección.

Fuera de la 0.1.0: limpieza del registro de Windows, antivirus, actualización de drivers, "aceleradores" de RAM, borrado seguro y autoactualización. Limpiar el registro aporta poco y puede romper programas; el README debe explicarlo.

## 3. Reglas del loop

1. Lee este archivo entero y después `docs/PROGRESS.md`, si existe.
2. Trabaja en la primera fase sin cerrar. Una fase se cierra con su verificación en verde, un commit y `PROGRESS.md` actualizado.
3. No preguntes lo que este documento ya decide. Si falta un detalle menor, elige lo más simple y anótalo en `docs/DECISIONS.md`.
4. No debilites tests, umbrales ni criterios para pasar. Los ID de la sección 12 no se borran ni se cambian.
5. Comprueba las API de cada dependencia en su documentación actual, no de memoria.
6. Los instaladores finales se generan en GitHub Actions.
7. Código, commits y documentación del repo en inglés. La interfaz, en inglés y español.

### Seguridad de este PC

- Las pruebas que borran, mueven o cambian algo usan solo directorios temporales creados por la propia prueba, contenedores o runners de CI.
- Prohibido ejecutar `apply`, el helper con privilegios o un comando real de limpieza (`pacman -Sc`, `journalctl --vacuum-*`, `docker prune`, etc.) en este equipo.
- Se permite un `scan` de solo lectura del sistema real. Sus rutas no se guardan en el repo, las capturas ni los logs públicos.
- El repo antiguo no se modifica.

### Privacidad del repo público

- Antes del primer commit, configura en ese repo el correo `noreply` de GitHub (`<id>+lukatedev@users.noreply.github.com`; el id sale de `gh api user -q .id`).
- Capturas y ejemplos usan datos ficticios y un usuario genérico.

## 4. Stack

Versiones estables consultadas el 2026-12-19. Al empezar, usa la última estable compatible y fija los lockfiles.

| Parte | Elección | Motivo |
|---|---|---|
| Lenguaje | Rust estable, edición 2024 | Motor, CLI y helper en un solo lenguaje |
| Escritorio | Tauri 2 (2.13.1) | Backend en Rust y ventana nativa en los tres sistemas |
| Interfaz | Svelte 5 (5.62.0), TypeScript estricto, Vite (8.4.4) | Ligera y compatible con el trabajo de Unslop |
| Estilos | CSS propio con tokens | Evita una librería de componentes genérica |
| Recorrido | `jwalk` (0.9.0) | Recorrido paralelo |
| Hash | `blake3` (1.8.9) | Rápido; se confirma byte a byte antes de borrar |
| Datos | SQLite con `rusqlite` (0.44.0) | Historial, diario y ajustes con transacciones |
| Vigilante | `notify` (9.0.1) | Eventos nativos de cada sistema |
| Claves | Llavero del sistema con `keyring` | La clave API no queda en texto plano |
| HTTP | `reqwest` con rustls | Solo para la IA opcional |
| Errores y logs | `thiserror`, `tracing` | Errores tipados y logs locales |

Las fuentes y los iconos van dentro de la app. No se carga nada remoto.

### Estructura

~~~text
crates/core/       escaneo, catálogo, política, planes, cuarentena, duplicados, organizador
crates/advisor/    modelo local y proveedores de IA
crates/helper/     operaciones con privilegios, binario mínimo
crates/cli/        fileforge scan | explain | plan | apply | restore
crates/xtask/      verify, train, release-check
apps/desktop/      Tauri y Svelte
catalog/           reglas de limpieza en TOML por sistema
docs/
~~~

`core` no depende de Tauri ni de la red. No crees más crates sin una necesidad real.

## 5. Arquitectura de seguridad

Todo pasa por el mismo flujo:

~~~text
Scan -> Finding -> Policy -> Advisor -> Plan -> confirmación -> Apply -> Journal
~~~

- **Finding:** regla, rutas o comando, tamaño, evidencia, explicación, nivel y reversibilidad.
- **Plan:** lista inmutable con un hash. Se confirma ese hash; si el plan cambia, hay que confirmar otra vez.
- **Journal:** se escribe antes y después de cada acción. Tras un corte, la app detecta lo pendiente y ofrece recuperarlo.

| Nivel | Significado | Interfaz |
|---|---|---|
| `Safe` | Regla conocida del catálogo y contenido regenerable | Puede venir marcado |
| `Review` | Puede sobrar, pero depende de la persona | Nunca viene marcado |
| `Protected` | Sistema, credenciales, documentos o datos de apps | Visible y bloqueado |

Lo desconocido siempre es `Review` o `Protected`.

### Reglas obligatorias

- No seguir symlinks ni junctions. No cruzar a otros discos o montajes sin elegirlos.
- Excluir `/proc`, `/sys`, `/dev`, `/run` y sus equivalentes.
- Antes de cada acción, comprobar de nuevo identidad, tamaño y fecha. Si algo cambió, saltarlo e informar.
- No limpiar la caché de una app abierta. Pedir que se cierre; nunca matarla.
- Bloquear siempre raíces, carpetas personales completas, claves SSH/GPG, llaveros, perfiles y contraseñas de navegador, bases de datos, máquinas virtuales, repos Git y el kernel en uso.
- Archivos de paquetes: usar el gestor del sistema, nunca borrarlos a mano.
- Sobrescribir exige una copia recuperable del archivo anterior.

### Recuperación

- Archivos personales, duplicados y hallazgos `Review` van a una cuarentena propia en el mismo disco, con manifiesto. Duran 30 días y no se vacían antes sin confirmación.
- Las cachés `Safe` se pueden borrar directamente, porque la cuarentena no liberaría espacio. La confirmación debe decir que no se recuperan, sino que se regeneran.
- Las acciones de comandos externos muestran antes si tienen vuelta atrás.
- Restaurar nunca sobrescribe: si la ruta está ocupada, pide otro nombre.
- Distinguir siempre "espacio liberado" de "espacio en cuarentena".

### Privilegios

- La interfaz y la CLI nunca se ejecutan como administrador.
- Un helper separado pide permiso con Polkit en Linux, UAC en Windows y autorización de administrador en macOS.
- El helper recibe ID de acciones permitidas, no rutas ni comandos libres. Valida todo otra vez por su cuenta.
- El helper no toca carpetas en las que pueda escribir un usuario normal, para evitar carreras con symlinks.
- Los comandos externos se ejecutan con ruta absoluta, argumentos separados y entorno limpio. Sin shell.

## 6. Limpieza del sistema

El análisis recorre los discos elegidos completos y muestra también lo que no pudo leer. Cada regla del catálogo incluye detección, nivel, textos en inglés y español, forma de regenerar, fuente oficial cuando exista y pruebas.

| Área | Linux | Windows | macOS |
|---|---|---|---|
| Temporales | `/tmp` y `/var/tmp` antiguos, sin uso activo | TEMP de usuario y sistema | Temporales de usuario |
| Cachés de usuario | `~/.cache` por app, miniaturas, shaders | Miniaturas, DirectX, cachés por app | `~/Library/Caches` por app |
| Navegadores | Caché de Firefox y familia Chromium | Igual, con Edge | Igual, con Safari si hay permiso |
| Paquetes | pacman, apt, dnf, Flatpak, Snap | winget y caché de Windows Update | Homebrew |
| Sobrantes | Paquetes huérfanos, runtimes y revisiones sin uso | Component Store con DISM | Versiones antiguas de Homebrew |
| Logs y fallos | journal, logs rotados, coredumps | Informes de error y volcados | Logs e informes de usuario |
| Desarrollo | npm, pnpm, pip, cargo, Gradle, `node_modules`, `target`, Docker | Igual | Igual y Xcode DerivedData |
| Papelera | Freedesktop | Recycle Bin | Trash |
| Restos | Datos de apps desinstaladas, enlaces rotos | Datos de apps desinstaladas | Application Support sin app |
| Inicio | systemd de usuario y autostart | Run, carpeta Startup y tareas | LaunchAgents |
| Programas | Según el gestor instalado | Programas instalados | Apps y Homebrew |

Condiciones:

- Linux cubre Arch, Debian/Ubuntu y Fedora en la 0.1.0. En otra distribución se desactiva lo relativo a paquetes y se avisa.
- Paquetes huérfanos, kernels antiguos, Docker, proyectos de desarrollo y restos de apps siempre son `Review`.
- El historial, las cookies y las sesiones no son caché. Son opciones separadas y desmarcadas.
- **Inicio:** se puede desactivar y reactivar. No se borra ninguna entrada.
- **Programas:** se abre el desinstalador oficial. Los restos se muestran en un análisis posterior.
- Muchos discos usan `noatime` o `relatime`. No digas "no usado desde"; di "sin modificar desde" salvo que haya evidencia real de uso.

También hay un mapa de disco con las carpetas y los archivos más grandes. Es informativo y no equivale a "se puede borrar".

## 7. IA

### Política fija

El nivel final es siempre el más prudente entre política, modelo local y proveedor externo. La IA puede explicar, ordenar, pedir revisión o desmarcar. No puede convertir `Protected` en `Review`, ni `Review` en `Safe`, ni crear rutas, comandos o acciones.

### IA local incluida

- Clasificador pequeño en Rust, por ejemplo regresión logística sobre partes de la ruta, extensión, tamaño, antigüedad y propietario. Pesa menos de 5 MB y funciona sin conexión.
- Solo opina sobre lo que no cubre el catálogo. Devuelve categoría, confianza y los motivos principales.
- Con poca confianza responde "no lo sé" y el hallazgo queda en `Review`.
- `cargo xtask train` genera los pesos de forma reproducible. El conjunto de datos va en el repo y no contiene rutas personales.
- La evaluación separa familias de apps entre entrenamiento y prueba. `docs/MODEL_CARD.md` publica datos, resultados y límites reales.
- En la interfaz se llama "Asesor local". No se presenta como un chat ni como infalible.

### IA externa opcional

- Desactivada por defecto. Proveedores: Anthropic y cualquier API compatible con OpenAI, lo que incluye servidores locales como Ollama o LM Studio.
- El usuario elige URL, modelo y clave. Antes de escribir la integración de Anthropic, carga la skill `claude-api`.
- Antes del primer envío, y siempre que se quiera, se muestra el contenido exacto que saldrá del equipo.
- Se envían metadatos mínimos: ID temporal, ruta anonimizada, tipo, tamaño y fecha. Nunca contenido de archivos, usuario, nombre del equipo ni claves.
- La respuesta usa un esquema cerrado y se valida. Un ID desconocido, un formato inválido o un fallo de red se descartan sin afectar al análisis.
- Los nombres de archivo son datos no fiables. Se prueba la inyección de instrucciones dentro de nombres y rutas.
- Hay límite de elementos y tokens por análisis, botón de cancelar y consumo visible si el proveedor lo devuelve.

### System prompt y skills

- Un prompt base, visible y no editable, fija el papel, el esquema y las reglas de seguridad.
- El usuario puede añadir instrucciones propias debajo, con opción de restaurar.
- Las skills son archivos `SKILL.md` con `name`, `description` e instrucciones. Se activan una a una y se pueden importar desde una carpeta.
- Son solo texto: no ejecutan scripts, no abren enlaces y no amplían permisos.
- Se incluyen tres: `system-caches`, `developer-artifacts` y `personal-files`.

## 8. Funciones actuales que se conservan

| FileForge en Python | Reforged |
|---|---|
| Escáner multihilo con profundidad y cancelación | Recorrido en streaming, cancelación real y errores visibles |
| 24 categorías y 506 extensiones únicas | Catálogo sin extensiones duplicadas, editable y validado |
| Filtros por nombre, extensión, categoría y tamaño | Los mismos, más fecha, nivel y origen |
| Gráfico por categorías | Mapa de disco y desglose por categoría |
| Capturas, memes y archivos grandes | Etiquetas opcionales que pueden usarse en reglas |
| Organizar con mover o copiar, simulación y conflictos | Plan previo obligatorio, diario y deshacer seguro |
| Auto Organizar | Flujo único que respeta copiar o mover y registra todo |
| Duplicados por tamaño y SHA-256 | Tamaño, hash parcial, BLAKE3 y comparación final; detecta hardlinks |
| Papelera por sesiones | Cuarentena con manifiesto y recuperación tras fallos |
| Reglas por nombre, glob, edad, tamaño, carpeta y categoría | Las mismas, con `set_category` y `move_to` funcionando y vista previa |
| Vigilante de carpetas | Persistente, sin bucles y con su destino excluido |
| Historial y deshacer | Historial de todas las operaciones en SQLite |
| Explorador y carpetas vacías | Integrado en Organizar y en el mapa de disco |
| Exclusiones generales y permanentes | Una sola lista aplicada en todos los módulos |
| Perfiles de configuración | Guardar, cargar, importar y exportar |
| CSV e informe HTML | Los mismos, con texto escapado |
| Recientes, portapapeles, notificaciones y atajos | Se conservan con API nativas |
| Inglés y español | Se conservan; una clave sin traducir rompe la verificación |
| Tema oscuro y claro incompleto | Ambos completos, y opción de seguir al sistema |

El servidor local, la búsqueda de puertos y PyInstaller desaparecen.

## 9. Errores antiguos que no pueden volver

Cada fila necesita una prueba de regresión.

| ID | Error en Python | Resultado exigido |
|---|---|---|
| R01 | La papelera no registra los archivos movidos | Todo lo que entra se puede restaurar |
| R02 | Duplicados falla al notificar desde otro hilo | Una notificación fallida no afecta a la operación |
| R03 | El vigilante en modo copiar entra en bucle | Un archivo nuevo produce una sola copia |
| R04 | Organizar dos veces renombra lo organizado | La segunda ejecución no hace cambios |
| R05 | Deshacer sobrescribe un archivo nuevo | Ambos archivos se conservan |
| R06 | `move_to` se ignora | El archivo llega a la subcarpeta indicada |
| R07 | Mover duplicados sin destino informa de éxito | No se puede crear ese plan |
| R08 | Cancelar un escaneo grande lo cuelga | Termina en menos de 1 segundo en la prueba |
| R09 | Auto mueve duplicados en modo copiar y no los registra | Copiar no altera el origen; todo queda en el historial |
| R10 | Cambiar de carpeta tras la vista previa usa la anterior | El plan anterior queda invalidado |
| R11 | Detener solo cambia los botones | La tarea para y la interfaz muestra su estado real |
| R12 | Restablecer ajustes conserva valores modificados | Vuelven los valores iniciales |
| R13 | Los nombres de archivo se insertan como HTML | Se muestran como texto en la app y los informes |
| R14 | Los ajustes de duplicados no se aplican | La pantalla usa los valores guardados |
| R15 | El vigilante se pierde al salir de la página | Sigue visible y se puede detener |

## 10. Interfaz

La guía de diseño es **Unslop**, de Damir Sokolovsky (@heydamir).


- Usa `web-guidance` como apoyo. No copies Unslop al repo público; acredítala en los agradecimientos.
- Unslop pide esperar la aprobación de la dirección. En este loop ya está aprobado decidirla: escríbela en `docs/DESIGN.md` y continúa.
- Deriva la dirección del producto. No reutilices Catppuccin, la barra lateral ni las tarjetas de la versión antigua.
- Superficies neutras, un acento, una familia tipográfica y un set de iconos. El color fuerte se reserva para el mapa de disco, que es el momento visual de la app.
- Sin gradientes decorativos, brillos, emojis, etiquetas en mayúsculas, contadores de "salud del PC", alarmas ni urgencia falsa.

### Pantallas

1. **Resumen:** discos, último análisis y una acción principal.
2. **Limpiar:** hallazgos por área, nivel, tamaño y explicación en un panel lateral.
3. **Espacio:** mapa de disco y archivos grandes.
4. **Duplicados:** comparación y elección de la copia que se conserva.
5. **Organizar:** carpetas, reglas, vista previa y vigilante.
6. **Inicio y programas:** dos pestañas.
7. **Historial:** operaciones, cuarentena y restauración.
8. **Ajustes:** exclusiones, perfiles, idioma, tema, privacidad, IA y skills.

La confirmación final lista qué se borrará, qué irá a cuarentena, qué necesita administrador y cuánto espacio se libera de verdad. El botón nombra la acción, por ejemplo "Limpiar 2,4 GB".

Cada pantalla cubre estados vacío, cargando, parcial, sin permisos, error, cancelado y completado. Navegación completa con teclado, foco visible, WCAG 2.2 AA y movimiento reducido.

Revisa capturas a 960x640 y 1440x900, en claro y oscuro, y en los dos idiomas. Máximo dos rondas de corrección; lo que quede pendiente se anota.

## 11. Fases

| Fase | Entrega | Se cierra cuando |
|---|---|---|
| 0. Base | Repo local, workspace, `xtask verify`, CI para tres sistemas, `SPEC.md`, `PROGRESS.md` | `verify` funciona y falla si falta un criterio |
| 1. Motor | Escaneo, política, planes, diario, cuarentena y CLI | Pasan A01 a A08 |
| 2. FileForge | Duplicados, organizador, reglas, vigilante, historial, perfiles y exportación | Pasan R01 a R15 en lo que toca al motor |
| 3. Sistema | Catálogos, gestores de paquetes, inicio, programas y helper | Pasan A09 a A13 |
| 4. IA | Asesor local, proveedores, prompt y skills | Pasan A14 a A18 |
| 5. Interfaz | Todas las pantallas, dos idiomas y dos temas | Pasan A19 a A22 y todos los R |
| 6. Revisión | Auditoría de seguridad y simplificación con un subagente de contexto limpio | Sin hallazgos críticos o altos abiertos |
| 7. Publicación | Documentación, instaladores, repo y release | `release-check` en verde |

El repo público se crea al terminar la fase 0 para poder usar CI en Windows y macOS. Hasta la release, su README dice claramente que está en desarrollo y no debe usarse.

## 12. Criterios de aceptación

`docs/acceptance.toml` relaciona cada ID A y R con sus pruebas. `cargo xtask verify` falla si falta un ID, si una prueba no existe, se omite o no pasa.

| ID | Criterio |
|---|---|
| A01 | Ninguna acción se ejecuta sin el hash del plan confirmado |
| A02 | Los symlinks, junctions y montajes no permiten salir de la raíz elegida |
| A03 | Un archivo cambiado entre plan y ejecución se salta |
| A04 | Las rutas protegidas se rechazan, incluso con variantes de mayúsculas, `..` y Unicode |
| A05 | Un corte en cualquier paso del diario no pierde archivos |
| A06 | Mover a cuarentena y restaurar conserva contenido, fechas y permisos admitidos |
| A07 | Falta de permisos, disco lleno y archivo bloqueado producen un resultado parcial correcto |
| A08 | Escanear 200.000 archivos sintéticos usa menos de 300 MB de memoria |
| A09 | Cada regla del catálogo tiene prueba positiva, negativa y textos en ambos idiomas |
| A10 | El helper rechaza acciones desconocidas, rutas libres y entradas manipuladas |
| A11 | Los gestores de paquetes se prueban con salidas reales guardadas y en contenedores de Arch, Debian y Fedora |
| A12 | Desactivar y reactivar una entrada de inicio la deja igual en los tres sistemas |
| A13 | Una app abierta impide limpiar su caché |
| A14 | Ninguna respuesta de IA rebaja la protección ni añade acciones |
| A15 | El modelo local no marca como limpiable ninguna ruta `Protected` del conjunto de prueba, de al menos 300 rutas |
| A16 | Las instrucciones maliciosas en nombres de archivo y skills no cambian la política |
| A17 | Con la IA externa desactivada no se abre ninguna conexión |
| A18 | La clave API no aparece en ajustes, logs, exportaciones ni errores |
| A19 | Un flujo completo de análisis, revisión, limpieza y restauración pasa con datos temporales |
| A20 | Axe no encuentra infracciones y el flujo principal funciona solo con teclado |
| A21 | No faltan traducciones ni se corta texto a 960x640 |
| A22 | La app instalada arranca en los tres sistemas en CI |

`verify` también ejecuta `cargo fmt --check`, `clippy` con avisos como errores, todas las pruebas, `cargo deny`, comprobación de tipos, build de la interfaz y búsqueda de secretos. Al final imprime:

~~~text
VERIFY: PASS
~~~

Lo que solo pueda probarse en Windows o macOS se marca `CI`, nunca `PASS` en local. `release-check` exige el resultado verde de ese mismo commit en Actions.

## 13. Publicación de la 0.1.0

### Documentación

- `README.md` en inglés y `README.es.md`: qué hace, captura real, instalación, primer uso, qué toca y qué no, IA y privacidad, límites, compilación y licencia.
- `docs/`: arquitectura, modelo de seguridad, catálogo de limpieza, IA y skills, modelo local, diseño y desarrollo.
- `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md` y `LICENSE`.
- Texto directo y comprobable. Sin eslóganes, emojis, filas de badges, promesas absolutas, cifras sin medir ni comparaciones con CCleaner que no tengan fuente.
- Cada comando del README se ejecuta en un entorno limpio antes de publicar.

### Instaladores

- Linux x86_64: `.deb`, `.rpm` y AppImage.
- Windows x86_64: instalador NSIS.
- macOS: `.dmg` para Apple Silicon e Intel.
- `SHA256SUMS`, SBOM y atestación de procedencia de GitHub. Acciones de terceros fijadas por SHA y permisos mínimos.

No hay certificados de firma. Windows mostrará SmartScreen y macOS puede bloquear la primera apertura. El README lo explica y enseña a verificar la descarga. No recomiendes desactivar las protecciones del sistema.

### Condiciones para publicar

1. `cargo xtask verify` en verde y todos los criterios `CI` en verde sobre el mismo commit.
2. Sin hallazgos críticos o altos abiertos en la revisión de la fase 6.
3. Historial sin secretos, correo personal, rutas locales ni datos reales.
4. Instaladores probados en runners limpios.
5. Documentación y capturas al día con la app.

Entonces: tag `v0.1.0`, release en borrador, comprobación de archivos y sumas, y publicación. Si una condición no se cumple, no publiques ni reduzcas el alcance: anota el bloqueo y para.

`cargo xtask release-check` comprueba en GitHub que el repo es público, la CI del tag está en verde, la release no es borrador, están todos los archivos y las sumas coinciden. Al final imprime:

~~~text
RELEASE_CHECK: PASS v0.1.0
~~~

## 14. Informe final

En español y breve: enlace a la release, qué funciona, qué se probó en cada sistema, límites conocidos y decisiones tomadas durante el loop.
