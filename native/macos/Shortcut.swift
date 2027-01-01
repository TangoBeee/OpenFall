import AppKit
import Carbon

enum ShortcutAgent {
  static let domain = "org.openfall.composer"
  static let plist = "org.openfall.shortcut.plist"
  static let claim = Notification.Name("org.openfall.shortcut.claim")
  static let released = Notification.Name("org.openfall.shortcut.released")
  /// The build whose helper would not start however it was put in: it is left alone until there is another one,
  /// because macOS shows a notice each time.
  static let gaveUp = "openfall.shortcut.gaveUp"
  static let path = "openfall.shortcut.path", build = "openfall.shortcut.build"
  static let enabled = "openfall.shortcut.afterQuit"
  static let microphone = "openfall.shortcut.microphone"
  static let dictationOff = "openfall.dictation.off"
  static let dictate = "--dictate"
  static let flag = "--summoned"

  static func available(console: Bool, locked: Bool, secure: Bool) -> Bool {
    console && !locked && !secure
  }
  static func ownsCopy(enabled: Bool, registered: String?, location: String, identifier: String?) -> Bool {
    enabled && registered == location && identifier == domain
  }
  enum Registration { case remove, wait, replace, register, keep }
  static func registration(wanted: Bool, approved: Bool, registered: Bool, changed: Bool) -> Registration {
    if !wanted { return registered || !approved ? .remove : .keep }
    if !approved { return .wait }
    if !registered { return .register }
    return changed ? .replace : .keep
  }
  static var availableHere: Bool {
    let session = CGSessionCopyCurrentDictionary() as? [String: Any]
    return available(console: session?["kCGSSessionOnConsoleKey"] as? Bool == true,
      locked: session?["CGSSessionScreenIsLocked"] as? Bool == true, secure: IsSecureEventInputEnabled())
  }
}

struct ShortcutPress {
  static func hides(showing: Bool, busy: Bool, editing: Bool) -> Bool {
    showing && (busy || editing)
  }
  private var down = Set<UInt32>()
  private var launching = false
  mutating func receive(_ id: UInt32, pressed: Bool) -> Bool {
    if !pressed { down.remove(id); return false }
    return down.insert(id).inserted && !launching
  }
  mutating func opening() { launching = true }
}

final class SummonShortcut {
  static let choices: [(String, [Int])] = [
    ("Option-Space", [optionKey]), ("Control-Space", [controlKey]),
    ("Option-Space or Control-Space", [optionKey, controlKey]),
    ("Off", [])]
  /// What was chosen before, as long as it can still be chosen: macOS keeps Control-Option-Space for keyboard languages.
  static func saved(_ name: String?) -> String { choices.first { $0.0 == name }?.0 ?? "Option-Space" }
  var name = "Option-Space"
  var action: () -> Void = {}
  var dictation = false, dictationBound = false
  var dictate: (Bool, Double) -> Void = { _, _ in }
  var press = ShortcutPress()
  private var keys: [EventHotKeyRef] = []
  private var handler: EventHandlerRef?
  var wanted: [Int] { Self.choices.first { $0.0 == name }?.1 ?? [] }
  static func reserved(_ flags: Int, in list: [[String: Any]]) -> Bool {
    list.contains {
      $0[kHISymbolicHotKeyEnabled] as? Bool == true && $0[kHISymbolicHotKeyCode] as? Int == kVK_Space &&
        $0[kHISymbolicHotKeyModifiers] as? Int == flags
    }
  }
  var warning: String {
    let other = name.hasPrefix("Option-Space") ? "Control-Space" : "Option-Space"
    return "\(name) is taken by macOS or another app. Try \(other)."
  }
  static let typing = "Shift-Option-Space", typingFlags = shiftKey | optionKey
  var failed: Bool { keys.count < wanted.count + (dictationBound ? 1 : 0) }

  func remove() {
    keys.forEach { UnregisterEventHotKey($0) }
    keys = []
    dictationBound = false
    press = ShortcutPress()
    if let handler { RemoveEventHandler(handler); self.handler = nil }
  }
  func register() {
    remove()
    guard dictation || !wanted.isEmpty else { return }
    var spec = [kEventHotKeyPressed, kEventHotKeyReleased].map { EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32($0)) }
    let target = GetApplicationEventTarget()
    guard InstallEventHandler(target, { _, event, context in
      var id = EventHotKeyID()
      guard let context, GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
        nil, MemoryLayout<EventHotKeyID>.size, nil, &id) == noErr, id.signature == 0x4F46414C
      else { return OSStatus(eventNotHandledErr) }
      let shortcut = Unmanaged<SummonShortcut>.fromOpaque(context).takeUnretainedValue()
      let down = GetEventKind(event) == UInt32(kEventHotKeyPressed)
      let fresh = shortcut.press.receive(id.id, pressed: down)
      if id.id == 100 {
        if !down || fresh { shortcut.dictate(down, GetEventTime(event)) }
      } else if fresh, ShortcutAgent.availableHere {
        shortcut.action()
      }
      return noErr
    }, 2, &spec, Unmanaged.passUnretained(self).toOpaque(), &handler) == noErr else { return }
    var list: Unmanaged<CFArray>?
    CopySymbolicHotKeys(&list)
    let reserved = list?.takeRetainedValue() as? [[String: Any]] ?? []
    for (i, flags) in wanted.enumerated() {
      if Self.reserved(flags, in: reserved) { continue }
      var key: EventHotKeyRef?
      let id = EventHotKeyID(signature:0x4F46414C,id:UInt32(i + 1))
      if RegisterEventHotKey(UInt32(kVK_Space),UInt32(flags),id,target,0,&key) == noErr, let key { keys.append(key) }
    }
    let flags = Self.typingFlags
    if dictation, !wanted.contains(flags), !Self.reserved(flags, in: reserved) {
      var key: EventHotKeyRef?
      let id = EventHotKeyID(signature:0x4F46414C,id:100)
      if RegisterEventHotKey(UInt32(kVK_Space),UInt32(flags),id,target,0,&key) == noErr, let key {
        keys.append(key)
        dictationBound = true
      }
    }
    if keys.isEmpty { remove() }
  }
}

enum ShortcutVoice {
  static let starting = "Starting microphone…"
  static func status(ready: Bool, trouble: String?, active: String) -> String {
    trouble ?? (ready ? active : starting)
  }
  static func reason(enabled: Bool, stopped: Bool, mic: Bool, speech: Bool, input: Bool, busy: Bool) -> String? {
    if !enabled || stopped { return "Microphone off" }
    if !mic { return "Microphone permission needed" }
    if !speech { return "Speech permission needed" }
    if !input { return "No microphone" }
    if busy { return "Microphone in use" }
    return nil
  }
}
