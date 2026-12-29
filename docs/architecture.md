# How Tinydroid works

A phone with Android runs dozens of processes that send messages to each other. Before the first app opens, zygote, system_server, SystemUI and surfaceflinger already hold hundreds of megabytes. Tinydroid asks the question the other way round: what does the one app on the screen need?

The answer is one process. It contains a virtual machine that runs the Java code of Android 11 straight from its files, an interpreter and a translator for the ARM64 code of apps, a renderer, and the system services as ordinary Java objects. The platform code itself is that of AOSP, unchanged. There is no Android kernel, no binder, no zygote and no emulated machine.

This document explains the ideas and says in which files they are. [Building](building.md) and [testing](testing.md) have the practical side.

## Where things are

| Path | Contents |
|---|---|
| `core/src/interp.rs`, `vm.rs`, `class.rs`, `dex.rs` | virtual machine for DEX code, threads and their scheduler |
| `core/src/heap.rs`, `steps.rs`, `seeds.rs`, `visits.rs`, `moves.rs` | Java heap and garbage collector |
| `core/src/dj/` | translator from DEX to x86-64 |
| `core/src/a64/` | ARM64: interpreter, translator (`jit/`), system calls (`proc.rs`), functions of libc in Rust (`hle.rs`), `malloc` (`blok.rs`), JNI |
| `core/src/hands.rs` | more processor cores for native code |
| `core/src/fw/` | native side of the framework: `view.rs` screen, `pulse.rs` time of the frames, `input.rs`, `text.rs`, `res.rs`, `audio.rs`, `os.rs` |
| `core/src/gfx/` | 2D drawing, fonts, picture files |
| `core/src/gl/` | OpenGL ES: a renderer of our own, and `host.rs` for the graphics card |
| `core/src/h264/`, `h265/`, `sound/` | decoders for video and sound, and the encoders for H.264 and AAC |
| `core/src/natives/` | native methods of `java.*`: files, ICU, SQLite, sockets, cryptography, heap dumps |
| `core/src/pack/`, `host/src/cold.rs` | memory compression |
| `core/src/adb/` | adb, the shell and its commands |
| `core/src/machine.rs` | the device as a whole; what a host calls |
| `java/tinydroid/` | system services: `Boot` start, `Pm` packages, `Atm` activities, `Am` processes, `Wm` windows, `Media`, `Installer`, `Settings` and others |
| `apps/home/` | home screen, file manager, settings page |
| `lang/` | what Tinydroid says, in other languages than English |
| `host/src/` | the program for Linux (`unix/`), macOS (`unix/mac/`) and Windows (`win/`); `main.rs` has the options and the script commands |
| `web/` | the browser version |
| `tests/`, `tools/` | tests, and what builds the system image and the packages |

`core` knows nothing about the operating system. It also runs in a browser, so it uses no files, threads or clocks of the standard library; a host hands them in.

## One process, one app

- The device runs on one thread of the operating system. Java threads and pthreads are green threads that the virtual machine schedules (`vm.rs`). Native code that computes a lot can get more cores for that time, see "More than one core".
- System services run in the thread that calls them, without a process, a lock or a thread of their own (`java/tinydroid/`). There is no binder: the interface of a service is a local object, and calling it is calling a method. This is safe because nobody is interrupted in the middle of a service. If a time slice ends there, with no code of the app above it, the thread goes on until it is out, for at most 3 ms (`serve` in `core/src/front.rs`). It stops being safe where a service waits for a lock, a file or a class that is being loaded. What has to stay together there needs a lock, and whoever holds that lock asks no database, calls no code of the app and waits for no class. `tests/services.sh` looks for mistakes of this kind.
- A service is made when somebody asks for it. Methods that nobody has written answer with default values; their classes are generated at run time (`Sys.implement`).
- There is no compositor process and no framebuffer while nothing moves. What has changed is drawn in strips of 128 rows straight into the window.
- One app is alive at a time. When another one opens, the state of the first is saved as Android saves it before it ends a process, and the process is replaced: `exec` on Linux, a new process on Windows, with `--open <apk> [intent]`. Nothing of the old app can stay in memory.

### Another app beside it

Sometimes an app needs another one: it binds to a service, asks a provider, sends a broadcast to a receiver, or waits for the answer of a page. That one is then loaded into the same process as a guest (`java/tinydroid/Guest.java`), with only what was asked for.

- A guest has its own `LoadedApk`, class loader, `Application`, resources, data folder, permissions and uid (10086 and up), and with the class loader its own static fields. `createPackageContext` with the code of a guest gives the app a third copy of the classes, which runs in the name of the app.
- Whose code is it that asks? The nearest frame on the stack whose class does not come from the boot class path says so (`who` in `core/src/fw/guests.rs`). `Process.myUid`, `Binder.getCallingUid`, `ActivityThread.currentApplication` and the services go by it. Every `Binder` remembers who has made it. As long as there is no guest, none of this looks at anything.
- A call to a `Binder` of the other side goes through `Far.java`, as a message does on a phone: `queryLocalInterface` answers null, so everything is written into parcels; the one who is called sees uid and pid of the caller; exceptions come back in the reply; one-way calls arrive later and in their order; calls from the main thread do not arrive on the main thread, and a call back while somebody waits comes to the thread that waits. Intents and results cross over as parcels, too.
- `Pm` says what is exported, which permission is needed, and which packages an app sees (`<queries>`, `Seek.java`). Rights for single addresses of a provider (`FLAG_GRANT_READ_URI_PERMISSION`) hold as long as the process.
- If a guest throws and nobody catches it, the guest is gone: its pages close, `onServiceDisconnected` and `binderDied` are called, and the app goes on.
- Web pages of a guest have cookies and storage of their own. There is one engine at a time, and it starts anew when the other side shows a page.
- For automation the page of a guest counts as that app: if it is not debuggable, nobody gets in through one that is (`robot.rs`).

What is not separate: the main thread, the memory of native code, native libraries by name and signals, and the way to files. Java code of one side does not reach objects of the other by accident, but native code can read all of the process, and whoever knows the path of a file can open it, as before. A native crash of a guest takes the app with it.

### Work in the background

A reminder has to come although another app is open, or the home screen. When an alarm or a job of an app is due that is not open, `java/tinydroid/Later.java` loads it as a guest, sends it the broadcast or binds to its `JobService`, and is done with it afterwards.

**Why a guest and not a process of its own.** A second process would be separate from the first one also in its native code, and could be killed. But it would be a second device beside the first: with services of its own that know nothing of the notifications, volume and files that the other one has, without a binder to ask for them, and with another 7 to 20 MB. And there is one device for each computer. A guest has all of that already, and what it lacks is less important for work without pages:

- It is as separate as any guest. If its native code crashes, the app in front goes with it. `data/system/busy` says who was at work; the next process finds it and counts that as a fall of that package.
- The main thread is shared: a receiver that computes for five seconds holds up the app in front for five seconds.
- A native library exists once in a process, by its name. A guest whose library has the same name as one of the app in front gets that one, as with every guest.
- It cannot ask for permissions. What it was allowed when it was open holds.

**When.** An alarm that has to be on time (`setExact`, `setAlarmClock`, `...AllowWhileIdle`) goes off beside whatever is open. Everything else waits for a pause: two seconds without a touch on the home screen, half a minute beside an app, and never while a game is in game mode; an inexact alarm waits until its window ends. The first seconds of a process belong to the app that was opened.

**Limits.** One package works at a time, and there are three seconds between two of them. An alarm that is due stops the job of another package, which goes on later. A guest has 20 seconds to come up, 10 for an alarm, and 10 minutes for a job (then `onStopJob`, and 8 seconds more); jobs of one package get 10 minutes in an hour, unless its user has let it always run in the background. Alarms of one package are at least 10 seconds apart, repeating ones a minute. Whoever takes longer is ended (`Sys.end`): from then on its threads get an `Error` at the next instruction of its own code (`falls` in `core/src/fw/guests.rs`), as Java has no other way to stop a thread; a loop in native code cannot be stopped. Who falls waits for a minute, after the second time for ten, and after the third until somebody opens the app (`data/system/later`). A guest that has ended is not loaded again into the same process, so beside another app it does nothing more until that one is left. An app that was never opened, or was stopped by force (`am force-stop`), has no alarms and no jobs, as on a phone. The settings of an app and its menu on the home screen have a switch for all of this.

**Pages, services, sound.** In the background nobody opens a page, as since Android 10; a tap on its notification opens the app. There is one exception, which a phone has too: a notification with a `fullScreenIntent`, as alarm clocks have it, shows its page if the home screen is in front and nobody has touched anything for ten seconds. That page belongs to the guest, which goes on ringing. Beside an app there is only the notification. A service in the foreground lives as long as the process: if the user opens another app, the ringing ends with the process. Other services end a minute after the last work.

**The same app is opened meanwhile.** The process is replaced, as always. An alarm that was not dealt with yet and a job that was not finished are still in their files and begin once more, in the app.

**What stays.** Each package has a file in `data/system/alarms` and one in `data/system/jobs`, written a tenth of a second after something has changed. Both begin with the time of the first thing that is due, so nobody has to read what is due next week. A `PendingIntent` is written with its intent and extras; what lives in a process (listeners, binders, files) is not. The end of Tinydroid is not a restart of the phone: nobody gets `BOOT_COMPLETED`, and so nobody would set his alarms again, which is why they stay. What was due while Tinydroid did not run goes off once when it starts again, a repeating alarm with the number of those missed (`EXTRA_ALARM_COUNT`). Uninstalling an app or clearing its data forgets both, an update does not.

**Time.** All of it is kept in the time of day, as the clock that programs measure with stands still while a computer sleeps. The runtime compares the two (`woke`), and if the time of day has jumped ahead, the sleep is added to `elapsedRealtime`, and `Later` looks at once what is due. Tinydroid does not wake the computer.

**Memory.** What a guest has loaded stays until its process ends. Beside an app that is until it is left; the home screen begins anew when the work is done, nothing more is to come within two minutes, and nobody is at it.

**On a Mac.** The window tells macOS that it does something its user waits for, or else App Nap would hold back the timers of a hidden one; the Mac may go to sleep all the same. The page, which makes the sounds, is told to go on when nobody sees it (`stay` and `open` in `host/src/unix/mac/window.rs`). While the window cannot be seen (`occlusionState`), its page tells the device `seen 0` (`Machine::seen`), and beats, `eglSwapBuffers` and `lockCanvas` come 250 ms apart (`pulse::see`); a mirrored or recorded screen, and surfaces that fill a queue, keep their pace. Not slower: Unity counts at most a third of a second for one picture. With the setting for it `Atm.seen` also pauses and stops the activities, 5 s later (`tests/tutup.sh`). When the window is closed, Tinydroid ends, and nothing rings. If an alarm clock is set, the window says so and asks (`data/system/clocks`).

### microG

`Micro.java` is all there is about it. microG asks systems to show other apps the signature that stands in its manifest (`fake-signature`), and only for microG. A package gets that only if it is called `com.google.android.gms` or `com.android.vending`, if it is signed with the key of microG's releases (the SHA-256 of the certificate is in the file) and all of its bytes agree with the signature, and if the user has turned it on. It changes what `PackageInfo` says, and lets all apps see the two packages. Checks among signatures, updates and who has installed an app stay as they are.

## Java code

### In place

DEX files are mapped and read where they lie (`dex.rs`). Classes, methods and `Class` objects are made when they are touched. There is no dex2oat and no boot image. The header of an object has 4 bytes, a reference 32 bits.

The platform code in the image is arranged so that what an app needs while it opens lies on the same pages. `tools/mkimage.py` merges the platform's JAR files into one set of DEX files, and `tools/arrange.py` puts strings and code that starts need next to each other. That saves 3 to 4 MB for each start.

### Tables about classes

A large app loads tens of thousands of classes and goes on with a few thousand of them. Most of the tables would be in memory for the sake of a tenth of their contents, so:

- A method has a record only once somebody asks for it (`class.rs`). A class says which numbers its methods have in the DEX file; `Vm::made` has one word for each method, and `Vm::make` reads the rest from the DEX when the method is first found. The number of a method therefore says nothing about its class or its order; use `in_order`, `virt` or `known_methods`. Fields have no record at all. Where they lie follows from the DEX (`Vm::laid`).
- What the numbers in DEX code stand for is known only as long as somebody asks (`answers.rs`). One hashed table for all files, 16 to 512 KB, forgets what was not used lately. In front of it is a small one with the latest answers, where the interpreter looks first. An answer that is needed again is found by the hash of its name in about a microsecond.
- What is used often lies together (`near.rs`). While an app runs, it is noted which classes and methods keep being asked for (`data/system/places-<hash>`, `places` for the platform). At the next start they get numbers from a range of their own. No class is loaded for this. `TINYDROID_NEAR=3` treats an arbitrary third as used often, for tests; the script command `tabel` shows the contents.
- What can be known about the methods of a DEX file once and for all is computed after an app has first opened, and mapped at later starts (`facts.rs`): the hash of name and descriptor, how many words the arguments take, whether the code is empty. A file that is missing, cut off or of another version is ignored and made again. Whoever changes its contents has to change `END`.

Which registers of a frame hold references is worked out when the garbage collector sees that frame, for that place only (`regmap.rs`). An object lives until its register is overwritten or its method ends, even if nobody reads it any more. Code such as `new Canvas(bitmap).drawOval(...)` relies on that.

### The translator

All Java code starts in the interpreter (`interp.rs`). On x86-64, methods that do a lot of work are translated to machine code (`core/src/dj/`: `mod.rs` runs, counts, enters and leaves, `gen.rs` generates code). One rule holds everywhere: the result is the same as that of the interpreter, bit for bit, and what cannot be translated is left to it.

- Finding hot methods costs nothing for each call. The interpreter works in portions of 2000 units, and whoever is working when a portion ends is noted. The translator starts only when the interpreter was busy for a tenth of a second within one second, so small apps never carry its memory. The threshold doubles with every 384 KB of code, up to a limit of 4 MB (`dj::room`; games get more).
- The frame remains that of the interpreter, the values do not. As long as nobody else can look, values stay in 8 integer and 14 floating-point registers, across blocks and loops. An exit is one call followed by four bytes: which instruction, why, and where the list of values is that are not in the frame yet. `land` writes them there. So exceptions, the garbage collector, stack traces and thread switches need to know nothing about translated code.
- The start of a method, loop headers, exception handlers and the place behind every call can be entered. What is known at an entry must also hold for an interpreter that left somewhere else and enters here again (`pass`).
- Calls go through one record per method (`Rec`), with the first six arguments in processor registers. Virtual calls compare with the class that came last to that place; others are looked up in a shared table.
- There are two tiers. If the slices of a thread keep ending inside one method, it is translated again: small methods are inlined, and calls that always meet one class go straight to the method of that class. If that guess is wrong, the interpreter does the call, and after ten times the code is made anew without the guess.
- What has not been overridden is called directly. A class that is loaded later can change that (`Vm::overrides`); from then on, code that relied on it is not used any more, and whoever runs it leaves.
- Lengths and contents of strings, `Math`, atomics, `arraycopy` and the like become a few instructions.
- Frames do not wait for the translator. While frames are coming it gets at most 0.7 ms of each (`SHARE`), and the rest waits for a pause.
- When its space is full, only code goes that nobody has visited for two seconds (`look`, `sweep`). Ten seconds without a frame leave 512 KB.

Two things are kept for the next start:

- Which methods were worth translating (`dj/warm.rs`, in `data/system/warm-<hash>` and `warm`), four bytes for each. At the next start they are translated in the pauses, at most 1.5 ms at a time. Without such a list the `baseline.prof` that many APKs contain is used.
- For apps with a lot of Java, the machine code itself (`dj/kept.rs`, in `data/system/code-<hash>.<n>`; that of the platform in `code-android.0`, which all apps share). It is made while nobody touches the app, and mapped at the next start. It contains no address of this process. The key is the program, the processor and all DEX files. `TINYDROID_KEPT=0` turns it off.

Apps do not see any of these files.

To find mistakes, a development build knows these variables:

| Variable | Effect |
|---|---|
| `TINYDROID_DEX=0`, `=all` | only interpret; translate everything from the first call |
| `TINYDROID_DEX_HOT=<n>` | second tier after n slices (6; 0 is at once) |
| `TINYDROID_DEX_LEAVE=<n>` | leave at any instruction, after n at the latest |
| `TINYDROID_DEX_NOT=<name>:<from>-<to>` | interpret just these instructions |
| `TINYDROID_DEX_CAP=<bytes>` | space for code |
| `TINYDROID_DEX_DUMP=<folder>` | write the machine code |
| `TINYDROID_SLICE=<n>` | time slices as short as n, also for native code |
| `TINYDROID_GC=<KiB>` | collect garbage each time so much is new |

`tests/acak.sh` makes random Java programs, runs them in the JVM of the computer, interpreted and translated, and compares every line.

## ARM64 code

### Interpreter and translator

All code starts in the interpreter (`cpu.rs`, `simd.rs`, `fast.rs`). In a browser and on processors other than x86-64 it stays there. On x86-64, what runs often is translated (`core/src/a64/jit/`):

- A unit is a group of blocks that have been passed through before, at most 384 instructions, so that a loop does not leave the processor registers. Condition flags are computed only if somebody reads them. Targets that are known only at run time are looked up in a table without leaving translated code. Those looked up last, returns among them, are in a second table that the code reads itself, with 65536 places for each hand: a program of many small functions returns to thousands of places. An instruction that has no translation calls its function in the interpreter.
- "Often" begins at 60 times and doubles with every 256 KB of code, up to 480. The space is a ring of 3 MB (64 MB for games); when it is full, the oldest 384 KB go, and what is still in use soon comes back.
- Code is written at one address and runs at another one that shows the same memory, so no page can be written and executed. At the start a small function that changes a few times shows whether the second address notices (`twins` in `host/src/unix/code.rs`). Where another program translates this one, Rosetta or QEMU, it may not; then both are one address, and if that does not help either, everything is interpreted.
- The code lies in memory that is mapped twice, once for writing and once for executing. If the system refuses that, everything is interpreted.
- Nearly all vector instructions have a translation (`jit/vec.rs`), and some pairs that often come together are done at once. `tests/neon.sh` measures real decoders.
- The result is the same as the interpreter's, bit for bit. `jit/test.rs` compares the two with random programs, and the interpreter was compared with QEMU. NaN values differ between Arm and x86, but every such case makes x86 report "invalid"; that report becomes a fault, and the interpreter repeats the instruction (`fpu.rs`).
- Nothing of this is kept from one start to the next. In games measured on Linux and on an Intel Mac, translating was a small part of a slow start, and translating ahead at the next start could at best save that. Where the time goes instead, a profile in the log can show (docs/building.md, macOS); `tests/mulai.sh` puts two starts of an app next to each other.

### The kernel that is not there

The dynamic linker and libc of AOSP run unchanged on about 100 system calls of our own (`proc.rs`). The functions of libc that are used most (`malloc`, `memcpy`, `strlen`, the locks of pthread) are written in Rust (`hle.rs`). Libraries of the platform such as liblog, libandroid, EGL, OpenSL ES and mediandk are small ELF files that are made when they are needed (`elfw.rs`); their functions are in Rust as well (`ndk.rs`, `sound.rs`, `gl.rs`, `mediandk.rs`, `activity.rs`).

- A system call does not trust an address. A wrong one becomes EFAULT, as on Linux.
- A wild pointer in the code of an app becomes a signal for that app, with the right address and registers, and does not end the process (`trap.rs`).
- A signal belongs to the app first, however often it comes, as on a phone. If there is no handler, that native call ends and its caller in Java gets an InternalError. Signals also end a system call that waits (`signal.rs`), which the garbage collectors of game engines depend on.
- Native methods called from Java run inside the same net (`trap::method`). The program is built with `panic = "unwind"`, so a panic inside of one becomes an InternalError in the app, too.
- `fork` gives a child that may do what nearly every child does: change a few descriptors and become another program, or end (`child.rs`). The thread that forks does that itself, and is the parent again afterwards. A child that wants more gets no process of its own, and `fork` answers EAGAIN. Protections that check an app from a second process cannot do so, and they are not deceived.
- ARM64 programs that an app starts (`ProcessBuilder`, scripts) get a process of their own, as on Android: this program once more with `--program` (`host/src/prog.rs`), without a window and without an app. Those that are linked statically, as Go does it, bring no dynamic linker and run without one.
- A socket that is bound to an address is heard by everyone on the device who sends there, without the network of the computer (`near` in `host/src/net.rs`). Games that are their own server depend on this.

### Memory of native code

Small blocks (below 800 KB, `blok.rs`) lie in chunks of 64 KiB whose places all have the same size. Which ones are used is noted outside of their pages, so `free` does not touch a cold page, and the packer knows which places are empty. Pages without blocks are given back after 0.1 to 0.2 seconds. Every size has a lock of its own. The script command `lubang` shows the contents.

Large blocks have a place of their own (`ghost.rs`), where memory can also have an address without contents: an app that copies pictures from buffer to buffer only moves the note "this row of that picture". The contents are made if somebody reads them outside of that path.

Dart (all Flutter apps) and V8 reserve several gigabytes at once so that 32 bits are enough for their pointers. The first such place (`cage` in `unix/fs.rs` and `win/mem.rs`) is packed like the rest.

### More than one core

The Java heap, windows and services have no locks, because one thread owns them all. ARM64 code that computes touches none of that. So there is one big lock that is free while ARM64 code runs or the first thread sleeps, and up to three other "hands" that go on with threads of the app that compute (`hands.rs`).

- A hand handles futexes, clocks, sleep and files itself, under the lock, and `malloc` and `memcpy` without it. For Java, OpenGL, windows and sound the thread goes back to the first hand.
- A turn on a hand is 1 ms only while another thread waits for a hand, and 8 ms at most. In it the hand asks for the lock only when it needs the device (`stay` and `answered` in `hands.rs`): not after each slice, and not for a futex wait whose word has changed already, a wake of a word that nobody waits for (a bit for each of 4096 hashes of addresses says whether somebody may, `proc::waited`), `ExceptionCheck` and `GetEnv`. A wake of a word that somebody may wait for is noted and done by whoever has the lock next (`proc::wake_later`, which says why none is lost). While Java had the lock, each of these had cost a wait until its turn was over.
- The first hand gives the lock away between two turns of Java, until all who were waiting then have had it (`breathe`), and while somebody waits a turn of Java is a quarter as long.
- Hands come only when native code has used the processor for 40 ms more than a quarter of its time while other threads were waiting (`full`), or when several native threads do so in short bursts and wait for each other, as those of a decoder do (`short`). If nobody has worked outside for 200 ms they sleep, and there is no lock any more. Most apps run without them nearly all the time.
- Atomic operations, ordered stores and barriers are translated differently when there is more than one hand (`lone` in `a64/jit`). Code from before is thrown away when a second hand comes for the first time.
- On Windows a page that is brought back cannot appear together with its contents, so the other hands are stopped for that moment (`quiet` in `host/src/win/mod.rs`). Only threads that have registered are stopped (`hands::hello`). A thread that has not registered must not read the heap of the program.
- Long native methods such as decoding a picture, compressing or a digest are handed to up to two helpers (`ship`, `back`). Only the Java thread that asked for it waits. A job owns everything that it uses: no references into the Java heap, no `Rc`, no `Vm`.
- `TINYDROID_HANDS=1` never uses a second hand, `<n>!` uses n at every opportunity, for tests. The console command `inti` changes it while the device runs, and the script command `jit` prints what each hand did.

On Windows a virus scanner reads a file that is new to it before anybody gets it, which takes 5 to 25 ms. Once two files in a row were slow to open, a helper opens them on the side (`host/src/ahead.rs`). `TINYDROID_SLOW=<ms>` makes new files slow, to try this on Linux (`tests/lambat.sh`).

## Memory

The goal is 50 MB for an ordinary app, everything included, and 6 to 8 MB for the home screen. 84 open-source apps from F-Droid took 25 MB on average and 42 MB at their peak. What is not used must cost nothing.

### Packed pages

Pages that are not in use are packed inside of the process, like zram but without privileges (`host/src/cold.rs`). Two hands of a clock go round the heap of the program, the Java heap and the memory of native code. The first one takes away the right to access a page. Whoever still needs it gets a fault, and the right comes back. What is still locked when the second hand passes is packed to about a quarter (`core/src/pack/`).

- `pack/bytes.rs` is made for opening quickly: about 2 µs for a page. A run of literals together with the copy behind it is one byte and a few bits beside it, and where the next byte is does not depend on this one.
- What nobody has asked for in half a minute is packed once more, four pages together with a search for the cheapest way, and gets another fifth smaller (`press`, `squeeze` in `cold.rs`).
- Pages of a large Java heap use a dictionary of 32 KB, made once from the heap of that app (`pack/heap.rs`).
- Pages of photos contain nothing twice. What is kept is how far each pixel is from the one before it: a third of the size, and 1 µs to unpack (`pack/pixels.rs`).
- Packed pages lie in a log that is filled from the front, in pieces of 32 KB. What goes leaves a hole, and the contents of the piece with the most holes are moved.
- Most pages that come back are looked at only once. So a page is opened for reading and its packed copy is kept; a moment later it goes again without being packed. Whoever comes back soon, or writes, gets it for real.
- For four seconds after the last touch nothing is packed while the screen stands still (`READING` in `machine.rs`): somebody is reading, and the next touch needs all of it again. After a longer rest, what the previous touch needed comes back a piece at a time (`wake`, `go_on`).
- Packing has a budget of time: a sixteenth while there is room, a third above the budget of memory, and at most 8 ms in one step.

A stronger general packer did not help. On real pages deflate at level 9 is only a few per cent smaller, and a table of codes for each page costs more than it saves. The tables in `core/src/pack` were chosen from the memory of apps by `tools/dev/kemas*.rs`.

### The garbage collector

Objects lie in regions of 64 KiB (`heap.rs`). New ones are collected often and quickly; the survivors grow old.

- Old objects are marked in steps of 1 ms, between two slices or while nothing runs (`steps.rs`), and so are the roots. Every store of a reference marks the card of its object. The small collection looks at those cards anyway, and marks what an already marked object now points to. The end is therefore just one small collection plus the weak references. Nothing moves; survivors fill the holes later.
- Native code that stores references has to use `wref`, `aset`, `store` or `static_set`, or call `dirty`. `TINYDROID_STEPS=<microseconds>` marks all the time and checks at every end that nothing was missed.
- Marking does not enter packed pages (`seeds.rs`). Before a page of the Java heap is locked, every object outside of it that something in it points to gets a seed. Marking takes what begins in a packed page as alive and everything with a seed as a root. Garbage in cold pages stays until a thorough marking, which comes when an app calls `System.gc`, when memory is short or when the heap has grown.
- A thorough marking reads packed pages without opening them for others (`visits.rs`): what it finds there waits until nothing else is left, then the pages come one after the other. A page that contains nothing but garbage is dropped without being unpacked.
- An array with more than 3070 references has a card for each few elements (`heap::LONG`).
- When the device is quiet, what is alive in the emptiest regions is moved together, region by region, in steps of 1 ms (`moves.rs`). A finger that arrives in the middle waits for one step at most.

`tests/sampah.sh` measures the pauses, `tests/umpan.sh` has scenes with a lot of garbage.

### Pictures

- Photos are drawn from their packed pages (`through` in `gfx/paint.rs`, `need` and `read` in `cold.rs`). A list that is scrolled needs each row of a photo once, so what is needed is unpacked into a buffer of 128 KB.
- Each bitmap remembers in which picture of the screen it was last drawn (`leave` in `fw/graphics.rs`). One that went without for ten pictures and half a second goes to the packer at once. If it came from a JPEG or a lossy WebP, its pixels go altogether and the file stays (`Pixels`, `Source` in `gfx/paint.rs`); whoever asks for the pixels has them decoded again.
- Photos are there before they are seen. The walk through the tree of views also passes what is just outside of the screen, and a helper decodes what comes near (`Walk::photos` in `gfx/damage.rs`, `near` in `fw/graphics.rs`). If somebody paints it earlier, he waits: what is drawn is always the photo, never something in its place.
- PNG is decoded row by row and lossy WebP in bands of 24 lines (`gfx/image.rs`, `gfx/vp8.rs`), so that a smaller picture never exists at full size.
- A frame of a video is a promise, see "Video and sound".

### Files and the budget

Pages of mapped files are released when they exceed seven eighths of the budget, or every second if they have grown by 6 MB. What is read once from an APK is released after every megabyte. On Windows, which leaves such pages in the working set until somebody asks, the pages of this program and of the libraries of Windows are released, too (`host/src/win/count.rs`). They stay in the memory of the system while there is room, so what is touched again comes back at once.

An app that needs more than the budget is asked to give back its caches (`Keeper` in `machine.rs`): `onTrimMemory`, as on a phone that is short of memory, after three seconds above the budget, then at most every 20 seconds. It hears nothing while somebody scrolls.

### Small things that matter

- `memset` with zeros and large `calloc` do not touch pages, and pages that hold only zeros are given back.
- The regular expressions of `android.util.Patterns` are compiled when somebody uses them, and the providers of `java.security` are made when somebody asks for one (`Safe.java`, `Keys.java`). The framework would do both at every start.
- Every window, dialog and view with a style of its own gets a copy of the theme of the app, more than a thousand attributes, and changes a few of them. The copies share their layers and own only the last one (`fw/res.rs`).
- Apps see two processors, unless they are games. Their pools of threads follow that number, and every thread takes memory even if it does nothing.

An honest number for memory includes the pages of files. RSS alone can look small while the kernel holds hundreds of megabytes on behalf of an app; `tools/limit.sh` runs the program with a limit that counts them.

`python3 tests/memori.py` opens apps, uses them, leaves them alone and prints one table with what the memory consisted of. Run it before and after a change that may cost memory.

## What is on the screen

### The beat

`fw/pulse.rs` makes the beat of the screen: a grid in time, not a pause after the last frame. On Windows the grid begins right after the monitor starts to show a frame, so that an app has as much time as possible. The distance is a whole multiple of the monitor's frame, the one closest to 60 a second or to what somebody has chosen (`fit`).

Every frame belongs to one beat, and what moves is drawn where it is at that moment. A frame is shown at the same time after its beat however long it took to make (`lead`); one that is finished earlier waits. The distance is short for apps that are always fast, and grows until it is enough for nine out of ten frames. Movements of a finger arrive together with the beat and are computed for the same moment (`Wm.tell`). Games wait for nothing.

Some game engines count beats in a thread and start the next frame after so many of them. A thread that only counts gets all beats that it missed (`next_for`), and an engine that would stay at 60 on a screen with 120 is told that its screen has 60 while the beat is 120 (`Setelan.hz`).

### What has changed and what has only moved

Every frame begins with finding out how it differs from the one before (`look` in `fw/view.rs`, `gfx/damage.rs`):

1. `Walk` goes through the tree of nodes. Every command that paints something becomes an item: where it was, where it is now, whether it is the same. Commands are recognised by a hash of their contents without their place, so a list that is recorded again with the same contents is not new.
2. Shadows, rounded corners, layers, windows, videos and the status bar are items, too.
3. `plan` chooses one move for the whole frame, the one that the largest part of the screen makes. Pixels whose contents moved by that distance are copied, the rest is drawn as a few rectangles that do not overlap. Without a difference there is no frame.

Copying has to give the same pixels as drawing. For that, the position in whole pixels is kept apart from the matrix (`Place`), and rows are counted from the origin of a shape, not from the edge of a strip.

One forgotten condition leaves wrong pixels until that part is drawn again. `TINYDROID_PAINT` finds them (`fw/proof.rs`):

| Value | Effect |
|---|---|
| `check` | compares every frame with one that is drawn completely; a difference is a line with `WRONG` in the log, which `suite.sh` and `umpan.sh` count as a failure |
| `check!` | the same, and the program ends there |
| `full` | always draws everything, to see whether a mistake comes from here |
| `sheets` | does without checking what happens in a window of Windows, for measuring on Linux |

The unit tests in `gfx/moves.rs` do the same with random trees; `TINYDROID_SEEDS=1000,900` checks others.

### Painting

- A colour that covers a whole strip is written only if something is drawn on top of it before another colour covers it (`Ren::wait`).
- Shadows come from a quarter of a small picture of their corner (`Shade`). Clips with rounded corners know which part of each row is whole.
- Layers, gradients and small photos are done four pixels at a time with SSE2, or eight with AVX2 (`gfx/canvas.rs`, `gfx/paint.rs`, `gfx/wide.rs`). Both give the same numbers as the plain code.
- A frame that would take one thread more than 1.2 ms is painted by the main thread together with up to three helpers (`Crew::wanted`, `gl/pool.rs`). The main thread writes down finished commands (`Tape` in `fw/view.rs`), and all of them paint strips from that list, which is only read. Only the main thread touches an `Rc`, a `RefCell` or a cache. The helpers leave after 3 seconds without work.

Milliseconds of work for one frame in `tests/umpan.sh`, with two sheets as on Windows:

| Scene | 480x854 | 720x1280 |
|---|---|---|
| shimmer, a layer over the whole screen | 0.68 | 1.34 |
| shimmer, each row by itself | 0.39 | 0.66 |
| a feed that is scrolled | 0.31 | 0.51 |
| a spinner | 0.17 | 0.19 |

`tests/mulus.sh` flings lists and prints the work for each picture. The clock of the device goes only while its process works (`TINYDROID_CLOCK=work`), so other programs on the same computer do not change the numbers. `jank on` and `jank off` in a script measure any part.

### Text and languages

Letters are drawn by code of our own (`gfx/font.rs`, `fw/text.rs`). Where they change with their neighbours, as in Arabic and in the scripts of India, they go through the tables of the font first (`gfx/forms.rs`, `gfx/layout.rs`). Lines that run in both directions follow the algorithm of Unicode (`gfx/bidi.rs`), and dictionaries know where a word ends in Thai, Lao, Khmer and Burmese (`gfx/words.rs`). The image has fonts for Latin, Greek and Cyrillic letters. Those for all other scripts belong to the computer, and one is mapped when its first letter is drawn (`host/src/fonts.rs`). Some fonts of macOS have tables of Apple's own: machines that change glyphs (`morx`, `gfx/apple.rs`, used where there is no `GSUB`), and pictures in several sizes (`sbix`, `gfx/font.rs`). Of its emoji font, 188 MB, only the pictures are read that are drawn. It is drawn as large as the one of Android, because lines and tables of emoji are made for that.

The rules and words of English and Indonesian are always at hand. Those of all other languages lie in two more files, of which nothing is loaded until the device or an app wants one of them: `world66l.dat` for dates, numbers, names and sorting (`natives/bundle.rs`, `natives/world.rs`), and `words.arsc` for the words of Android itself (`fw/res.rs`). An older image may lack the first one. Then every other language becomes English, with the customs of its region (`spoken` in `natives/world.rs`).

Language, region, time zone and the way of counting hours are those of the computer (`Config::here` in `machine.rs`) until somebody chooses others (`Tempat.java`). `zone.rs` reads the rules of time zones from the image, for the status bar, the shell and the databases.

What Tinydroid itself says to people stands in the code in English, as `tr("Install {0}?", name)` in Java, `tr!` in Rust and `[[Back]]` in the page of `--serve`. That text is also what its translation is found by, in one file for each language (`lang/id.txt`), which `build.rs` puts into the program. `core/src/lang.rs` looks a text up when it is shown. It keeps no table: English costs nothing, and of another language only the pages of its file are in memory while somebody reads. The language is that of the device, so a change in the settings counts for the next text that is shown. The log, the console, `--help`, answers to `adb` and the self-check are for developers, and always in English.

### On its way into the window

On Windows the device draws straight into a sheet, a DIB section with the colours in the order of Windows (`win/carry.rs`). One thread copies the parts that have changed, one `BitBlt` for each rectangle, and waits if it is not time yet; the app meanwhile draws into a second sheet, which exists only while it is needed. If the window has another size than the device, `Fit` computes the pixels (`gfx/fit.rs`). That thread never reads the heap of the program, because its pages may be packed.

### A window on a Mac

Tinydroid.app (`host/src/unix/mac/window.rs`) is a second process of the same program. It opens a window with the WebKit of the system, which shows the page of `--serve`, and starts the device with `--serve` beside it.

- **Why the page, and no picture of our own as on Windows:** camera, microphone, tilting, sound, input methods and dropped files are in that page already, and are tried out there. WebKit belongs to macOS, so nothing comes along with the program. What it costs is a copy of each picture through a socket of this computer.
- **Why two processes:** for each app the device becomes another process with the same number (`exec`), and macOS closes the windows of a program that does this. AppKit also wants the first thread for itself, which is that of the device. So the main loop of the device is the same with and without a window, and if the device breaks, the window stays and starts it again.
- **What holds them together:** the window opens a port that the system chooses, on 127.0.0.1 only, and leaves it to the device (`--under <socket>,<process>`). A page that asks before the device is there waits for it, and is not refused. SIGTERM means that the window is closed: the app in front gets the time to save. The device also ends if the window is gone.
- **What the page does not know:** `window.js` runs in it before everything else. It lets the device fill the window, tells the program about its shape, and brings what WebKit has not: `navigator.geolocation` (`place.rs`, CoreLocation) and `navigator.bluetooth` (`blue.rs`, CoreBluetooth, with a list to choose from in the page). Notifications of apps go to macOS by way of it, too (`note.rs`). `serve.html` is the same file as in a browser. It also stops the sound of the page when there has been none for ten seconds, as a Mac does not go to sleep otherwise, and begins again with the next one; the same if WebKit has stopped it. Pages may only ever be those of this port, and only these get the camera.
- **Without Apple's SDK:** the program is linked on Linux with the C library alone. `objc.rs` loads AppKit, WebKit and the others when the window opens, sends messages by their names, and makes the classes that listen. Nobody checks the types of a message there, so they stand at each call.

`tests/jendela.sh` tries all of that on Linux but for AppKit, with Chromium in the place of WebKit.

### Rotation

`Atm.wanted` finds the rotation that the front activity asks for, or that the user has chosen. It is applied before that activity starts, so a landscape game never sees a portrait screen. Until its windows have drawn in the new size, the old picture stays.

An activity that another activity has started waits until other threads that have work have done it, 30 ms at most (`Atm.others`). On a phone that delay exists by itself, and some apps rely on it.

### PDF files

`PdfRenderer` on a phone is PDFium, some megabytes of C++. Here it is code of our own, `core/src/pdf`, which draws with the same canvas as everything else.

- `mod.rs` is the file: objects are read when somebody asks for them, from the bytes of the file. If the tables that say where they are do not hold, it looks through the file and makes its own. `filter.rs` undoes keys (RC4, AES, with an empty password) and filters, `ccitt.rs` and `jbig2.rs` are for scanned pages, JPEG goes through zune-jpeg.
- `draw.rs` follows the orders on a page. Shapes are worked out in pixels, then `gfx/canvas.rs` fills them; groups, masks and blend modes are its layers. As in PDFium, upright rectangles and pictures take whole pixels and no line is thinner than one.
- `picture.rs` makes a picture smaller line by line, to the size that it has on the screen, so that a scanned page never lies in memory in full size and colour.
- `fonts.rs` and `glyphs.rs` have fonts of the file (Type 1, CFF, TrueType, Type 3); others are replaced by those of the system with the widths that the file wants. `names.rs` is made by `tools/pdf/names.py`.
- Nobody knows who wrote a file. Each page has a budget of work (`Fuel`), and depth, sizes and lists have their limits: a page that wants more is left as far as it came.

## OpenGL ES

The renderer is in `core/src/gl/`. It needs no graphics card and no other libraries. Native code and Java use the same functions (`fw/gl.rs`).

- Commands are recorded. Vertices are computed at once, because the app may overwrite its data, and triangles are sorted into tiles of 64 by 64. `eglSwapBuffers` hands the recording to the compositor, which draws it tile by tile into its strips. Colour, depth and stencil exist for one tile only, so a screen needs no buffer of its own. The pixels of a whole screen are made only if somebody reads them.
- Textures stay as they were sent: RGB565 stays 565, ETC1, ETC2 and EAC stay compressed. Pages of a large atlas that nobody has written take no memory.
- There is never more than one sample for a pixel in memory. `GL_EXT_multisampled_render_to_texture` lets apps draw into a texture at once.
- Shaders in GLSL ES 1.00 and 3.00 become a graph of scalar values (`lex.rs`, `parse.rs`, `lower.rs`, `ir.rs`, `code.rs`). Functions are inlined, short loops unrolled, branches become choices. What is the same for the whole picture is computed once, the rest for eight pixels at a time. With AVX2, straight pieces become machine code (`jit.rs`), and reading textures, testing depth and blending have loops of their own (`fast.rs`). Without AVX2 the result is the same, to the last bit.
- Helper threads exist only while OpenGL is in use, three at most.
- Native code can also draw into a window without OpenGL (`ANativeWindow`, `a64/ndk.rs`): RGBA, RGBX, RGB565, RGBA_1010102, YV12, NV21 and P010.

`TINYDROID_GL=record=<file>` records all calls of an app; `tools/gl/harness` plays them again here and in Mesa, and compares the pictures. `TINYDROID_GL=errors,time,shaders,calls` reports while an app runs, `slow` turns the fast ways off.

### With a graphics card

Games may use the graphics card of the PC: `--gl gpu`, or the settings. Without a driver the processor draws; the log says who does.

- `gl/host.rs` hands calls to the driver as they are. What changes is "framebuffer 0", video textures, ETC1 and ASTC where the card does not know them (`astc.rs`), and formats that desktop OpenGL does not have. OpenGL ES 1 stays with our own renderer.
- `host/src/win/gl.rs` loads opengl32.dll, `host/src/unix/gl.rs` loads libEGL, both only when they are used.
- macOS has only OpenGL 4.1 without anything old (`host/src/unix/mac/gl.rs`, through CGL). `gl/strict.rs` gives apps the rest of OpenGL ES: arrays in their own memory, vertex array 0, formats like luminance, ETC2. `gl/glsl.rs` writes their shaders anew in GLSL 4.10, from the words that our own compiler reads, and gives each name of theirs a `_u`, as the bigger language has more words of its own.
- A Mac with two cards uses that of the processor, and the big one for games. `TINYDROID_GL=integrated` or `discrete` chooses one.
- The window of Tinydroid.app belongs to another process. In game mode the card draws into memory that both can see (IOSurface, sent to the window as a Mach port), and the window lays it behind its page (`mac/glass.rs`). If it cannot, the frames go through the page.
  - Our own renderer uses the same way while something moves (`Sheets` in `unix/glass.rs`): it draws into one of up to four surfaces and copies what is as it was from the last one, so nothing is packed, sent or unpacked, and nobody waits for the page. The window answers each picture. With two unanswered nothing more is drawn, and while nobody sees the window it does not answer.
  - 1.5 seconds after the last movement the page gets the last picture, and the surfaces go: 5.8 MB each at 900x1600. Small changes and the first picture of each size always go through the page, which gives the window its shape.
  - `ledger.rs` counts the beats that had no picture in each movement, and those for which the window was not ready. It says so when more than one of 25 is missing, or always with `TINYDROID_JANK=1`.
- In game mode a finished frame goes straight from the card to the window, and what lies above it (status bar, dialogs) becomes one texture (`Above`, `front`, `present` in `gl/host.rs`). On Windows `Eye` compares 25 points of the desktop with the frame. If the window turns out to be empty, the frame is fetched into memory as without this. "Straight to the window" in the settings turns it off.
- A driver runs inside of this process. If it takes the program down, the next start goes on without it (`host/src/card.rs`).

## Video and sound

H.264, H.265 (4:2:0 with 8 to 12 bits, progressive), VP9 and AV1 (main profile) are decoded in `core/src/h264`, `core/src/h265`, `core/src/vp9` and `core/src/av1`, with common parts in `video.rs`. They are announced as codecs of the device (`Codec.java`). What a decoder does not know, such as H.265 with colours in full size, is refused when the codec starts, so that the app can choose another one.

Everything that shows pictures here takes 8 bits and colours of half the size. For H.265, VP9 and AV1 with more bits, or with colours in full size, the decoder keeps the samples as they are beside such a picture (`Raw` in `video.rs`), because the next pictures are made from them. The code for both is the same, written for any `Sample` (the inner loops of H.265 are written twice, `wide.rs` and `more.rs`); for 8 bits the compiler leaves out what only the others need.

Films with PQ or HLG, or with the colours of BT.2020, become normal pictures when they are complete (`light.rs`): everything that shows them, a window, a texture of OpenGL, an `ImageReader` or a bitmap, reads the same memory, so nobody else has to know of it. What the colours mean is said by the stream (VUI and messages of H.265, the sequence header and metadata of AV1), and where it is silent by the file (`colr`, `mdcv`, `clli`, `vpcC`, `Colour` of Matroska) or by the app in its `MediaFormat`. The way is: light in candela per square metre; the curve of BT.2390 on the brightest of red, green and blue, from the brightest of the film (1000 if nobody says it) down to 203, the white of BT.2408, which leaves everything that is darker than about 90 as it is; the primaries of BT.709, where what lies outside is cut off; a gamma of 2.2. It is worked out for a grid of 65 x 129 x 129 colours, a column when it is needed first, and the colours between are interpolated: 7 to 10 ms for a picture of 1080p. As on a phone whose decoder does this, the output format says BT.709 and SDR for a surface; an app that takes the samples from a buffer gets those of the stream, and is told PQ or HLG.

The decoder for AV1 is written after the standard, like the others, although there is a good one in Rust: rav1d, which began as dav1d. These were the reasons (December 2026, rav1d 1.1.0, one thread, milliseconds for a picture with 8 bits):

| | 720p | 1080p | adds to the program |
|---|---|---|---|
| ours | 7 | 19 | 0.7 MB |
| rav1d without machine code | 13 | 48 | 1.4 MB |
| rav1d with it, which needs nasm for the build | 2.4 | 7 | 2.6 MB |

- A damaged stream made it end the whole process, in every one of 180 tries, and here that is the device. With several threads it did not come back at all now and then.
- It cannot be built for the browser: its interface is that of the C library, with pointers and `libc`, so whoever calls it has to be `unsafe` too.
- It brings fourteen more crates.

`tests/av1.sh` compares ours with dav1d. The tables come from the text of the standard through `tools/av1/tables.py`. A packet holds several pictures, and `pictures` in `av1/mod.rs` cuts it so that each part has one header; the filters come after all blocks of a picture, line by line, so that a long picture does not hold up the player. Film grain is laid over a copy: other pictures are made from the one without it.

A frame is a promise. The decoder first reads only the headers, to know which frames there are and in what order, and makes the contents just before somebody looks. A player that asks for eleven frames in advance gets eleven promises, not nine megabytes.

Video players often put the planes of a picture into textures and compute the colours in a shader, which costs more than one core without a graphics card. A texture that is filled from the planes of a decoded picture points to that picture instead of copying it. If the finished frame turns out to be one upright rectangle that covers everything, it is replaced by that picture (`only`, `planes` in `gl/show.rs`). What the shader means is found out by trying it on sixteen colours.

Sound files are decoded in `core/src/sound` (MP3, AAC, Vorbis, Opus, FLAC, WAV), a piece at a time. `fw/audio.rs` mixes what all tracks have. OpenSL ES and AAudio are on top of the same mixer (`a64/sound.rs`).

`sound/lc.rs` decodes AAC. HE-AAC is a stream of AAC-LC at half the rate, with a few bytes in each packet that say how the upper half of the spectrum is made out of the lower one (`sbr.rs`), and two channels out of one (`ps.rs`). A file may say so in its setup, or only by these bytes. As in Android, MediaExtractor names what the setup says, and the format that MediaCodec announces with the first sound has the real rate and channels; one channel always becomes two then. Whoever cannot change its mind later, like MediaPlayer, decodes the first packets to find out (`sure`, `settle`). After a jump the upper half is missing until a packet says how loud it is without the packet before, so a player begins a little earlier.

The way back begins at the microphone (`fw/senses.rs`), which has 48 kHz and one channel. `fw/record.rs` keeps for each one who records the samples as he wants them: AudioRecord, and below it OpenSL ES, AAudio and MediaRecorder. The rate changes through a table of sin(x) / x, so that tones which do not fit are left out and do not come back as others. As long as nothing comes, because the browser still asks or because the microphone is mute, there is silence that takes just as long. If the browser says no, `startRecording` fails as if another app had the microphone. Who records now is known to AudioManager (`Mic.java`).

Recording what the device plays (`AudioPlaybackCaptureConfiguration`) is a `Tap` of such a recorder: it names the packages and usages that may be heard. The rules come together in `Mic.java`: what the app has asked for, what the manifests of the others allow, and the yes to the recording of the screen, with whose end only silence comes. Every track of the mixer knows whose it is, what for, and whether it is `shy`, that is, does not want to be recorded (`From` in `fw/audio.rs`). When the mixer goes on, it hands each tap the sum of what that one may hear, before the volume of the device. If nobody plays, `quiet` counts the silence, so the times of picture and sound have the same clock.

The camera goes the same way (`Senses.look`). `Eye.java` is the lens that all ways to it share: one at a time, asked again when the device is held another way or an app wants bigger pictures, and it writes the JPEG files. `Lens.java` is `media.camera` and one opened device: requests, bursts, repeating ones, results. The framework makes camera2 from that, with the metadata in `fw/eye.rs`. Native code comes to the same service: `a64/camera.rs` has what it holds in its hands (metadata, requests, outputs), `NdkCamera.java` its devices and sessions, whose functions run on the thread on which `Lens` tells things, in the order of a phone. `Shutter.java` is the older `android.hardware.Camera`, `Snap.java` the page that takes a photo or a video for another app. MediaRecorder gets the pictures of the older one through `Shutter.show`, as the sensor sees them, and the file says how to turn them. The sensor sits in the case as in a phone, at 90 degrees at the back and at 270 in front, so the browser turns its pictures to where such a sensor would have them. Apps that turn them back show them upright.

A SurfaceView that is scaled does not know it: its position comes from the thread of the app, which knows only the layout. `gfx/damage.rs` finds out where its node is in the end and tells it (`Node::asks`), but only once something is scaled, because that comes one picture later.

`sound/aac.rs` is the encoder for AAC-LC. A model of hearing says how much noise each band of the spectrum hides; from that follow the scale factors, and what does not fit into the bits of a packet makes the noise of all bands louder. Sudden sounds get short windows. `Encoder.java` is the side of MediaCodec that compresses, with one `Kind` for each format; `Recorder.java` is MediaRecorder, with one `Side` for sound and one for pictures, and writes through `Muxer.java`. The codes and bands in `aactab.rs` are the same for it and for the decoder.

`sound/opus/encode.rs` is the encoder for Opus, for the part of it that is called CELT. Each packet has a fixed size, and most of what an encoder could choose is a rule that the decoder knows as well (`share` in `celt.rs`), so both use the same code for that; `Coder` is whoever writes or reads. What is left to decide: short blocks for sudden sounds, how far pulses are spread, how the two sides are put together, and how high the tones go for so many bits. Rates below 48000 get zeros in between, and the tones that come from that are not written. `Tones.java` gives apps both encoders for sound.

`h264/encode.rs` is the encoder for H.264: Constrained Baseline, one slice for each picture, and only the picture before as a reference. It shares prediction, transforms and the deblocking filter with the decoder, so what it believes to have written is what a decoder shows. `measure.rs` compares blocks, eight or sixteen samples at a time, and `rate.rs` chooses the quantizer: a small copy of each picture says how much is new, where something scrolls and where another scene begins, and a debt of bits is paid back slowly, so that a cut does not empty the buffer. The work is done in pieces, so that other threads get their turn.

What an encoder is to compress comes as bytes or through a surface (`fw/film.rs`). Such a surface is a queue like that of an ImageReader: OpenGL, a canvas, a decoder or a camera puts pictures into it, with their times, and `Avc.java` or the `Film` of `Recorder.java` takes them out on a thread of its own. Frames of a decoder or a camera keep their colours, everything else becomes YCbCr on the way in.

An app that records the screen asks for it (`Ask.java`) and gets a virtual display for its surface (`Mirror.java`). The yes is for that package and for nobody who lives beside it. The compositor tells `fw/mirror.rs` which parts have changed. These are painted once more into a picture for others, in which secret windows are black, at most 30 times a second and not at all while nothing changes.

## Game mode

A game may use as much memory, as many cores and as many frames as it wants. `Setelan.decide` says whether an app is one before any of its code runs. In game mode the keeper of the memory does nothing, the ARM64 translator starts earlier and has all of its space, OpenGL gets as many helpers as there are cores, and the app sees a device with 4 GB of RAM (`game` in `fw/os.rs`). Every app gets a new process, so nothing has to be undone.

## Services

### Packages

There is no database of packages: `Pm.java` reads manifests straight from the APKs, with the framework's own `PackageParser`. An app that consists of several APKs is a folder `/data/app/<package>` with `base.apk` and `split_*.apk`. `Bundles.java` unpacks archives (.xapk, .apks, .apkm, .zip), chooses the parts that are needed, and puts OBB files into `Android/obb/<package>`.

`Installer.java` serves `PackageInstaller` sessions. What an app hands in is checked (complete, signature, processor, version), then `Install.java` asks the user. An app hears the truth about who has installed it.

When several activities take an intent equally well, `Pm.resolveIntent` answers with `ResolverActivity`, and `Atm` shows the sheet of `Share.java`.

### Work for later, accounts, permissions

- `Alarms.java` has the alarms and `Jobs.java` the jobs of `JobScheduler`, which is what WorkManager uses. They also run while their app is not open, see "Work in the background". `Sync.java`, which wakes the `SyncAdapter` of an app, only does so while that one is open.
- `Accounts.java` is the account manager. It has the accounts that apps make themselves, in `data/system/app-accounts`. That file is sealed on Windows and hidden from apps (`host/src/vault.rs`).
- Permissions are asked for once for each group (`Ask.java`). After two refusals nobody asks again; the page of the app in the settings changes them. What is granted is in `data/system/grants`. The telephone does not exist, so it is refused without a question; the same goes for the camera and the microphone if no browser lends them.
- The app runs in the same process as the services, and so does another app that it uses. Permissions are checked by the providers (`Table.need`); they do not protect files against an app that opens their path itself. Tinydroid is not a sandbox for malware. See "What an app can reach".

### Location and motion

- `Place.java` is the location manager. A place comes from the page of `--serve` (`navigator.geolocation`), from the settings of the device, or from a test provider; the last two are marked as mock. The page is asked only while somebody listens. A computer that does not move says so once, so that place is repeated as often as the app wants to hear it. Whoever may only know about where he is gets the middle of a square of two kilometres, every ten minutes. The satellites are none, and that is what `GnssStatus` says.
- `core/src/fw/motion.rs` has all sensors. The page says how the device is held, as a quaternion: from `DeviceOrientationEvent` if the browser feels something, otherwise from the panel "Tilt". Between two words the device turns evenly, so gyroscope, gravity and compass agree with each other. How the screen is turned is added there. Events are computed when they are due, on the timers of the looper that listens; when nobody does, the page is told to be silent. `a64/sensor.rs` gives the same queues to native code.
- Without such a page there are no sensors, no features for them, and no provider of a place, unless one is set by hand.

### Notifications, printing, the start of an app

- `Notes.java` keeps the channels and the notifications of an app: a dot beside the clock, and a list when somebody pulls at the status bar (`Shade.java`), whichever app is open. Each notification is a file in `data/system/notes`, with its pictures and its pending intents (`Atm.keep`, `Sys.seal`). A process that begins only counts the names; what is in them is read when somebody wants to see it. What says how something in the process is getting on has no file, and ends with the process.
- When somebody touches one whose app is not open, a page opens that app with `--open <apk> note:tap:<name>`, and its own process sends the intent (`Notes.opened`), with extras that only the app can read. A receiver or a service is called right here, with the app as a guest. A service in the foreground runs as long as its app does.
- On the desktop of a Mac: `Notes.tell` says what there is in JSON, `window.js` hands it to `note.rs`, which has UserNotifications. macOS is asked for permission when the first one comes. If it refuses, the window and Settings say why (`state`), and unless that was what its user wanted, the icon in the Dock counts the notifications. It forgets nothing when Tinydroid ends, so each process says which ones there are still (`note all`), and a click may be what starts the program. The app in front gets none while somebody looks at it, unless a phone would put it over the app (importance high). The names in both places are the same, so an update replaces, and one that is swept away in one place goes in the other.
- `Paper.java` stands in for a printer. An app lays out its pages as on a phone, and they become a PDF file among the downloads.
- `Splash.java` shows the background of an app's theme if its first picture takes more than 120 ms. Flutter apps have their logo there.
- `Vpn.java` gives an app its VPN after one question. Nothing of other apps goes through it, because only one app runs at a time.
- `Blue.java` is Bluetooth Low Energy: `IBluetoothManager`, `IBluetooth` and `IBluetoothGatt`, below the classes of the framework, which do the rest. It asks the page of `--serve`, which has Web Bluetooth, with lines as for the microphone; they stand at the beginning of the file. The page (`S.bt` and `S.gatt` in `host/src/serve.html`) shows the panels, keeps what was chosen, does one thing after the other for each device, and numbers the attributes in the order of the table, as handles. Callbacks come on a thread of their own, as on a phone: `BluetoothLeScanner` holds a lock and waits for them. `BluetoothGatt.getService` goes through `Blue.java` as well, because only there one hears that an app misses a service that the browser holds back. What an app has asked for and which devices were chosen for it is in `data/system/bluetooth`, one file for each package. `android.hardware.bluetooth` is there together with `bluetooth_le`: every phone that has the second has the first, apps use it to ask whether there is an adapter at all, and an adapter that finds nothing of the classic kind is nothing unusual.
- What the device does not have is said in the words that apps know: no recording of the screen (`Ask.java`), no place for widgets on the home screen (`Widgets.java`), no driver for Vulkan (`a64/pict.rs`).

### Contacts, calendar, messages, media

- `People`, `Dates`, `Calls` and `Texts` (on top of `Table.java`) are empty until an app writes something, and have no files before that. When a repeating event takes place is worked out for each question (`Repeat.java`, RFC 5545). No message or call goes out or comes in; `SmsManager` answers `RESULT_ERROR_NO_SERVICE`.
- The media store (`Media.java`, `Index.java`) learns about files from whoever changes them (`core/src/watch.rs`). The size of pictures and the length of videos are read only when somebody asks for those columns.
- File picker, share sheet and file manager are activities that run in the process of the app that asks for them. A file that another app shall get is copied to a place that the provider of documents can read, before the process changes.
- A statement of SQLite runs on a stack of its own on the same thread (`core/src/fiber.rs`). After 3 ms it steps aside.

### The way back from the browser

An app that opens a page of the computer's browser, to sign in for example, gets its answer through an address with a name of its own. `Atm` tells the host which names the app takes; the host registers them with the system while an answer may come, and notes that in `data/system/schemes` (`host/src/link.rs`). The browser then starts `tinydroid --link ADDRESS`, which hands the address to the Tinydroid that runs, or becomes it. `--link` is always the last option and everything behind it is part of the address, so an address cannot add options.

## Files and the disk

`/system` is the image and cannot be written. Everything else is an ordinary folder on the computer, `storage` beside the program (`host/src/unix/fs.rs`, `host/src/win/fs.rs`; `core/src/vfs.rs` has the descriptors). With `--share`, `/sdcard/Computer` is one folder of the computer; links that lead out of it are treated as if they did not exist. The links that apps make themselves are a table of their own (`core/src/links.rs`), because neither Windows nor the browser has any, and on Linux they would lead to another place of the computer. What an app makes in its own folder is for its user alone (0700 and 0600, as on a phone), and `chmod` changes that, but never so that others can write there; Windows and the browser keep no such rights. Any file can be run, whether it is marked as a program or not. Older versions had other names for what the system keeps in `data/system`; the first start of a device gives those files the names of today (`host/src/old.rs`).

A feed of videos writes hundreds of megabytes an hour into its cache, looks at them once and deletes them. None of that has to reach an SSD (`host/src/disk.rs`):

- On Linux the contents of cache folders are in `/dev/shm`, at most an eighth of the free memory and no more than 64 MB. A file that does not fit moves to the disk.
- On Windows such files are marked as temporary and written through a mapping that is kept (`win/keep.rs`), so they stay in the memory of the system. The limits are the same.
- `fsync` calls are collected. Linux is asked to write 10 seconds later at the latest, Windows does so by itself within a few seconds. A process that is killed loses nothing (`tests/mati.sh`); a power failure can lose what was written in that time. `--safe-writes`, or turning off "Cache in RAM" in the settings, writes at every `fsync`.

## Web pages

There is no web engine in Tinydroid. A WebView is shown by the Chrome or Chromium that is on the computer, without a window and with a folder of its own for each app. It runs as a separate process with its protections intact. The status bar gives its memory separately.

- It runs only while a page can be seen. A WebView that is only created, `CookieManager` and the name of the browser are answered without it (`Web.java`, `WebCookies.java`). Ten seconds after the last page has gone it is ended.
- `WebEngine` speaks the DevTools protocol through two pipes (`host/src/web.rs`), `WebPage` turns that into the callbacks of Android, `WebBridge` serves `addJavascriptInterface`.
- Every document is held until the app has answered `shouldOverrideUrlLoading`. Addresses that belong to apps never reach the browser. What `loadDataWithBaseURL` and `shouldInterceptRequest` supply comes in at the same point, so the origin of the page is right.
- Calls from the page to the app have to be answered on the spot. The only thing in a browser that waits is `prompt()`, so a call is a prompt with a random word in front, answered by the thread `JavaBridge`.
- `WebPort` is the end of a message channel on the side of the app. What the library `androidx.webkit` adds is in `WebGlue`. Only what exists is announced.
- The page arrives as JPEG and is decoded into the bitmap of the WebView, so it is in screenshots, too.
- Questions of the browser itself (save the password? open another program?) would wait forever in a window that nobody sees, so they are prevented.

On Windows `TINYDROID_BROWSER=edge` takes WebView2 instead (`host/src/win/web.rs`). Chrome for Windows does not run under Wine; `tests/chrome-win` stands in for it there.

## adb, the shell and the console

The protocol of adb, the shell and its hundred or so commands are in `core/src/adb/`, as futures that go on after every slice of the device, without processes and threads. The console (`--console`) is the same shell without the protocol. When the app changes, the next process inherits the socket, so `adb` stays connected.

It is the shell of a phone that somebody has bought: no root, and `run-as` only for debuggable apps.

### The debugger

`core/src/debug/` speaks JDWP, the protocol of `jdb` and Android Studio, with whoever comes through `adb forward tcp:N jdwp:4321`; `core/src/adb/wire.rs` lets in one at a time, and only to an app under development. A second copy of the interpreter (`exec_::<true>`) asks before every instruction whether a thread has to halt there. It is used only while a debugger is attached, so without one nobody pays for it: what is left is one flag that is looked at when a thread gets its turn.

With a debugger, translated code still runs, but methods with a breakpoint have none and lie inside no other one, and a thread that steps is interpreted. Steps over a call run at full speed: the frame above the one that waits is marked, and code hands over to the interpreter when such a frame returns. When a debugger comes, all code is made anew, and from then on keeps every variable of an app in its frame, also those that nobody reads any more. Halted threads just get no turn. The rest of the device goes on, except for what needs them.

## What is fixed in the source

Tinydroid is for one person at a window and for developing apps. Some limits belong to that. They are part of the code, and no option, file, variable or build profile changes them:

- One device per computer (`host/src/one.rs`). A second start brings the first one to the front or ends with a message, whichever user, folder or copy of the program it comes from.
- What a program does to an app (taps, keys, text, a random monkey, reading its views) works only while the app in front is debuggable or belongs to Tinydroid (`core/src/robot.rs`). This holds for adb and for scripts in the same way.
- No root, and no data of other apps through adb, unless they are debuggable. A debugger gets at debuggable apps only (`debuggee` in `core/src/robot.rs`), and at none while a page of a released app lies among theirs.
- The device says what it is. It does not take the name of another phone, it does not claim that a store installed an app, and it reports no check as passed that was not made.

[CONTRIBUTING.md](../CONTRIBUTING.md) says why changes to these are not accepted.

### What an app can reach

Everything that an app opens goes through the file layer of the device. It sees `/system`, its own data, the shared storage, and the folder given with `--share`. It does not see other files of the computer or the keys of other apps. ARM64 code runs in the same process as the device, however, and Tinydroid makes no promise against code that attacks it on purpose. Do not open an app here that you would not open on your computer.

## In a browser

WebAssembly has no page faults, so readers of files announce what they are going to read (`mem::need`), and pieces of 4 KiB are filled at that moment. In the program for Linux the same function produces no code. With the feature `lazy`, pages that nobody has announced are protected there, so that a forgotten announcement is found at once.

The system image is one pack of blocks of 32 KiB that are compressed separately (`tools/mkpack.py`, `web/src/fs.rs`). Large files are kept in the browser's private file system, small ones are written as snapshots now and then (`web/www/device.js`). Every app is an instance of its own; changing the app throws the instance away. There is no translator there, no network and no WebView.

## When something breaks

- On Windows the app comes back by itself (`remember`, `rise` in `host/src/win/window.rs`). The broken process writes its record, starts the next one and ends. All of that happens without the heap and without locks, because those may be what is broken. An app that did not even run for half a minute goes back to the home screen.
- If the main loop does not go round for 2 seconds, the place is written to the log; after 10 seconds the user is asked (`watch` in `host/src/win/mod.rs`).
- If the main thread of an app does not take a touch for 10 seconds, Tinydroid offers to open the app again, as Android does (`Machine::listens`).
- Windows ends a program that frees a block with the wrong size, Linux says nothing. With `TINYDROID_STRICT_HEAP=1` every block is checked (`core/src/strict.rs`; always in `cargo test`).
- If an app ends with an error, the log has its last 60 events with files and the network.

The log explains slow frames without any tools, also in released versions, and only if there is something to say:

- Frames per second and milliseconds for each frame during five slow seconds: where the time of the first thread went, and which threads used it (`tick` in `fw/ledger.rs`). With a graphics card also how many frames it did not finish in time. A game with that at most of its frames is limited by the card.
- The longest slice that made the main thread wait, and which method was called last in it (`held`).
- A frame that took more than one and a quarter beats: how long the main thread worked, was ready but waited for its turn, or waited for another thread (`Late`).
- Memory: what it consists of, what is packed, and how many pages a second had to be opened again (`made_of` in `core/src/machine.rs`).

[Testing](testing.md) describes the tools for looking closer.
