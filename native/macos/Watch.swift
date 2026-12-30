import AppKit
import ApplicationServices
import Carbon.HIToolbox

private struct WatchKeepOut {
  private static let browsers: Set<String> = [
    "safari", "chrome", "chromium", "edge", "firefox", "brave", "arc",
    "opera", "vivaldi", "zen", "orion", "waterfox", "librewolf",
  ]
  private var apps: [String] = []
  private var sites: [String] = []
  private var unreadable = false
  private var checked: CFAbsoluteTime = 0

  init() {
    reload()
  }

  mutating func refresh() {
    if CFAbsoluteTimeGetCurrent() - checked >= 1.0 {
      reload()
    }
  }

  private mutating func reload() {
    checked = CFAbsoluteTimeGetCurrent()
    let root = ProcessInfo.processInfo.environment["OPENFALL_HOME"]
      ?? NSHomeDirectory() + "/Library/Application Support/Openfall"
    let path = root + "/keep-out"
    apps = []
    sites = []
    unreadable = false
    guard FileManager.default.fileExists(atPath: path) else { return }
    guard let text = try? String(contentsOfFile: path, encoding: .utf8) else {
      unreadable = true
      return
    }
    for raw in text.split(whereSeparator: \.isNewline) {
      let line = raw.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !line.isEmpty else { continue }
      let lower = line.lowercased()
      let name = Self.stripExt(lower)
      if name.contains(".") || lower.contains("://") {
        var h = Self.host(lower)
        if h.hasPrefix("www.") { h = String(h.dropFirst(4)) }
        if !h.isEmpty { sites.append(h) }
      }
      if !name.contains("/") { apps.append(name) }
    }
  }

  var active: Bool { unreadable || !apps.isEmpty || !sites.isEmpty }
  var hasSites: Bool { unreadable || !sites.isEmpty }

  func blocksApp(_ app: String) -> Bool {
    guard active else { return false }
    let name = Self.stripExt(app.trimmingCharacters(in: .whitespacesAndNewlines).lowercased())
    return unreadable || name.isEmpty || apps.contains(name)
  }

  func blocksDocument(app: String, url: String?) -> Bool {
    guard hasSites else { return false }
    if unreadable { return true }
    if let raw = url, !raw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      if raw.hasPrefix("file:") && !Self.isBrowser(app) { return false }
      let h = Self.host(raw)
      return h.isEmpty || h.contains("%") || h.contains("\\")
        || sites.contains { h == $0 || h.hasSuffix("." + $0) }
    }
    return Self.isBrowser(app)
  }

  static func isBrowser(_ name: String) -> Bool {
    let lower = name.lowercased()
    if lower.contains("remote") { return false }
    return lower.split { !$0.isLetter && !$0.isNumber }.contains { browsers.contains(String($0)) }
  }

  private static func stripExt(_ s: String) -> String {
    if s.hasSuffix(".app") || s.hasSuffix(".exe") { return String(s.dropLast(4)) }
    return s
  }

  private static func host(_ url: String) -> String {
    let afterScheme: Substring
    if let range = url.range(of: "://") { afterScheme = url[range.upperBound...] }
    else { afterScheme = url[...] }
    let authority = afterScheme.split(whereSeparator: { $0 == "/" || $0 == "?" || $0 == "#" }).first ?? ""
    let hostPort = authority.split(separator: "@").last ?? ""
    let name = hostPort.split(separator: ":").first ?? ""
    var out = String(name).lowercased()
    while out.hasSuffix(".") { out.removeLast() }
    return out
  }
}

/// Observes semantic user actions on macOS between an explicit start and stop (at most 15 minutes).
/// Uses only existing Accessibility + global event monitor permissions; asks for no new permission.
/// Never captures pixels, video, key logs, password fields, secure input, private windows, or kept-out apps.
final class WatchRecorder {
  static let maxSeconds: TimeInterval = 15 * 60

  private var events: [[String: Any]] = []
  private var keepOut = WatchKeepOut()
  private var lastApp: String?
  private var lastURL: String?
  private var lastHidden: String?
  private var appObserver: NSObjectProtocol?
  private var eventMonitor: Any?
  private var limitTimer: Timer?
  private var lastFieldApp: String?
  private var lastFieldPid: pid_t?
  private var lastFieldRole: String?
  private var lastFieldLabel: String?
  private var lastFieldElement: AXUIElement?
  private let onAutoStop: () -> Void

  init(onAutoStop: @escaping () -> Void) {
    self.onAutoStop = onAutoStop
    startObservers()
  }

  deinit {
    stopObservers()
  }

  private func startObservers() {
    appObserver = NSWorkspace.shared.notificationCenter.addObserver(
      forName: NSWorkspace.didActivateApplicationNotification,
      object: nil,
      queue: .main
    ) { [weak self] note in
      guard let self,
            let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
            app != .current,
            let name = app.localizedName
      else { return }
      self.flushField()
      self.recordSwitch(app: name, pid: app.processIdentifier)
    }

    eventMonitor = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .keyDown]) { [weak self] ev in
      guard let self else { return }
      switch ev.type {
      case .leftMouseDown:
        self.flushField()
        self.handleClick()
      case .keyDown:
        self.handleKey(ev)
      default:
        break
      }
    }

    limitTimer = Timer.scheduledTimer(withTimeInterval: Self.maxSeconds, repeats: false) { [weak self] _ in
      self?.stopObservers()
      self?.onAutoStop()
    }
  }

  func stop() -> [[String: Any]] {
    flushField()
    stopObservers()
    return events
  }

  private func stopObservers() {
    limitTimer?.invalidate()
    limitTimer = nil
    if let appObserver {
      NSWorkspace.shared.notificationCenter.removeObserver(appObserver)
      self.appObserver = nil
    }
    if let eventMonitor {
      NSEvent.removeMonitor(eventMonitor)
      self.eventMonitor = nil
    }
  }

  private func frontApp() -> (String, pid_t)? {
    guard let app = NSWorkspace.shared.frontmostApplication, app != .current, let name = app.localizedName else {
      return nil
    }
    return (name, app.processIdentifier)
  }

  private func markHidden(_ reason: String) {
    if lastHidden != reason {
      events.append(["kind": "ask_me_here", "app": "", "reason": reason])
      lastHidden = reason
      lastApp = nil
      lastURL = nil
    }
  }

  private func notePlace(app: String, pid: pid_t) -> (axApp: AXUIElement, windowKind: String)? {
    keepOut.refresh()
    if keepOut.blocksApp(app) {
      markHidden("kept-out app")
      return nil
    }
    let axApp = AXUIElementCreateApplication(pid)
    let title = axString(axApp, kAXFocusedWindowAttribute as String, kAXTitleAttribute as String) ?? ""
    if Self.looksPrivate(app) || Self.looksPrivate(title) {
      markHidden("private window")
      return nil
    }
    let url = axDocumentURL(axApp)
    if keepOut.blocksDocument(app: app, url: url) {
      markHidden("kept-out site")
      return nil
    }
    lastHidden = nil
    let windowKind = (url != nil || WatchKeepOut.isBrowser(app)) ? "browser" : "normal"
    if app != lastApp || url != lastURL {
      lastApp = app
      lastURL = url
      var ev: [String: Any] = [
        "kind": "switch_app",
        "app": app,
        "window_kind": windowKind,
        "private_window": false,
      ]
      if let url { ev["url"] = url }
      events.append(ev)
    }
    return (axApp, windowKind)
  }

  private func recordSwitch(app: String, pid: pid_t) {
    _ = notePlace(app: app, pid: pid)
  }

  private func handleClick() {
    guard let (app, pid) = frontApp() else { return }
    if IsSecureEventInputEnabled() {
      events.append(["kind": "ask_me_here", "app": app, "reason": "secure input"])
      return
    }
    guard let (axApp, windowKind) = notePlace(app: app, pid: pid) else { return }
    let loc = NSEvent.mouseLocation
    guard let primary = NSScreen.screens.first else { return }
    let pt = CGPoint(x: loc.x, y: primary.frame.height - loc.y)
    var rawEl: AXUIElement?
    guard AXUIElementCopyElementAtPosition(axApp, Float(pt.x), Float(pt.y), &rawEl) == .success, let el = rawEl else {
      return
    }
    let role = Self.simpleRole(axAttrString(el, kAXRoleAttribute as String) ?? "")
    let subrole = axAttrString(el, kAXSubroleAttribute as String) ?? ""
    let label = axAttrString(el, kAXTitleAttribute as String)
      ?? axAttrString(el, kAXDescriptionAttribute as String)
      ?? axAttrString(el, kAXPlaceholderValueAttribute as String)
      ?? ""
    let isSecure = role.contains("secure") || subrole == "AXSecureTextField"

    if isSecure {
      events.append(["kind": "ask_me_here", "app": app, "reason": "password field"])
      return
    }
    if role == "textfield" || role == "textarea" || role == "combobox" {
      // Remember the ordinary field so we capture its resulting text when focus leaves (no key log).
      lastFieldApp = app
      lastFieldPid = pid
      lastFieldRole = role
      lastFieldLabel = label
      lastFieldElement = el
      return
    }
    guard !label.isEmpty else { return }
    events.append([
      "kind": "click",
      "app": app,
      "window_kind": windowKind,
      "control": [
        "role": role,
        "label": label,
        "place": ["toolbar": false],
        "secure": false,
      ],
      "private_window": false,
    ])
  }

  private func handleKey(_ ev: NSEvent) {
    // Never log plain typing keys. Only record explicit modifier shortcuts (Cmd/Ctrl/Opt).
    let mods = ev.modifierFlags.intersection([.command, .control, .option, .shift])
    guard mods.contains(.command) || mods.contains(.control) || mods.contains(.option) else { return }
    guard let (app, pid) = frontApp() else { return }
    if IsSecureEventInputEnabled() {
      events.append(["kind": "ask_me_here", "app": app, "reason": "secure input"])
      return
    }
    guard notePlace(app: app, pid: pid) != nil else { return }
    guard let chars = ev.charactersIgnoringModifiers?.lowercased(), !chars.isEmpty else { return }
    var parts: [String] = []
    if mods.contains(.command) { parts.append("cmd") }
    if mods.contains(.control) { parts.append("ctrl") }
    if mods.contains(.option) { parts.append("alt") }
    if mods.contains(.shift) { parts.append("shift") }
    parts.append(chars)
    events.append([
      "kind": "shortcut",
      "app": app,
      "keys": parts.joined(separator: "+"),
      "private_window": false,
    ])
  }

  private func flushField() {
    guard let app = lastFieldApp, let role = lastFieldRole, let label = lastFieldLabel, let el = lastFieldElement else {
      return
    }
    let pid = lastFieldPid
    defer {
      lastFieldApp = nil; lastFieldPid = nil; lastFieldRole = nil; lastFieldLabel = nil; lastFieldElement = nil
    }
    keepOut.refresh()
    if keepOut.blocksApp(app) {
      markHidden("kept-out app")
      return
    }
    if let pid {
      let axApp = AXUIElementCreateApplication(pid)
      let url = axDocumentURL(axApp)
      if keepOut.blocksDocument(app: app, url: url) {
        markHidden("kept-out site")
        return
      }
    }
    if IsSecureEventInputEnabled() {
      events.append(["kind": "ask_me_here", "app": app, "reason": "secure input"])
      return
    }
    let subrole = axAttrString(el, kAXSubroleAttribute as String) ?? ""
    if subrole == "AXSecureTextField" {
      events.append(["kind": "ask_me_here", "app": app, "reason": "password field"])
      return
    }
    guard let value = axAttrString(el, kAXValueAttribute as String), !value.isEmpty else { return }
    events.append([
      "kind": "field_text",
      "app": app,
      "window_kind": WatchKeepOut.isBrowser(app) ? "browser" : "normal",
      "control": [
        "role": role,
        "label": label,
        "place": ["toolbar": false],
        "secure": false,
      ],
      "text": value,
      "private_window": false,
      "secure_input": false,
    ])
  }

  private func axAttrString(_ el: AXUIElement, _ attr: String) -> String? {
    var val: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, attr as CFString, &val) == .success else { return nil }
    return val as? String
  }

  private func axString(_ app: AXUIElement, _ childAttr: String, _ leafAttr: String) -> String? {
    var child: CFTypeRef?
    guard AXUIElementCopyAttributeValue(app, childAttr as CFString, &child) == .success, let c = child else { return nil }
    return axAttrString(c as! AXUIElement, leafAttr)
  }

  private func axDocumentURL(_ app: AXUIElement) -> String? {
    axString(app, kAXFocusedWindowAttribute as String, kAXDocumentAttribute as String)
  }

  private static func simpleRole(_ axRole: String) -> String {
    let r = axRole.replacingOccurrences(of: "AX", with: "").lowercased()
    return r.isEmpty ? "control" : r
  }

  private static func looksPrivate(_ text: String) -> Bool {
    let low = text.lowercased()
    return low.contains("incognito") || low.contains("inprivate") || low.contains("private browsing") || low.contains("private window")
  }
}

extension Composer {
  var learnByWatching: Bool { setupDefaults.bool(forKey: "openfall.learnByWatching") }

  @objc func toggleLearnByWatching() {
    if learnByWatching {
      watchRecorder?.stop()
      watchRecorder = nil
      island.watching = automatic && signals != nil
      setupDefaults.set(false, forKey: "openfall.learnByWatching")
      show("Learn by watching is off.")
    } else {
      setupDefaults.set(true, forKey: "openfall.learnByWatching")
      show("Learn by watching is on. Say “watch me” to record a routine.")
    }
    dropWarm()
    refreshMenuState()
  }

  @objc func startWatching() {
    guard learnByWatching else { show("Turn on Learn by watching in the menu first."); return }
    guard watchRecorder == nil else { show("Already watching."); return }
    island.watching = true
    watchRecorder = WatchRecorder { [weak self] in
      self?.finishWatching(autoStopped: true)
    }
    show("● Watching… Do the task, then say “finish recording”.")
  }

  @objc func stopWatching() {
    finishWatching(autoStopped: false)
  }

  func finishWatching(autoStopped: Bool) {
    guard let recorder = watchRecorder else { return }
    watchRecorder = nil
    island.watching = automatic && signals != nil
    let raw = recorder.stop()
    guard !raw.isEmpty,
          let data = try? JSONSerialization.data(withJSONObject: raw),
          let json = String(data: data, encoding: .utf8)
    else {
      show(autoStopped ? "Stopped watching after 15 minutes (no steps recorded)." : "Stopped watching (no steps recorded).")
      return
    }
    let preview = engine(["watch", "finish", "My Routine"], input: json)
    let alert = NSAlert()
    alert.messageText = autoStopped ? "Stopped watching (15-minute limit)" : "Save learned routine?"
    alert.informativeText = preview
    let nameField = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
    nameField.placeholderString = "Routine name (e.g. Weekly report)"
    alert.accessoryView = nameField
    alert.addButton(withTitle: "Save")
    alert.addButton(withTitle: "Discard")
    if alert.runModal() == .alertFirstButtonReturn {
      let name = nameField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      let chosen = name.isEmpty ? "My Routine" : name
      let saved = engine(["watch", "finish", chosen, "--save"], input: json)
      refreshMenuState()
      show(saved.isEmpty ? "Saved routine “\(chosen)”." : "Saved routine “\(chosen)”.")
    } else {
      show("Discarded.")
    }
  }

  func routinesList() -> [[String: Any]] {
    guard learnByWatching else { return [] }
    let out = engine(["watch", "list"])
    guard let data = out.data(using: .utf8),
          let list = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]]
    else { return [] }
    return list
  }

  func routinesMenu(_ cached: [[String: Any]]? = nil) -> NSMenu {
    let m = NSMenu()
    m.autoenablesItems = false
    if watchRecorder != nil {
      add(m, "● Stop watching", #selector(stopWatching))
    } else {
      add(m, "Start watching", #selector(startWatching))
    }
    let list = cached ?? routinesList()
    if !list.isEmpty {
      m.addItem(.separator())
      for item in list {
        guard let name = item["name"] as? String else { continue }
        let sub = NSMenu()
        sub.autoenablesItems = false
        add(sub, "Run", #selector(runRoutineFromMenu(_:)), name)
        add(sub, "Rename…", #selector(renameRoutineFromMenu(_:)), name)
        add(sub, "Delete", #selector(deleteRoutineFromMenu(_:)), name)
        let row = NSMenuItem(title: name, action: nil, keyEquivalent: "")
        row.submenu = sub
        m.addItem(row)
      }
    }
    return m
  }

  @objc func runRoutineFromMenu(_ item: NSMenuItem) {
    guard let name = item.representedObject as? String else { return }
    startTask(Work(), "run routine " + name, false)
  }

  @objc func renameRoutineFromMenu(_ item: NSMenuItem) {
    guard let oldName = item.representedObject as? String else { return }
    let alert = NSAlert()
    alert.messageText = "Rename routine “\(oldName)”"
    let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
    field.stringValue = oldName
    alert.accessoryView = field
    alert.addButton(withTitle: "Rename")
    alert.addButton(withTitle: "Cancel")
    if alert.runModal() == .alertFirstButtonReturn {
      let newName = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
      if !newName.isEmpty {
        show(engine(["watch", "rename", oldName, newName]))
        refreshMenuState()
      }
    }
  }

  @objc func deleteRoutineFromMenu(_ item: NSMenuItem) {
    guard let name = item.representedObject as? String else { return }
    show(engine(["watch", "delete", name]))
    refreshMenuState()
  }
}
