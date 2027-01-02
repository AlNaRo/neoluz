# NeoLuz: software for the MadKat Katboard Neo keyboard and MadMouse Neo mouse

[Español](README.md)

Free app for Windows and Linux to change the RGB lighting of the **MadKat Katboard Neo** in layers and every setting of the **MadMouse Neo**, without relying on a website.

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
- Keeps running next to the clock when you close the window, and can open when you turn on your PC.
- In Spanish and English.

## Getting it

### On Windows

1. Download `neoluz.exe` from the [latest release](../../releases/latest). There's nothing to install.
2. Open it. If Windows says it doesn't recognize the app, that's because it isn't digitally signed: **More info > Run anyway**.
3. In the Keyboard tab, click **Connect keyboard**, run the **Memory test** and turn on **Send effects to the keyboard**.

### On Linux

1. Download `neoluz-linux.tar.gz` from the [latest release](../../releases/latest), extract it and put it where it will stay, for example:

   ```
   mkdir -p ~/.local/bin && tar -xzf neoluz-linux.tar.gz -C ~/.local/bin neoluz && ~/.local/bin/neoluz
   ```
2. In the Keyboard tab, click **Install the service**. Your system asks for your password once.
3. Carry on as on Windows: **Connect keyboard**, **Memory test** and **Send effects to the keyboard**. In Settings you can add it to the applications menu.

**Who sees your keys on Linux.** Effects that respond to typing need to read the keyboard, and giving your user that permission would give it to all your programs. That's why NeoLuz comes in two parts:

- A small **service**, with its own user, is the only one that reads the keys, computes the effects and paints the lights. It has no internet, can't see your files and can't write to disk. It only runs while NeoLuz is open, and only looks at the keys if an effect uses them.
- The **window** sends it your layers and never receives what you type. Like any program, it only sees the keys you press while it's in front.

Only the user who installed the service can connect to it. Your other programs could ask it to change the lights or the mouse settings, but not to tell them what you type. In Settings you can check that the keyboard is closed to other programs, and remove the service. Everything it installs is in [`recursos/instalar.sh`](recursos/instalar.sh), and its limits are in [`recursos/neoluz.service`](recursos/neoluz.service).

Linux details:
- Tested on CachyOS with a real Katboard Neo. It should work the same on other distributions, but nobody has checked yet.
- It needs systemd, which almost every distribution uses.
- Effects respond to keys on the Katboard, not on other keyboards.
- On Wayland it runs through XWayland, which comes with KDE and GNOME. The effect that copies your screen colors only works on X11.
- On GNOME, the icon next to the clock needs the AppIndicator extension.

### Checking the download

GitHub builds the files from this code. To check them with [GitHub CLI](https://cli.github.com):

```
gh attestation verify neoluz.exe --repo AlNaRo/neoluz
```

## What it works with

| Device | USB | Status |
|---|---|---|
| Katboard Neo, Spanish layout | `1A2C:B820` | Tested on a real one |
| Katboard Neo, American shape (ANSI) | `1A2C:B820` | Experimental, untested. Choose it in Settings |
| MadMouse Neo, by cable or receiver | `04F3:026E` · `04F3:026F` | Lighting and battery tested on a real one, by receiver. Everything else sends the same messages as its website |

You need Windows 10 or 11, or a 64-bit Linux from 2024 or later. Bluetooth doesn't work.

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

With [Rust](https://rustup.rs):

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
| `src/hid.rs`, `src/entrada.rs`, `src/bandeja.rs`, `src/entorno.rs`, `src/admin.rs` | What differs between Windows and Linux: USB, key presses, tray icon, sound and permissions |
| `src/servicio.rs`, `src/remoto.rs` | On Linux, the service that sees the keys and how it talks to the window |
| `src/main.rs`, `src/paginas.rs`, `src/tema.rs` | The window |

## Thanks to

[OpenAjazz](https://github.com/fried0onion/OpenAjazz-AK820MP), [ak820-control](https://github.com/prasantsh/ak820-control) and [AK820 Control](https://github.com/AkashPanja/AJAZZ-AK820-keyboard-driver), which documented the protocol on a keyboard with a chip from the same family. NeoLuz doesn't copy their code.

NeoLuz was programmed with help from Claude, Anthropic's AI.

## License

[MIT](LICENSE). MadKat, Katboard and MadMouse are trademarks of their owners.
