import Carbon

// No application, service, preferences, microphone or key registration.
@main enum ShortcutCheck {
  static func main() {
    var count = 0
    func check(_ value: Bool) { precondition(value); count += 1 }
    var keys = ShortcutPress()
    check(keys.receive(1, pressed: true))
    check(!keys.receive(1, pressed: true))
    check(!keys.receive(1, pressed: false))
    check(keys.receive(1, pressed: true))
    keys.opening()
    for id in [1, 2, 1, 2] {
      check(!keys.receive(UInt32(id), pressed: false))
      check(!keys.receive(UInt32(id), pressed: true))
    }
    keys = ShortcutPress()
    check(!keys.receive(1, pressed: false))
    check(keys.receive(1, pressed: true))

    check(ShortcutPress.hides(showing: true, busy: true, editing: false))
    check(ShortcutPress.hides(showing: true, busy: false, editing: true))
    check(!ShortcutPress.hides(showing: false, busy: true, editing: false))
    check(!ShortcutPress.hides(showing: true, busy: false, editing: false))

    typealias Agent = ShortcutAgent
    check(Agent.available(console: true, locked: false, secure: false))
    check(!Agent.available(console: false, locked: false, secure: false))
    check(!Agent.available(console: true, locked: true, secure: false))
    check(!Agent.available(console: true, locked: false, secure: true))
    check(Agent.ownsCopy(enabled: true, registered: "/A", location: "/A", identifier: Agent.domain))
    check(!Agent.ownsCopy(enabled: true, registered: "/A", location: "/B", identifier: Agent.domain))
    check(!Agent.ownsCopy(enabled: true, registered: "/A", location: "/A", identifier: nil))
    check(!Agent.ownsCopy(enabled: false, registered: "/A", location: "/A", identifier: Agent.domain))
    check(Agent.registration(wanted: true, approved: true, registered: false, changed: true) == .register)
    check(Agent.registration(wanted: true, approved: true, registered: true, changed: true) == .replace)
    check(Agent.registration(wanted: true, approved: true, registered: true, changed: false) == .keep)
    check(Agent.registration(wanted: true, approved: false, registered: false, changed: true) == .wait)
    check(Agent.registration(wanted: false, approved: false, registered: false, changed: false) == .remove)
    check(Agent.registration(wanted: false, approved: true, registered: true, changed: false) == .remove)

    let input: [[String: Any]] = [[kHISymbolicHotKeyEnabled: true, kHISymbolicHotKeyCode: kVK_Space, kHISymbolicHotKeyModifiers: controlKey]]
    check(SummonShortcut.reserved(controlKey, in: input))
    check(!SummonShortcut.reserved(optionKey, in: input))
    let shortcut = SummonShortcut()
    check(shortcut.failed && shortcut.warning.contains("Control-Space"))
    shortcut.name = "Control-Space"
    check(shortcut.warning.contains("Option-Space"))
    check(SummonShortcut.saved("Control-Option-Space") == "Option-Space" && SummonShortcut.saved("Off") == "Off" && SummonShortcut.saved(nil) == "Option-Space")
    for (name, flags) in SummonShortcut.choices {
      shortcut.name = name
      check(shortcut.wanted == flags)
    }
    shortcut.name = "Off"
    check(!shortcut.failed)

    func reason(_ enabled: Bool = true, stopped: Bool = false, mic: Bool = true, speech: Bool = true,
                input: Bool = true, busy: Bool = false) -> String? {
      ShortcutVoice.reason(enabled: enabled, stopped: stopped, mic: mic, speech: speech, input: input, busy: busy)
    }
    check(ShortcutVoice.status(ready: false, trouble: nil, active: "ready") == "Starting microphone…")
    check(ShortcutVoice.status(ready: true, trouble: nil, active: "ready") == "ready")
    check(ShortcutVoice.status(ready: true, trouble: "wait", active: "ready") == "wait")
    check(reason() == nil)
    check(reason(false) == "Microphone off")
    check(reason(stopped: true) == "Microphone off")
    check(reason(mic: false) == "Microphone permission needed")
    check(reason(speech: false) == "Speech permission needed")
    check(reason(input: false) == "No microphone")
    check(reason(busy: true) == "Microphone in use")
    print("\(count) shortcut checks passed")
  }
}
