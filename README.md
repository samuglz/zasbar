# Zasbar

Lanzador ligero para Windows, escrito en Rust. Abre aplicaciones y archivos desde un atajo de
teclado sin gastar memoria de más y sin depender de programas externos.

## Qué hace

- Buscar y abrir aplicaciones y archivos, con favoritos
- Si no hay resultados, buscar lo escrito en Google o DuckDuckGo
- Menú de acciones (`Ctrl+K` o botón derecho): administrador, Explorador, copiar ruta, ocultar…
- Gestión de ventanas (`Alt+Shift+W`): mitades, tercios, otro monitor y deshacer, con el teclado o el ratón; márgenes, atajos directos y comandos en el buscador; posiciones propias y disposiciones de varias apps
- Calculadora y conversor de px, rem y em
- Historial del portapapeles
- Emojis y símbolos
- Lista de tareas
- Silenciar el micrófono y los altavoces
- Apagar, reiniciar e hibernar, con confirmación
- Modo expandido o compacto, tema claro u oscuro, varios monitores, español e inglés

## Atajos

| Atajo | Acción |
|---|---|
| `Alt+Shift+Space` | Abrir el lanzador |
| `Alt+Shift+V` | Historial del portapapeles |
| `Win+.` | Emojis y símbolos |
| `Alt+Shift+W` | Gestión de ventanas |
| `Ctrl+K` | Acciones del resultado elegido (con el lanzador abierto) |
| `Ctrl+,` | Configuración (con el lanzador abierto) |

Se pueden cambiar en la configuración.

## Compilar

Hace falta [Rust](https://rustup.rs) con las herramientas de compilación de Microsoft (MSVC).

```
cargo build --release
```

El programa queda en `target\release\zasbar.exe`. Los datos se guardan en `%LOCALAPPDATA%\zasbar`,
sin cifrar, incluido el historial del portapapeles.

## Distribuir

Cada descarga de `zasbar.exe` debe ir acompañada de `LICENSE` y `THIRD-PARTY-LICENSES.txt`.
Al cambiar las dependencias, regenera este último:

```
pwsh tools/gen_licenses.ps1
```

## Licencia

El código de Zasbar se publica con la [licencia MIT](LICENSE).

La interfaz usa [Slint](https://slint.dev) con su licencia
[Royalty-free 2.0](https://github.com/slint-ui/slint/blob/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).
Quien redistribuya Zasbar debe cumplir también esa licencia, o elegir otra de las de Slint.

El resto de avisos (librerías, tipografía Inter y datos de emojis) están en
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
