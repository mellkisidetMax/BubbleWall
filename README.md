# BubbleWall

**One ripple across your desktop.** Pick an image and watch it spread from your pointer, across monitor edges, all the way to the farthest corner. The icons stay visible. When the reveal ends, BubbleWall exits.

[Download for Windows x64](https://github.com/mellkisidetMax/BubbleWall/releases/latest) · [Español](#en-español) · [Build from source](#build-from-source)

![Real screen recording showing a blue wallpaper changing to a mountain lake across a portrait and a landscape monitor, then back again](demo.gif)

Recorded on Windows 11 with a 900 × 1440 monitor to the left of a 1920 × 1080 display. The two reveals use different origins. The recording is cropped for privacy. The artwork shown in the demo belongs to its respective creators and is not distributed as wallpaper.

## Try it

1. Extract the portable ZIP. Open **BubbleWall.exe** or drop a JPG, PNG or BMP file onto it.
2. Choose a picture in the Windows file picker. Cancel leaves the wallpaper untouched.
3. The selected image becomes the wallpaper on **all displays**. Keep the image in its location.

The executable is unsigned. You can inspect the source and build your own copy. BubbleWall runs on demand, needs no admin rights and does not replace Explorer, Smooth or the Windows wallpaper settings. Changes made through other apps do not trigger BubbleWall.

## From PowerShell

~~~powershell
.\BubbleWall.exe ".\lake.jpg"
.\BubbleWall.exe --from -480 120 --duration 650 ".\blue.png"
~~~

- The default origin is the cursor position when the picker closes. Coordinates use physical desktop pixels, including negative values.
- The default reveal takes 920 ms after Windows prepares the image. Duration accepts 0 through 3000 ms. Set it to 0 for an immediate change.
- Windows reduced motion takes priority. A second launch while a change is in progress is ignored.

## How it works

The program asks Explorer for the outgoing desktop and icon layer. This temporary frame stays in memory. A click-through window per display sits below normal applications. Windows changes the wallpaper underneath, then a soft circular mask removes the old frame across all screens. The temporary windows close and the process ends.

If the desktop surface is unavailable, BubbleWall requests a normal wallpaper change. Large images may take extra time to appear. Icon updates can lag until the animation finishes. The standard Explorer desktop is the supported configuration. Live wallpaper engines, remote desktops and mixed DPI configurations have not been validated.

## En español

Descarga y descomprime el ZIP de la versión portátil. Abre **BubbleWall.exe** y elige una imagen, o arrástrala al ejecutable. El mismo fondo se aplicará a todas tus pantallas. Para elegir el origen de la burbuja, haz doble clic en la imagen dentro del selector. El programa termina al completar el cambio y respeta la opción de Windows para reducir animaciones.

## Build from source

Use Windows 11, Rust 1.90 or newer and the Windows build tools for your Rust toolchain.

~~~powershell
cargo test --locked
cargo build --release --locked
.\target\release\BubbleWall.exe
~~~

## Origins and license

BubbleWall started as [a wallpaper transition prototype for Smooth](https://github.com/fursonek/smooth/issues/1553). This standalone utility is maintained independently by [@mellkisidetMax](https://github.com/mellkisidetMax). Thanks to the Smooth contributors for the original context. Source code is licensed under [GPL-3.0-only](LICENSE).
