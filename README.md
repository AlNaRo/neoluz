# NeoLuz: programa para el teclado MadKat Katboard Neo y el ratón MadMouse Neo

[English](README.en.md)

App gratis para Windows y Linux con la que cambiar las luces RGB del **MadKat Katboard Neo** por capas y todos los ajustes del **MadMouse Neo**, sin depender de una web.

> **No es un programa oficial de MadKat** ni tiene relación con la marca. Se usa bajo tu responsabilidad.

![Página del teclado](docs/teclado.png)

## Qué hace

**Teclado**
- Efectos por capas: color fijo, tecla que se queda encendida, onda al pulsar, arcoíris, fuego, medidor de audio, colores de la pantalla… más de 20 en total.
- Cada capa, en todo el teclado o solo en las teclas que elijas.
- Los 20 efectos de fábrica del propio teclado.

**Ratón**
- Luz, niveles de DPI y sus colores, sondeo, altura de lectura (LOD), reposo, Motion Sync, Angle Snap y Ripple Control.
- Qué hace cada botón, con combinaciones de teclas y macros.
- Perfiles, y nivel de batería.

![Página del ratón](docs/raton.png)

**Programa**
- Sigue junto al reloj al cerrar la ventana y puede abrirse al encender el PC.
- En español y en inglés.

## Instalarlo

### En Windows

1. Baja `neoluz.exe` de la [última versión](../../releases/latest). No hay que instalar nada.
2. Ábrelo. Si Windows avisa de que no lo conoce, es porque no lleva firma digital: **Más información > Ejecutar de todas formas**.
3. En la pestaña Teclado, pulsa **Conectar teclado**, haz la **Prueba de memoria** y activa **Enviar los efectos al teclado**.

### En Linux

1. Baja `neoluz-linux.tar.gz` de la [última versión](../../releases/latest), descomprímelo y ponlo donde se vaya a quedar, por ejemplo:

   ```
   mkdir -p ~/.local/bin && tar -xzf neoluz-linux.tar.gz -C ~/.local/bin neoluz && ~/.local/bin/neoluz
   ```
2. En la pestaña Teclado, pulsa **Instalar el servicio**. El sistema te pide la contraseña una vez.
3. Sigue como en Windows: **Conectar teclado**, **Prueba de memoria** y **Enviar los efectos al teclado**. En Ajustes puedes añadirlo al menú de aplicaciones.

**Quién ve tus teclas en Linux.** Los efectos que responden al escribir necesitan leer el teclado, y dar ese permiso a tu usuario se lo daría a todos tus programas. Por eso NeoLuz va en dos partes:

- Un **servicio** pequeño, con su propio usuario, es el único que lee las teclas, calcula los efectos y pinta las luces. No tiene internet, no puede ver tus archivos ni escribir en el disco. Solo está en marcha mientras NeoLuz está abierta, y solo mira las teclas si algún efecto las usa.
- La **ventana** le manda tus capas y nunca recibe lo que escribes. Como cualquier programa, solo ve las teclas que pulsas con ella delante.

Al servicio solo puede conectarse el usuario que lo instaló. Tus otros programas podrían pedirle que cambie las luces o los ajustes del ratón, pero no que les diga qué escribes. En Ajustes puedes comprobar que el teclado está cerrado a los demás programas y quitar el servicio. Todo lo que instala está en [`recursos/instalar.sh`](recursos/instalar.sh), y sus límites, en [`recursos/neoluz.service`](recursos/neoluz.service).

Detalles de Linux:
- Probado en CachyOS con un Katboard Neo real. Debería ir igual en otras distribuciones, pero nadie lo ha comprobado aún.
- Hace falta systemd, que es lo que usan casi todas las distribuciones.
- Los efectos responden a las teclas del Katboard, no a las de otros teclados.
- En Wayland funciona a través de XWayland, que ya viene con KDE y GNOME. El efecto que copia los colores de la pantalla solo va en X11.
- En GNOME, el icono junto al reloj necesita la extensión AppIndicator.

### Comprobar la descarga

Los archivos los compila GitHub a partir de este código. Para comprobarlo, con [GitHub CLI](https://cli.github.com):

```
gh attestation verify neoluz.exe --repo AlNaRo/neoluz
```

## Con qué funciona

| Aparato | USB | Estado |
|---|---|---|
| Katboard Neo, distribución española | `1A2C:B820` | Probado en uno real |
| Katboard Neo, forma americana (ANSI) | `1A2C:B820` | Experimental, sin probar. Se elige en Ajustes |
| MadMouse Neo, por cable o receptor | `04F3:026E` · `04F3:026F` | Luz y batería probadas en uno real, por receptor. El resto envía los mismos mensajes que su web |

Hace falta Windows 10 u 11, o un Linux de 64 bits de 2024 en adelante. Por Bluetooth no funciona.

**El teclado refresca unas 17 veces por segundo** cuando se le pinta tecla a tecla. Es su límite, medido en vídeo: ninguna app puede ir más rápido en ese modo.

### Si una tecla no se enciende

Ajustes > **Una tecla no se enciende**. Haz clic en ella y contesta a unas 7 preguntas de sí o no. Si tu teclado no es como el de la tabla, [abre una incidencia](../../issues) contando qué tecla era y qué número de luz ha salido: así vendrá bien de serie para los demás.

## Qué envía a tus aparatos

- Solo escribe en esos modelos exactos. Del resto de dispositivos únicamente lee cómo se presentan.
- Al teclado, solo órdenes de luces. Las de firmware, macros y reasignar teclas no existen en el programa.
- Al ratón, los mismos mensajes que su configurador web, y solo cuando pulsas «Aplicar».
- Las teclas que pulsas se usan para los efectos y se olvidan: ni se guardan ni salen del PC. La excepción son las macros que grabes tú.
- No se conecta a internet.

## Compilarlo

Con [Rust](https://rustup.rs):

```
cargo test
cargo build --release
```

En Linux, `NEOLUZ_SIMULADO=1 cargo run` abre la ventana con un teclado y un ratón de mentira.

## Colaborar

**Añadir un idioma:** copia `idiomas/en.json`, traduce la parte derecha de cada línea y añade tu idioma a la lista `IDIOMAS` de `src/idioma.rs`. `cargo test` te dice si falta alguna frase.

**Por dónde empezar en el código:**

| Archivo | Qué tiene |
|---|---|
| `src/katboard.rs` | El protocolo del teclado, y qué luz es cada tecla |
| `src/raton.rs`, `src/mando.rs` | Los mensajes del ratón |
| `src/efectos.rs`, `src/patrones.rs` | Los efectos: entran el tiempo y las pulsaciones, salen los colores |
| `src/salida.rs` | El hilo que calcula y envía los fotogramas |
| `src/teclado.rs` | El dibujo del teclado, europeo y americano |
| `src/hid.rs`, `src/entrada.rs`, `src/bandeja.rs`, `src/entorno.rs`, `src/admin.rs` | Lo que cambia entre Windows y Linux: USB, pulsaciones, icono, sonido y permisos |
| `src/servicio.rs`, `src/remoto.rs` | En Linux, el servicio que ve las teclas y cómo habla con la ventana |
| `src/main.rs`, `src/paginas.rs`, `src/tema.rs` | La ventana |

## Gracias a

[OpenAjazz](https://github.com/fried0onion/OpenAjazz-AK820MP), [ak820-control](https://github.com/prasantsh/ak820-control) y [AK820 Control](https://github.com/AkashPanja/AJAZZ-AK820-keyboard-driver), que documentaron el protocolo en un teclado con un chip de la misma familia. NeoLuz no copia su código.

NeoLuz se ha programado con ayuda de Claude, la IA de Anthropic.

## Licencia

[MIT](LICENSE). MadKat, Katboard y MadMouse son marcas de sus dueños.
