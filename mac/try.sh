#!/bin/bash
# Runs the built app on a throwaway build machine and takes pictures of it. Used by the workflow only: it installs and
# uninstalls the app. Give the part to try: basic, install, widgets, typing, room, programs, permission or media.
cd "$(dirname "$0")/.."
part=$1
mkdir -p shots; out=$PWD/shots; tmp=$(mktemp -d)
exec > >(tee "$out/try.log") 2>&1
cfg=~/.sidebardock; mkdir -p $cfg
sw_vers | tr '\n' ' '; echo
# Opened the way a user would, from the disk image.
hdiutil attach dmg/*.dmg -nobrowse -mountpoint "$tmp/disk" >/dev/null
app="$tmp/disk/Sidebar Dock.app"; exe="$app/Contents/MacOS/SidebarDock"
snap() { screencapture -x "$out/$1.png"; }
stop() { pkill -x SidebarDock; sleep 1; }
crash() { if [ -f $cfg/crash.txt ]; then echo "CRASH after $1"; cat $cfg/crash.txt; mv $cfg/crash.txt $cfg/crash-$1.txt; fi; }
hand() { "$tmp/hand" "$@" "$out"; }
swiftc mac/click.swift -o "$tmp/hand" 2>"$tmp/swift.txt" || { echo "NO HAND"; grep error "$tmp/swift.txt"; }
# Waits for a window; when none has come after a while, says what the program is waiting for.
seen() {
  t=$SECONDS
  for i in $(seq 30); do hand windows | grep -qE ", [1-9][0-9]{2}\.0, [0-9]{2,3}\.0\), " && { echo "window after $((SECONDS-t)) s"; return; }; sleep 1; done
  echo "NO WINDOW after $((SECONDS-t)) s"; hand windows; sample SidebarDock 1 -file "$out/stuck-$1.txt" >/dev/null 2>&1; grep -A45 "Call graph" "$out/stuck-$1.txt" | cut -c1-150
}
start() { DOCK_TEST=1 "$exe" "$@" 2>"$out/err.log" & dock=$!; sleep 1; seen start; sleep 4; }
# These machines come with "Reduce transparency" on, which makes frosted glass solid.
sudo defaults write com.apple.universalaccess reduceTransparency -bool false 2>&1; defaults write com.apple.universalaccess reduceTransparency -bool false 2>&1; killall cfprefsd Dock WindowManager SystemUIServer 2>/dev/null; sleep 2
hand wallpaper

case $part in
basic)
  codesign --verify --strict "$app" && echo "signature whole"
  start --test-note; snap live-note; sleep 8; snap live
  hand info; hand windows; hand basic
  ps -o rss,%cpu,time -p "$(pgrep -x SidebarDock)"
  ;;
install)
  # "Install" pressed in the question the first start asks.
  open -n "$app"; sleep 1; seen install; sleep 1; snap first; hand install; sleep 6; snap installed
  mine="$HOME/Applications/Sidebar Dock.app/Contents/MacOS/SidebarDock"
  "$mine" --status; plutil -lint ~/Library/LaunchAgents/io.github.saqibzafar.sidebardock.plist; ps -x -o command | grep "[S]idebarDock"
  stop
  echo "== started the way macOS does at sign-in"
  launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/io.github.saqibzafar.sidebardock.plist; sleep 3
  launchctl print gui/$(id -u)/io.github.saqibzafar.sidebardock | grep -E "state|last exit"; pgrep -l SidebarDock
  echo "== a second copy leaves at once"; "$mine"; echo "exit $?"; pgrep -l SidebarDock
  "$mine" --uninstall; sleep 1
  ls ~/Applications ~/Library/LaunchAgents; echo "still running after uninstall: $(pgrep -l SidebarDock)"
  echo "== the released 0.9.1 is installed and running; then this version is opened"
  # As on a Mac that has only ever had 0.9.1: nothing this version has written so far may count.
  printf "layout=cpu:m,notes:m,mem:s\nlook=1\nkv.notes.text=Keep me\n" > $cfg/settings.ini
  gh run download 51634945544 -R "$GITHUB_REPOSITORY" -n dmg -D "$tmp/old" && hdiutil attach "$tmp"/old/*.dmg -nobrowse -mountpoint "$tmp/olddisk" >/dev/null
  of() { plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist"; }
  "$tmp/olddisk/Sidebar Dock.app/Contents/MacOS/SidebarDock" --install; sleep 1; pgrep -x SidebarDock >/dev/null || open -n "$HOME/Applications/Sidebar Dock.app"; sleep 5
  echo "installed $(of "$HOME/Applications/Sidebar Dock.app"), running: $(pgrep -fl SidebarDock)"
  open -n "$app"; sleep 6; snap update-asks; hand press; sleep 14; snap updated; hand windows
  echo "installed $(of "$HOME/Applications/Sidebar Dock.app"), running: $(pgrep -fl SidebarDock)"; grep -E "kv.notes|mac.asked|^layout" $cfg/settings.ini; "$mine" --status
  ;;
widgets)
  all="layout=prayer:m,weather:m,media:m,power:l,battery:s,mem:s,gpu:s,qibla:s,calendar:m,world:m,timer:m,notes:m,todo:m,cpu:m,net:m,drives:m,apps:m"
  city="place=Lahore\ncc=PK\nlat=31.52\nlon=74.36\nasked=1\nkv.notes.text=Call the bank\nmethod=1"
  draw() { printf "$2\n" > "$tmp/$1.ini"; "$exe" --shot "$tmp/$1.bmp" $3 950 900 "$4" 1.5 "$tmp/$1.ini" 2; sips -s format png "$tmp/$1.bmp" --out "$out/$1.png" >/dev/null; }
  draw all "$all\n$city\ncols=4" pin - &
  draw light "$all\n$city\ncols=4\ntheme=1" pin - &
  draw urdu "$all\n$city\ncols=4\nlang=ur" pin - &
  sleep 25; for p in $(pgrep -x SidebarDock); do echo "drawing hangs"; sample $p 1 -file "$out/stuck-$p.txt" >/dev/null 2>&1; grep -A45 "Call graph" "$out/stuck-$p.txt" | cut -c1-150; kill -9 $p; done
  printf "$all\n$city\ncols=4\nlook=1\n" > $cfg/settings.ini
  start; sleep 3; snap frosted; hand glass; ps -o rss,%cpu,time -p "$(pgrep -x SidebarDock)"; hand arrange; stop
  printf "$all\n$city\ncols=2\nlook=1\nmode=1\ntheme=1\n" > $cfg/settings.ini
  start; snap glass-desktop
  ;;
typing)
  printf "layout=notes:m,todo:m,cpu:m\nlook=1\n" > $cfg/settings.ini
  start; hand typing; grep "^kv" $cfg/settings.ini
  ;;
room|programs)
  # Do other programs' windows keep clear of the dock? First with test windows, then with real programs.
  printf "layout=prayer:m,cpu:m,mem:s\nlook=1\n" > $cfg/settings.ini
  sudo xattr -dr com.apple.quarantine "/Applications/Google Chrome.app" 2>/dev/null
  [ $part = room ] && hand full
  start; hand $part
  if [ $part = room ]; then for i in 1 2 3; do pgrep -x SidebarDock >/dev/null || start; hand term & h=$!; sleep 9; pkill -x SidebarDock; wait $dock; echo "the dock ended with $? (0 is right, 143 is killed)"; wait $h; sleep 1; done; fi
  echo "left running: $(pgrep -l SidebarDock)"
  start; sleep 8; a=$(ps -o time= -p "$(pgrep -x SidebarDock)"); sleep 10; echo "processor time: $a then $(ps -o time= -p "$(pgrep -x SidebarDock)"), ten seconds later"
  ps -M -p "$(pgrep -x SidebarDock)"
  ;;
permission)
  # Opened as a user does, without the permission, and with a useless entry that an older version left behind.
  id=io.github.saqibzafar.sidebardock; db="/Library/Application Support/com.apple.TCC/TCC.db"
  rows() { sudo sqlite3 "$db" "select client,auth_value,length(csreq) from access where service='kTCCServiceAccessibility' and client='$id'"; }
  put() { sudo sqlite3 "$db" "insert or replace into access(service,client,client_type,auth_value,auth_reason,auth_version,csreq,indirect_object_identifier) values('kTCCServiceAccessibility','$id',0,2,4,1,$1,'UNUSED')"; sudo killall tccd; sleep 2; }
  csrutil status
  echo 'cdhash H"0123456789012345678901234567890123456789"' | csreq -r- -b "$tmp/old"; put "X'$(xxd -p "$tmp/old" | tr -d '\n')'"; echo "old entry: $(rows)"
  mkdir -p ~/Applications; ditto "$app" "$HOME/Applications/Sidebar Dock.app"
  printf "layout=cpu:m,mem:s\nlook=1\n" > $cfg/settings.ini
  open -n "$HOME/Applications/Sidebar Dock.app"; sleep 1; seen permission; sleep 9; snap asks; hand windows
  hand later; sleep 2; echo "after Not now: $(rows)"; hand hint; sleep 1; snap asks-again; hand press
  for i in $(seq 25); do pgrep -f universalAccessAuthWarn >/dev/null && break; sleep 1; done; sleep 3; snap macos-asks; echo "after Continue, $i s: $(rows)"
  pgrep -fl universalAccessAuthWarn; sample universalAccessAuthWarn 1 -file "$out/warn.txt" >/dev/null 2>&1; echo "macOS' question waits for its icon: $(grep -c "IconServices" "$out/warn.txt" 2>/dev/null)"
  sleep 8; snap safety-net; pgrep -l "System Settings"
  put NULL; hand told; echo "allowed: $(rows)"; pkill -f universalAccessAuthWarn; sleep 4
  hand small; snap allowed; pgrep -l SidebarDock
  ;;
media)
  printf "layout=media:l,cpu:m\n" > $cfg/settings.ini
  python3 - "$tmp/tone.wav" <<'P'
import sys,wave,math,struct
w=wave.open(sys.argv[1],'w'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000)
w.writeframes(b''.join(struct.pack('<h',int(2000*math.sin(i*.3))) for i in range(8000*120))); w.close()
P
  afconvert "$tmp/tone.wav" "$tmp/Test Tone.m4a" -f m4af -d aac
  start; open -a "QuickTime Player" "$tmp/Test Tone.m4a"; sleep 5; hand play; sleep 4; snap playing; hand media
  ps -x -o %cpu,rss,command | grep "[o]sascript" | cut -c1-60
  stop; sleep 3; echo "left over: $(pgrep -l osascript)"
  ;;
esac
crash $part; cat "$out/err.log" 2>/dev/null
exit 0
