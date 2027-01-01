import AppKit
import Carbon

@main final class Agent {
  let keys = SummonShortcut()
  let defaults = UserDefaults(suiteName: ShortcutAgent.domain)!
  /// The app it lies in. macOS starts it by a path that is short by the app's own folder, so its arguments do not tell.
  let home = Agent.home(of: Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0]))
  var watching: DispatchSourceProcess?
  var location: DispatchSourceFileSystemObject?
  var pid: pid_t?

  /// The outermost app: the helper is a small one of its own inside it. In the same one macOS took the helper for
  /// Openfall itself, and "opened" that.
  static func home(of file: URL) -> URL {
    var (at, found) = (file, file.deletingLastPathComponent())
    while at.pathComponents.count > 1 { at.deleteLastPathComponent(); if at.pathExtension == "app" { found = at } }
    return found
  }

  static func main() {
    let agent = Agent()
    NSApplication.shared.setActivationPolicy(.prohibited)
    agent.start()
    withExtendedLifetime(agent) { NSApp.run() }
  }

  func start() {
    // Events on our bundle directory only. No read or write access.
    let fd = Darwin.open(home.path, O_EVTONLY)
    guard fd >= 0 else { exit(0) }
    let source = DispatchSource.makeFileSystemObjectSource(fileDescriptor: fd, eventMask: [.delete, .rename, .revoke], queue: .main)
    source.setEventHandler { exit(0) }
    source.setCancelHandler { Darwin.close(fd) }
    source.resume()
    location = source
    keys.dictate = { [weak self] down, time in
      if down, ShortcutAgent.availableHere, let front = NSWorkspace.shared.frontmostApplication {
        self?.open([ShortcutAgent.dictate, String(front.processIdentifier), String(time)])
      }
    }
    keys.action = { [weak self] in self?.open() }
    DistributedNotificationCenter.default().addObserver(self, selector: #selector(refresh),
      name: ShortcutAgent.claim, object: nil, suspensionBehavior: .deliverImmediately)
    NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(launched),
      name: NSWorkspace.didLaunchApplicationNotification, object: nil)
    NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(terminated),
      name: NSWorkspace.didTerminateApplicationNotification, object: nil)
    refresh()
  }

  @objc func terminated(_ note: Notification) {
    guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
      pid == app.processIdentifier else { return }
    reconcile(excluding: app.processIdentifier)
  }

  @objc func launched(_ note: Notification) {
    if let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
      app.bundleIdentifier == ShortcutAgent.domain { watch(app) }
  }

  func watch(_ app: NSRunningApplication) {
    guard app.processIdentifier != getpid() else { return }
    keys.remove()
    if pid != app.processIdentifier {
      watching?.cancel()
      let id = app.processIdentifier
      pid = id
      let source = DispatchSource.makeProcessSource(identifier: id, eventMask: .exit, queue: .main)
      source.setEventHandler { [weak self] in
        guard let self, self.pid == id else { return }
        self.reconcile(excluding: id)
      }
      watching = source
      source.resume()
    }
    DistributedNotificationCenter.default().postNotificationName(ShortcutAgent.released,
      object: String(app.processIdentifier), userInfo: nil, deliverImmediately: true)
  }

  /// Read from the file: asked for the app's bundle from inside it, macOS answers with the helper's own.
  func valid() -> Bool {
    defaults.synchronize()
    return ShortcutAgent.ownsCopy(enabled: defaults.bool(forKey: ShortcutAgent.enabled),
      registered: defaults.string(forKey: ShortcutAgent.path), location: home.path,
      identifier: NSDictionary(contentsOf: home.appendingPathComponent("Contents/Info.plist"))?["CFBundleIdentifier"] as? String)
  }

  @objc func refresh() { reconcile(excluding: nil) }

  func reconcile(excluding departed: pid_t?) {
    guard valid() else { exit(0) }
    if let app = NSRunningApplication.runningApplications(withBundleIdentifier: ShortcutAgent.domain).first(where: { $0.processIdentifier != getpid() && $0.processIdentifier != departed && !$0.isTerminated }) {
      watch(app)
    } else {
      watching?.cancel()
      watching = nil
      pid = nil
      keys.name = SummonShortcut.saved(defaults.string(forKey: "openfall.shortcut"))
      keys.dictation = !defaults.bool(forKey: ShortcutAgent.dictationOff)
      keys.register()
    }
  }

  func open(_ arguments: [String] = [ShortcutAgent.flag]) {
    guard valid() else { exit(0) }
    keys.press.opening()
    let config = NSWorkspace.OpenConfiguration()
    config.arguments = arguments
    config.createsNewApplicationInstance = false
    config.activates = false
    NSWorkspace.shared.openApplication(at: home, configuration: config) { app, _ in
      DispatchQueue.main.async {
        if let app, !app.isTerminated { self.watch(app) }
        else { self.refresh() }
      }
    }
  }
}
