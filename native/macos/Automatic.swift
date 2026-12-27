import AppKit
import Network
import IOKit.ps

extension Composer {
  var automatic: Bool { setupDefaults.bool(forKey: "openfall.automatic") }

  @objc func toggleAutomatic() {
    guard !offers, running.isEmpty, run == nil, live == nil else { show("Finish the current task first."); return }
    if !automatic {
      guard warmable.contains(agent) else { show("Choose a built-in agent first."); return }
      offers = true
      defer { offers = false }
      let alert = NSAlert()
      alert.messageText = "Turn on Automatic tasks?"
      alert.informativeText = "Saved tasks can start while Openfall is open. I’ll still ask before risky steps, even in auto mode."
      alert.addButton(withTitle: "Turn On").keyEquivalent = ""
      alert.addButton(withTitle: "Cancel").keyEquivalent = "\u{1b}"
      guard Self.warns(alert), running.isEmpty, run == nil else { return }
    }
    dropWarm()
    setupDefaults.set(!automatic, forKey: "openfall.automatic")
    onAuto()
    resetAutomatic()
  }

  func resetAutomatic() {
    laterTimer?.invalidate()
    laterTimer = nil
    signals = nil
    island.watching = false
    guard automatic else { timers = true; planLater(); return }
    guard askLater(["resume"]) == "Ready" else { show("Couldn’t resume automatic tasks."); return }
    signals = Signals()
    planLater()
  }

  static func quiet(_ typingAgo: Double, call: Bool, fullScreen: Bool) -> Bool {
    typingAgo >= 3 && !call && !fullScreen
  }

  var quietForTask: Bool {
    #if CHECK_UI
    return true
    #else
    return Self.quiet(CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: .keyDown),
                      call: SoundUse.now().call, fullScreen: NSApp.currentSystemPresentationOptions.contains(.fullScreen))
    #endif
  }
}

// One set of subscriptions for the current list. No event payload becomes a request.
final class Signals {
  struct Hit: Equatable { let id: Int; var inode: UInt64 = 0 }
  var pending = [Hit]()
  private var rows = [Composer.Due]()
  private var remove = [() -> Void]()
  private var receive: (Hit) -> Void = { _ in }
  private var plugged = false
  private var generation = 0
  deinit { for cancel in remove { cancel() } }

  func update(_ all: [Composer.Due], _ owner: Composer) {
    let next = all.filter { !$0.kind.isEmpty && !$0.paused }
    pending.removeAll { hit in !next.contains { $0.id == hit.id } }
    guard rows.map(\.id) != next.map(\.id) else { return }
    rows = next
    generation += 1
    for cancel in remove { cancel() }
    remove = []
    receive = { [weak owner, weak self] hit in
      guard let owner, let self, owner.signals === self, !owner.running.contains(where: { $0.automatic }),
        !owner.laterStarts, owner.now >= owner.suppressUntil, self.pending.filter({ $0.id == hit.id }).count < 13 else { return }
      self.pending.append(hit)
      owner.wakeLater(in: 0.2)
    }
    #if !CHECK_UI
    let kinds = Set(rows.map(\.kind))
    for (kind, note) in [("open", NSWorkspace.didLaunchApplicationNotification), ("quit", NSWorkspace.didTerminateApplicationNotification)] where kinds.contains(kind) {
      observe(NSWorkspace.shared.notificationCenter, note) { [weak self] n in
        guard let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication, let name = app.localizedName else { return }
        self?.send(kind, name)
      }
    }
    if !kinds.isDisjoint(with: ["display", "undisplay"]) {
      var count = NSScreen.screens.count
      observe(.default, NSApplication.didChangeScreenParametersNotification) { [weak self] _ in
        let n = NSScreen.screens.count
        if n != count { self?.send(n > count ? "display" : "undisplay"); count = n }
      }
    }
    if !kinds.isDisjoint(with: ["online", "offline"]) {
      let monitor = NWPathMonitor()
      var last: Bool?
      monitor.pathUpdateHandler = { [weak self, generation] path in
        guard let self, generation == self.generation else { return }
        let up = path.status == .satisfied
        if let last, last != up { self.send(up ? "online" : "offline") }
        last = up
      }
      monitor.start(queue: .main)
      remove.append { monitor.cancel() }
    }
    if !kinds.isDisjoint(with: ["power", "battery"]) {
      plugged = Self.onPower()
      let callback: IOPowerSourceCallbackType = { ptr in
        guard let ptr else { return }
        let s = Unmanaged<Signals>.fromOpaque(ptr).takeUnretainedValue()
        let up = Signals.onPower()
        if up != s.plugged { s.plugged = up; s.send(up ? "power" : "battery") }
      }
      if let source = IOPSNotificationCreateRunLoopSource(callback, Unmanaged.passUnretained(self).toOpaque())?.takeRetainedValue() {
        CFRunLoopAddSource(CFRunLoopGetMain(), source, .commonModes)
        remove.append { CFRunLoopSourceInvalidate(source) }
      }
    }
    for row in rows where row.kind == "file" {
      if !folder(row) { owner.show("Couldn’t watch that folder.") }
    }
    #endif
  }

  func send(_ kind: String, _ name: String = "") {
    for row in rows where row.kind == kind && row.name.caseInsensitiveCompare(name) == .orderedSame { receive(Hit(id: row.id)) }
  }

  private static func onPower() -> Bool {
    guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(), let type = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() else { return false }
    return type as String == kIOPSACPowerValue
  }

  private func observe(_ center: NotificationCenter, _ name: Notification.Name, _ block: @escaping (Notification) -> Void) {
    let observer = center.addObserver(forName: name, object: nil, queue: .main, using: block)
    remove.append { center.removeObserver(observer) }
  }

  // Only remember identities, never names or contents. An existing file changing size isn't an arrival.
  private func folder(_ row: Composer.Due) -> Bool {
    guard !row.name.isEmpty, !row.name.hasPrefix("."), !row.name.contains("/") else { return false }
    let url = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent(row.name)
    let fd = open(url.path, O_EVTONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
    guard fd >= 0 else { return false }
    func identities() -> Set<UInt64>? {
      var old = stat(), current = stat()
      guard fstat(fd, &old) == 0, lstat(url.path, &current) == 0, old.st_dev == current.st_dev, old.st_ino == current.st_ino,
        let names = try? FileManager.default.contentsOfDirectory(atPath: url.path) else { return nil }
      var ids = Set<UInt64>()
      for name in names where !name.hasPrefix(".") && (row.suffix.isEmpty || (name as NSString).pathExtension.lowercased() == row.suffix) {
        var info = stat()
        if fstatat(fd, name, &info, AT_SYMLINK_NOFOLLOW) == 0, info.st_mode & S_IFMT == S_IFREG { ids.insert(info.st_ino) }
      }
      return ids
    }
    guard var seen = identities() else { close(fd); return false }
    let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.write, .rename, .delete], queue: .main)
    source.setEventHandler { [weak self, generation] in
      guard let self, generation == self.generation, let now = identities() else { return }
      let arrivals = now.subtracting(seen)
      seen = now
      for id in arrivals.prefix(13) { self.receive(Hit(id: row.id, inode: id)) }
    }
    source.setCancelHandler { close(fd) }
    remove.append { source.cancel() }
    source.resume()
    return true
  }
}
