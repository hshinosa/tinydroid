# Usage

- [Windows](#windows)
- [Linux](#linux)
- [macOS](#macos)
- [Browser](#browser)
- [Installing apps](#installing-apps)
- [Developing with adb](#developing-with-adb)
- [Options](#options)
- [Frame rate](#frame-rate)
- [Rotation, full screen and keys](#rotation-full-screen-and-keys)
- [Location and motion](#location-and-motion)
- [Game mode and graphics](#game-mode-and-graphics)
- [Web pages in apps](#web-pages-in-apps)
- [Files, disk and memory](#files-disk-and-memory)
- [One device per computer](#one-device-per-computer)
- [What Tinydroid does not do, and why](#what-tinydroid-does-not-do-and-why)
- [When something goes wrong](#when-something-goes-wrong)
- [Measurements](#measurements)
- [Limitations](#limitations)
- [Patents](#patents)

Most settings are in the app Settings on the home screen of the device. They are kept in the folder `storage`, together with the apps and their data. Language, region, time zone and the way of counting hours are those of the computer until you choose others there.

## Windows

You need 64-bit Windows 10 (1803) or newer.

Unpack the whole ZIP into a folder and start `tinydroid-v<version>.exe`. The program is not signed, so Windows may show "Windows protected your PC" the first time: choose "More info", then "Run anyway".

Drag an `.apk`, `.xapk`, `.apks`, `.apkm` or a `.zip` with APKs into the window to install it. Other files go to the Download folder of the device. A button below the screen allows or blocks the network for apps.

Everything lies in the folder of the program. `image` is Android, `storage` has the apps, their data and the log `tinydroid.log`. If that folder cannot be written to, the data goes to `%LOCALAPPDATA%\Tinydroid`. To update, put the new program into the old folder and start it. To uninstall, delete the folder.

## Linux

You need x86-64 and glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36). A program that you have built yourself also needs a glibc that is not older than on the computer where it was built.

There is no window on Linux. The screen is a page that only this computer can open:

    ./tinydroid --serve 8080                          # the screen is at http://localhost:8080
    ./tinydroid --serve 8080 --net                    # apps may use the network
    ./tinydroid --serve 8080 --net --adb              # and adb can connect
    ./tinydroid --serve 8080 --app app.apk            # install an APK for this run only
    ./tinydroid --serve 8080 --share ~/Documents      # apps see that folder as /sdcard/Computer

Files that you drop on the page go to the Download folder of the device, APKs are installed. What you copy into `storage/data/app` is installed as well. `storage` is made next to the program, or at the top of the source tree if the program was started from `target`.

Apps have no network unless you say `--net`.

## macOS

**On an Intel Mac: Tinydroid.app**, a program like others, with a window of its own. It needs macOS 11 or newer, no Linux and no browser. There is no finished package to download so far; [it is built on Linux](building.md#macos). Unpack it on the Mac, put `Tinydroid.app` into `Applications` and open it with a double click.

- **The first time** macOS refuses to open a program that was downloaded and that Apple has not checked, and Tinydroid has not been sent there. On macOS 15 and newer: click Done, open System Settings, Privacy & Security, and at the bottom click Open Anyway. On older versions: hold Ctrl, click the program, and choose Open. A program that you have built or copied yourself opens at once.
- **Apps** are installed by dropping an APK onto the window or onto the icon in the Dock, with Open APK in the menu (Cmd+O), or with a double click on the APK. Other files go to the Download folder of the device. "Open folder on the computer" in the menu shows where they are.
- **Apps and their data** are in `Library/Application Support/Tinydroid` in your home folder. Delete that folder and the program, and everything is gone. The logs `tinydroid.log` and `window.log` are there as well.
- **Camera, microphone, location and Bluetooth** are those of the Mac. The device asks which of its apps may use them, and macOS asks once whether Tinydroid may. What was refused can be changed in System Settings, Privacy & Security. For the location, Location Services have to be turned on for the whole Mac as well; if they are off, macOS asks nobody and apps get no location. Tinydroid then says so, with a button that leads to the settings. On macOS 11 camera and microphone may be missing: programs could answer for their pages only from macOS 12 on, and nobody has tried it.
- **The window** is as big as the device and as sharp as the screen, and turns with it. Cmd+0 brings back the size at which each pixel is one of the screen. "Screen" in Settings has other sizes, from 720 x 1280 to a tablet, and takes any width, height and density of your own; Tinydroid restarts for it, and the window shows a screen smaller that does not fit. That changes the screen only: the device still says that it is Tinydroid. [All keys](#rotation-full-screen-and-keys)
- Closing the window ends the device. The app in front gets a moment to save. Opening Tinydroid a second time brings the window to the front.

It has run on one Intel Mac so far, with macOS 15.7: the window opens with the home screen, sharp, and takes clicks and scrolling. It gave pictures of the camera and sound of the microphone, played sound before, during and after that, found Bluetooth devices and let one be chosen, and left no process behind when it ended. A page of emoji came out whole, and its Radeon Pro 5300M showed 60 pictures a second of a test in 3D in game mode. Scrolling in Settings, which goes past the page of the window as well, missed one beat of 60 a second where it missed forty through the page. Notifications have not been seen on a Mac yet. That Mac had Location Services turned off, so nobody has seen a location there yet. The program behind the window has passed its tests on macOS 26 as well. A connection to a Bluetooth device, files that are dropped and the menus are tried on Linux only, with something else in the place of macOS (`tests/jendela.sh`), or not at all. Compared with the program for Linux it does not pack unused memory, and web pages cannot lead back to apps by a name of their own (`example://`). Emoji are Apple's, from the font of macOS; it stays where it is and is only read. If you would rather have those of Android, `brew install --cask font-noto-color-emoji` and start Tinydroid again (not tried). For web pages inside apps it takes Chrome, Chromium, Edge or Brave from `Applications`; without one of them, such pages have a button that opens them in your browser.

**The same program with its screen in a browser**: `tools/mac.sh`, in the folder with the source code, in Terminal.

    tools/mac.sh --package tinydroid-macos-x86_64.tar.xz     # the first time, and for a newer package
    tools/mac.sh                                             # start it
    tools/mac.sh stop                                        # end it

Program, apps and data are in `.tinydroid` in your home folder then, and not those of Tinydroid.app; `tools/mac.sh remove` deletes them.

**On every Mac, in a small Linux machine**, in which the script builds Tinydroid:

    tools/mac.sh                 # the first time it sets everything up, later it only starts it
    tools/mac.sh stop            # ends it, and gives the memory of the machine back
    tools/mac.sh update          # after git pull; apps and data stay

It needs macOS 13 or newer, an Intel processor or Apple silicon, 8 GB of RAM and 10 GB on the disk. An administrator is not needed. Before it fetches anything it says what, and asks. Google asks by itself about the licence for the build tools and Android's system image; read it, and answer that yourself. With `--package FILE` it takes a finished package for Linux and builds nothing. What is installed in the one way is not seen in the other.

**This way has not been tried on a real Mac so far.** The script and the same version of Lima have run on Linux, with a real machine that was emulated: from nothing to the home screen in the browser, an app dropped onto the page, `adb`, stopping and starting again. Building was tried in Debian 13, too. Not tried are the parts that only a Mac has: Apple's virtualization, the shared folder, and Rosetta. If it fails, please send what it prints.

- **Install an app**: drop the APK onto the page. Or start it with `tools/mac.sh -- --adb`, and on the Mac `adb connect localhost:5555`.
- **Files**: what lies in the folder `Tinydroid` in your home folder is `/sdcard/Computer` for apps, in both directions. Files that you drop on the page go to the Download folder of the device. Nothing else of the Mac can be seen from the machine.
- **Apps and their data** are on the disk of the machine, if there is one, and not in a folder of the Mac, because databases want a file system that is their own, and a shared one is slower. `tools/mac.sh remove` deletes them.
- **Camera, microphone and place** come from the browser, which gives them only to `https` and to `localhost`, so open the page under exactly that name. Tests run in Chromium, so Chrome is the safest choice. Safari and Firefox have not been tried.
- **Web pages inside apps** and the letters of other scripts: `tools/mac.sh extras` installs Chromium and fonts in the machine.
- **If apps crash**, try `tools/mac.sh stop`, then `tools/mac.sh -- --no-jit`. That interprets everything, which is slow, and shows whether translated code is to blame.
- `tools/mac.sh log` shows what Tinydroid prints, `tools/mac.sh --help` the rest.

On an Intel Mac the machine runs on the processor itself, and nothing translates the program. On Apple silicon the machine is one for ARM64, and Apple's Rosetta translates the program in it. Tinydroid finds out at the start whether code that it writes at one address and runs at another one is noticed there, and does without the second address, or without translated code, if not. Whether Rosetta gets along with everything else is not known.

The machine is made with [Lima](https://lima-vm.io), because it is free software (Apache 2.0), needs only what macOS has, and is still built for Intel Macs. As of December 2026:

| | Intel Macs | macOS | Terms |
|---|---|---|---|
| Lima 2.3 | a package with each version | 13 or newer | free |
| Homebrew | makes no new packages for Intel any more, and will stop running there from September 2027 on, so the script takes Lima from its authors | 11 to 26 | free |
| OrbStack 2.3 | 2.3.1, one version behind the one for Apple silicon | 15 or newer | paid for work |
| Docker Desktop | yes | the newest and two before; Intel Macs end with macOS 26 | paid for large companies |

In Docker Desktop, turn on host networking in its settings and use `docker run --network host -v /dev/full:/dev/full ...`: Tinydroid listens at 127.0.0.1 only, and has to see that it is the only one on the computer ([below](#one-device-per-computer)). That way, and OrbStack, are not tried.

On macOS 12 or older Lima does not run. There the [version for browsers](#browser) is left, which needs no machine.

## Browser

The same runtime also exists as WebAssembly. It interprets all code, so it is much slower, and it has no network. It also has no `adb`, no web pages inside apps, no shared folder, and no camera, microphone or place. For that it runs on every computer with a current browser, a Mac of any age included, and nothing has to be installed. [building.md](building.md#webassembly) says how to put the page together.

## Installing apps

Native libraries of an app have to be there for arm64-v8a. Apps without native code always fit.

An app comes in through the window, through `adb install`, or from a store inside the device. [F-Droid](https://f-droid.org) works: download its APK and install it like any other. Apps that install or remove others always ask you first.

Of an app that consists of several APKs, only the parts for the processor, the density and the languages of the device are installed. OBB files go to `Android/obb`. An update keeps the data of an app if both versions are signed with the same key.

An app sees the other installed apps only if it declares `QUERY_ALL_PACKAGES` or was made for an older version than Android 11. What other apps can do for it, opening a link or taking a shared text, works in any case.

## Developing with adb

Take `adb` from the Android SDK Platform-Tools. On Windows, Tinydroid listens on port 5555 (`--no-adb` turns that off). On Linux add `--adb`.

    adb connect localhost:5555
    adb install -r app-debug.apk
    adb shell am start -n org.example.app/.MainActivity
    adb logcat

Android Studio, Gradle, Flutter and React Native find the device as soon as `adb` is connected. If your app has native code, build it for arm64-v8a, which is the only processor that the device announces.

| | |
|---|---|
| Files | `push`, `pull`, `run-as` for debuggable apps |
| Packages | `install`, `install-multiple`, `uninstall`, `pm`, `cmd package` |
| Tests | `am instrument`, if the test is signed with the same key as the app |
| Input and views | `input`, `monkey`, `uiautomator dump`, `UiAutomation`, for debuggable apps |
| Ports | `forward` and `reverse`. As in the official emulator, an app reaches the computer as `10.0.2.2`, and a name server that runs on the computer itself as `10.0.2.3` |
| Location | `cmd location providers add-test-provider`, `set-test-provider-enabled`, `set-test-provider-location gps --location 52.5,13.4`, as in Android 12 |
| Looking | `logcat`, `dumpsys`, `screencap`, `settings`, `wm`, `top`, and about a hundred Unix commands |

`screencap` leaves windows black that forbid pictures, as on a phone.

**Debugging.** Java and Kotlin code of an app under development (`android:debuggable`, as every debug build is) can be debugged over `adb`, by whatever speaks JDWP. In Android Studio that is "Debug", or "Attach Debugger to Android Process" for an app that runs already. By hand:

    adb jdwp                                             # 4321, if the app that is open may be debugged
    adb forward tcp:8700 jdwp:4321
    jdb -attach localhost:8700 -sourcepath app/src/main/java

    adb shell am start -D -n org.example.app/.MainActivity   # the app waits for the debugger before anything of it runs
    adb shell am set-debug-app -w org.example.app            # the same whenever it is opened next, by whomever

Breakpoints, steps, exceptions, watched fields, variables and what is in them, and calls of methods work. Code cannot be changed while it runs ("Apply Changes"), and native code has no debugger. While the main thread is halted, shell commands that the app side answers (`am`, `pm`, `settings`) say so and do nothing; `am force-stop` works. A released app is on no list and nobody can attach to it, as on a phone from the shop.

The port is open to this computer only, and it does not ask for a key. The shell is that of a phone from the shop: it has no root and sees no data of apps that are not debuggable.

`tinydroid --console` opens the same shell without adb. `bantuan` lists what Tinydroid adds to it.

## Options

| Option | |
|---|---|
| `--serve PORT` | show the screen as a page at `http://localhost:PORT` |
| `--app FILE` | install an APK for this run; can be given more than once. An archive (`.xapk` and so on) is installed for good |
| `--net`, `--offline` | allow the network (Linux, off unless given), block it (Windows, on unless given) |
| `--share FOLDER` | a folder of the computer that apps see as `/sdcard/Computer` |
| `--adb [PORT]`, `--no-adb` | let `adb` connect, on port 5555 or another one; do not |
| `--console` | a shell of the device in this terminal |
| `--fps N` | frame rate for this run |
| `--game`, `--no-game` | game mode for everything, or for nothing |
| `--gl gpu`, `cpu`, `auto` | who draws OpenGL |
| `--landscape` | hold the device lying, for apps that do not mind |
| `--size WxH`, `--dpi N` | another screen, for example `--size 1080x1920 --dpi 480` |
| `--locale id-ID` | another language and country than that of the computer |
| `--565` | 16-bit colours, which takes less memory |
| `--budget MB` | above this, pages of files are released and unused memory is packed (50) |
| `--no-pack` | do not pack memory |
| `--no-jit` | interpret native code instead of translating it |
| `--safe-writes` | write caches to the disk as well, and wait for the disk when an app asks for it |
| `--proxy URL` | reach the network through an HTTP proxy |
| `--sim CC` | a SIM card from this country, such as `id`, to try an app with it; otherwise there is none |
| `--data FOLDER`, `--sys FOLDER` | another place for apps and data, or for the system image |
| `--script "..."` | without a window: wait, take pictures, measure, and use an app under development; `--help` lists the commands |
| `--log 2..7` | the least important message in the log: 2 is everything, 7 almost nothing |
| `--check [FILE]` | only on Windows: try all parts, see [below](#when-something-goes-wrong) |

`tinydroid --help` lists them all. A development build has a few more, for tests.

## Language

Tinydroid speaks the language of the computer if it knows it, and otherwise English. So far it knows English and Indonesian; [another language is one text file](../CONTRIBUTING.md#translating). "Language and region" in Settings changes it at once, for Tinydroid and for the apps. The words of Android itself, such as Copy and Paste, are there in 80 languages. The log, the console and `--help` are always in English.

## Frame rate

The rate can be dynamic, which is about 60, or 30, 60, 90 or 120 frames per second. A frame is only drawn when something has changed. On Windows the rate goes with the monitor: 120 on a 60 Hz monitor gives 60, dynamic on a 144 Hz monitor gives 72.

Set it in Settings, with the FPS button of the window, or through adb:

    adb shell settings put system peak_refresh_rate 120

In the console, `fps 120` sets it, and `laju 5` counts for five seconds how many frames were shown and how evenly they came.

If an app is too heavy for the chosen rate, it gets an even fraction of it, for example 60 instead of 120. Games do not: each of their frames is shown as soon as it is there.

In Tinydroid.app on a Mac, while nobody can see the window (covered completely, minimised, hidden, or on another desktop) apps get only 4 frames a second, to save the battery. Sound, downloads, alarms, timers, notifications and a screen that an app records go on as always, and full speed is back when the window is seen. A window that is partly visible counts as seen. A game goes on, but slowly: what it does once in each frame (a few do their network or their counting that way) happens 4 times a second, and one that waits for two frames between two of its own moves slower than the clock.

With "Pause apps while the window is hidden" in Settings (off at first), the app in front is also paused and stopped after 5 seconds in which nobody can see the window, as when a phone's screen is turned off, and comes back with the window. It is not paused while a media session says that it plays (or its foreground service is one for media playback or a call), while it shows a video, is in a call, uses the camera or microphone, or records the screen. A game that only makes music is paused. An app that starts a new activity (a ringing alarm clock) is up again.

## Rotation, full screen and keys

The device turns when an app asks for it. Rotation and full screen are remembered for each app.

| Key | |
|---|---|
| F11, Alt+Enter | full screen; the buttons appear when the mouse touches the lower edge |
| Ctrl+R | turn the device |
| F10 | show the frame rate |
| Ctrl+V | paste text |
| Esc, right mouse button | Back |
| Wheel | scroll |

In the window of a Mac these are in the menus, with the keys that a Mac has for them: Cmd+[ or Esc for Back, Cmd+Shift+H for Home, Cmd+R to turn the device, Ctrl+Cmd+F for the full screen, Cmd with +, - and 0 for the size, Cmd with X, C, V and A for text, Cmd+T for a panel that tilts and shakes the device, if the device has it. What you copy in an app is on the clipboard of the Mac as well.

The keyboard types into the text field that has the focus. If there is none, apps get the keys themselves, which games use (arrows, WASD, Space, Enter).

## Location and motion

With `--serve`, an app that is allowed to know the location gets the one of your computer. The browser asks you first, and in Tinydroid.app macOS does; on a Mac, Location Services have to be on for either. "Location" in Settings sets a fixed one instead, which also works without a page. Apps are told that such a location was entered by hand, and some refuse it. Test providers of apps under development work as on a phone.

"Tilt" below the screen opens a panel for the sensors: drag the small phone to tilt the device, turn it with the compass, or shake it. In a browser that feels motion itself, such as that of a tablet, the device moves with it until you use the panel; "Reset" goes back to that. When an app vibrates, the phone on the page trembles.

## Game mode and graphics

Game mode removes the limit on memory, packs nothing, uses all cores for drawing and keeps 60 frames per second. It turns itself on for apps that declare themselves as games, that use a known engine (Unity, Cocos, Godot, libGDX, SDL and others) or that draw the whole screen with OpenGL, and it ends with the game. Settings, `--game` and `--no-game`, or `game on|off|auto` in the console override it.

In game mode OpenGL is drawn by the graphics card, if its driver supports OpenGL 4.3 or OpenGL ES 3, or on a Mac OpenGL 4.1. Everything else uses a renderer of our own on the processor, because loading a driver can take hundreds of megabytes. Settings, `--gl`, or `gl gpu|cpu|auto` in the console override that. If a driver takes Tinydroid down, the next start uses the processor.

From its second start on, a game that the graphics card draws has as many pixels as its window shows, up to 1920x1080. If the card cannot keep up with that for half a minute, the game gets fewer the next time.

The graphics card has been tested with Mesa's software drivers, and little with real cards. If the window of a game stays black or flickers, turn off "Straight to the window" in Settings. If the picture is wrong, let the processor draw. A report with the name of the card helps.

## Web pages in apps

Tinydroid has no web engine of its own. A WebView is drawn by the Chrome or Chromium of this computer, which runs without a window, with a folder of its own in `storage`, and only while a page can be seen. It takes about 240 MB then, which are not part of Tinydroid's own memory; the title of the window shows them separately. Without a browser an app gets a button that opens the page outside. `TINYDROID_BROWSER` can name the program if it is not found.

An app can also open a page in the browser that you use yourself, to sign in for example, and get the answer back through an address of its own (`org.example.app:/callback`). For that, Tinydroid registers the name with the system for the current user, for 15 minutes at most: under `HKCU\Software\Classes` on Windows, as a `.desktop` file on Linux. It does so only if no other program has that name, and takes it back when the answer is there.

## Files, disk and memory

The shared storage of the device is `storage/storage/emulated/0`. The app Files shows it, and on Windows it can open a folder in Explorer.

Caches of apps stay in memory and are not written to the disk. Everything else is written, but not at once: a crash of an app or of Tinydroid loses nothing, a power failure can lose the last seconds and may damage a database that was just being written. `--safe-writes`, or the switch in Settings, writes as a phone does. Settings also shows how much has been written since the start.

An app that needs more than its budget of memory gets it. It is only asked to give back caches, as on a phone that is short of memory.

## microG

[microG](https://microg.org) is an open replacement for a part of Google's Play services. It is not included, and nothing of Google's is. This fork only recognises it if you install it yourself:

1. Get `com.google.android.gms` and `com.android.vending` from [microG's releases](https://github.com/microg/GmsCore/releases) (the files without `-hw` or `-user` in their names) and install both like any other app.
2. Open the settings of Tinydroid, and turn on "Stand in for Google Play services" under microG. It is off at first. The line is there only if microG is installed and signed with microG's own key.
3. Open microG's own settings. "Self-Check" says what works. Let it have the location there if apps shall get theirs through it. Device registration and Cloud Messaging are off until you turn them on, and only then microG speaks to Google's servers for them.

From then on microG may show other apps the signature that it asks for, as its [documentation](https://github.com/microg/GmsCore/wiki/Signature-Spoofing) wants it from a system. Every byte of its files is checked against microG's key first. No other app can do this, whatever it is called.

What works: apps find Google Play services in the right version, maps are drawn (by MapLibre, with maps of microG's providers), and the page to sign in opens. Questions for the location go to microG, which takes it from this device ([Location and motion](#location-and-motion)). What does not: messages could arrive only while the app that wants them is open, checks like Play Integrity and SafetyNet are not passed, and there is no store, no purchase and no licence.

microG runs in the process of the app that needs it, so it adds to its memory, and native code of that app could read what microG has in memory. If that worries you, do not sign in with an account that matters to you.

## Bluetooth

Apps can talk to devices with Bluetooth Low Energy (a heart rate strap, a thermometer, a board that you program) if the page of `--serve` is open in Chrome or Edge and the computer has Bluetooth. On macOS and Windows that works at once; macOS asks whether the browser may use Bluetooth. On Linux Chrome wants the flag `#enable-experimental-web-platform-features`. Safari and Firefox have no Bluetooth for pages.

When an app starts a scan, a panel appears on the page. "Choose a device" opens the browser's own list, and what you choose there is what the app finds. A device that was chosen stays known to this app until the page is closed or loaded again; after that the page asks you to choose it once more when the app wants to connect to it.

The browser sets these limits, and Tinydroid does not get around them:

- One device at a time, after a click. An app never hears about devices that you have not chosen. A scan without a click finds nothing, and one that lasts only a few seconds may end before you have chosen: then the device is found by the next scan.
- Services have to be named before the choice. The page names those of the Bluetooth standard, those in the filters of the scan, those whose UUID stands as a text in the code of the app, and those that the app has asked for earlier. If an app wants another one, the page says so and lets you choose the device again.
- Some things no page may use: input devices, security keys, updates without a signature, and serial numbers.
- Addresses are made up from a name that the browser gives a device. They look like random ones, and are not those that are printed on the device.
- The strength of the signal is unknown: 127 in a scan, and `readRemoteRssi` fails. What a device advertises is known only as far as the name and the services that it was filtered by.
- `requestMtu` answers with the size that the browser tells, and with 23 if it tells none, which is what every device takes. Longer values can still be written with an answer, and read.
- Filters by the data of a service or by an address cannot be handed to the browser; its list is longer then.
- No bonding by the app: the browser pairs by itself when a device wants it. No signed or reliable writes, no advertising, no GATT server, no L2CAP, and none of the classic kind: a search finds nothing, and sockets fail.

`CompanionDeviceManager` works, too: the list of the browser takes the place of its dialog. In the window of Windows and in the build for the browser there is no Bluetooth.

In the window of a Mac it comes from macOS itself. "Choose a device" opens a list of Tinydroid's own, which shows what is near and fits what the app looks for, with the strength of the signal. Of the limits above, the one on services does not hold there: an app sees all services of a device but those for input devices and security keys, which a phone does not open to apps either. The others stay, the click among them.

## One device per computer

A computer runs one Tinydroid at a time, whichever user starts it, from whichever folder, and whatever the program is called.

- On Windows a second start brings the open window to the front and hands it the APK or address that you wanted to open. If another version is open, it asks whether to close that one.
- On a Mac a second start of Tinydroid.app brings the open window to the front. If another Tinydroid runs that has no window, it says so and ends.
- On Linux a second start prints that Tinydroid is already running on this computer, and ends with code 3.
- In a browser a second tab waits until the first one is closed.
- In a container Tinydroid starts only if it can tell that it is the only one on the computer. With Docker, `-v /dev/full:/dev/full` makes that possible: a file that all containers share says whether another one runs.

This is part of the source code. There is no option, variable or file for it, because Tinydroid is meant for trying and developing apps, not for running many phones at once.

To run the tests of an app on many devices at the same time, use the official emulator or a test lab.

## What Tinydroid does not do, and why

These limits are part of the source code as well. [CONTRIBUTING.md](../CONTRIBUTING.md#what-is-not-accepted) says what that means for changes.

**No Google services.** Google Play Services and the Play Store belong to Google and are not included. Nothing of Tinydroid pretends to be them either: an app that asks hears that the package is not there, as on every phone without Google. You can install [microG](#microg) yourself, which stands in for some of them. Many apps get along with that. Without microG, those that need Google to sign in, to receive push messages, for maps or for purchases do not, or only partly. A link to the Play Store shows a page that says so and offers F-Droid or your browser.

**No automation of released apps.** A person at the window can do anything. A program can tap, type, and read the views of an app only while the app is debuggable, which is what Android Studio builds while you work on it, and what released apps are not. Our own home screen and settings are open to it as well. This holds for `adb`, for scripts, and for other apps. Pictures of the screen are not covered: `screencap` takes one of any app, as the button of your keyboard does. And what comes in through the window, or through the page of `--serve`, counts as a person; a program that moves the mouse cannot be told from one. Automating the apps of others is what bots do, and Tinydroid shall not be a tool for that. If you test your own app, use its debug build.

**No root.** The shell has the rights that the shell of a phone has. `run-as` opens the data of debuggable apps.

**No disguise.** The device says that it is Tinydroid. It does not take the name of another phone, does not claim that a store has installed an app, and reports no check as passed that it has not made. Apps that insist on a certified phone, as many banking apps and some games do, refuse to run. That is their decision, and we do not work around it.

## When something goes wrong

The log is `storage\tinydroid.log` on Windows; on Linux it is printed. It can contain names of apps and addresses of web pages, so read it before you pass it on.

On Windows, `Periksa.cmd` (or `--check`) tries all parts of Tinydroid on this computer in about two minutes, with a data folder that is deleted afterwards. The result is in `storage\check.txt` and contains no personal data.

If an app stops by itself, try it once with `--no-jit` and once with `--no-pack`. If one of the two helps, please say so in the report.

## Measurements

The numbers are megabytes of RAM for the whole process: Android, the runtime and the app together, without any limit set from outside (RSS, on Linux x86-64).

| | |
|---|---|
| Home screen | 5 to 6 MB |
| 84 open-source apps from F-Droid in use, without a network, third start | 25 MB on average |
| The same apps, the highest moment of each | 42 MB on average; 16 of them go above 50 MB for a moment, mostly games and Flutter apps |

One app beside Android Studio's emulator: [Markor](https://f-droid.org/packages/net.gsantner.markor/) from F-Droid, freshly installed, its first page open, nobody touches it for 45 seconds. Both devices have Android 11.

| | Memory | Home screen only | System on the disk |
|---|---|---|---|
| Emulator, image `google_apis` | 2,962 MB | 2,897 MB | 3,284 MB |
| Emulator, image `aosp_atd` (without Google) | 2,506 MB | 2,489 MB | 3,195 MB |
| Tinydroid | 6 MB | 5 to 6 MB | 120 MB, with the program |

The emulator ran on Linux with KVM and without a window, as a Pixel with 1.5 GB. Its number counts shared pages once (PSS).

An app that is being used takes more than one that waits: compare 25 MB from the first table with 6 MB from the second. Native code, photos and videos are what makes the difference.

To measure yourself, build Tinydroid and run `python3 tests/memori.py`, or `tools/limit.sh`, which sets a hard limit that also counts the pages of files.

## Limitations

- One app at a time. Alarms, reminders and jobs of the others go on beside it, or beside the home screen, for a short time and one after the other. That ends with the window: while Tinydroid is closed or the computer sleeps, nothing rings, and what was missed comes once when it is there again. Tinydroid does not wake a computer. If an alarm clock is set, Tinydroid.app asks before it quits.
- An app that rings falls silent when you open another one. Its page only comes by itself over the home screen; otherwise there is a notification. Accounts are synchronized only while their app is open, unless the app does that with jobs.
- To forbid an app to work in the background, hold it on the home screen, or open its page in the settings.
- Notifications stay when their app is closed: a dot beside the clock says that there is something, and pulling at the status bar shows it, on the home screen and in every app. What shows progress, plays something or belongs to a service in the foreground goes with its app. In Tinydroid.app they are also among the notifications of macOS, which asks once whether that is wanted: with buttons and answers, but without those that only say how something is getting on, and without those that an app wants to keep off a locked screen (`VISIBILITY_SECRET`). "Notifications on the desktop" in Settings turns that off; the menu of an app on the home screen (hold its icon) turns off all of its notifications.
- An app has one process. A service that its manifest puts into a second one is not started; if the app binds to it, it runs in the same process.
- An app can use services, providers and receivers of another installed one that are meant for others. That one is loaded beside it then, and goes away with it. If it fails, it is gone until the app is opened again. It cannot ask for permissions there: open it itself and allow them.
- Native code only for arm64-v8a.
- No telephone.
- Location, motion and vibration need the page of `--serve` or the window of Tinydroid.app, except for a location that you enter yourself. There are no satellites, no addresses (`Geocoder`), and no sensors for light, proximity or steps. Pages in a WebView are not told where the device is.
- Bluetooth is that of the browser that shows the page of `--serve`, or of the Mac in Tinydroid.app, and only as a central device for Bluetooth Low Energy. [What that means](#bluetooth)
- The camera is one of the browser which shows the page of `--serve`, or one of the Mac in Tinydroid.app; without them there is none. An app sees two, one at the back and one in front. Both are whatever camera the browser hands out: a computer with one has the same picture in both, and the browser may ask you first. It has no flash and a fixed focus. Native code has the same two (`ACameraManager`); none of them consists of several, so what the NDK has for the parts of a camera answers that there are none.
- The microphone is that of the browser which shows the page of `--serve`, or of the Mac in Tinydroid.app; without them there is none. Recordings are AAC-LC, or Opus in an Ogg file: an app that asks for AMR in an MP4 or 3GP file gets AAC, and AMR files do not work. Opus is written with the half of it that is made for music, in packets of 20 ms; below about 24000 bits a second a phone sounds better.
- Video: H.264 with 8 bits, H.265 and VP9 with 8, 10 and 12 bits, AV1 in its main profile (8 and 10 bits). More than 8 bits are shown as 8. Films in HDR (HDR10, HLG, and what HDR10+ and most of Dolby Vision have as their base) are shown with the brightness and the colours of a normal screen; their dynamic metadata are not used, and Dolby Vision without such a base (profile 5) has wrong colours. An app that brings its own way from HDR to a normal screen and does not ask the decoder what it gets does that a second time. Others only if the app brings a decoder. Recordings are H.264 without B pictures (Constrained Baseline) with up to 1920 x 1080 pixels at 30 pictures a second: an app that asks for H.265 finds no encoder, and one that asks MediaRecorder for H.263 or MPEG-4 gets H.264.
- Apps can record the screen, and with it what the device plays, under the rules of Android: only media, games and what does not say what it is, and nothing of an app that does not allow it. A service or provider of another app that is loaded only while the recording runs is not heard in it.
- Sound: AAC (LC, and HE-AAC in both versions), MP3, Ogg Vorbis, Opus, FLAC and WAV. Not AAC Main, LTP, LD, ELD and xHE-AAC.
- Without a graphics card OpenGL ES 1.1 to 3.0 is drawn by the processor. That is fine for 2D games and too slow for heavy 3D games.
- Chinese, Japanese, Arabic, Hindi and other scripts are drawn with the fonts of the computer. Where it has none for a script, boxes stand in for the letters.
- A debugger for Java and Kotlin, but none for native code.
- What an app prints becomes a PDF file in the folder with the downloads.
- Apps can show PDF files with the reader of the device (`PdfRenderer`). Pictures in JPEG 2000 stay empty, and fonts that a file does not bring are replaced by those of the device. Notes and filled-in forms are not drawn, as on a phone with Android 11.
- In the browser: no network, no web pages in apps, and everything is interpreted.

[roadmap.md](roadmap.md) says which of these are being worked on, and where help is welcome.

## Patents

Tinydroid contains decoders for H.264, H.265, VP9, AV1 and AAC, and encoders for H.264 and AAC. In some countries patents of others may cover these standards. The AGPL grants rights only to patents of the contributors. Whoever distributes or sells Tinydroid has to find out for themselves whether a licence is needed.
