// Compile with -D CHECK_UI Later.swift Automatic.swift. No app, windows, defaults or real event sources.
import AppKit

struct SoundUse {
  static var busyForTask = false
}
final class Work { var automatic = false }
final class Composer: NSObject {
  class Settings {
    var on = false
    func bool(forKey: String) -> Bool { on }
    func set(_ v: Bool, forKey: String) { on = v }
  }
  let setupDefaults = Settings()
  var field: Composer { self }
  var island: Composer { self }
  var watching = false, stringValue = ""
  var signals: Signals?, laterTimer: Timer?, laterStarts = false, laterPlace = "", laterFile = ""
  var laterRows: [Due]?
  var work = Work(), running = [Work](), suppressUntil = 0.0, now = 1.0
  var offers = false, watches = false, recording = false, settingUp = false, cancelled = false, leftWatch = false
  var run: Int?, live: Int?, captureID: Int?, asking: Int?, dragHelp: Int?, browserTarget: Int?, selection: Int?
  var heardAt = 0, agent = "test", warmable = ["test"], away = false, listening = false
  var autoWorks = false, task = "", question = "", asked = false, lastExchange = 0.0, unsure = false, hearings = [String]()
  var stopCallWatch: (() -> Void)?
  var timers = false, due = false
  var reads = 0, launches = [String]()
  static func oneLine(_ s: String, _ n: Int) -> String { s }
  static func warns(_ a: NSAlert) -> Bool { fatalError() }
  static func attended() -> Bool { true }
  func onAuto() {}
  func comeBack() {}
  func unhide() {}
  func dropWarm() {}
  func stop(_ w: Work) { fatalError() }
  func reply(_ s: String, for seconds: Double = 0, asked: Bool = false) { fatalError() }
  func show(_ s: String) {}
  func refreshMenuState() {}
  func add(_ menu: NSMenu, _ label: String, _ selector: Selector, _ id: String) -> NSMenuItem { fatalError() }
  func launch(_ text: String, _ snapshot: Data?) { precondition(laterStarts); launches.append(text) }
  func askLater(_ args: [String]) -> String {
    if !automatic {
      let timer = #"{"id":2,"at":0,"text":"open Slate"}"#
      if args == ["timers"] { return due ? "[\(timer)]" : "[]" }
      precondition(args == ["timer"] && due)
      due = false
      return timer
    }
    reads += 1
    let row = #"{"id":1,"at":0,"text":"open Notes","event":{"kind":"open","name":"Quill"}}"#
    switch args {
    case ["resume"]: return "Ready"
    case ["list"]: return "[\(row)]"
    case ["event","1"]: return row
    default: fatalError()
    }
  }
}

@main struct Check {
  static func main() {
    precondition(Composer.quiet(4, call: false, fullScreen: false))
    precondition(!Composer.quiet(1, call: false, fullScreen: false))
    precondition(!Composer.quiet(4, call: true, fullScreen: false))
    precondition(!Composer.quiet(4, call: false, fullScreen: true))
    let c = Composer()
    func off() {
      let before = c.reads
      c.resetAutomatic()
      c.planLater()
      c.wakeLater(in: 1)
      c.startLater()
      precondition(c.waiting().isEmpty && before == c.reads && c.laterTimer == nil && c.signals == nil && !c.watching)
    }
    off()
    c.due = true
    c.resetAutomatic()
    precondition(c.signals == nil && c.laterTimer != nil)
    SoundUse.busyForTask = true
    c.startLater()
    precondition(c.launches.isEmpty && c.laterTimer == nil)
    SoundUse.busyForTask = false
    c.planLater()
    c.startLater()
    c.startLater()
    precondition(c.launches == ["open Slate"] && !c.timers)
    c.launches = []
    c.setupDefaults.on = true
    c.resetAutomatic()
    let events = c.signals!
    precondition(c.watching && c.laterTimer == nil)
    let active = Work()
    active.automatic = true
    c.running = [active]
    events.send("open", "Quill")
    c.running = []
    events.send("open", "Other")
    precondition(c.laterTimer == nil)
    events.send("open", "Quill")
    c.running = [active]
    c.startLater()
    precondition(c.launches.isEmpty && c.laterTimer != nil)
    c.running = []
    c.stringValue = "busy"
    c.startLater()
    precondition(c.laterTimer != nil && c.launches.isEmpty)
    c.stringValue = ""
    c.startLater()
    c.startLater()
    precondition(c.launches == ["open Notes"] && c.laterTimer == nil)
    c.now += 120
    events.send("open", "Quill")
    precondition(events.pending.isEmpty)
    events.send("quit", "Quill")
    events.send("open", "Quill")
    precondition(events.pending.count == 1)
    c.toggleAutomatic()
    events.send("open", "Quill")
    off()
    precondition(c.launches.count == 1)
    // Enabling from a running task works without killing it, runs resume, and refuses non-warmable agents.
    let task = Work()
    c.running = [task]
    c.run = 1
    c.toggleAutomatic()
    precondition(!c.automatic && c.signals == nil)
    c.agent = "mcp"
    c.enableAutomaticFromTask()
    precondition(!c.automatic && c.signals == nil)
    c.agent = "test"
    c.enableAutomaticFromTask()
    precondition(c.automatic && c.signals != nil && c.running.count == 1 && c.run == 1)
    c.running = []
    c.run = nil
    c.toggleAutomatic()
    off()
    print("Automatic tasks passed")
  }
}
