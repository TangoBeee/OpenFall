import AVFoundation
import AppKit
import Network
import Carbon
import ScreenCaptureKit
import ServiceManagement
import Speech

extension Composer: NSApplicationDelegate, NSMenuDelegate, SCContentSharingPickerObserver {
  func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool
  {
    let from = NSAppleEventManager.shared().currentAppleEvent?.attributeDescriptor(forKeyword: AEKeyword(keySenderPIDAttr))?.int32Value
    if accessPanel == nil, Self.hides(sender: from, dock: Self.dock(), showing: panel.isVisible) {
      hide()
    } else {
      let was = away
      comeBack()
      accessPanel?.orderFrontRegardless()
      if !settingUp, dragHelp == nil { unhide(from: was ? sky : nil) }
    }
    giveBack()
    return false
  }
  static var dock = { NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.dock").first?.processIdentifier }
  /// A click in the Dock puts away what is there. Opening Openfall in any other way always shows it.
  static func hides(sender: pid_t?, dock: pid_t?, showing: Bool) -> Bool { showing && sender != nil && sender == dock }
  /// Such a click makes Openfall the active app, but it has nothing to type into: the person goes
  /// on in the app they were in.
  func giveBack() {
    DispatchQueue.main.async { [self] in
      guard NSApp.isActive, accessPanel == nil, let before, !before.isTerminated else { return }
      NSApp.yieldActivation(to: before)
      before.activate(from: .current)
    }
  }
  #if !CHECK_UI
  func applicationDidFinishLaunching(_ notification: Notification) {
    defer {
      readyForShortcut = true
      DispatchQueue.main.async { [weak self] in self?.configureAgent(); self?.linkedReady() }
    }
    NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(linkedWake), name: NSWorkspace.didWakeNotification, object: nil)
    // Started by the Mac at login: be ready for the shortcut, show nothing.
    let event = NSAppleEventManager.shared().currentAppleEvent
    let login = event?.paramDescriptor(forKeyword: keyAEPropData)?.enumCodeValue == keyAELaunchedAsLogInItem
    let summoned = CommandLine.arguments.contains(ShortcutAgent.flag)
    if let i = CommandLine.arguments.firstIndex(of: ShortcutAgent.dictate) {
      away = true
      setupOnReturn = unfinishedSetup
      let args = CommandLine.arguments.dropFirst(i + 1)
      if args.count == 2, let pid = Int32(args.first!), let time = Double(args.last!),
         NSWorkspace.shared.frontmostApplication?.processIdentifier == pid {
        typingKey(true, at: time, launching: true)
      }
      return
    }
    if login || summoned {
      away = true
      setupOnReturn = unfinishedSetup
    }
    if login {
      NSApp.setActivationPolicy(.accessory)
      return
    }
    if summoned {
      guard ShortcutAgent.availableHere else {
        NSApp.setActivationPolicy(.accessory)
        if !unfinishedSetup { loadAgents() }
        return
      }
      summon()
      if !unfinishedSetup {
        loadAgents()
        checkUpdate()
      }
    } else {
      restoreSetup()
      startPointer()
      listenAgain()
    }
    warnShortcut()
  }
  #endif
  func applicationDidChangeScreenParameters(_ notification: Notification) {
    layout()
    notice.settle()
    bubble.settle()
  }
  func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    guard screenRecording != nil else { return .terminateNow }
    quittingWithRecording = true
    stopScreenRecording()
    return .terminateLater
  }
  func applicationWillTerminate(_ notification: Notification) {
    stopScreenRecording()
    linkedNetwork?.cancel()
    try? (linkedListener?.standardInput as? Pipe)?.fileHandleForWriting.close()
    CursorOverlay.shared.shutdown()
    for job in running { if let p = job.run { Launches.shared.stop(p) } }
    if let checking { Launches.shared.stop(checking.process) }
    shortcut.remove()
    stopLive()
    dropWarm()
    Launches.shared.drain()
    endSpeech()
    try? pipe?.fileHandleForWriting.close()
    run = nil
    releaseApps()
    SCContentSharingPicker.shared.remove(self)
    SCContentSharingPicker.shared.isActive = false
  }
  func installMenu() {
    #if CHECK_UI
    checkMenu.delegate = self
    loadAgents()
    #else
    let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    statusItem = item
    let menu = NSMenu()
    menu.delegate = self
    item.menu = menu
    shortcut.name = setupDefaults.string(forKey: "openfall.shortcut") ?? "Option-Space"
    shortcut.dictation = !setupDefaults.bool(forKey: ShortcutAgent.dictationOff)
    shortcut.dictate = { [weak self] in self?.typingKey($0, at: $1) }
    shortcut.action = { [weak self] in
      guard let self, self.readyForShortcut else { return }
      self.summon()
    }
    DistributedNotificationCenter.default().addObserver(self, selector: #selector(takeKeys),
      name: ShortcutAgent.released, object: String(getpid()), suspensionBehavior: .deliverImmediately)
    shortcut.register()
    claimKeys()
    refreshSymbol()
    if !CommandLine.arguments.contains(ShortcutAgent.dictate) && (!CommandLine.arguments.contains(ShortcutAgent.flag) || unfinishedSetup) {
      checkUpdate()
      loadAgents()
      refreshMenuState()
    }
    SCContentSharingPicker.shared.add(self)
    #endif
  }
  func refreshSymbol() {
    guard let button = statusItem?.button else { return }
    let symbol =
      selection == nil ? "circle.bottomhalf.filled" : "rectangle.inset.filled.and.person.filled"
    var image = NSImage(systemSymbolName: symbol, accessibilityDescription: "Openfall")
    if selection == nil, let mark = Mark.face?.copy() as? NSImage {
      mark.isTemplate = true
      mark.size = NSSize(width: 18, height: 18)
      image = mark
    }
    button.image = image
    button.toolTip = selection == nil ? "Openfall" : "Openfall · One image selected"
    button.setAccessibilityLabel("Openfall")
  }
  func record(_ outcome: String) {
    let elapsed = ProcessInfo.processInfo.systemUptime - started
    receipts.insert(String(format: "%@  ·  %.1f s", outcome, elapsed), at: 0)
    receipts = Array(receipts.prefix(5))
  }
  @discardableResult func add(
    _ menu: NSMenu, _ name: String, _ selector: Selector? = nil, _ value: String? = nil
  ) -> NSMenuItem {
    let item = NSMenuItem(title: name, action: selector, keyEquivalent: "")
    item.target = self
    item.representedObject = value
    menu.addItem(item)
    return item
  }
  var commandPath: String {
    let home = NSHomeDirectory()
    let node = home + "/.nvm/versions/node"
    let versions = (try? FileManager.default.contentsOfDirectory(atPath: node)) ?? []
    var paths = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin", home + "/.local/bin"]
    paths += (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":").map(String.init)
    paths += [".volta/bin", ".bun/bin", ".npm-global/bin", ".cargo/bin", "bin"].map { home + "/" + $0 }
    paths += versions.sorted(by: >).map { node + "/" + $0 + "/bin" }
    return paths.filter { $0.hasPrefix("/") && !$0.contains(":") }.joined(separator: ":")
  }
  /// Ask the engine something that needs no agent.
  @discardableResult func engine(_ arguments: [String], input: String? = nil) -> String {
    guard let path = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return "" }
    let p = Process(), pipe = Pipe()
    p.executableURL = path
    p.arguments = arguments
    p.standardOutput = pipe
    let feed = Pipe()
    if input != nil {
      p.standardInput = feed
      // An engine that ends without reading it must not end the bar.
      _ = fcntl(feed.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    }
    guard (try? p.run()) != nil else { return "" }
    if let input { try? feed.fileHandleForWriting.write(contentsOf: Data(input.utf8)); try? feed.fileHandleForWriting.close() }
    return String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
  }
  private static func linkedProcess(_ operation: String) -> Process? {
    guard let executable = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return nil }
    let p = Process()
    p.executableURL = executable
    p.arguments = ["link", operation]
    p.standardError = FileHandle.nullDevice
    return p
  }

  @objc private func linkedWake(_ notification: Notification) { linkedReady() }

  func linkedReady() {
    let env = ProcessInfo.processInfo.environment
    let root = env["OPENFALL_HOME"] ?? NSHomeDirectory() + "/Library/Application Support/Openfall"
    guard FileManager.default.fileExists(atPath: root + "/linked.db"), !pairing else { return }
    if linkedNetwork == nil {
      let network = NWPathMonitor()
      network.pathUpdateHandler = { path in
        if path.status == .satisfied { DispatchQueue.main.async { [weak self] in self?.linkedReady() } }
      }
      linkedNetwork = network
      network.start(queue: DispatchQueue.global(qos: .utility))
    }
    let start = linkedListener == nil ? Self.linkedProcess("host") : nil
    if let start {
      let input = Pipe()
      _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
      start.standardInput = input
      start.standardOutput = Pipe()
      linkedListener = start
      start.terminationHandler = { [weak self] stopped in
        DispatchQueue.main.async { if self?.linkedListener === stopped { self?.stopPhone(); self?.linkedListener = nil } }
      }
    }
    let sync = Self.linkedProcess("sync")
    DispatchQueue.global(qos: .utility).async {
      if let start, (try? start.run()) == nil {
        DispatchQueue.main.async { [weak self] in if self?.linkedListener === start { self?.linkedListener = nil } }
      }
      sync?.standardOutput = FileHandle.nullDevice
      try? sync?.run()
      if let start, start.isRunning, let output = start.standardOutput as? Pipe {
        var pending = Data()
        while true {
          let chunk = output.fileHandleForReading.availableData
          if chunk.isEmpty { break }
          pending.append(chunk)
          while let end = pending.firstIndex(of: 10) {
            let line = Data(pending[..<end])
            pending.removeSubrange(...end)
            DispatchQueue.main.async { [weak self] in
              if self?.linkedListener === start { self?.phoneEvent(line) }
            }
          }
        }
      }
    }
  }

  @objc func linkedDevices() {
    guard !pairing, let process = Self.linkedProcess("devices-ui") else { return }
    let out = Pipe()
    process.standardOutput = out
    DispatchQueue.global(qos: .utility).async {
      try? process.run()
      try? out.fileHandleForWriting.close()
      let bytes = out.fileHandleForReading.readDataToEndOfFile()
      DispatchQueue.main.async { [weak self] in
        guard let self else { return }
        guard let info = (try? JSONSerialization.jsonObject(with: bytes)) as? [String: Any] else {
          self.show("Linked memory is unavailable.")
          return
        }
        self.linkedMenu(info)
      }
    }
  }

  private func linkedMenu(_ data: [String: Any]) {
    let alert = NSAlert()
    alert.messageText = "Linked devices"
    let linked = data["linked"] as? Bool == true
    let admin = data["admin"] as? Bool == true
    let peers = data["peers"] as? [[String: String]] ?? []
    alert.informativeText = linked
      ? (peers.map { $0["name"] ?? "" }.joined(separator: ", ") + (admin ? "" : "\nAdd or remove devices on the computer that started the link."))
      : "Pair once and choose what to remember on all your devices."
    let share = NSButton(checkboxWithTitle: "Usually share what I ask Openfall to remember", target: nil, action: nil)
    if !linked { alert.accessoryView = share }
    alert.addButton(withTitle: "Done")
    if !linked || admin { alert.addButton(withTitle: "Link a device") }
    if !linked {
      alert.addButton(withTitle: "Join a computer…")
      alert.addButton(withTitle: "Use my own relay…")
    }
    if admin {
      for peer in peers { alert.addButton(withTitle: "Remove " + (peer["name"] ?? "device")) }
    }
    if admin {
      for peer in peers {
        let action = peer["tasks"] == "true" ? "Stop tasks from " : "Allow tasks from "
        alert.addButton(withTitle: action + (peer["name"] ?? "device"))
      }
    }
    let index = alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    let taskIndex = index - 2 - peers.count
    if admin, peers.indices.contains(taskIndex), let id = peers[taskIndex]["id"] {
      linkRun(peers[taskIndex]["tasks"] == "true" ? "deny-ui" : "allow-ui", Data(id.utf8))
      return
    }
    if index == 1 && (!linked || admin) {
      let setup = linked ? Data("{}".utf8) : ((try? JSONSerialization.data(withJSONObject: ["share": share.state == .on])) ?? Data("{}".utf8))
      linkRun("pair-ui", setup)
      return
    }
    if index == 2 && !linked { linkJoin(share: share.state == .on); return }
    if index == 3 && !linked { linkRelay(share: share.state == .on); return }
    if admin, peers.indices.contains(index - 2), let id = peers[index - 2]["id"] {
      linkRun("remove-ui", Data(id.utf8))
    }
  }

  private func linkJoin(share: Bool) {
    let form = NSAlert()
    form.messageText = "Join a computer"
    form.informativeText = "Paste the invitation from the computer."
    let room = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
    room.placeholderString = "Invitation from the computer"
    form.accessoryView = room
    form.addButton(withTitle: "Join")
    form.addButton(withTitle: "Cancel")
    guard form.runModal() == .alertFirstButtonReturn,
          let data = try? JSONSerialization.data(withJSONObject: ["room": room.stringValue.trimmingCharacters(in: .whitespacesAndNewlines), "share": share]) else { return }
    linkRun("join-ui", data)
  }

  private func linkRelay(share: Bool) {
    let form = NSAlert()
    form.messageText = "Use my own relay"
    form.informativeText = "Enter your wss:// relay address and access key."
    let address = NSTextField(), access = NSSecureTextField()
    address.placeholderString = "Relay address (wss://)"
    access.placeholderString = "Relay access key"
    let stack = NSStackView(views: [address, access])
    stack.orientation = .vertical
    stack.alignment = .leading
    stack.frame = NSRect(x: 0, y: 0, width: 320, height: 54)
    for field in [address, access] { field.widthAnchor.constraint(equalToConstant: 320).isActive = true }
    form.accessoryView = stack
    form.addButton(withTitle: "Continue")
    form.addButton(withTitle: "Cancel")
    guard form.runModal() == .alertFirstButtonReturn,
          let data = try? JSONSerialization.data(withJSONObject: [
            "address": address.stringValue.trimmingCharacters(in: .whitespacesAndNewlines),
            "access": access.stringValue.trimmingCharacters(in: .whitespacesAndNewlines),
            "share": share
          ]) else { return }
    linkRun("pair-ui", data)
  }

  private func linkRun(_ operation: String, _ data: Data) {
    guard !pairing, let process = Self.linkedProcess(operation) else { return }
    pairing = true
    stopPhone()
    let restart = linkedListener
    linkedListener = nil
    let out = Pipe(), input = Pipe()
    process.standardInput = input
    process.standardOutput = out
    _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    DispatchQueue.global(qos: .utility).async {
      if let restart {
        try? (restart.standardInput as? Pipe)?.fileHandleForWriting.close()
        if restart.isRunning { restart.waitUntilExit() }
      }
      defer {
        DispatchQueue.main.async { [weak self] in self?.pairing = false; self?.linkedReady() }
      }
      guard (try? process.run()) != nil else { return }
      try? input.fileHandleForWriting.write(contentsOf: data + Data([10]))
      var pending = Data()
      while true {
        let chunk = out.fileHandleForReading.availableData
        if chunk.isEmpty { break }
        pending.append(chunk)
        while let end = pending.firstIndex(of: 10) {
          let line = Data(pending[..<end])
          pending.removeSubrange(...end)
          DispatchQueue.main.async { [weak self] in self?.linkEvent(line, process, input) }
        }
      }
    }
  }

  private func linkEvent(_ line: Data, _ process: Process, _ input: Pipe) {
    guard let event = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any] else {
      show(String(decoding: line, as: UTF8.self))
      return
    }
    let details = event["data"] as? [String: String] ?? [:]
    let alert = NSAlert()
    switch event["event"] as? String {
    case "taken":
      alert.messageText = "Linked devices"
      alert.informativeText = event["data"] as? String ?? "Start over with this device?"
      alert.addButton(withTitle: "Start over")
      alert.addButton(withTitle: "Cancel")
      let response = alert.runModal() == .alertFirstButtonReturn ? "yes\n" : "no\n"
      try? input.fileHandleForWriting.write(contentsOf: Data(response.utf8))
    case "invite":
      alert.messageText = "Link a device"
      alert.informativeText = "Scan with your camera or paste this invitation in Join a computer within 90 seconds. Then choose Continue."
      let field = NSTextField(string: details["invitation"] ?? "")
      field.isEditable = false
      field.isSelectable = true
      field.maximumNumberOfLines = 3
      field.frame = NSRect(x: 0, y: 0, width: 420, height: 56)
      let rows = (details["qr"] ?? "").split(separator: "\n")
      if !rows.isEmpty {
        let size = CGFloat((rows.count + 8) * 5)
        let image = NSImage(size: NSSize(width: size, height: size), flipped: false) { rect in
          NSColor.white.setFill()
          rect.fill()
          NSColor.black.setFill()
          for (y, row) in rows.reversed().enumerated() {
            for (x, bit) in row.enumerated() where bit == "1" {
              NSRect(x: CGFloat(x + 4) * 5, y: CGFloat(y + 4) * 5, width: 5, height: 5).fill()
            }
          }
          return true
        }
        let stack = NSStackView(views: [NSImageView(image: image), field])
        stack.orientation = .vertical
        stack.frame = NSRect(x: 0, y: 0, width: 420, height: size + 56)
        alert.accessoryView = stack
      } else {
        alert.accessoryView = field
      }
      alert.addButton(withTitle: "Continue")
      alert.addButton(withTitle: "Cancel")
      if alert.runModal() != .alertFirstButtonReturn, process.isRunning { process.terminate() }
    case "confirm":
      alert.messageText = "Pair with " + (details["name"] ?? "this device") + "?"
      alert.informativeText = "Both devices must show " + (details["code"] ?? "") + "."
      let home = details["home"] == "yes"
      if home { alert.addButton(withTitle: "Pair and allow tasks") }
      alert.addButton(withTitle: home ? "Share memory only" : "Pair")
      alert.addButton(withTitle: "Cancel")
      let choice = alert.runModal()
      let response = choice == .alertFirstButtonReturn ? (home ? "tasks\n" : "yes\n")
        : (home && choice == .alertSecondButtonReturn ? "yes\n" : "no\n")
      try? input.fileHandleForWriting.write(contentsOf: Data(response.utf8))
    default: show(event["data"] as? String ?? "Linked memory is unavailable.")
    }
  }

  func refreshMenuState() {
    if menuRefreshing {
      menuAgain = true
      return
    }
    menuRefreshing = true
    menuAgain = false
    DispatchQueue.global(qos: .utility).async { [weak self] in
      guard let self else { return }
      let raw = self.engine(["--menu-state"])
      let parsed = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any]
      DispatchQueue.main.async { [weak self] in
        guard let self else { return }
        self.menuRefreshing = false
        if self.menuAgain {
          self.menuAgain = false
          self.refreshMenuState()
          return
        }
        if let parsed {
          self.menuState = parsed
          let raw = self.clockEnabled ? ((parsed[self.automatic ? "later_all" : "later_timers"] as? [[String: Any]]) ?? []) : []
          self.laterRows = raw.compactMap(Due.init)
          let m = parsed["mode"] as? String ?? "run"
          let next = (m == "preview" || m == "guide") ? m : ""
          if next != self.runMode {
            self.runMode = next
            self.layout()
          }
        }
      }
    }
  }
  private func loadMenuStateSync() -> [String: Any] {
    let raw = engine(["--menu-state"])
    let parsed = (try? JSONSerialization.jsonObject(with: Data(raw.utf8))) as? [String: Any] ?? [:]
    menuState = parsed
    let m = parsed["mode"] as? String ?? "run"
    let next = (m == "preview" || m == "guide") ? m : ""
    if next != runMode {
      runMode = next
      layout()
    }
    return parsed
  }
  func menuDidClose(_ menu: NSMenu) {
    refreshMenuState()
  }
  private static func formatWorkflowRun(_ name: String, _ pairs: [(String, String)]) -> String {
    guard !pairs.isEmpty else { return "run workflow \(name)" }
    let parts: [String] = pairs.map { k, v in
      let needsQuote = v.isEmpty
        || v.trimmingCharacters(in: .whitespacesAndNewlines) != v
        || v.contains(where: { ";=\"\\\n\r".contains($0) })
      if needsQuote,
         let data = try? JSONSerialization.data(withJSONObject: [v]),
         let arr = String(data: data, encoding: .utf8),
         arr.count >= 2 {
        let quoted = String(arr.dropFirst().dropLast())
        return "\(k)=\(quoted)"
      }
      return "\(k)=\(v)"
    }
    return "run workflow \(name) with " + parts.joined(separator: "; ")
  }

  @objc func toggleMemory(_ item: NSMenuItem) {
    engine(["memory", item.state == .on ? "off" : "on"])
    if listening { refreshVoiceShortcuts() }
    refreshMenuState()
    show(item.state == .on ? "Memory is off, and the log is empty" : "Memory is on. It stays on this Mac.")
  }
  @objc func toggleExtension(_ item: NSMenuItem) {
    if item.state == .on {
      engine(["extension", "off"])
      refreshMenuState()
      show("Browser extension is off.")
      return
    }
    let code = engine(["extension", "on"])
    refreshMenuState()
    guard !code.isEmpty else { show("Could not enable the browser extension."); return }
    let alert = NSAlert()
    alert.messageText = "Browser extension enabled"
    alert.informativeText = "Open the Openfall extension popup in your browser and enter this one-time pairing code:\n\n\(code)"
    alert.addButton(withTitle: "Close")
    NSApp.activate(ignoringOtherApps: true)
    alert.runModal()
  }
  @objc func pairExtension() {
    let code = engine(["extension", "pair"])
    guard !code.isEmpty else { show("Enable the browser extension first."); return }
    let alert = NSAlert()
    alert.messageText = "One-time pairing code"
    alert.informativeText = "Enter this one-time code in the Openfall browser extension popup:\n\n\(code)"
    alert.addButton(withTitle: "Close")
    NSApp.activate(ignoringOtherApps: true)
    alert.runModal()
  }
  @objc func toggleExternalTools(_ item: NSMenuItem) {
    let next = item.state == .on ? "off" : "on"
    engine(["tools", next])
    refreshMenuState()
    show(next == "on" ? "External tools enabled." : "External tools are off.")
  }
  @objc func toggleOneTool(_ item: NSMenuItem) {
    guard let name = item.representedObject as? String else { return }
    let action = item.state == .on ? "disable" : "enable"
    let out = engine(["tools", action, name])
    refreshMenuState()
    if !out.isEmpty { show(out) }
  }
  @objc func addExternalTool() {
    let kind = NSPopUpButton(frame: NSRect(x: 0, y: 120, width: 320, height: 26))
    kind.addItems(withTitles: ["Local program (stdio)", "Remote server (https://)"])
    let name = NSTextField(frame: NSRect(x: 0, y: 90, width: 320, height: 24))
    name.placeholderString = "Name (e.g. calendar)"
    let target = NSTextField(frame: NSRect(x: 0, y: 60, width: 320, height: 24))
    target.placeholderString = "Command path or https:// URL"
    let secretEnv = NSTextField(frame: NSRect(x: 0, y: 30, width: 320, height: 24))
    secretEnv.placeholderString = "Optional secret env var name (never paste the secret)"
    let readOnly = NSButton(checkboxWithTitle: "Mark server as read-only", target: nil, action: nil)
    readOnly.frame = NSRect(x: 0, y: 4, width: 320, height: 20)
    let box = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 150))
    box.addSubview(kind); box.addSubview(name); box.addSubview(target); box.addSubview(secretEnv); box.addSubview(readOnly)
    let alert = NSAlert()
    alert.messageText = "Add an external MCP tool"
    alert.informativeText = "Off by default. Secrets are referenced by environment variable name or a 0600 file in tools.json. Sign-in flows are not supported yet."
    alert.accessoryView = box
    alert.addButton(withTitle: "Add"); alert.addButton(withTitle: "Cancel")
    alert.window.initialFirstResponder = name
    NSApp.activate(ignoringOtherApps: true)
    guard alert.runModal() == .alertFirstButtonReturn else { return }
    let n = name.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    let t = target.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !n.isEmpty, !t.isEmpty else { show("Name and command or URL are required."); return }
    var args = ["tools", "add", n]
    let isHttps = kind.indexOfSelectedItem == 1
    args += isHttps ? ["--url", t] : ["--command", t]
    let envName = secretEnv.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    if !envName.isEmpty { args += isHttps ? ["--bearer-env", envName] : ["--env", envName] }
    if readOnly.state == .on { args.append("--read-only") }
    let out = engine(args)
    refreshMenuState()
    show(out.isEmpty ? "Could not save tool. Check the name, URL or env var." : out)
  }
  @objc func openToolsSettings() {
    let path = engine(["tools", "path"])
    guard !path.isEmpty else { return }
    NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
  }
  @objc func setRunMode(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    _ = engine(["mode", id])
    runMode = (id == "preview" || id == "guide") ? id : ""
    layout()
    refreshMenuState()
    show(id == "preview" ? "Preview (dry run) is on." : id == "guide" ? "Guide mode is on." : "Normal mode.")
  }
  @objc func addAppNote() {
    promptAppNote(app: "", current: "")
  }
  @objc func editAppNote(_ item: NSMenuItem) {
    guard let app = item.representedObject as? String else { return }
    promptAppNote(app: app, current: engine(["notes", app]))
  }
  private func promptAppNote(app: String, current: String) {
    let appField = NSTextField(frame: NSRect(x: 0, y: 34, width: 320, height: 24))
    appField.placeholderString = "App name"
    appField.stringValue = app
    let noteField = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
    noteField.placeholderString = "Instruction for this app"
    noteField.stringValue = current
    let box = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 64))
    box.addSubview(appField); box.addSubview(noteField)
    let alert = NSAlert()
    alert.messageText = "App note"
    alert.accessoryView = box
    alert.addButton(withTitle: "Save"); alert.addButton(withTitle: "Cancel")
    alert.window.initialFirstResponder = app.isEmpty ? appField : noteField
    NSApp.activate(ignoringOtherApps: true)
    guard alert.runModal() == .alertFirstButtonReturn else { return }
    let name = appField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    let text = noteField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !name.isEmpty else { show("Enter an app name."); return }
    _ = engine(["notes", name, text.isEmpty ? "--clear" : text])
    refreshMenuState()
    show(text.isEmpty ? "Cleared note for \(name)." : "Saved note for \(name).")
  }
  @objc func removeAppNote(_ item: NSMenuItem) {
    guard let app = item.representedObject as? String else { return }
    _ = engine(["notes", app, "--clear"])
    refreshMenuState()
    show("Cleared note for \(app).")
  }
  @objc func runWorkflowFromMenu(_ item: NSMenuItem) {
    guard let raw = item.representedObject as? String else { return }
    let parts = raw.split(separator: "\n").map(String.init)
    guard let name = parts.first else { return }
    let params = Array(parts.dropFirst())
    var pairs: [(String, String)] = []
    if !params.isEmpty {
      let h = CGFloat(params.count * 32)
      let box = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: h))
      var fields: [(String, NSTextField)] = []
      for (i, p) in params.enumerated() {
        let y = h - CGFloat((i + 1) * 32) + 4
        let f = NSTextField(frame: NSRect(x: 0, y: y, width: 320, height: 24))
        f.placeholderString = p
        box.addSubview(f)
        fields.append((p, f))
      }
      let alert = NSAlert()
      alert.messageText = name
      alert.accessoryView = box
      alert.addButton(withTitle: "Run"); alert.addButton(withTitle: "Cancel")
      alert.window.initialFirstResponder = fields.first?.1
      NSApp.activate(ignoringOtherApps: true)
      guard alert.runModal() == .alertFirstButtonReturn else { return }
      for (p, f) in fields {
        pairs.append((p, f.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)))
      }
    }
    startTask(Work(), Self.formatWorkflowRun(name, pairs), false)
  }
  @objc func forgetWorkflowFromMenu(_ item: NSMenuItem) {
    guard let name = item.representedObject as? String else { return }
    _ = engine(["workflow", "forget", name])
    refreshMenuState()
    show("Forgot workflow \(name).")
  }
  @objc func saveWorkflowFromMenu() {
    let nameField = NSTextField(frame: NSRect(x: 0, y: 34, width: 320, height: 24))
    nameField.placeholderString = "Name (e.g. daily-mail)"
    let reqField = NSTextField(frame: NSRect(x: 0, y: 0, width: 320, height: 24))
    reqField.placeholderString = "Request to record"
    let box = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 64))
    box.addSubview(nameField); box.addSubview(reqField)
    let alert = NSAlert()
    alert.messageText = "Save workflow"
    alert.accessoryView = box
    alert.addButton(withTitle: "Save"); alert.addButton(withTitle: "Cancel")
    alert.window.initialFirstResponder = nameField
    NSApp.activate(ignoringOtherApps: true)
    guard alert.runModal() == .alertFirstButtonReturn else { return }
    let name = nameField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    let req = reqField.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !name.isEmpty, !req.isEmpty else { show("Enter a name and request."); return }
    startTask(Work(), "save workflow \(name): \(req)", false)
  }
  @objc func setSpendingLimit() {
    let alert = NSAlert()
    alert.messageText = "Daily API spending limit"
    alert.informativeText = "In US dollars, or “off”. Counts what your API keys cost today, not sign-ins like Codex or Claude Code."
    let amount = NSTextField(frame: NSRect(x: 0, y: 0, width: 220, height: 24))
    amount.placeholderString = "5.00"
    alert.accessoryView = amount
    alert.addButton(withTitle: "Save")
    alert.addButton(withTitle: "Cancel")
    alert.window.initialFirstResponder = amount
    if alert.runModal() == .alertFirstButtonReturn {
      let value = amount.stringValue.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
      let result = engine(["spending", value])
      refreshMenuState()
      show(result.isEmpty ? "Enter a positive dollar amount or “off”." : result)
    }
  }
  @objc func pickLookColor(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    setLook(color: id, sample: true)
    show("Cursor and drawings are \(id) now.")
  }
  @objc func pickLookSize(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    setLook(size: id, sample: true)
    show("Screen words are \(id) now.")
  }
  @objc func pickLookSpeed(_ item: NSMenuItem) {
    guard let id = item.representedObject as? String else { return }
    setLook(speed: id, sample: true)
    show("Cursor speed is \(id) now.")
  }
  static var editInstructionsModal: (String) -> String? = { current in
    let alert = NSAlert()
    alert.messageText = "My instructions"
    alert.informativeText = "Sent with every task as your own wishes (at most 1,500 characters). They never approve risky steps or turn off questions."
    let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 480, height: 180))
    scroll.hasVerticalScroller = true
    scroll.borderType = .bezelBorder
    let view = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
    view.isEditable = true
    view.isRichText = false
    view.font = .systemFont(ofSize: 13)
    view.string = current
    view.autoresizingMask = [.width]
    scroll.documentView = view
    alert.accessoryView = scroll
    alert.addButton(withTitle: "Save")
    alert.addButton(withTitle: "Cancel")
    alert.window.initialFirstResponder = view
    return alert.runModal() == .alertFirstButtonReturn ? String(view.string.prefix(1500)) : nil
  }
  static var loadInstructions: (() -> String)?
  static var saveInstructions: ((String) -> Void)?
  @objc func editInstructions() {
    let current = Self.loadInstructions?() ?? engine(["instructions", "show"])
    guard let updated = Self.editInstructionsModal(current) else { return }
    let clipped = String(updated.trimmingCharacters(in: .whitespacesAndNewlines).prefix(1500))
    if let save = Self.saveInstructions { save(clipped) } else { _ = engine(["instructions", "set"], input: clipped) }
    show(clipped.isEmpty ? "Instructions cleared." : "Instructions saved.")
  }
  @objc func showMemory() {
    while true {
      let alert = NSAlert()
      alert.messageText = "What Openfall remembers"
      alert.accessoryView = Self.page(engine(["memory", "show"]))
      alert.addButton(withTitle: "Close")
      alert.addButton(withTitle: "Forget Everything")
      let factData = Data(engine(["memory", "facts"]).utf8)
      let facts = (try? JSONSerialization.jsonObject(with: factData)) as? [String] ?? []
      let data = Data(engine(["memory", "shortcuts"]).utf8)
      let entries = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] ?? []
      let phrases = entries.compactMap { $0["phrase"] as? String }
      var items: [(title: String, isShortcut: Bool, value: String)] = []
      for f in facts { items.append((f, false, f)) }
      for p in phrases { items.append(("Shortcut: \(p)", true, p)) }
      if !items.isEmpty { alert.addButton(withTitle: "Forget an Item…") }
      switch alert.runModal() {
      case .alertSecondButtonReturn:
        engine(["memory", "forget"])
        if listening { refreshVoiceShortcuts() }
        show("Forgotten.")
        return
      case .alertThirdButtonReturn:
        let pick = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 420, height: 26))
        for entry in items {
          pick.menu?.addItem(NSMenuItem(title: entry.title, action: nil, keyEquivalent: ""))
        }
        let remove = NSAlert()
        remove.messageText = "Forget an item"
        remove.accessoryView = pick
        remove.addButton(withTitle: "Forget")
        remove.addButton(withTitle: "Cancel")
        if remove.runModal() == .alertFirstButtonReturn {
          let idx = pick.indexOfSelectedItem
          if idx >= 0, idx < items.count {
            let chosen = items[idx]
            if chosen.isShortcut {
              let out = engine(["memory", "forget-shortcut"], input: chosen.value + "\n")
              if out.isEmpty { show("Could not forget that shortcut.") }
              if listening { refreshVoiceShortcuts() }
            } else {
              let out = engine(["memory", "forget-fact"], input: chosen.value)
              if out.isEmpty { show("Could not forget that item.") }
            }
          }
        }
      default: return
      }
    }
  }
  /// What it did for the last tasks, the newest at the end: to read, to copy, or to throw away.
  @objc func showLog() {
    let text = engine(["log","30"]), alert = NSAlert()
    alert.messageText = "What Openfall did lately"
    alert.informativeText = "Your last tasks: what you asked, each step, and why something went wrong. It stays on this Mac. What was typed into fields is left out."
    let page = Self.page(text)
    alert.accessoryView = page
    for title in ["Close", "Copy", "Clear"] { alert.addButton(withTitle: title) }
    switch alert.runModal() {
    case .alertSecondButtonReturn:
      NSPasteboard.general.clearContents()
      NSPasteboard.general.setString(text, forType: .string)
      show("Copied.")
    case .alertThirdButtonReturn: engine(["log","clear"]); show("Cleared.")
    default: break
    }
  }
  /// Text to scroll in, which opens at its end.
  static func page(_ text: String) -> NSScrollView {
    let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 640, height: 380)), view = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
    scroll.hasVerticalScroller = true
    scroll.borderType = .bezelBorder
    view.autoresizingMask = .width
    view.isVerticallyResizable = true
    view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: .greatestFiniteMagnitude)
    view.isEditable = false
    view.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
    view.textContainerInset = NSSize(width: 6, height: 8)
    view.string = text
    scroll.documentView = view
    view.scrollToEndOfDocument(nil)
    return scroll
  }
  func loadAgents() { if let found = Self.catalog(commandPath) { know(found) } }
  func know(_ found: [AgentChoice]) {
    agents = found
    if autoAgent, let best = bestAgent() { agent = best }
    restoreModel()
  }
  /// What the engine finds on this Mac. It takes a moment: not for the main thread while something moves.
  static func catalog(_ paths: String) -> [AgentChoice]? {
    guard let path = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return nil }
    let p = Process(), pipe = Pipe()
    p.executableURL = path
    p.arguments = ["agents"]
    var env = ProcessInfo.processInfo.environment
    env["PATH"] = paths
    p.environment = env
    p.standardOutput = pipe
    guard (try? p.run()) != nil else { return nil }
    return try? JSONDecoder().decode([AgentChoice].self, from: pipe.fileHandleForReading.readDataToEndOfFile())
  }
  /// Fastest first among what is set up: an OpenAI key, other API keys, then signed-in agents, then local.
  func bestAgent() -> String? {
    let order = ["openfall","openai","anthropic","realtime","gemini","gemini-live","openrouter","chatgpt","codex","claude","ollama","lmstudio"]
    return order.first { id in agents.contains { $0.id == id && $0.available } }
      // Then a server the person saved, before no AI at all.
      ?? agents.first { $0.available && $0.route == "builtin" }?.id ?? "local"
  }
  @objc func chooseAuto() {
    guard run == nil, captureID == nil, selection == nil else {return}
    dropWarm()
    autoAgent = true
    UserDefaults.standard.set("auto",forKey:"openfall.agent")
    if let best = bestAgent() { agent = best }
    restoreModel()
    show("")
  }
  func restoreModel() {
    let pref = "openfall.model." + agent
    let saved = UserDefaults.standard.string(forKey:pref)
      ?? (agent == "codex" ? UserDefaults.standard.string(forKey:"openfall.model") : nil) ?? ""
    let choices = currentAgent?.models ?? []
    model = choices.contains(saved) ? saved : (agent == "ollama" ? choices.first ?? "" : "")
  }
  @objc func chooseAgent(_ sender:NSMenuItem) {
    guard run == nil, captureID == nil, selection == nil,
      let id = sender.representedObject as? String, agents.contains(where:{$0.id == id && $0.available}) else {return}
    dropWarm()
    agent = id
    autoAgent = false
    UserDefaults.standard.set(id,forKey:"openfall.agent")
    restoreModel()
    if agent == "agy" { browserTarget = nil }
    show("")
  }
  @objc func refreshAgents(){loadAgents()}
  @objc func addKey() {
    let plan = agents.contains { $0.id == "openfall" }
    let key = NSSecureTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
    let alert = NSAlert()
    alert.messageText = plan ? "Add a licence or an API key" : "Add an API key"
    alert.informativeText = "Paste " + (plan ? "your Openfall licence, or " : "") + "a key from OpenAI, Anthropic, Gemini or OpenRouter. Openfall finds out whose it is and tries it once."
    alert.accessoryView = key
    alert.addButton(withTitle: "Save"); alert.addButton(withTitle: "Cancel"); alert.addButton(withTitle: "Sign in to OpenRouter")
    alert.window.initialFirstResponder = key
    NSApp.activate(ignoringOtherApps: true)
    let chosen = alert.runModal()
    if chosen == .alertThirdButtonReturn { signIn("openrouter"); return }
    guard chosen == .alertFirstButtonReturn, !key.stringValue.isEmpty else { return }
    show("Trying the key…")
    askEngine(["key", "auto"], input: key.stringValue + "\n", else: "The key could not be saved.")
  }
  /// A key or a sign-in: the engine says which AI can be used now, and what to tell about it.
  private func askEngine(_ arguments: [String], input: String? = nil, else failed: String) {
    DispatchQueue.global(qos: .userInitiated).async { [self] in
      let told = (try? JSONSerialization.jsonObject(with: Data(engine(arguments, input: input).utf8))) as? [String: Any]
      DispatchQueue.main.async { [self] in
        let said = told?["said"] as? String ?? failed, id = told?["id"] as? String
        show(said)
        // One that stands ready has the old key.
        if run == nil { dropWarm() }
        loadAgents()
        if brainTrouble != nil { keyCame(id, said) }
        // Who has just signed in wants to use it.
        else if arguments.first == "signin", let id, agent != id { let item = NSMenuItem(); item.representedObject = id; chooseAgent(item); show(said) }
      }
    }
  }
  /// In the person's own browser, or in the window of the program it belongs to.
  func signIn(_ what: String) {
    show(["claude", "codex"].contains(what) ? "Opening its own sign-in…" : "Finish signing in in your browser.")
    askEngine(["signin", what], else: "Signing in did not work. Try again.")
  }
  @objc func signInFrom(_ sender: NSMenuItem) { if let what = sender.representedObject as? String { signIn(what) } }
  @objc func signOutOfChatGPT() { askEngine(["signout", "chatgpt"], else: "Signing out did not work. Try again.") }
  @objc func openUsage() { if let page = URL(string: "https://chatgpt.com/settings/usage") { NSWorkspace.shared.open(page) } }
  @objc func openPlan() {
    DispatchQueue.global(qos: .userInitiated).async { [self] in
      let wrong = engine(["plan", "open"])
      if !wrong.isEmpty { DispatchQueue.main.async { [self] in show(wrong) } }
    }
  }
  @objc func chooseModel(_ sender:NSMenuItem) {
    guard run == nil, captureID == nil, let id = sender.representedObject as? String else {return}
    dropWarm()
    model = id
    UserDefaults.standard.set(id,forKey:"openfall.model." + agent)
  }
  func modelName(_ id:String)->String {
    if id.isEmpty {
      guard let usual = currentAgent?.usual, !usual.isEmpty else {return "Default"}
      return "Default (" + modelName(usual) + ")"
    }
    if id.hasPrefix("gpt-") {
      return "GPT " + id.dropFirst(4).replacingOccurrences(of:"-",with:" ").capitalized
    }
    if agent == "ollama" {return id.replacingOccurrences(of:":",with:" · ")}
    if id.hasPrefix("claude-") {
      let parts = id.dropFirst(7).split(separator:"-")
      guard let family = parts.first else {return id}
      return family.capitalized + " " + parts.dropFirst().joined(separator:".")
    }
    return id.capitalized
  }
  @objc func chooseMonitor(_ sender: NSMenuItem) {
    guard let id = sender.representedObject as? String else { return }
    shortcutScreen = nil
    UserDefaults.standard.set(id, forKey: "bar-monitor")
    layout()
  }
  func menuNeedsUpdate(_ menu: NSMenu) {
    menu.removeAllItems()
    menu.autoenablesItems = false
    let busy = run != nil || captureID != nil
    let locked = busy || recording || dragHelp != nil
    @discardableResult func row(_ name:String,_ symbol:String,_ action:Selector? = nil)->NSMenuItem{
      let item = add(menu,name,action)
      item.image = NSImage(systemSymbolName:symbol,accessibilityDescription:nil)
      return item
    }
    func setting(_ label:String, _ value:String, _ symbol:String) -> NSMenuItem {
      let item = row(label + "    " + value,symbol)
      let style = NSMutableParagraphStyle()
      style.tabStops = [NSTextTab(textAlignment:.left,location:78)]
      let title = NSMutableAttributedString(string:label + "\t",attributes:[.font:NSFont.menuFont(ofSize:0),.paragraphStyle:style])
      title.append(NSAttributedString(string:value,attributes:[.font:NSFont.menuFont(ofSize:12),.foregroundColor:NSColor.secondaryLabelColor,.paragraphStyle:style]))
      item.attributedTitle = title
      item.setAccessibilityLabel(label + ", " + value)
      return item
    }
    if settingUp || dragHelp != nil {
      row("Return to setup","rectangle.on.rectangle",#selector(resumeSetup))
    } else if voiceTyping != nil {
      row("Stop voice typing","stop.circle",#selector(toggleMic))
    } else if listening && run == nil {
      row("Stop listening","mic.slash",#selector(toggleMic))
    } else if busy || recording {
      row(live != nil ? "End live voice" : recording ? "Stop dictation" : "Stop request","stop.circle",#selector(toggleMic))
    }
    if !settingUp && dragHelp == nil {
      if screenRecording != nil || recordingIntent != nil {
        row("Stop screen recording","stop.circle",#selector(stopScreenRecording))
      } else {
        row("Record screen","record.circle",#selector(recordScreenFromMenu)).isEnabled = captureID == nil
      }
      row(panel.isVisible ? "Hide Openfall" : "Show Openfall", "rectangle.topthird.inset.filled", #selector(togglePanel))
        .toolTip = "Only out of sight: a running task and listening go on"
    }
    menu.addItem(.separator())
    row("Show what the agent sees","eye",#selector(preview)).isEnabled = !locked && !settingUp
    row(setupProgress ?? "Set up a local model","arrow.down.circle",#selector(localSetup)).isEnabled = !locked && selection == nil && setupProgress == nil
    let providers = NSMenu()
    providers.autoenablesItems = false
    let auto = add(providers,"Auto  ·  " + (currentAgent?.name ?? "best available"),#selector(chooseAuto))
    auto.state = autoAgent ? .on : .off
    providers.addItem(.separator())
    for choice in agents {
      let hint = choice.id == "agy" ? "requires agy" : choice.id == "openfall" ? "needs your licence" : choice.id == "chatgpt" ? "sign in below" : (choice.isLive || ["anthropic","openai","gemini","openrouter"].contains(choice.id)) ? "needs an API key" : ["ollama","lmstudio"].contains(choice.id) ? "start it, then refresh" : "unavailable"
      let option = add(providers,choice.name + (choice.available ? "" : "  ·  " + hint),#selector(chooseAgent(_:)),choice.id)
      option.isEnabled = choice.available
      option.state = !autoAgent && choice.id == agent ? .on : .off
      if choice.available, let why = choice.hint { option.toolTip = why }
    }
    providers.addItem(.separator())
    if agents.contains(where: { $0.id == "openfall" && $0.available }) { add(providers,"Your plan…",#selector(openPlan)) }
    add(providers,agents.contains { $0.id == "openfall" } ? "Add a licence or API key…" : "Add an API key…",#selector(addKey))
    if agents.contains(where: { $0.id == "chatgpt" && $0.available }) {
      add(providers,"ChatGPT: Manage usage…",#selector(openUsage))
      add(providers,"Sign out of ChatGPT",#selector(signOutOfChatGPT))
    } else if agents.contains(where: { $0.id == "chatgpt" }) { add(providers,"Continue with ChatGPT…",#selector(signInFrom(_:)),"chatgpt") }
    let others = NSMenu()
    others.autoenablesItems = false
    for (id, title) in [("openrouter", "OpenRouter…"), ("claude", "Claude Code…"), ("codex", "Codex…")] { add(others,title,#selector(signInFrom(_:)),id) }
    let signIns = NSMenuItem(title: "Sign in to", action: nil, keyEquivalent: "")
    signIns.submenu = others
    providers.addItem(signIns)
    add(providers,"Refresh agents",#selector(refreshAgents))
    let agentRow = setting("Agent",(autoAgent ? "Auto · " : "") + (currentAgent?.name ?? agent),"person.crop.circle")
    agentRow.submenu = providers
    agentRow.isEnabled = !locked && selection == nil
    let choices = currentAgent?.models ?? []
    if !choices.isEmpty {
      let models = NSMenu()
      for id in (agent == "ollama" ? [] : [""]) + choices {
        let option = add(models,modelName(id),#selector(chooseModel(_:)),id)
        option.state = id == model ? .on : .off
      }
      let modelRow = setting("Model",modelName(model),"cpu")
      modelRow.submenu = models
      modelRow.isEnabled = !locked
    }
    menu.addItem(.separator())
    let displays = NSMenu()
    for (i, screen) in NSScreen.screens.enumerated() {
      guard let id = displayID(screen) else { continue }
      let item = add(displays, "\(i + 1) · \(screen.localizedName)", #selector(chooseMonitor), id)
      item.state = screen == barScreen ? .on : .off
    }
    row("Bar monitor", "display").submenu = displays
    let targets = NSMenu()
    targets.autoenablesItems = false
    let normal = add(targets,"App you're using",#selector(resetTarget))
    normal.state = browserTarget == nil && selection == nil ? .on : .off
    if let browser = defaultBrowser(),agent != "agy" {
      let option = add(targets,"Current " + (browser.localizedName ?? "browser") + " page · once",#selector(toggleBrowser))
      option.state = browserTarget != nil ? .on : .off
      option.isEnabled = selection == nil
    }
    if agent == "codex" {
      targets.addItem(.separator())
      add(targets,"Choose window or display…",#selector(chooseShare)).isEnabled = browserTarget == nil
      if selection != nil {add(targets,"Cancel image sharing",#selector(clearShare))}
    }
    let source = selection.map { $0.style == .display ? "Display snapshot" : "Window snapshot" } ?? browserTarget?.localizedName ?? "App you're using"
    let targetRow = setting("Target",source,"macwindow")
    targetRow.submenu = targets
    targetRow.isEnabled = !locked && !settingUp
    let voice = row("Keep listening","waveform",#selector(toggleVoiceMode))
    voice.isEnabled = !locked && selection == nil
    voice.state = voiceMode ? .on : .off
    voice.toolTip = "With the microphone on, keep talking. Say “stop listening” to end. Speech becomes text on this Mac, and only requests go to the selected agent."
    let dictate = row(shortcut.name == "Control-Option-Space" ? "Type by voice" : "Type by voice · Control-Option-Space","mic",#selector(toggleTypingKey))
    dictate.state = shortcut.dictation ? .on : .off
    let tidy = row("Tidy up long dictation","text.alignleft",#selector(toggleTidy))
    tidy.state = setupDefaults.bool(forKey: "openfall.typing.tidy") ? .on : .off
    tidy.toolTip = "Send pieces over 40 words to the selected model for punctuation."
    if shortcut.dictation && !shortcut.dictationBound {
      row(shortcut.name == "Control-Option-Space" ? "Control-Option-Space opens the bar" : "Control-Option-Space unavailable or in use","exclamationmark.triangle").isEnabled = false
    }
    let printMenu = NSMenu()
    let printing = setting("Only my voice", voiceEnrollment != nil ? "Setting up" : voicePrint == nil ? "Off" : "On", "waveform")
    printing.submenu = printMenu
    printing.isEnabled = !locked && !settingUp
    if voiceEnrollment != nil { add(printMenu,"Cancel",#selector(cancelVoicePrint)) }
    else if voicePrint != nil { add(printMenu,"Remove voice print",#selector(removeVoicePrint)) }
    else { add(printMenu,"Set up",#selector(setupVoicePrint)) }
    printing.toolTip = "Your voice print stays on this device."
    let automaticRow = row("Automatic tasks", "clock.arrow.circlepath", #selector(toggleAutomatic))
    automaticRow.state = automatic ? .on : .off
    automaticRow.isEnabled = automatic || warmable.contains(agent)
    let state = menuState ?? loadMenuStateSync()
    let watchRow = row("Learn by watching", "eye", #selector(toggleLearnByWatching))
    watchRow.state = learnByWatching ? .on : .off
    watchRow.toolTip = "Off by default. When on, say “watch me” to teach Openfall a routine on this Mac."
    if learnByWatching {
      let cachedRoutines = (state["routines"] as? [[String: Any]]) ?? []
      row(watchRecorder != nil ? "● Watching…" : "Routines", "list.bullet.rectangle").submenu = routinesMenu(cachedRoutines)
    }
    let mode = row("Auto mode","bolt",#selector(toggleAuto))
    (mode.state, mode.isEnabled) = (self.auto ? .on : .off, warmable.contains(agent))
    mode.toolTip = mode.isEnabled ? "Skips questions for direct requests. Automatic tasks still ask before risky steps." : "Not with this agent: it asks as ever"
    let curMode = (state["mode"] as? String) ?? "run"
    let modeLabel = curMode == "preview" ? "Dry run" : curMode == "guide" ? "Guide" : "Off"
    let previewMenu = NSMenu()
    previewMenu.autoenablesItems = false
    add(previewMenu, "Off", #selector(setRunMode(_:)), "run").state = (curMode != "preview" && curMode != "guide") ? .on : .off
    add(previewMenu, "Preview (dry run)", #selector(setRunMode(_:)), "preview").state = curMode == "preview" ? .on : .off
    add(previewMenu, "Guide me", #selector(setRunMode(_:)), "guide").state = curMode == "guide" ? .on : .off
    setting("Preview", modeLabel, "eye.circle").submenu = previewMenu
    let shortcuts = NSMenu()
    for (name, _) in SummonShortcut.choices {
      add(shortcuts,name,#selector(setShortcut(_:)),name).state = shortcut.name == name ? .on : .off
    }
    setting("Summon",shortcut.name,"keyboard").submenu = shortcuts
    if shortcut.failed {
      row(shortcut.warning,"exclamationmark.triangle").isEnabled = false
    }
    row("Shortcut opens the microphone","mic",#selector(toggleShortcutMic)).state = shortcutMic ? .on : .off
    row("Shortcut works after quitting","keyboard",#selector(toggleAfterQuit)).state = afterQuit ? .on : .off
    if afterQuit && shortcutService.status == .requiresApproval {
      row("Shortcut paused in Login Items","exclamationmark.triangle").isEnabled = false
    } else if let agentProblem {
      row(agentProblem,"exclamationmark.triangle").isEnabled = false
    }
    let look = NSMenu()
    look.autoenablesItems = false
    let curColor = lookColor, curSize = lookSize, curSpeed = lookSpeed
    let colorHead = NSMenuItem(title: "Colour", action: nil, keyEquivalent: "")
    colorHead.isEnabled = false
    look.addItem(colorHead)
    for c in Self.lookColors {
      add(look, c.title, #selector(pickLookColor(_:)), c.id).state = curColor == c.id ? .on : .off
    }
    look.addItem(.separator())
    let sizeHead = NSMenuItem(title: "Words on screen", action: nil, keyEquivalent: "")
    sizeHead.isEnabled = false
    look.addItem(sizeHead)
    for s in Self.lookSizes {
      add(look, s.title, #selector(pickLookSize(_:)), s.id).state = curSize == s.id ? .on : .off
    }
    look.addItem(.separator())
    let speedHead = NSMenuItem(title: "Cursor speed", action: nil, keyEquivalent: "")
    speedHead.isEnabled = false
    look.addItem(speedHead)
    for sp in Self.lookSpeeds {
      add(look, sp.title, #selector(pickLookSpeed(_:)), sp.id).state = curSpeed == sp.id ? .on : .off
    }
    row("Look", "paintbrush").submenu = look
    row("My instructions…", "text.quote", #selector(editInstructions))
    let notesMenu = NSMenu()
    notesMenu.autoenablesItems = false
    let notesMap = (state["notes"] as? [String: String]) ?? [:]
    for app in notesMap.keys.sorted() {
      let note = notesMap[app] ?? ""
      let short = note.count > 48 ? String(note.prefix(48)) + "…" : note
      let sub = NSMenu()
      sub.autoenablesItems = false
      add(sub, "Edit…", #selector(editAppNote(_:)), app)
      add(sub, "Remove", #selector(removeAppNote(_:)), app)
      let item = NSMenuItem(title: "\(app): \(short)", action: nil, keyEquivalent: "")
      item.submenu = sub
      notesMenu.addItem(item)
    }
    if !notesMap.isEmpty { notesMenu.addItem(.separator()) }
    add(notesMenu, "Add app note…", #selector(addAppNote))
    row("App notes", "note.text").submenu = notesMenu
    let wfMenu = NSMenu()
    wfMenu.autoenablesItems = false
    let wfRows = (state["workflows"] as? [[String: Any]]) ?? []
    for wf in wfRows {
      guard let name = wf["name"] as? String else { continue }
      let params = (wf["params"] as? [String]) ?? []
      let sub = NSMenu()
      sub.autoenablesItems = false
      add(sub, params.isEmpty ? "Run" : "Run…", #selector(runWorkflowFromMenu(_:)), ([name] + params).joined(separator: "\n"))
      add(sub, "Forget", #selector(forgetWorkflowFromMenu(_:)), name)
      let item = NSMenuItem(title: name, action: nil, keyEquivalent: "")
      item.submenu = sub
      wfMenu.addItem(item)
    }
    if !wfRows.isEmpty { wfMenu.addItem(.separator()) }
    add(wfMenu, "Save workflow…", #selector(saveWorkflowFromMenu))
    row("Workflows", "arrow.triangle.2.circlepath").submenu = wfMenu
    let memory = NSMenu()
    memory.autoenablesItems = false
    let remembers = (state["memory"] as? Bool) ?? true
    add(memory,"Remember between tasks",#selector(toggleMemory)).state = remembers ? .on : .off
    add(memory,"What Openfall remembers…",#selector(showMemory))
    add(memory,"What Openfall did lately…",#selector(showLog)).isEnabled = remembers
    add(memory,"Linked devices…",#selector(linkedDevices))
    row("Memory","brain").submenu = memory
    setting("API spending today", (state["spending"] as? String) ?? "", "dollarsign.circle").submenu = {
      let menu = NSMenu()
      add(menu, "Change daily limit…", #selector(setSpendingLimit))
      return menu
    }()
    let ext = NSMenu()
    ext.autoenablesItems = false
    let extStatus = (state["extension"] as? String) ?? "off"
    let extOn = extStatus.hasPrefix("on")
    add(ext,"Enable browser extension",#selector(toggleExtension)).state = extOn ? .on : .off
    add(ext,"New pairing code…",#selector(pairExtension)).isEnabled = extOn
    row("Browser extension","puzzlepiece.extension").submenu = ext
    let tools = NSMenu()
    tools.autoenablesItems = false
    let toolsObj = state["tools"] as? [String: Any]
    let toolsOn = (toolsObj?["enabled"] as? Bool) ?? false
    add(tools,"Enable external tools",#selector(toggleExternalTools)).state = toolsOn ? .on : .off
    let serverRows = (toolsObj?["servers"] as? [[String: Any]]) ?? []
    if !serverRows.isEmpty {
      tools.addItem(.separator())
      for s in serverRows {
        guard let name = s["name"] as? String else { continue }
        let kind = (s["kind"] as? String) ?? "stdio"
        let ro = (s["read_only"] as? Bool) == true ? " · read-only" : ""
        let item = add(tools,"\(name) (\(kind)\(ro))",#selector(toggleOneTool(_:)),name)
        item.state = ((s["enabled"] as? Bool) ?? false) ? .on : .off
        item.isEnabled = toolsOn
      }
    }
    tools.addItem(.separator())
    add(tools,"Add external tool…",#selector(addExternalTool))
    add(tools,"Show tools.json in Finder…",#selector(openToolsSettings))
    row("External tools","wrench.and.screwdriver").submenu = tools
    let later: [Due] = clockEnabled
      ? (laterRows ?? ((state[automatic ? "later_all" : "later_timers"] as? [[String: Any]]) ?? []).compactMap(Due.init))
      : []
    if !later.isEmpty { row("Later (\(later.count))","alarm").submenu = laterMenu(later) }
    let permissions = NSMenu()
    permissions.autoenablesItems = false
    add(permissions,"Review permissions…",#selector(setupAccess)).isEnabled = !locked && selection == nil
    permissions.addItem(.separator())
    for (name, key, allowed) in accessRows {
      let option = add(permissions,name + "…",#selector(settings(_:)),key)
      option.state = allowed ? .on : .off
    }
    row("Permissions","lock.shield").submenu = permissions
    row("Quick tour","book",#selector(welcome)).isEnabled = !locked && selection == nil && dragHelp == nil
    if !receipts.isEmpty {
      let history = NSMenu()
      for result in receipts {add(history,result).isEnabled = false}
      row("Recent requests","clock").submenu = history
    }
    menu.addItem(.separator())
    let login = row("Open at login","power.circle",#selector(toggleLogin))
    login.state = SMAppService.mainApp.status == .enabled ? .on : .off
    login.toolTip = "Starts out of sight, so the shortcut works right after you log in"
    row("Check uncertain actions with AI","checkmark.circle",#selector(toggleChecks)).state = checksEnabled ? .on : .off
    row("Check for updates daily","arrow.clockwise",#selector(toggleUpdates)).state = updatesEnabled ? .on : .off
    if let tag = releaseURL?.lastPathComponent {
      row(updating ? "Updating… Openfall opens again by itself" : "Update to \(tag.hasPrefix("v") ? String(tag.dropFirst()) : tag)…","arrow.up.circle",#selector(openRelease)).isEnabled = !updating && run == nil
    }
    row("Close Openfall","xmark.circle",#selector(dismiss)).toolTip = closeHint
    row("Quit Openfall","power",#selector(quit)).keyEquivalent = "q"
  }
  @objc func toggleTidy() {
    let key = "openfall.typing.tidy"
    setupDefaults.set(!setupDefaults.bool(forKey: key), forKey: key)
  }
  @objc func toggleTypingKey() {
    shortcut.dictation.toggle()
    setupDefaults.set(!shortcut.dictation, forKey: ShortcutAgent.dictationOff)
    if !shortcut.dictation { endTypingVoice() }
    shortcut.register()
    claimKeys()
  }
  @objc func setShortcut(_ item:NSMenuItem) {
    shortcut.name = item.title
    setupDefaults.set(shortcut.name, forKey: "openfall.shortcut")
    conflictShown = false
    shortcut.register()
    claimKeys()
    warnShortcut()
  }
  @objc func toggleLogin() {
    let item = SMAppService.mainApp
    do {
      if item.status == .enabled { try item.unregister() } else { try item.register() }
      show(item.status == .requiresApproval ? "Allow Openfall in System Settings → General → Login Items" : "")
    } catch {
      show("Could not change that. Use System Settings → General → Login Items.")
    }
  }
  /// The shortcut shows the island with the field open. Pressed once more, while the person could
  /// type or a task leaves nothing to type into, it puts the island away.
  func summon() {
    guard !leaving else { return }
    if voiceTyping != nil, !settingUp, dragHelp == nil {
      if typing && panel.isKeyWindow { stopTyping() } else { startTyping() }
      return
    }
    endTypingVoice()
    clearTypingLine()
    let showing = panel.isVisible
    comeBack(summoned: true)
    if settingUp || dragHelp != nil { resumeSetup(); return }
    if ShortcutPress.hides(showing: showing, busy: listening || recording || live != nil || run != nil,
      editing: !field.isEnabled || typing && Self.hasKeyboard(panel)) { hide(); return }
    let at = Self.pointer()
    shortcutScreen = NSScreen.screens.first { $0.frame.contains(at) }
    if runningWithoutInput { unhide(); return }
    unhide()
    startTyping()
    listenFromShortcut()
  }
  @objc func toggleVoiceMode() {
    guard !recording,run == nil,selection == nil,captureID == nil else {return}
    voiceMode.toggle()
    UserDefaults.standard.set(voiceMode,forKey:"openfall.autoVoice")
    if !voiceMode { listenOff("not wanted all the time") }
    show(voiceMode ? "Say “stop listening” to turn off the microphone" : "Voice fills the field; press Return to send")
  }
  @objc func resumeSetup(){dragHelp?.stop(); accessPanel?.orderFrontRegardless()}
  @objc func resetTarget(){
    browserTarget = nil
    clearShare()
  }
  func defaultBrowser() -> NSRunningApplication? {
    guard let url = URL(string: "https://example.org"),
      let appURL = NSWorkspace.shared.urlForApplication(toOpen: url),
      let identifier = Bundle(url: appURL)?.bundleIdentifier else { return nil }
    let matches = NSRunningApplication.runningApplications(withBundleIdentifier: identifier)
      .filter { !$0.isTerminated && $0.activationPolicy == .regular }
    return matches.count == 1 ? matches.first : nil
  }
  @objc func toggleBrowser() {
    guard run == nil, selection == nil, captureID == nil else { return }
    browserTarget = browserTarget == nil ? defaultBrowser() : nil
    show(browserTarget == nil ? "Browser target cleared" : "Current page · next request")
  }
  @objc func togglePanel() {
    let was = away
    if panel.isVisible { hide() } else { comeBack(); if !settingUp { unhide(from: was ? sky : nil) } }
  }
  @objc func settings(_ item: NSMenuItem) {
    guard let key = item.representedObject as? String,
      let link = URL(
        string: "x-apple.systempreferences:com.apple.preference.security?Privacy_" + key)
    else { return }
    guard !recording, run == nil, captureID == nil, selection == nil else {return}
    if accessPanel == nil || step != .access { setupAccess() }
    guard NSWorkspace.shared.open(link) else { show("Open Privacy & Security in System Settings."); return }
    if (key == "Accessibility" && !AXIsProcessTrusted()) ||
       (key == "ScreenCapture" && !CGPreflightScreenCaptureAccess()) {
      showDragHelp(key)
    }
  }
  @objc func chooseShare() {
    guard run == nil, captureID == nil else { return }
    if accessPanel != nil { finishAccess() }
    clearShare()
    let picker = SCContentSharingPicker.shared
    var config = SCContentSharingPickerConfiguration()
    config.allowedPickerModes = [.singleWindow, .singleDisplay]
    config.excludedBundleIDs = [Bundle.main.bundleIdentifier ?? "org.openfall.composer"]
    picker.defaultConfiguration = config
    picker.isActive = true
    picker.present()
  }
  @objc func clearShare() {
    selection = nil
    captureID = nil
    SCContentSharingPicker.shared.isActive = false
    refreshSymbol()
    if run == nil {
      field.isEnabled = true
      if recording { placeholder(Self.idle) } else { rest() }
      show("")
    }
  }
  func contentSharingPicker(_ picker: SCContentSharingPicker, didCancelFor stream: SCStream?) {
    DispatchQueue.main.async { self.clearShare() }
  }
  func contentSharingPickerStartDidFailWithError(_ error: Error) {
    DispatchQueue.main.async {
      self.clearShare()
      self.show("Unable to open the macOS sharing picker.")
    }
  }
  func contentSharingPicker(
    _ picker: SCContentSharingPicker, didUpdateWith filter: SCContentFilter, for stream: SCStream?
  ) {
    DispatchQueue.main.async {
      guard self.run == nil else { return }
      self.selection = filter
      self.refreshSymbol()
      self.unhide()
      let target = filter.style == .display ? "display" : "window"
      self.placeholder("Ask about this " + target + "…")
      self.startTyping()
      self.show("Return sends one image of this " + target + " to Codex. View only.")
    }
  }
  func capture(_ filter: SCContentFilter, _ text: String, previewOnly: Bool = false) {
    let id = UUID()
    captureID = id
    field.isEnabled = false
    stopTyping()
    placeholder("Working…")
    mic.turn(.stop, "Cancel capture")
    let config = SCStreamConfiguration()
    let size = filter.contentRect.size
    guard size.width > 0, size.height > 0 else {
      clearShare()
      show("No image available.")
      return
    }
    let scale = min(CGFloat(filter.pointPixelScale), 1600 / max(size.width, size.height))
    config.width = max(1, Int(size.width * scale))
    config.height = max(1, Int(size.height * scale))
    config.showsCursor = false
    config.capturesAudio = false
    SCScreenshotManager.captureImage(contentFilter: filter, configuration: config) { image, _ in
      let data = image.flatMap {
        NSBitmapImageRep(cgImage: $0).representation(
          using: .jpeg, properties: [.compressionFactor: 0.82])
      }
      DispatchQueue.main.async {
        guard self.captureID == id else { return }
        self.clearShare()
        guard let data = data else {
          self.show("Capture failed. Nothing sent. Choose a window again.")
          return
        }
        if previewOnly { self.displayPreview("Selected snapshot",data) }
        else { self.launch(text, data) }
      }
    }
  }
}

// Access stays under the user's control. Opening this list never starts a capture.
extension Composer {
  var accessRows: [(String,String,Bool)] {
    [
      ("Accessibility", "Accessibility", AXIsProcessTrusted()),
      ("Screen Recording", "ScreenCapture", CGPreflightScreenCaptureAccess()),
      ("Microphone", "Microphone", AVCaptureDevice.authorizationStatus(for: .audio) == .authorized),
      ("Speech Recognition", "SpeechRecognition", SFSpeechRecognizer.authorizationStatus() == .authorized)
    ]
  }

  func applicationDidBecomeActive(_ notification: Notification) {
    refreshAccess()
    #if !CHECK_UI
    linkedReady()
    #endif
  }
  func refreshAccess() {
    guard step == .access, accessPanel != nil else { return }
    // Asking macOS takes some hundredths of a second: not while the window is drawn and clicked.
    DispatchQueue.global(qos: .userInitiated).async { [self] in
      let rows = accessRows
      DispatchQueue.main.async { self.renderAccess(rows) }
    }
  }
  @objc func requestAccess(_ sender:NSButton) {
    guard let key = sender.identifier?.rawValue else { return }
    switch key {
    case "Microphone" where AVCaptureDevice.authorizationStatus(for:.audio) == .notDetermined:
      AVCaptureDevice.requestAccess(for:.audio){ [weak self] _ in DispatchQueue.main.async { self?.refreshAccess() } }
    case "SpeechRecognition" where SFSpeechRecognizer.authorizationStatus() == .notDetermined:
      SFSpeechRecognizer.requestAuthorization { [weak self] _ in DispatchQueue.main.async { self?.refreshAccess() } }
    default:
      // The system's own request also puts Openfall in the list, ready to be switched on.
      if key == "ScreenCapture" { CGRequestScreenCaptureAccess() }
      if key == "Accessibility" {
        _ = AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary)
      }
      let item = NSMenuItem()
      item.representedObject = key
      settings(item)
    }
  }
}

extension Composer {
  func displayPreview(_ text:String,_ jpeg:Data?) {
    let alert = NSAlert()
    alert.messageText = "Local preview · Nothing sent"
    let scroll = NSScrollView(frame:NSRect(x:0,y:0,width:560,height:400))
    scroll.hasVerticalScroller = true
    let view = NSTextView(frame:scroll.bounds)
    view.isEditable = false
    view.isVerticallyResizable = true
    view.textContainer?.widthTracksTextView = true
    view.font = .monospacedSystemFont(ofSize:12,weight:.regular)
    view.string = text
    if let data = jpeg, let image = NSImage(data:data) {
      let attachment = NSTextAttachment()
      attachment.image = image
      let scale = min(1,530/max(1,image.size.width))
      attachment.bounds = NSRect(x:0,y:0,width:image.size.width*scale,height:image.size.height*scale)
      view.textStorage?.append(NSAttributedString(string:"\n"))
      view.textStorage?.append(NSAttributedString(attachment:attachment))
    }
    scroll.documentView = view
    alert.accessoryView = scroll
    alert.runModal()
  }

  @objc func preview() {
    if let filter = selection { capture(filter,"",previewOnly:true); return }
    guard let dir = Bundle.main.executableURL?.deletingLastPathComponent() else { return }
    let p = Process(), input = Pipe(), output = Pipe()
    p.executableURL = dir.appendingPathComponent("openfall")
    p.arguments = ["mcp"]
    p.standardInput = input
    p.standardOutput = output
    p.standardError = FileHandle.nullDevice
    var env = ProcessInfo.processInfo.environment
    env["OPENFALL_BROWSER_PID"] = browserTarget.map { String($0.processIdentifier) }
    p.environment = env
    DispatchQueue.global().async {
      defer { input.fileHandleForWriting.closeFile() }
      do {
        try p.run()
        let request = #"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"observe","arguments":{}}}"#
        try input.fileHandleForWriting.write(contentsOf:Data((request+"\n").utf8))
        var data = Data()
        while data.last != 10 {
          let chunk = output.fileHandleForReading.availableData
          if chunk.isEmpty { break }
          data.append(chunk)
        }
        let reply = try JSONSerialization.jsonObject(with:data) as? [String:Any]
        let result = reply?["result"] as? [String:Any]
        let parts = result?["content"] as? [[String:String]]
        let text = parts?.first?["text"] ?? "Observation unavailable."
        let image = parts?.compactMap { $0["data"].flatMap { Data(base64Encoded:$0) } }.first
        DispatchQueue.main.async { self.displayPreview(text,image) }
      } catch {
        DispatchQueue.main.async { self.show("Observation unavailable.") }
      }
    }
  }

  var checksEnabled:Bool { !UserDefaults.standard.bool(forKey:"openfall.checksOff") }
  @objc func toggleChecks() {
    UserDefaults.standard.set(checksEnabled,forKey:"openfall.checksOff")
    dropCheck()
    dropWarm()
  }

  var updatesEnabled:Bool { !UserDefaults.standard.bool(forKey:"openfall.updatesOff") }
  @objc func toggleUpdates() {
    UserDefaults.standard.set(updatesEnabled,forKey:"openfall.updatesOff")
    releaseURL = nil
    checkUpdate()
  }
  @objc func openRelease() {
    // A running task is never cut off by it.
    guard let url = releaseURL, !updating, run == nil else { return }
    updating = true
    let bar = String(ProcessInfo.processInfo.processIdentifier)
    DispatchQueue.global().async {
      let done = self.engine(["update",url.lastPathComponent,bar]).hasSuffix("ready")
      DispatchQueue.main.async {
        self.updating = false
        // It could not replace itself: then the page of the new version, to do it by hand.
        if done { NSApp.terminate(nil) } else { NSWorkspace.shared.open(url) }
      }
    }
  }
  func checkUpdate() {
    guard updatesEnabled, let cache = FileManager.default.urls(for:.cachesDirectory,in:.userDomainMask).first else { return }
    helper(["update",cache.appendingPathComponent("Openfall").path]) { line in
      if self.updatesEnabled && line.hasPrefix("https://github.com/") { self.releaseURL = URL(string:line) }
    }
  }

  func helper(_ args:[String],_ receive:@escaping (String)->Void) {
    let p = Process(), output = Pipe()
    p.executableURL = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall-tools")
    p.arguments = args
    var env = ProcessInfo.processInfo.environment
    env["PATH"] = commandPath + ":/Applications/Ollama.app/Contents/Resources"
    p.environment = env
    p.standardOutput = output
    p.standardError = FileHandle.nullDevice
    DispatchQueue.global().async {
      do {
        try p.run()
        var pending = Data()
        while true {
          let chunk = output.fileHandleForReading.availableData
          if chunk.isEmpty { break }
          pending.append(chunk)
          while let end = pending.firstIndex(of:10) {
            let line = String(decoding:pending[..<end],as:UTF8.self)
            pending.removeSubrange(...end)
            DispatchQueue.main.async { receive(line) }
          }
        }
        p.waitUntilExit()
        if p.terminationStatus != 0 { DispatchQueue.main.async { receive("failed") } }
      } catch { DispatchQueue.main.async { receive("failed") } }
    }
  }

  @objc func localSetup() {
    setupProgress = "Checking local servers…"
    helper(["detect"]) { servers in
      self.setupProgress = nil
      let alert = NSAlert()
      alert.messageText = "Set up a local model"
      let missing = servers.hasPrefix("missing:")
      let names = missing ? String(servers.dropFirst(8)) : servers
      alert.informativeText = "Local ports detected: " + (names.isEmpty ? "none" : names)
        + (missing ? "\nInstall Ollama, then try setup again." : "\nDownload qwen3-vl:2b-instruct through Ollama and select it for desktop requests?")
      alert.addButton(withTitle:"Cancel")
      alert.addButton(withTitle:missing ? "Get Ollama…" : "Download and select")
      guard alert.runModal() == .alertSecondButtonReturn else { return }
      if missing {
        NSWorkspace.shared.open(URL(string:"https://ollama.com/download")!)
        return
      }
      self.setupProgress = "Downloading qwen3-vl:2b-instruct…"
      self.show("Downloading qwen3-vl:2b-instruct…")
      self.helper(["pull"]) { line in
        if line.hasSuffix("%") {
          self.setupProgress = "Downloading · " + line
          // The menu has every step. A notice comes and goes by itself: one for every tenth is enough.
          if line.hasSuffix("0%") { self.show("Downloading · " + line) }
          return
        }
        self.setupProgress = nil
        if line == "missing" {
          NSWorkspace.shared.open(URL(string:"https://ollama.com/download")!)
        } else if line == "qwen3-vl:2b-instruct" {
          self.loadAgents()
          guard self.run == nil && !self.recording && self.selection == nil else {
            self.show("Downloaded. Choose Ollama when idle.")
            return
          }
          self.dropWarm()
          self.agent = "ollama"
          self.model = line
          self.autoAgent = false
          UserDefaults.standard.set(self.agent,forKey:"openfall.agent")
          UserDefaults.standard.set(line,forKey:"openfall.model.ollama")
          self.show("Selected " + line)
        } else { self.show("Start Ollama and retry the download.") }
      }
    }
  }
}

extension Composer {
  /// Openfall's pointer lives as long as the app. It comes out of the island, and stays beside the widest one.
  func startPointer() {
    let home = panel.frame.width > 0 ? global(NSPoint(x: nest.x + Island.most / 2 + 24, y: nest.y)) : nil
    CursorOverlay.shared.start(home: home, from: panel.isVisible ? global(nest) : nil, after: island.opensIn + 0.25) { [weak self] in
      if let self, self.run != nil { self.stopRun() }
    }
    Self.sendLookOverlay(lookColor, lookSize, lookSpeed, false)
  }
  /// The same point counted from the top of the first screen, as the pointer and the engine do.
  func global(_ p: NSPoint) -> CGPoint { CGPoint(x: p.x, y: (NSScreen.screens.first?.frame.height ?? 0) - p.y) }
}

extension Composer {
  var afterQuit: Bool { setupDefaults.object(forKey: ShortcutAgent.enabled) as? Bool ?? true }
  var shortcutService: SMAppService { .agent(plistName: ShortcutAgent.plist) }

  func claimKeys() {
    #if !CHECK_UI
    setupDefaults.synchronize()
    DistributedNotificationCenter.default().postNotificationName(ShortcutAgent.claim, object: nil, userInfo: nil, deliverImmediately: true)
    #endif
  }
  @objc func takeKeys() {
    guard !leaving, shortcut.failed || shortcut.dictation && !shortcut.dictationBound else { return }
    shortcut.register()
    warnShortcut()
  }
  func warnShortcut() {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [weak self] in
      guard let self, self.shortcut.failed, !self.conflictShown, self.panel.isVisible else { return }
      self.conflictShown = true
      self.show(self.shortcut.warning)
    }
  }

  func configureAgent() {
    #if !CHECK_UI
    let service = shortcutService
    agentProblem = nil
    do {
      let home = Bundle.main.bundleURL.path
      let build = Bundle.main.object(forInfoDictionaryKey: "ShortcutBuild") as? String ?? ""
      let changed = setupDefaults.string(forKey: ShortcutAgent.path) != home || setupDefaults.string(forKey: ShortcutAgent.build) != build
      let status = service.status
      switch ShortcutAgent.registration(wanted: afterQuit, approved: status != .requiresApproval,
        registered: status == .enabled, changed: changed) {
      case .wait, .keep: return
      case .remove:
        try service.unregister()
        setupDefaults.removeObject(forKey: ShortcutAgent.build)
        setupDefaults.removeObject(forKey: ShortcutAgent.path)
        return
      case .replace: try service.unregister()
      case .register: break
      }
      setupDefaults.set(true, forKey: ShortcutAgent.enabled)
      setupDefaults.set(home, forKey: ShortcutAgent.path)
      setupDefaults.set(build, forKey: ShortcutAgent.build)
      setupDefaults.synchronize()
      try service.register()
      claimKeys()
    } catch {
      agentProblem = afterQuit ? "Shortcut works until Quit. Use Close to keep it." : "Remove Openfall in Login Items"
    }
    #endif
  }
  @objc func toggleAfterQuit() {
    setupDefaults.set(!afterQuit, forKey: ShortcutAgent.enabled)
    claimKeys()
    configureAgent()
  }
  @objc func toggleShortcutMic() {
    let enable = !shortcutMic
    setupDefaults.set(enable, forKey: ShortcutAgent.microphone)
    if enable && !listening { setupDefaults.removeObject(forKey: "openfall.listening") }
    if !enable { endShortcutListening() }
  }
}

extension Composer {
  private func phoneReply(_ id: String, _ fields: [String: Any]) {
    var message = fields
    message["id"] = id
    guard let pipe = linkedListener?.standardInput as? Pipe,
          let data = try? JSONSerialization.data(withJSONObject: message), data.count < 8190 else { return }
    try? pipe.fileHandleForWriting.write(contentsOf: data + Data([10]))
  }

  func endPhone(_ text: String) {
    guard let id = phoneWork?.phoneID else { return }
    phoneReply(id, ["done": String(text.prefix(950))])
    phonePanel?.orderOut(nil)
    phonePanel = nil
    phoneWork = nil
  }

  @objc func stopPhone() {
    guard let job = phoneWork else { return }
    stop(job)
    endPhone("Stopped.")
  }

  func phoneStatus(_ line: String) -> Bool {
    guard let id = work.phoneID else { return false }
    if line.hasPrefix("\u{1}confirm ") {
      if let q = (try? JSONSerialization.jsonObject(with: Data(line.dropFirst(9).utf8))) as? [String: Any] {
        work.phoneQuestion = q["n"] as? Int
        phoneReply(id, ["confirm": q])
      }
      return true
    }
    if line.hasPrefix("\u{1}settled ") {
      let n = Int(line.dropFirst(9)) ?? 0
      if n == work.phoneQuestion { work.phoneQuestion = nil }
      phoneReply(id, ["settled": n])
      return true
    }
    if !line.hasPrefix("\u{1}") { phoneReply(id, ["step": String(line.prefix(160))]) }
    return line == "\u{1}linked-devices"
  }

  private func phoneEvent(_ data: Data) {
    guard let event = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
          let msg = event["data"] as? [String: Any], let id = msg["id"] as? String else { return }
    if away || !Self.attended() {
      stopPhone()
      phoneReply(id, ["done":"The computer is locked or asleep."])
      return
    }
    if let request = msg["start"] as? String, let name = msg["name"] as? String {
      guard running.isEmpty, backlog.isEmpty, phoneWork == nil, live == nil, !typing, !fed,
            !pairing, !settingUp, selection == nil, browserTarget == nil, recovering == nil, !laterStarts else {
        phoneReply(id, ["done":"The computer is busy."])
        return
      }
      guard !agents.contains(where: { $0.id == agent && $0.route == "mcp" }) else {
        phoneReply(id, ["done":"Choose an agent that supports phone approvals on the computer."])
        return
      }
      let job = Work()
      job.phoneID = id
      phoneWork = job
      let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 300, height: 44),
                          styleMask: [.nonactivatingPanel, .titled, .fullSizeContentView], backing: .buffered, defer: true)
      panel.titleVisibility = .hidden
      panel.titlebarAppearsTransparent = true
      panel.isFloatingPanel = true
      panel.hidesOnDeactivate = false
      panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
      let label = NSTextField(labelWithString: name + " is working")
      label.lineBreakMode = .byTruncatingTail
      label.frame = NSRect(x: 12, y: 12, width: 200, height: 20)
      let stop = NSButton(title: "Stop", target: self, action: #selector(stopPhone))
      stop.frame = NSRect(x: 214, y: 6, width: 80, height: 32)
      panel.contentView?.addSubview(label)
      panel.contentView?.addSubview(stop)
      guard let frame = NSScreen.main?.visibleFrame else { endPhone("The computer is asleep."); return }
      panel.setFrameTopLeftPoint(NSPoint(x: frame.maxX - 312, y: frame.maxY - 12))
      panel.orderFrontRegardless()
      phonePanel = panel
      startTask(job, request, false)
      if job.run == nil { endPhone("Could not start the task.") }
      return
    }
    guard let job = phoneWork, job.phoneID == id, !job.cancelled, let input = job.pipe else { return }
    if msg["stop"] as? Bool == true { stopPhone() }
    else if let more = msg["more"] as? String {
      job.phoneQuestion = nil
      Self.write((msg["ambient"] as? Bool == true ? "\u{1}perhaps " : "\u{1}more ") + more, to: input)
    } else if let answer = msg["answer"] as? String, let n = msg["n"] as? Int, n == job.phoneQuestion {
      job.phoneQuestion = nil
      Self.write(answer, to: input)
    }
  }
}
