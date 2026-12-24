#!/bin/bash
# Runs the built app on a throwaway build machine and takes pictures of it. Used by the workflow only: it installs and
# uninstalls the app.
cd "$(dirname "$0")/.."
mkdir -p shots; out=$PWD/shots; tmp=$(mktemp -d)
exec > >(tee "$PWD/try.log") 2>&1
app="$PWD/mac/out/dmg/Sidebar Dock.app"; exe="$app/Contents/MacOS/SidebarDock"
sw_vers; sysctl -n machdep.cpu.brand_string
otool -L "$exe" | head -20; lipo -info "$exe"; vtool -show-build "$exe" | grep -i minos
echo "build machine's folder names inside: $(strings "$exe" | grep -c "/Users/")"
cfg=~/.sidebardock
snap() { screencapture -x "$out/$1.png"; }
stop() { pkill -x SidebarDock; sleep 1; }
crash() { if [ -f $cfg/crash.txt ]; then echo "CRASH after $1"; cat $cfg/crash.txt; mv $cfg/crash.txt $cfg/crash-$1.txt; fi; }

echo "== drawings"
draw() { "$exe" --shot "$tmp/$1.bmp" "$2" "$3" 900 "$4" 2 "" 3; sips -s format png "$tmp/$1.bmp" --out "$out/$1.png" >/dev/null; }
draw pin pin 1000 -; draw desk desk 1000 -; draw window window 800 -; draw settings pin 1400 settings

echo "== the real window"
swift mac/click.swift info
DOCK_TEST=1 "$exe" --test-note & sleep 3; snap live-note; sleep 9; snap live
ps -x -o pid,rss,%cpu,command | grep -E "SidebarDock|osascript" | grep -v grep | cut -c1-140
swift mac/click.swift windows
sleep 5; ps -o rss,%cpu,time -p "$(pgrep -x SidebarDock)"
crash live
swift mac/click.swift drive "$out"
crash drive
stop; sleep 3; echo "left over: $(pgrep -l osascript)"

echo "== install"
"$exe" --install; sleep 6
"$HOME/Applications/Sidebar Dock.app/Contents/MacOS/SidebarDock" --status
ls ~/Applications; plutil -lint ~/Library/LaunchAgents/io.github.saqibzafar.sidebardock.plist
pgrep -l SidebarDock; snap installed; stop
echo "== started the way macOS does at sign-in"
launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/io.github.saqibzafar.sidebardock.plist; sleep 3
launchctl print gui/$(id -u)/io.github.saqibzafar.sidebardock | grep -E "state|last exit"; pgrep -l SidebarDock
"$HOME/Applications/Sidebar Dock.app/Contents/MacOS/SidebarDock" --uninstall; sleep 1
ls ~/Applications ~/Library/LaunchAgents; echo "still running after uninstall: $(pgrep -l SidebarDock)"
crash install
echo "== first start asks"
mv $cfg "$tmp/old"; open -n "$app"; sleep 5; snap first; stop; crash first
exit 0
