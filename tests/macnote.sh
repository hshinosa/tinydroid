#!/bin/bash
# macnote.sh <Tinydroid.app of a test build>: why does macOS refuse notifications? On a Mac, for macOS without anybody in front of it above all; about a minute. It only prints, and takes away what it has made.
# macOS says "UNErrorDomain 1" for every reason: a signature without the name of the bundle, a Notification Center that is turned off, a user who has said no. So small programs ask for the same thing in ways that
# differ in one point each (tests/kabar/tanya.m), and Tinydroid.app asks as well, from where it is and from /Applications.
# The images of GitHub turn the Notification Center off (actions/runner-images, images/macos/scripts/build/configure-system.sh). There, and only there, this turns it on halfway, to see whether that was it.
# On the Mac of a person: only what is there and Tinydroid.app itself, without the small programs, as each of them would put a question on the screen.
A=$(cd "$1" 2> /dev/null && pwd -P) && [ -f "$A/Contents/Info.plist" ] || { echo "macnote.sh <Tinydroid.app>"; exit 2; }
cd "$(dirname "$0")/.."; HERE=$PWD; T=$(mktemp -d /tmp/macnote.XXXXXX); U=$(id -u); ID=id.tinydroid.Tinydroid; NC=com.apple.notificationcenterui; S0=$SECONDS; MADE=(); SINCE=$(date '+%Y-%m-%d %H:%M:%S')
LS=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
CI=; [ "$GITHUB_ACTIONS" = true ] && CI=1
away() { for a in "${MADE[@]}"; do pkill -9 -f "$a/Contents/MacOS/" 2> /dev/null; "$LS" -u "$a" 2> /dev/null; rm -rf "$a"; done; rm -rf "$T"; }; trap away EXIT
say() { echo "== $* ($((SECONDS - S0)) s)"; }
center() { echo "disabled by launchctl: $({ launchctl print-disabled gui/$U; launchctl print-disabled user/$U; } 2>&1 | sort -u | grep -i 'notificationcenterui\|usernot' | tr -s ' \t\n' ' ')"; echo "running: $(ps -axo comm= | grep -i 'usernot\|NotificationCenter' | sed 's|.*/||' | sort | uniq -c | tr -s ' \n' ' ')"; }

say "this Mac"; echo "$(sw_vers -productVersion) $(sw_vers -buildVersion) $(uname -m), $(csrutil status 2>&1), at the screen: $(stat -f %Su /dev/console), this is $(id -un)"; center
say "signature"; codesign -dv --verbose=4 "$A" 2>&1 | grep -i '^Executable\|^Identifier\|flags=\|^Signature\|^Info.plist\|^Sealed\|^TeamId\|^CDHash=\|not signed'; codesign --verify --strict "$A" 2>&1 && echo "it holds"
echo "bundle: $(plutil -extract CFBundleIdentifier raw "$A/Contents/Info.plist" 2>&1); quarantine: $(xattr -p com.apple.quarantine "$A" 2>&1 | tail -1)"

# <name> <signature: none|linker|whole|runtime> <folder> <how: open|new|direct>: one of the small programs begins
probe() {
    local i=id.tinydroid.probe.$1 a="$3/Probe-$1.app"; MADE+=("$a"); mkdir -p "$a/Contents/MacOS"; cp "$T/tanya" "$a/Contents/MacOS/tanya"
    printf '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>%s</string><key>CFBundleName</key><string>Probe %s</string><key>CFBundleExecutable</key><string>tanya</string><key>CFBundlePackageType</key><string>APPL</string><key>CFBundleVersion</key><string>1</string><key>CFBundleShortVersionString</key><string>1</string></dict></plist>' "$i" "$1" > "$a/Contents/Info.plist"
    case $2 in
        none) codesign --remove-signature "$a/Contents/MacOS/tanya" 2> /dev/null ;;
        # what a linker writes: the program alone, with a name of its own
        linker) codesign --force -s - -i tanya-5555 "$T/tanya" 2> /dev/null; cp "$T/tanya" "$a/Contents/MacOS/tanya"; codesign --remove-signature "$T/tanya" 2> /dev/null ;;
        whole) codesign --force -s - "$a" 2> /dev/null ;;
        runtime) codesign --force --options runtime -s - "$a" 2> /dev/null ;;
    esac
    case $4 in open) open "$a" --args "$T/$1.txt" 6 ;; new) open -n "$a" --args "$T/$1.txt" 6 ;; direct) "$a/Contents/MacOS/tanya" "$T/$1.txt" 6 > /dev/null 2>&1 & ;; esac
}
told() { local k=0; while [ ! -s "$T/$1.txt" ] && [ $k -lt 20 ]; do k=$((k + 1)); sleep 0.5; done; printf '%-52s %s\n' "$2:" "$(cat "$T/$1.txt" 2> /dev/null || echo 'it did not start, or did not come back')"; }
# <name> <Tinydroid.app>: and Tinydroid itself
tiny() {
    local k=0; mkdir -p "$T/$1"; echo "setTimeout(() => webkit.messageHandlers.tiny.postMessage('note post ' + JSON.stringify({ k: 'check-1', thread: 'check', app: 'An app', title: 'Tinydroid', text: 'A test', acts: [], again: false, level: 2, heads: true, front: false })), 2000); setTimeout(() => webkit.messageHandlers.tiny.postMessage('note look'), 5000)" > "$T/$1/do.js"
    open -n -W "$2" --args --data "$T/$1/data" --shot "$T/$1,10000" & local w=$!
    while kill -0 $w 2> /dev/null && [ $k -lt 50 ]; do k=$((k + 1)); sleep 0.5; done; grep notifications: "$T/$1/data/window.log" 2> /dev/null || echo "nothing about notifications in its log"
    pkill -9 -f "$2/Contents/MacOS/" 2> /dev/null
}

if [ -n "$CI" ]; then
    say "small programs, the Notification Center as it was"
    clang -fobjc-arc -framework AppKit -framework UserNotifications -o "$T/tanya" tests/kabar/tanya.m || exit 1
    probe a1 none "$T" new; probe a2 linker "$T" new; probe a3 whole "$T" new; probe a4 whole /Applications new; probe a5 whole /Applications open; probe a6 whole /Applications direct; probe a7 runtime /Applications new
    told a1 "not signed, /tmp, open -n"; told a2 "signed by the linker only, /tmp, open -n"; told a3 "ad hoc as a whole, /tmp, open -n"; told a4 "ad hoc as a whole, /Applications, open -n"
    told a5 "ad hoc as a whole, /Applications, open"; told a6 "ad hoc as a whole, /Applications, not by open"; told a7 "ad hoc, hardened runtime, /Applications, open -n"
    say "the Notification Center is turned on"
    launchctl enable gui/$U/$NC; launchctl enable user/$U/$NC; launchctl bootstrap gui/$U /System/Library/LaunchAgents/$NC.plist 2>&1; launchctl kickstart gui/$U/$NC 2>&1; sleep 2; center
    probe b1 none "$T" new; probe b2 linker "$T" new; probe b3 whole "$T" new; probe b4 whole /Applications new; probe b7 runtime /Applications new
    told b1 "not signed, /tmp, open -n"; told b2 "signed by the linker only, /tmp, open -n"; told b3 "ad hoc as a whole, /tmp, open -n"; told b4 "ad hoc as a whole, /Applications, open -n"; told b7 "ad hoc, hardened runtime, /Applications, open -n"
fi
say "Tinydroid where it is: $A"; tiny here "$A"
if [ -n "$CI" ] && [ ! -e /Applications/Tinydroid.app ]; then say "Tinydroid in /Applications"; MADE+=(/Applications/Tinydroid.app); cp -Rc "$A" /Applications/ 2> /dev/null || cp -R "$A" /Applications/; tiny apps /Applications/Tinydroid.app; fi
say "what Launch Services know"; "$LS" -dump 2> /dev/null | awk -v id="$ID" '/^-----/ { if (b ~ id) print b; b = ""; next } { b = b $0 "\n" } END { if (b ~ id) print b }' | grep '^ *\(path\|identifier\|flags\|reg date\|bundle flags\|codesign\|teamID\):\{0,1\}' | tr -s ' ' | head -24
say "the log of macOS"; /usr/bin/log show --start "$SINCE" --info --debug --style compact --predicate '(process == "usernotificationsd" OR process == "usernoted" OR process == "NotificationCenter") AND eventMessage CONTAINS "id.tinydroid"' 2>&1 | grep -v '^Timestamp\|^Filtering' | cut -c1-260 | awk '{ k = $0; sub(/^[^ ]+ [^ ]+ /, "", k); gsub(/[0-9]+/, "", k) } !s[k]++' | head -60
say "the end"
