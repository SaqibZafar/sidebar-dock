// Test help for try.sh: lists the dock's windows, and drives the mouse over them the way a person would.
import AppKit
func wins() -> [(Int, CGRect, Int)] {
    let l = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    return l.filter { ($0[kCGWindowOwnerName as String] as? String ?? "").contains("idebar") }.map {
        ($0[kCGWindowNumber as String] as! Int, CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary)!, $0[kCGWindowLayer as String] as! Int) }
}
func dock() -> CGRect { wins().max(by: { $0.1.height < $1.1.height })?.1 ?? .zero }
func post(_ t: CGEventType, _ p: CGPoint, _ b: CGMouseButton = .left) { CGEvent(mouseEventSource: nil, mouseType: t, mouseCursorPosition: p, mouseButton: b)!.post(tap: .cghidEventTap); usleep(60_000) }
func right(_ x: CGFloat, _ y: CGFloat) { let p = CGPoint(x: x, y: y); post(.mouseMoved, p); post(.rightMouseDown, p, .right); post(.rightMouseUp, p, .right); usleep(700_000) }
func drag(_ a: CGPoint, _ b: CGPoint) {
    post(.mouseMoved, a); post(.leftMouseDown, a)
    for i in 1...12 { let k = CGFloat(i) / 12; post(.leftMouseDragged, CGPoint(x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k)) }
    usleep(200_000)
}
func drop(_ b: CGPoint) { post(.leftMouseUp, b); usleep(700_000) }
// Flags are always set: a new event otherwise carries on with the last one's, such as Command.
func key(_ c: CGKeyCode) { for d in [true, false] { let e = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: d)!; e.flags = []; e.post(tap: .cghidEventTap); usleep(40_000) }; usleep(300_000) }
func click(_ x: CGFloat, _ y: CGFloat) { let p = CGPoint(x: x, y: y); post(.mouseMoved, p); post(.leftMouseDown, p); post(.leftMouseUp, p); usleep(700_000) }
func type(_ s: String) { for c in s { let u = Array(String(c).utf16); for d in [true, false] { let e = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: d)!; e.flags = []; e.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u); e.post(tap: .cghidEventTap); usleep(15_000) } }; usleep(400_000) }
func command(_ c: CGKeyCode) { for d in [true, false] { let e = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: d)!; e.flags = .maskCommand; e.post(tap: .cghidEventTap); usleep(40_000) }; usleep(400_000) }
let out = CommandLine.arguments.last!
func snap(_ n: String) { let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); p.arguments = ["-x", "-C", "\(out)/\(n).png"]; try! p.run(); p.waitUntilExit() }

// ---- other programs' windows, and whether they keep clear of the dock ----
setbuf(stdout, nil) // a test that hangs still shows how far it came
var failed = 0
func check(_ what: String, _ ok: Bool, _ more: Any = "") { print(ok ? "  ok  " : "  FAIL", what, ok ? "" : more); if !ok { failed += 1 } }
func rest(_ s: Double) { usleep(UInt32(s * 1_000_000)) }
/// A window as other programs see it.
struct Other {
    let e: AXUIElement
    func get(_ a: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, a as CFString, &v) == .success ? v : nil }
    var at: CGRect {
        var p = CGPoint.zero, s = CGSize.zero
        if let v = get("AXPosition") { AXValueGetValue(v as! AXValue, .cgPoint, &p) }
        if let v = get("AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }
        return CGRect(origin: p, size: s)
    }
    func set(_ r: CGRect) {
        var p = r.origin, s = r.size
        let pv = AXValueCreate(.cgPoint, &p)!, sv = AXValueCreate(.cgSize, &s)!
        AXUIElementSetAttributeValue(e, "AXPosition" as CFString, pv); AXUIElementSetAttributeValue(e, "AXSize" as CFString, sv); AXUIElementSetAttributeValue(e, "AXPosition" as CFString, pv)
    }
}
/// A program's front window, looked up anew each time: a program may replace the one it starts with.
struct Program {
    let name: String
    var window: Other? {
        guard let a = NSWorkspace.shared.runningApplications.first(where: { $0.bundleURL?.lastPathComponent == name + ".app" }) else { return nil }
        var v: CFTypeRef?
        let e = AXUIElementCreateApplication(a.processIdentifier); AXUIElementSetMessagingTimeout(e, 2)
        AXUIElementCopyAttributeValue(e, "AXWindows" as CFString, &v)
        return ((v as? [AXUIElement]) ?? []).map { Other(e: $0) }.first { ($0.get("AXSubrole") as? String) == "AXStandardWindow" && $0.at.width > 100 }
    }
    var at: CGRect { window?.at ?? .zero }
}
func launch(_ name: String, _ what: [String] = []) -> Program {
    let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/bin/open"); p.arguments = ["-a", name] + what; try? p.run() // not waited for: macOS checks a large program for a long time before its first start
    let q = Program(name: name)
    for _ in 0..<(name == "Google Chrome" ? 70 : 40) { if q.window != nil { break }; rest(1) }
    rest(1); return q
}
func same(_ a: CGRect, _ b: CGRect) -> Bool { abs(a.minX - b.minX) < 3 && abs(a.minY - b.minY) < 3 && abs(a.maxX - b.maxX) < 3 && abs(a.maxY - b.maxY) < 3 }
/// Our own test windows live in this program, whose main thread keeps answering while the test runs on another.
func room() {
    let a = NSApplication.shared; a.setActivationPolicy(.regular)
    let tall = NSScreen.main!.frame.height, v = NSScreen.main!.visibleFrame
    let full = CGRect(x: v.minX, y: tall - v.maxY, width: v.width, height: v.height)
    func main<T>(_ f: () -> T) -> T { DispatchQueue.main.sync(execute: f) }
    func top(_ w: NSWindow) -> CGRect { main { CGRect(x: w.frame.minX, y: tall - w.frame.maxY, width: w.frame.width, height: w.frame.height) } }
    func put(_ w: NSWindow, _ r: CGRect) { main { w.setFrame(NSRect(x: r.minX, y: tall - r.maxY, width: r.width, height: r.height), display: true); w.makeKeyAndOrderFront(nil) } }
    func make(_ style: NSWindow.StyleMask, _ min: CGFloat, _ name: String) -> NSWindow { main {
        let w = NSWindow(contentRect: NSRect(x: 200, y: 300, width: 700, height: 500), styleMask: style, backing: .buffered, defer: false)
        w.isReleasedWhenClosed = false; w.title = name; w.minSize = NSSize(width: min, height: 200); w.backgroundColor = .systemIndigo; w.collectionBehavior = [.fullScreenPrimary]; return w } }
    let usual: NSWindow.StyleMask = [.titled, .closable, .miniaturizable, .resizable]
    DispatchQueue.global().async {
        let d = dock(); print("allowed", AXIsProcessTrusted(), "dock", d, "screen part", full); let edge = d.minX
        let left = CGRect(x: 0, y: full.minY, width: edge, height: full.height)
        let w = make(usual, 300, "Plain")
        main { a.activate(ignoringOtherApps: true) }
        put(w, full); rest(1.5); snap("room-full"); check("a full window", same(top(w), left), top(w))
        put(w, CGRect(x: 150, y: 120, width: 800, height: 500)); rest(1.5); check("one out of the way stays", same(top(w), CGRect(x: 150, y: 120, width: 800, height: 500)), top(w))
        main { w.zoom(nil) }; rest(2); check("zoomed", same(top(w), left), top(w))
        main { w.zoom(nil) }; rest(2.5); check("zoomed again: back to before", same(top(w), CGRect(x: 150, y: 120, width: 800, height: 500)), top(w))
        main { w.zoom(nil) }; rest(2); check("and once more", same(top(w), left), top(w))
        put(w, CGRect(x: full.midX, y: full.minY, width: full.width / 2, height: full.height)); rest(1.5); check("right half", abs(top(w).minX - edge / 2) < 3 && abs(top(w).maxX - edge) < 3, top(w))
        put(w, CGRect(x: 0, y: full.minY, width: full.width / 2, height: full.height)); rest(1.5); check("left half", abs(top(w).maxX - edge / 2) < 3, top(w))
        put(w, CGRect(x: edge - 200, y: 200, width: 450, height: 400)); rest(1.5); check("partly under: moved, same size", abs(top(w).maxX - edge) < 2 && abs(top(w).width - 450) < 2, top(w))
        // Opened a little under the dock, and made to fill the screen just when the dock moves it.
        for wait in [0.1, 0.2, 0.3, 0.45, 0.6, 0.9] { put(w, CGRect(x: 150, y: 120, width: 700, height: 500)); rest(1); put(w, CGRect(x: 298, y: 60, width: edge - 276, height: 800)); rest(wait); put(w, full); rest(2.5); check("made large \(wait) s after it opened", same(top(w), left), top(w)) }
        // The same with a zoom, twice: back to where the dock had moved it.
        put(w, CGRect(x: edge - 200, y: 200, width: 450, height: 400)); rest(1.5); main { w.zoom(nil) }; rest(2.5); check("zoomed from beside the dock", same(top(w), left), top(w))
        main { w.zoom(nil) }; rest(2.5); check("and back beside the dock", abs(top(w).maxX - edge) < 2 && abs(top(w).width - 450) < 2, top(w))
        // By hand: nothing happens while the button is held.
        put(w, CGRect(x: 300, y: 200, width: 600, height: 400)); rest(1)
        let from = CGPoint(x: 600, y: 214), to = CGPoint(x: edge + 20, y: 414)
        drag(from, to); rest(1); let held = top(w); check("left alone while dragged", held.maxX > edge + 50, held); drop(to); rest(1.5); snap("room-dropped"); check("moved out after the drop", top(w).maxX <= edge + 1 && abs(top(w).width - 600) < 2, top(w))
        // Awkward windows.
        let wide = make(usual, edge + 100, "Wide"); put(wide, full); rest(4); let one = top(wide); rest(3); check("cannot become that narrow: no fighting", same(one, top(wide)) && one.minX == 0, [one, top(wide)]); main { wide.close() }
        let half = make(usual, 800, "Half"); put(half, CGRect(x: full.maxX - 850, y: 300, width: 850, height: 400)); rest(2.5); check("narrow only to its least width", top(half).maxX <= edge + 1 && top(half).width >= 799, top(half)); main { half.close() }
        let fixed = make([.titled, .closable], 0, "Fixed"); put(fixed, CGRect(x: full.maxX - 500, y: 300, width: 480, height: 300)); rest(2); check("fixed size: moved", top(fixed).maxX <= edge + 1 && abs(top(fixed).width - 480) < 2, top(fixed)); main { fixed.close() }
        let film = make([.borderless], 0, "Film"); put(film, main { NSScreen.main!.frame }); rest(2); check("the dock hides for a film", dock().height < 100, dock()); check("a film over the whole screen stays", top(film).width == full.width, top(film)); main { film.close() }
        put(w, full); rest(1.5)
        main { w.toggleFullScreen(nil) }; for _ in 0..<20 { rest(1); if dock().height < 100 { break } }; rest(2); snap("room-fullscreen"); check("the dock hides", dock().height < 100, dock()); check("macOS' own full screen", main { w.styleMask.contains(.fullScreen) } && top(w).width == full.width, top(w))
        // Asked again when macOS was still busy with going in.
        for _ in 0..<4 { if main({ w.styleMask.contains(.fullScreen) }) { main { w.toggleFullScreen(nil) } }; for _ in 0..<10 { rest(1); if dock().height > 100 { break } } }; rest(3); check("the dock is back", same(dock(), d), dock()); check("after full screen", top(w).maxX <= edge + 1, top(w))
        print("       mask still full screen:", main { w.styleMask.contains(.fullScreen) }); main { w.close() }; print(failed == 0 ? "ALL WELL" : "\(failed) FAILED"); exit(0)
    }
    a.run()
}
/// The dock is ended by a signal, as an update and signing out do: the windows go back all the same.
func term() {
    let a = NSApplication.shared; a.setActivationPolicy(.regular); let v = NSScreen.main!.visibleFrame, edge = dock().minX
    let w = NSWindow(contentRect: v, styleMask: [.titled, .resizable], backing: .buffered, defer: false); w.isReleasedWhenClosed = false; w.setFrame(v, display: true); w.makeKeyAndOrderFront(nil)
    DispatchQueue.global().async {
        rest(4); let one = DispatchQueue.main.sync { w.frame }; check("before the signal", dock().height > 100 && one.maxX <= edge + 1, one)
        for _ in 0..<20 { rest(1); if dock().height < 100 { break } }; rest(1)
        let two = DispatchQueue.main.sync { w.frame }; check("ended by a signal: the window is full again", dock().height < 100 && abs(two.maxX - v.maxX) < 2, two); exit(0)
    }
    a.run()
}
/// Without the dock: how this machine itself does at going into full screen and out again.
func full() {
    let a = NSApplication.shared; a.setActivationPolicy(.regular)
    let w = NSWindow(contentRect: NSRect(x: 200, y: 300, width: 700, height: 500), styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
    w.isReleasedWhenClosed = false; w.collectionBehavior = [.fullScreenPrimary]; w.makeKeyAndOrderFront(nil); a.activate(ignoringOtherApps: true)
    for n in ["WillEnter", "DidEnter", "WillExit", "DidExit"] { NotificationCenter.default.addObserver(forName: .init("NSWindow\(n)FullScreenNotification"), object: w, queue: nil) { _ in print("  no dock:", n, ProcessInfo.processInfo.systemUptime.rounded()) } }
    DispatchQueue.global().async {
        rest(2); DispatchQueue.main.sync { w.toggleFullScreen(nil) }; rest(10); DispatchQueue.main.sync { w.toggleFullScreen(nil) }; rest(12)
        print("  no dock: still in full screen", DispatchQueue.main.sync { w.styleMask.contains(.fullScreen) }, DispatchQueue.main.sync { w.frame }); exit(0)
    }
    a.run()
}
/// Real programs.
func programs() {
    let a = NSApplication.shared; a.setActivationPolicy(.accessory)
    let tall = NSScreen.main!.frame.height, v = NSScreen.main!.visibleFrame
    let full = CGRect(x: v.minX, y: tall - v.maxY, width: v.width, height: v.height)
    DispatchQueue.global().async {
        let d = dock(); print("allowed", AXIsProcessTrusted(), "dock", d); let edge = d.minX
        try? "Hello".write(toFile: "/tmp/hello.txt", atomically: true, encoding: .utf8)
        var others: [(String, Program)] = []
        for (n, what) in [("TextEdit", ["/tmp/hello.txt"]), ("Finder", ["/Applications"]), ("Safari", ["about:blank"]), ("Terminal", []), ("Calculator", []), ("System Settings", []), ("Google Chrome", ["--args", "--no-first-run", "--no-default-browser-check"])] {
            let o = launch(n, what); if o.window == nil { print("  --   no window of", n); continue }; o.window?.set(full); var ms = 0; while ms < 4000, o.at.maxX > edge + 1 || o.at.width < 50 { usleep(50_000); ms += 50 }
            rest(1); check("\(n) after \(ms) ms", o.at.maxX <= edge + 1 && o.at.width > 50, o.at); print("       ", o.at); if ["TextEdit", "Finder", "Safari", "Google Chrome"].contains(n) { others.append((n, o)) }
        }
        snap("room-apps")
        // The same, in a hurry: a little under the dock, then the whole screen just when the dock moves it.
        for (n, o) in others { for wait in [0.1, 0.25, 0.4, 0.7] {
            o.window?.set(CGRect(x: 150, y: 120, width: 900, height: 600)); rest(1); o.window?.set(CGRect(x: 298, y: 40, width: edge - 276, height: 900)); rest(wait); o.window?.set(full); rest(3)
            check("\(n) made large after \(wait) s", o.at.width > 50 && o.at.maxX <= edge + 1, o.at)
        } }
        // A real program into macOS' full screen and out of it.
        if let s = others.first(where: { $0.0 == "Safari" })?.1 {
            let go = { (on: Bool) in if let e = s.window?.e { AXUIElementSetAttributeValue(e, "AXFullScreen" as CFString, on as CFBoolean) } }
            go(true); for _ in 0..<20 { rest(1); if dock().height < 100 { break } }; rest(4); snap("room-safari-full"); check("Safari in full screen: the dock hides", dock().height < 100, dock())
            for _ in 0..<3 { if dock().height < 100 { go(false); for _ in 0..<10 { rest(1); if dock().height > 100 { break } } } }; rest(3)
            check("Safari out of full screen: the dock is back", same(dock(), d), dock()); check("and Safari keeps clear of it", s.at.width > 50 && s.at.maxX <= edge + 1, s.at)
        }
        // The dock itself changes: narrower, floating, back at the edge, gone.
        let e = CGPoint(x: d.minX + 2, y: d.midY); drag(e, CGPoint(x: e.x + 150, y: e.y)); drop(CGPoint(x: e.x + 150, y: e.y)); rest(2.5)
        for (n, o) in others { check("narrower dock: \(n)", abs(o.at.maxX - dock().minX) < 14, o.at) }
        var h = dock(); drag(CGPoint(x: h.minX + 60, y: h.minY + 8), CGPoint(x: 400, y: 200)); drop(CGPoint(x: 400, y: 200)); rest(3); snap("room-floating")
        for (n, o) in others { check("floating dock: \(n) is full again", o.at.maxX > full.maxX - 14, o.at) }
        h = dock(); drag(CGPoint(x: h.minX + 60, y: h.minY + 8), CGPoint(x: 1915, y: 300)); drop(CGPoint(x: 1915, y: 300)); rest(3); snap("room-back")
        for (n, o) in others { check("pinned again: \(n)", o.at.width > 50 && o.at.maxX <= dock().minX + 1, o.at) }
        h = dock(); drag(CGPoint(x: h.minX + 60, y: h.minY + 8), CGPoint(x: 5, y: 300)); drop(CGPoint(x: 5, y: 300)); rest(3); snap("room-left"); h = dock()
        check("the dock is on the left", h.minX < 2, h); for (n, o) in others { check("left edge: \(n)", o.at.minX >= h.maxX - 1 && o.at.maxX > full.maxX - 14, o.at) }
        right(h.minX + 60, h.minY + 8); snap("room-menu"); click(h.minX + 130, h.minY + 145); rest(3); snap("room-gone")
        check("the dock has quit", dock().height < 100, dock()); for (n, o) in others { check("no dock: \(n) is full again", o.at.minX < 14 && o.at.maxX > full.maxX - 14, o.at) }
        print(failed == 0 ? "ALL WELL" : "\(failed) FAILED"); exit(0)
    }
    a.run()
}
var f = dock()
switch CommandLine.arguments[1] {
case "wallpaper":
    // Something with colour behind the frosted glass.
    let i = NSImage(size: NSSize(width: 1920, height: 1080)); i.lockFocus()
    NSGradient(colors: [.systemOrange, .systemPink, .systemTeal, .systemGreen])!.draw(in: NSRect(x: 0, y: 0, width: 1920, height: 1080), angle: 60)
    for k in 0..<20 { NSColor.white.setFill(); NSRect(x: k * 100, y: k * 54, width: 40, height: 40).fill() }
    i.unlockFocus()
    let u = URL(fileURLWithPath: NSTemporaryDirectory() + "paper.png")
    try! NSBitmapImageRep(data: i.tiffRepresentation!)!.representation(using: .png, properties: [:])!.write(to: u)
    try? NSWorkspace.shared.setDesktopImageURL(u, for: NSScreen.main!)
case "info":
    for s in NSScreen.screens { print("screen", s.frame, s.visibleFrame, s.backingScaleFactor) }
    print("may post events:", CGPreflightPostEventAccess())
case "windows": for w in wins() { print(w) }
case "install":
    print("question", f); snap("question"); click(f.maxX - 60, f.maxY - 32)
    if dock().height == f.height { key(36) }
case "typing":
    click(f.minX + 160, f.minY + 140); print("notes", wins()); type("Milk, eggs"); key(36); type("Call Ali"); snap("notes"); print("in front", NSWorkspace.shared.frontmostApplication?.localizedName ?? "-", wins().count); command(0); command(8); key(124); command(9); command(36); snap("notes-done")
    click(f.minX + 160, f.minY + 160); type(" Buy rice"); NSWorkspace.shared.open(URL(fileURLWithPath: "/System/Applications/Calculator.app")); usleep(6_000_000); snap("notes-behind")
    if let w = wins().first(where: { $0.2 == 101 })?.1 { click(w.minX + 60, w.minY + 100); type("!"); command(36) } else { print("the note closed") }
    print("after another program", wins().count); snap("notes-after")
    // Settings, Font: the searchable list.
    click(f.minX + 292, f.minY + 21); snap("settings"); click(f.minX + 260, f.minY + 598); snap("fonts"); type("georg"); snap("fonts-search"); key(36); snap("fonts-done")
    click(f.minX + 260, f.minY + 566); snap("languages"); key(53)
    click(f.minX + 260, f.minY + 598); print("list open", wins()); click(500, 500); usleep(500_000); print("after a click elsewhere", wins())
case "play": key(49)
case "media": click(f.midX, f.minY + 203); usleep(2_500_000); snap("after-press"); click(f.midX, f.minY + 203); usleep(2_500_000); snap("after-press-2")
case "glass":
    // The plainest frosted window macOS can make, to compare the dock's with.
    let a = NSApplication.shared; a.setActivationPolicy(.accessory)
    let w = NSPanel(contentRect: NSRect(x: 900, y: 300, width: 300, height: 500), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    let v = NSVisualEffectView(frame: w.frame); v.material = .hudWindow; v.blendingMode = .behindWindow; v.state = .active; v.appearance = NSAppearance(named: .darkAqua)
    w.isOpaque = false; w.backgroundColor = .clear; w.contentView = v; w.level = .floating; w.orderFrontRegardless()
    print("less transparency:", NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency)
    RunLoop.main.run(until: Date() + 1.5); snap("glass-compare")
case "arrange":
    // Pick a card up by its empty middle and drop it lower down.
    let a = CGPoint(x: f.minX + 80, y: f.minY + 95), b = CGPoint(x: f.minX + 480, y: f.minY + 400)
    drag(a, b); snap("dragging"); drop(b); snap("dropped")
case "room": room()
case "programs": programs()
case "press": if let q = wins().first(where: { $0.2 == 8 || $0.2 == 101 })?.1 { click(q.maxX - 60, q.maxY - 32) } else { print("no question") } // its first button
case "later": if let q = wins().first(where: { $0.2 == 8 || $0.2 == 101 })?.1 { click(q.maxX - 180, q.maxY - 32) } // its second one
case "full": full()
case "term": term()
case "hint": click(f.minX + 292, f.minY + 21); snap("hint"); click(f.minX + 260, f.minY + 253) // the setting, while the permission is missing
case "told": DistributedNotificationCenter.default().postNotificationName(.init("com.apple.accessibility.api"), object: nil, deliverImmediately: true); usleep(500_000) // what System Settings says after its switch is used
case "small": // one window that reaches under the dock: does it make room?
    let w = launch("Finder", ["/Applications"]); w.window?.set(CGRect(x: 200, y: 100, width: 1700, height: 700)); usleep(2_500_000); print("window", w.at, "dock", dock()); check("makes room", w.at.width > 100 && w.at.maxX <= dock().minX + 1)
default:
    print("dock", f)
    // The header's empty part: pull the dock off the edge.
    drag(CGPoint(x: f.minX + 90, y: f.minY + 12), CGPoint(x: 400, y: 200)); snap("moving"); drop(CGPoint(x: 400, y: 200)); print("after moving", wins()); snap("floating")
    f = dock(); let h = CGPoint(x: f.midX, y: f.maxY - 3); drag(h, CGPoint(x: h.x, y: h.y - 200)); drop(CGPoint(x: h.x, y: h.y - 200)); print("after shortening", wins())
    f = dock(); right(f.midX, f.minY + 130); snap("card-menu"); key(53)
    // The header back to the right edge pins it.
    drag(CGPoint(x: f.minX + 90, y: f.minY + 12), CGPoint(x: 1915, y: 300)); snap("snapping"); drop(CGPoint(x: 1915, y: 300)); print("after the edge", wins())
    // A side edge: narrower, then wider.
    f = dock(); let e = CGPoint(x: f.minX + 2, y: f.midY); drag(e, CGPoint(x: e.x + 150, y: e.y)); drop(CGPoint(x: e.x + 150, y: e.y)); print("after narrowing", wins()); snap("narrow")
    f = dock(); let n = CGPoint(x: f.minX + 2, y: f.midY); drag(n, CGPoint(x: n.x - 150, y: n.y)); drop(CGPoint(x: n.x - 150, y: n.y)); print("after widening", wins())
}
