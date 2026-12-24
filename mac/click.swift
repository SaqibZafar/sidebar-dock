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
    click(f.minX + 292, f.minY + 21); snap("settings"); click(f.minX + 260, f.minY + 567); snap("fonts"); type("georg"); snap("fonts-search"); key(36); snap("fonts-done")
    click(f.minX + 260, f.minY + 535); snap("languages"); key(53)
    click(f.minX + 260, f.minY + 567); print("list open", wins()); click(500, 500); usleep(500_000); print("after a click elsewhere", wins())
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
