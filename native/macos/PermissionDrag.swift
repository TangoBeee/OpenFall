import AppKit

// Only the running bundle is offered, on the drag pasteboard. No selection,
// general clipboard, simulated input, or attempt to alter a privacy setting.
final class AppDrag: NSView, NSDraggingSource {
  private let url = Bundle.main.bundleURL
  private lazy var icon = NSWorkspace.shared.icon(forFile: url.path)
  private(set) var dragging = false
  var onDrop: (() -> Void)?
  var dragURL: NSURL? {
    guard url.isFileURL, url.pathExtension == "app",
          FileManager.default.fileExists(atPath: url.path) else { return nil }
    return url as NSURL
  }
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
  override func hitTest(_ point: NSPoint) -> NSView? {
    !isHidden && frame.contains(point) ? self : nil
  }
  override func draw(_ dirtyRect: NSRect) {
    if dragging { return }
    icon.draw(in: NSRect(x: 9, y: 8, width: 36, height: 36))
  }
  override func resetCursorRects() { addCursorRect(bounds, cursor: .openHand) }
  override func mouseDown(with event: NSEvent) {}
  override func mouseDragged(with event: NSEvent) {
    guard !isHidden, !dragging, let file = dragURL else { return }
    let item = NSDraggingItem(pasteboardWriter: file)
    let pt = convert(event.locationInWindow, from: nil)
    item.setDraggingFrame(NSRect(x: pt.x-20, y: pt.y-20, width: 40, height: 40), contents: icon)
    dragging = true
    needsDisplay = true
    beginDraggingSession(with: [item], event: event, source: self)
  }
  func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation {
    context == .outsideApplication ? [.copy, .link, .generic] : []
  }
  func draggingSession(_ session: NSDraggingSession, endedAt point: NSPoint, operation: NSDragOperation) {
    dragging = false
    needsDisplay = true
    if !operation.isEmpty { onDrop?() }
  }
}

final class PermissionDrag {
  let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 332, height: 52),
                      styleMask: [.borderless,.nonactivatingPanel], backing: .buffered, defer: false)
  let source = AppDrag(frame: NSRect(x: 0, y: 0, width: 294, height: 52))
  private let confirmation = NSTextField(labelWithString:"")
  private let indicator = NSImageView()
  private var timer: Timer?
  private let key: String
  private var started = ProcessInfo.processInfo.systemUptime
  private var seen = false
  private let dismiss: () -> Void

  init(key: String, dismiss: @escaping () -> Void) {
    self.key = key
    self.dismiss = dismiss
    panel.hidesOnDeactivate = false
    panel.level = .floating
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    panel.isOpaque = false
    panel.backgroundColor = .clear
    panel.hasShadow = true
    let view = NSView(frame: NSRect(origin: .zero, size: panel.frame.size))
    panel.contentView = view
    view.appearance = NSAppearance(named: .darkAqua)
    view.wantsLayer = true
    view.layer?.cornerRadius = 15
    view.layer?.backgroundColor = NSColor(white: 0.07, alpha: 0.98).cgColor
    view.layer?.borderWidth = 0.7
    view.layer?.borderColor = NSColor.white.withAlphaComponent(0.23).cgColor
    view.addSubview(source)
    source.onDrop = { [weak self] in self?.acceptedDrop() }
    indicator.frame = NSRect(x:266,y:15,width:22,height:22)
    indicator.image = NSImage(systemSymbolName:"arrow.down",accessibilityDescription:"Drop below")
    indicator.contentTintColor = NSColor(white:0.94,alpha:1)
    indicator.wantsLayer = true
    view.addSubview(indicator)
    if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
      let cue = CABasicAnimation(keyPath:"transform.translation.y")
      cue.fromValue = 2
      cue.toValue = -3
      cue.duration = 0.65
      cue.autoreverses = true
      cue.repeatCount = 4
      cue.timingFunction = CAMediaTimingFunction(name:.easeInEaseOut)
      indicator.layer?.add(cue,forKey:"direction")
    }
    confirmation.frame = NSRect(x:16,y:15,width:245,height:21)
    confirmation.font = .systemFont(ofSize:13,weight:.medium)
    confirmation.textColor = .white
    confirmation.isHidden = true
    view.addSubview(confirmation)
    let permission = key == "Accessibility" ? "Accessibility" : "Screen Recording"
    source.toolTip = "Drag Openfall.app to the " + permission + " list, then turn it on."
    source.setAccessibilityLabel(source.toolTip)
    for (title, y, size) in [("Drag and drop in Settings", 26, 13), ("Openfall → " + permission + " list", 9, 11)] {
      let text = NSTextField(labelWithString: title)
      text.frame = NSRect(x: 54, y: y, width: 208, height: 17)
      text.textColor = NSColor(white: 0.98, alpha: y == 26 ? 1 : 0.72)
      text.font = .systemFont(ofSize: CGFloat(size), weight: y == 26 ? .semibold : .regular)
      source.addSubview(text)
    }
    let close = Control(frame: NSRect(x: 295, y: 10, width: 30, height: 32))
    close.isBordered = false
    close.image = NSImage(systemSymbolName: "xmark.circle.fill", accessibilityDescription: "Close helper")
    close.target = self
    close.action = #selector(stop)
    view.addSubview(close)
  }

  func acceptedDrop() {
    source.isHidden = true
    confirmation.stringValue = "Turn on Openfall in Settings"
    confirmation.isHidden = false
    indicator.layer?.removeAllAnimations()
    indicator.image = NSImage(systemSymbolName:"switch.2",accessibilityDescription:"Waiting for permission")
    if !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
      let fade = CABasicAnimation(keyPath:"opacity")
      fade.fromValue = 0
      fade.toValue = 1
      fade.duration = 0.2
      confirmation.wantsLayer = true
      confirmation.layer?.add(fade,forKey:"hint")
    }
  }

  func start() {
    timer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in self?.update() }
    timer?.tolerance = 0.05
    update()
  }
  @objc func stop() {
    timer?.invalidate()
    timer = nil
    panel.orderOut(nil)
    dismiss()
  }
  deinit { timer?.invalidate() }

  // Window bounds only, available before the user has granted Accessibility.
  static func settingsFrame(_ pid: pid_t) -> NSRect? {
    guard let top = NSScreen.screens.first?.frame.maxY,
          let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String:Any]]
    else { return nil }
    return windows.compactMap { row -> NSRect? in
      guard row[kCGWindowOwnerPID as String] as? Int32 == pid,
            row[kCGWindowLayer as String] as? Int == 0,
            let bounds = row[kCGWindowBounds as String] as? [String:Any],
            let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
            rect.width >= 450, rect.height >= 320 else { return nil }
      return NSRect(x: rect.minX, y: top-rect.maxY, width: rect.width, height: rect.height)
    }.max { $0.width*$0.height < $1.width*$1.height }
  }
  static func position(_ frame:NSRect, visible:NSRect, size:NSSize) -> NSPoint {
    let center = frame.midX + min(110,frame.width * 0.15)
    let x = max(visible.minX+4, min(center-size.width/2,visible.maxX-size.width-4))
    // Inside the upper edge of Settings, below its toolbar.
    let y = min(frame.maxY - 55 - size.height,visible.maxY-size.height-5)
    return NSPoint(x:x.rounded(), y:max(visible.minY+4,y).rounded())
  }
  private func update() {
    if source.dragging { return }
    let elapsed = ProcessInfo.processInfo.systemUptime - started
    if elapsed > 120 || (key == "Accessibility" ? AXIsProcessTrusted() : CGPreflightScreenCaptureAccess()) {
      stop()
      return
    }
    guard let app = NSWorkspace.shared.frontmostApplication,
          app.bundleIdentifier == "com.apple.systempreferences" else {
      if seen || elapsed > 6 { stop() }
      return
    }
    seen = true
    let frame = Self.settingsFrame(app.processIdentifier)
    let screen = NSScreen.screens.max { a,b in
      guard let f = frame else {return false}
      let x = a.frame.intersection(f), y = b.frame.intersection(f)
      return x.width*x.height < y.width*y.height
    }
    guard let visible = screen?.visibleFrame else { return }
    let pt = Self.position(frame ?? visible, visible: visible, size: panel.frame.size)
    if panel.frame.origin != pt { panel.setFrameOrigin(pt) }
    if !panel.isVisible {panel.orderFrontRegardless()}
  }
}

extension Composer {
  func showDragHelp(_ key: String) {
    dragHelp?.stop()
    let wasVisible = panel.isVisible
    let hadChecklist = accessPanel != nil
    if hadChecklist { accessPanel?.orderOut(nil) }
    panel.orderOut(nil)
    let help = PermissionDrag(key:key) { [weak self] in
      guard let self else { return }
      self.dragHelp = nil
      if wasVisible, !self.away { self.unhide() }
      if hadChecklist { self.refreshAccess(); self.accessPanel?.orderFrontRegardless() }
    }
    dragHelp = help
    help.start()
  }
}
