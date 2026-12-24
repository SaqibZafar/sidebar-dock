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
func key(_ c: CGKeyCode) { for d in [true, false] { CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: d)!.post(tap: .cghidEventTap); usleep(40_000) }; usleep(300_000) }
let out = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : "."
func snap(_ n: String) { let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); p.arguments = ["-x", "-C", "\(out)/drive-\(n).png"]; try! p.run(); p.waitUntilExit() }
switch CommandLine.arguments[1] {
case "info":
    for s in NSScreen.screens { print("screen", s.frame, s.visibleFrame, s.backingScaleFactor) }
    print("may post events:", CGPreflightPostEventAccess())
case "windows": for w in wins() { print(w) }
default:
    var f = dock(); print("dock", f)
    // The header's empty part: pull the dock off the edge.
    drag(CGPoint(x: f.minX + 90, y: f.minY + 12), CGPoint(x: 400, y: 200)); snap("moving"); drop(CGPoint(x: 400, y: 200)); print("after moving", wins()); snap("floating")
    f = dock(); right(f.midX, f.minY + 200); snap("menu"); key(53)
    right(f.minX + 90, f.minY + 12); snap("dockmenu"); key(125); key(36); print("after choosing Pinned", wins()); snap("pinned")
    // A side edge: narrower, then wider.
    f = dock(); let e = CGPoint(x: f.minX + 2, y: f.midY); drag(e, CGPoint(x: e.x + 150, y: e.y)); drop(CGPoint(x: e.x + 150, y: e.y)); print("after narrowing", wins()); snap("narrow")
    f = dock(); let n = CGPoint(x: f.minX + 2, y: f.midY); drag(n, CGPoint(x: n.x - 150, y: n.y)); drop(CGPoint(x: n.x - 150, y: n.y)); print("after widening", wins())
}
