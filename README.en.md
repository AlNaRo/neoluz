# NeoLuz

[Español](README.md)

Layered lighting for the **MadKat Katboard Neo** keyboard and every setting of the **MadMouse Neo** mouse, in a single Windows app.

> **This is not an official MadKat program** and has no connection with the brand. Use it at your own risk.

![Keyboard page](docs/keyboard.png)

## What it does

**Keyboard**
- Layered effects: solid color, keys that stay lit, ripples when you type, rainbow, fire, audio meter, screen colors… more than 20 in all.
- Each layer can cover the whole keyboard or just the keys you choose.
- The keyboard's 20 built-in effects.

**Mouse**
- Lighting, DPI levels and their colors, polling rate, lift-off distance (LOD), sleep, Motion Sync, Angle Snap and Ripple Control.
- What each button does, including key combinations and macros.
- Profiles, and battery level.

![Mouse page](docs/mouse.png)

**App**
- Keeps running next to the clock when you close the window, and can open with Windows.
- In Spanish and English.

## Getting it

1. Download `neoluz.exe` from the [latest release](../../releases/latest). There's nothing to install.
2. Open it. If Windows says it doesn't recognize the app, that's because it isn't digitally signed: **More info > Run anyway**.
3. In the Keyboard tab, click **Connect keyboard**, run the **Memory test** and turn on **Send effects to the keyboard**.

GitHub builds the `.exe` from this code. To check it with [GitHub CLI](https://cli.github.com):

```
gh attestation verify neoluz.exe --repo AlNaRo/neoluz
```

## What it works with

| Device | USB | Status |
|---|---|---|
| Katboard Neo, Spanish layout | `1A2C:B820` | Tested on a real one |
| Katboard Neo, American shape (ANSI) | `1A2C:B820` | Experimental, untested. Choose it in Settings |
| MadMouse Neo, by cable or receiver | `04F3:026E` · `04F3:026F` | Lighting and battery tested on a real one, by receiver. Everything else sends the same messages as its website |

You need Windows 10 or 11. Bluetooth doesn't work.

**The keyboard refreshes about 17 times per second** when it's painted key by key. That's its own limit, measured on video: no app can go faster in that mode.

### If a key doesn't light up

Settings > **A key doesn't light up**. Click the key and answer about 7 yes-or-no questions. If your keyboard isn't the one in the table, [open an issue](../../issues) saying which key it was and which light number came out, so it works out of the box for everyone else.

## What it sends to your devices

- It only writes to those exact models. For any other device, it just reads how it identifies itself.
- To the keyboard, only lighting commands. Firmware, macro and key-remapping commands don't exist in the program.
- To the mouse, the same messages as its web configurator, and only when you click "Apply".
- The keys you press are used for the effects and then forgotten: they're never saved and never leave your PC. The exception is macros you record yourself.
- It never connects to the internet.

## Building it

With [Rust](https://rustup.rs) on Windows:

```
cargo test
cargo build --release
```

On Linux, `NEOLUZ_SIMULADO=1 cargo run` opens the window with a pretend keyboard and mouse.

## Contributing

**Adding a language:** copy `idiomas/en.json`, translate the right-hand side of each line and add your language to the `IDIOMAS` list in `src/idioma.rs`. `cargo test` tells you if any phrase is missing.

**Where to start in the code** (names and comments are in Spanish):

| File | What's in it |
|---|---|
| `src/katboard.rs` | The keyboard protocol, and which light belongs to each key |
| `src/raton.rs`, `src/mando.rs` | The mouse messages |
| `src/efectos.rs`, `src/patrones.rs` | The effects: time and key presses go in, colors come out |
| `src/salida.rs` | The thread that computes and sends frames |
| `src/teclado.rs` | The keyboard drawing, European and American |
| `src/main.rs`, `src/paginas.rs`, `src/tema.rs` | The window |

## Thanks to

[OpenAjazz](https://github.com/fried0onion/OpenAjazz-AK820MP), [ak820-control](https://github.com/prasantsh/ak820-control) and [AK820 Control](https://github.com/AkashPanja/AJAZZ-AK820-keyboard-driver), which documented the protocol on a keyboard with a chip from the same family. NeoLuz doesn't copy their code.

NeoLuz was programmed with help from Claude, Anthropic's AI.

## License

[MIT](LICENSE). MadKat, Katboard and MadMouse are trademarks of their owners.
