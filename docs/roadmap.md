# Roadmap

What is missing, what is wrong, and what we would like to do next. If you look for something to work on, take anything from here, or an app that does not run. [CONTRIBUTING.md](../CONTRIBUTING.md) says how.

Nothing here has a date.

## Where help is needed most

- Apps. Try the ones that you use or write, and report what does not work.
- Real graphics cards. The path from OpenGL straight into the window has been tried with Mesa's software drivers, hardly with cards of Intel, AMD and NVIDIA (`core/src/gl/host.rs`, `host/src/win/gl.rs`). On macOS one Mac with 15.7 has drawn the test scenes with its Intel UHD 630 and its Radeon Pro 5300M, and shown 60 pictures a second in the window with the latter; no released game has been tried there (`host/src/unix/mac/gl.rs`, `glass.rs`).
- Windows. Most tests run on Linux and under Wine.
- The browser version. It is built with every change, and hardly anybody tries it (`web/`).

## Missing

| What | Where to begin |
|---|---|
| Notifications on the desktop of Windows and Linux; Tinydroid.app has them | `java/tinydroid/Notes.java`, `host/src/unix/mac/note.rs` |
| Work in the background: a `SyncAdapter` runs only while its app is open; ringing ends when another app is opened; `BOOT_COMPLETED` is never sent; jobs that wait for a change of a content address run only while their app is open; the computer is not woken | `java/tinydroid/Later.java`, `Sync.java` |
| Processes of an app besides its main one ([why there are none](#more-than-one-process-for-an-app)): a service that a manifest puts into one is not started unless the app binds to it | `java/tinydroid/Am.java`, `Pm.aside` |
| Another app beside the one that is open cannot ask for permissions, has services and receivers that an intent without a package does not find, and takes the whole process with it if its native code fails | `java/tinydroid/Guest.java`, `Atm.java`, `Pm.java` |
| `<queries>` in a manifest is not looked at: an app for Android 11 without `QUERY_ALL_PACKAGES` does not see the others | `sees` in `java/tinydroid/Pm.java` |
| The debugger cannot change code while it runs ("Apply Changes"), drop frames, count the objects of a class, or tell when threads wait for each other's locks; there is none for native code | `core/src/debug/jdwp.rs`, `core/src/a64/` |
| Location for pages in a WebView (`onGeolocationPermissionsShowPrompt`) | `java/tinydroid/WebPage.java`, `java/tinydroid/Place.java` |
| Encoder and decoder for AMR; recordings that ask for it are AAC. The half of Opus that is made for voices (SILK) at few bits, which the decoder knows and the encoder does not | `core/src/sound/opus/encode.rs` shows how one is built in, `java/tinydroid/Tones.java` how it gets to the apps |
| Encoders for H.265 and VP9; H.264 is there | `core/src/h264/encode.rs` shows how one is built in, `java/tinydroid/Avc.java` how it gets to the apps |
| PDF files: JPEG 2000 pictures (nothing is drawn), ICC profiles (they count as the usual colours), groups that see through to what lies below them, transfer functions; changing a file (`PdfEditor`) | `core/src/pdf/` |
| Printing on paper; now a page becomes a PDF file | `java/tinydroid/Paper.java` |
| RenderScript that an app brings itself; the ready-made scripts work | `core/src/fw/script.rs` |
| Hyphenation for other languages than English | `core/src/gfx/hyphen.rs` |
| Dark colours by force (`forceDarkAllowed`) | `core/src/fw/view.rs` |
| "Always" in the question which app opens something | `java/tinydroid/Atm.java` |
| `window.opener` in a WebView, and input inside frames from other sites | `java/tinydroid/WebPage.java`, `host/src/web.rs` |
| A window on Linux, instead of a page in the browser | `host/src/unix/` |
| macOS without a Linux machine. The program for Intel Macs ([how](building.md#macos)) has run on one Mac, with a window of its own, and nobody has used it for longer. Missing: packed memory, which needs a way to locked pages (Mach exceptions, or a second address for the heaps), emoji of Apple in packed form (`emjc`, which no font of macOS 15 has), its tables for the places of signs (`kerx`, in its Malayalam fonts), native programs with a fixed address below 4 GB (`ET_EXEC`, which Android 5 and later refuse for programs with a linker), a signature that Apple knows and its notarisation, the way back from the browser to an app | `host/src/unix/mac/`, `host/src/unix/code.rs`, `core/src/gfx/font.rs`, `core/src/gfx/apple.rs` |
| `tools/mac.sh` with its Linux machine on a real Mac: Apple's virtualization, the shared folder, Rosetta | `tools/mac.sh` |
| Computers with an ARM64 processor. The program has not been tried there, and it would interpret everything, although the code of apps could run as it is | `core/src/a64/` |
| A system image that is built from the sources of AOSP ([why](building.md#licences)) | `tools/mkimage.py` |

## Wrong, and not understood yet

- With Mesa's OpenGL on Direct3D 12, which Microsoft offers for computers without a driver of their own, an app in game mode ended with E_INVALIDARG as soon as it drew.
- The tests of the ARM64 translator crashed once with SIGSEGV after a few seconds, on a busy computer. More than a hundred attempts did not bring it back.
- Once the installed apps in a data folder were gone: their folders in `/data/app` could not be read as packages. If that happens to you, the log has the contents of `/data/app`. Please send it.

## More than one process for an app

`android:process=":remote"` and `android:isolatedProcess` put parts of an app into processes of their own. Here all of them share the main one. What an app notices of that:

- `Application.onCreate` runs once, with the name of the main process. What an app sets up only for the name of another one is missing when it binds to a service from there.
- Static fields are the same on both sides, and `onBind` hands over the object itself, not a proxy. Apps seldom mind.
- `Process.myPid`, `Application.getProcessName` and `getRunningAppProcesses` know one process, and an isolated service has the number (uid) and the rights of the app.
- A crash in such a service takes the app with it. If a component of another process ends its process, though, that does not end the app (`ending` in `Atm.java`), and pages that show a crash or start the app again work.
- What such a service would do in the background does not happen, because it is not started.

An app that lies beside another one has a class loader, an `Application` and static fields of its own (`Guest.java`), and the same could be done with a second copy of one package. It was looked at and not done:

- Native libraries exist once. Whichever copy loads one second does not get its `JNI_OnLoad`, and its classes would call into the globals of the first. Services in other processes are often there because of native code: players, push, databases, things that may crash. Each copy would need its own libraries, with their data, their relocations and their own translated code.
- Who asks is told by the uid, and the services keep their notes by package. Here both would be equal for the two, and files, preferences and databases would be the same as well, with locks that hold between processes and not within one.
- Classes, statics, strings and translated Java code would be there twice, along with everything that the second `Application.onCreate` sets up, out of 50 MB. That has not been measured.
- Services that work today, because they find what the main process has set up, would stop doing so.

What would carry it is a second real process with a binder between the two, and that is another design than this one.

## Faster and smaller

- The ARM64 translator: guessing where a function returns to, keeping registers across units, condition flags, the instructions for SHA (`core/src/a64/jit/`). Berberis and Digitalis below are worth reading for that.
- Several cores for native code that works in short bursts (`core/src/hands.rs`).
- Every app has its highest memory use in its first seconds. What is read or unpacked there only to be thrown away again?
- When regions of the Java heap are emptied, the search for references opens every packed page. Marking does without that already (`core/src/moves.rs`, `visits.rs`).
- Photos from WebP files stay in memory, because decoding one again takes too long for a frame, 40 ms for a large one. Those from JPEG files give their pixels back (`core/src/gfx/image.rs`, `paint.rs`).
- The tables about classes at the first start of a large app, before it is known which ones are used (`core/src/near.rs`).
- Late pictures in heavy apps, in general: `tests/mulus.sh`, and `tools/dev/late.py`.

## Android's compatibility tests

In 25 modules of the CTS that need no hardware, 9,081 of about 9,735 tests passed when all of them were run. What is known about the others: DNG and lossy WebP, edges and colours of vector drawables, variable fonts, SQL functions that an app writes, dark colours by force, and pictures that are compared with those of a phone. The modules for media, WebView, telephony and security have not been looked at. [testing.md](testing.md#androids-own-tests) says how to run a module.

## What will not come

Google's services or anything of ours in their place (microG is for users to install, see [usage.md](usage.md#microg)), several devices on one computer, automation of released apps, root, and disguises. [usage.md](usage.md#what-tinydroid-does-not-do-and-why) says why.

## Reading

- What a device with Android 11 has to do: [Compatibility Definition](https://source.android.com/docs/compatibility/11/android-11-cdd)
- Translators: [why Rosetta 2 is fast](https://dougallj.wordpress.com/2022/11/09/why-is-rosetta-2-fast/), [Berberis](https://android.googlesource.com/platform/frameworks/libs/binary_translation/+/refs/heads/master), [Digitalis](https://digitalisx64.github.io/)
- Several cores: [QEMU](https://qemu.googlesource.com/qemu/+/021e68ea63c2ca29a657d59ca0a41ee37ecc4513/docs/devel/multi-thread-tcg.rst), [exclusive access on top of compare-and-swap](https://www.sld.cs.columbia.edu/pubs/cota_cgo17.pdf)
- Frames: [refresh rates in Android](https://developer.android.com/games/optimize/display-refresh-rate-change)
