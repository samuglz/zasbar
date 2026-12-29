# Zasbar

Lanzador ligero para Windows en Rust con interfaz Slint. Alternativa personal a Raycast:
el objetivo principal es gastar poca RAM y no depender de programas externos.

## Arquitectura

```
ui/             solo aspecto (.slint); colores y medidas en theme.slint
src/features/   qué hace cada utilidad
src/platform/   llamadas a Windows
src/app/        une las tres (lo único que conoce Slint)
src/main.rs     arranque
```

Dependencias permitidas: `app` usa todo; `features` usa `platform`; `platform` no usa
ningún otro módulo del proyecto. Las utilidades llaman a `platform` directamente, sin
interfaces intermedias.

## Reglas

1. `features/` y `platform/` no usan Slint. `ui/` no contiene lógica de las utilidades.
2. Cada utilidad nueva es un módulo en `features/` que implementa `Feature`. La excepción es la gestión de
   ventanas: es un panel y no una lista, así que solo pone su cálculo y sus datos en `features/`.
3. `unsafe` y las llamadas a Windows solo van en `platform/`.
4. Cada utilidad con lógica lleva su test.
5. Ninguna dependencia nueva sin justificarla.
6. Memoria: menos de 20 MB de RAM privada con la ventana abierta. Si se supera, se
   revisa antes de seguir.
7. "Extensión" significa plugin hecho por terceros. Lo que viene de serie no se llama así: cada utilidad
   tiene su propia opción en el menú de Configuración.
8. Las apps se abren a través del Explorador, para que no sean procesos hijos del lanzador.

9. Toda confirmación usa el diálogo de `ui/dialog.slint` (Cancelar y confirmar), nunca el texto de la fila
   o del botón. Confirmar va en `Theme.danger` si se puede perder algo y en `Theme.accent` si no.

`tests/arquitectura.rs` comprueba las reglas 1 (parte de Rust) y 3. El resto se revisan a mano.
No relajes ese test para que pase un cambio: corrige el cambio.

## Idiomas

Todo texto visible se escribe en inglés dentro de `tr("…")` (Rust) o `@tr("…")` (Slint) y se traduce
en `lang/<idioma>/LC_MESSAGES/zasbar.po`. Un test falla si falta alguna traducción.

## Comandos

```
cargo test
cargo build --release
```

Antes de dar un cambio por terminado, `cargo test` debe pasar.
