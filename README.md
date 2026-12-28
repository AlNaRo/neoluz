# NeoLuz

[English](README.en.md)

Luces por capas para el teclado **MadKat Katboard Neo** y todos los ajustes del ratón **MadMouse Neo**, en un solo programa para Windows.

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
- Sigue junto al reloj al cerrar la ventana y puede abrirse con Windows.
- En español y en inglés.

## Instalarlo

1. Baja `neoluz.exe` de la [última versión](../../releases/latest). No hay que instalar nada.
2. Ábrelo. Si Windows avisa de que no lo conoce, es porque no lleva firma digital: **Más información > Ejecutar de todas formas**.
3. En la pestaña Teclado, pulsa **Conectar teclado**, haz la **Prueba de memoria** y activa **Enviar los efectos al teclado**.

El `.exe` lo compila GitHub a partir de este código. Para comprobarlo, con [GitHub CLI](https://cli.github.com):

```
gh attestation verify neoluz.exe --repo AlNaRo/neoluz
```

## Con qué funciona

| Aparato | USB | Estado |
|---|---|---|
| Katboard Neo, distribución española | `1A2C:B820` | Probado en uno real |
| Katboard Neo, forma americana (ANSI) | `1A2C:B820` | Experimental, sin probar. Se elige en Ajustes |
| MadMouse Neo, por cable o receptor | `04F3:026E` · `04F3:026F` | Luz y batería probadas en uno real, por receptor. El resto envía los mismos mensajes que su web |

Hace falta Windows 10 u 11. Por Bluetooth no funciona.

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

Con [Rust](https://rustup.rs) en Windows:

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
| `src/main.rs`, `src/paginas.rs`, `src/tema.rs` | La ventana |

## Gracias a

[OpenAjazz](https://github.com/fried0onion/OpenAjazz-AK820MP), [ak820-control](https://github.com/prasantsh/ak820-control) y [AK820 Control](https://github.com/AkashPanja/AJAZZ-AK820-keyboard-driver), que documentaron el protocolo en un teclado con un chip de la misma familia. NeoLuz no copia su código.

NeoLuz se ha programado con ayuda de Claude, la IA de Anthropic.

## Licencia

[MIT](LICENSE). MadKat, Katboard y MadMouse son marcas de sus dueños.
