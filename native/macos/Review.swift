import AppKit

// The review helper has no network connection. Rust owns expiry and cancellation.
final class DecisionButton: NSButton {
  override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
final class Review: NSObject {
  let panel = NSPanel(
    contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered,
    defer: false)
  let view = NSView()
  let request: [String: String]
  var heading = DecisionButton()
  let start = ProcessInfo.processInfo.systemUptime
  init(_ data: [String: String]) {
    request = data
    super.init()
    panel.backgroundColor = .clear
    panel.isOpaque = false
    panel.level = .statusBar
    panel.hidesOnDeactivate = false
    panel.isMovable = false
    panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
    view.wantsLayer = true
    view.layer?.backgroundColor = NSColor(white: 0.09, alpha: 1).cgColor
    view.layer?.cornerRadius = 17
    view.layer?.masksToBounds = true
    panel.contentView = view
    layout()
    panel.orderFrontRegardless()
    let t = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in self?.tick() }
    t.tolerance = 0.1
  }
  func tick() {
    let left = 45 - Int(ProcessInfo.processInfo.systemUptime - start)
    if left <= 0 || getppid() == 1 { exit(1) }
    heading.title = "\(left)s"
  }
  func control(_ name: String, _ action: Selector?, _ x: CGFloat, _ y: CGFloat, _ width: CGFloat)
    -> DecisionButton
  {
    let button = DecisionButton(frame: NSRect(x: x, y: y, width: width, height: 36))
    button.title = name
    button.target = self
    button.action = action
    button.isBordered = false
    button.font = .systemFont(ofSize: 14, weight: .semibold)
    button.appearance = NSAppearance(named: .darkAqua)
    button.wantsLayer = true
    button.layer?.cornerRadius = 12
    view.addSubview(button)
    return button
  }
  func preview() -> NSImage? {
    guard request["title"] == "Allow browser action?",
      let line = request["detail"]?.components(separatedBy: "\n").last,
      line.hasPrefix("Preview: ") else { return nil }
    let path = String(line.dropFirst(9))
    let file = URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL
    let folder = file.deletingLastPathComponent()
    let manager = FileManager.default
    let data = manager.urls(for: .applicationSupportDirectory, in: .userDomainMask).first?.appendingPathComponent("Openfall")
    let roots = [data, manager.temporaryDirectory].compactMap { $0?.resolvingSymlinksInPath().standardizedFileURL.path }
    guard file.path == path, file.lastPathComponent == "review.png",
      folder.lastPathComponent.range(of: "^browser-[0-9a-f]{16}$", options: .regularExpression) != nil,
      roots.contains(folder.deletingLastPathComponent().path),
      let bytes = try? Data(contentsOf: file), bytes.starts(with: [137,80,78,71,13,10,26,10]) else { return nil }
    return NSImage(data: bytes)
  }
  /// The question large, what it is about below it, both to be read completely.
  func words() -> NSAttributedString {
    let title = request["title"] ?? "", detail = request["detail"] ?? ""
    let lines = NSMutableParagraphStyle()
    lines.lineBreakMode = .byWordWrapping
    lines.paragraphSpacing = 3
    let all = NSMutableAttributedString(string: title + "\n", attributes: [.font: NSFont.systemFont(ofSize: 17, weight: .semibold), .foregroundColor: NSColor.white, .paragraphStyle: lines])
    // In an address every letter has to be told from its neighbours.
    let address = title.contains("website") || title.contains("browser")
    all.append(NSAttributedString(string: detail, attributes: [
      .font: address ? NSFont.monospacedSystemFont(ofSize: 13, weight: .regular) : .systemFont(ofSize: 13.5),
      .foregroundColor: NSColor(white: 1, alpha: 0.82), .paragraphStyle: lines,
    ]))
    return all
  }
  func layout() {
    guard let screen = NSScreen.screens.first(where: { NSMouseInRect(NSEvent.mouseLocation, $0.frame, false) }) ?? NSScreen.screens.first else { exit(1) }
    let frame = screen.visibleFrame
    let w: CGFloat = min(440, frame.width)
    let words = words(), picture = preview()
    let needs = words.boundingRect(with: NSSize(width: w - 46, height: .greatestFiniteMagnitude), options: [.usesLineFragmentOrigin, .usesFontLeading]).height
    let height = ceil(needs) + 6, image: CGFloat = picture == nil ? 0 : 136
    // As high as its text; a very long one scrolls.
    let h = min(height + image + 82, 410, frame.height - 54)
    panel.setFrame(
      NSRect(x: frame.midX - w / 2, y: frame.maxY - h - 54, width: w, height: h), display: true)
    if let picture {
      let shown = NSImageView(frame: NSRect(x: 18, y: h - 16 - 130, width: w - 36, height: 130))
      shown.imageScaling = .scaleProportionallyDown
      shown.image = picture
      view.addSubview(shown)
    }
    let scroll = NSScrollView(frame: NSRect(x: 18, y: 62, width: w - 36, height: h - image - 78))
    scroll.drawsBackground = false
    scroll.hasVerticalScroller = height > h - image - 78
    scroll.autohidesScrollers = false
    let text = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
    text.isEditable = false
    text.isSelectable = false
    text.drawsBackground = false
    text.isHorizontallyResizable = false
    text.autoresizingMask = [.width]
    text.maxSize = NSSize(width: w, height: CGFloat.greatestFiniteMagnitude)
    text.textContainerInset = .zero
    text.textContainer?.containerSize = NSSize(width: scroll.contentSize.width, height: CGFloat.greatestFiniteMagnitude)
    text.textStorage?.setAttributedString(words)
    text.isVerticallyResizable = true
    text.textContainer?.widthTracksTextView = true
    scroll.documentView = text
    text.sizeToFit()
    view.addSubview(scroll)
    heading = control("45s", nil, w - 58, h - 40, 46)
    heading.font = .monospacedDigitSystemFont(ofSize: 12, weight: .medium)
    heading.isEnabled = false
    tick()
    let deny = control("Deny", #selector(reject), 14, 14, w / 2 - 19)
    deny.layer?.backgroundColor = NSColor(white: 0.18, alpha: 1).cgColor
    let allow = control("Allow once", #selector(approve), w / 2 + 5, 14, w / 2 - 19)
    allow.appearance = NSAppearance(named: .aqua)
    allow.layer?.backgroundColor = NSColor(white: 0.97, alpha: 1).cgColor
  }
  /// A click that was already on its way to what was here before is no answer.
  private var early: Bool { ProcessInfo.processInfo.systemUptime - start < 0.8 }
  @objc func reject() { if early { return }; exit(1) }
  @objc func approve() {
    if early { return }
    guard ProcessInfo.processInfo.systemUptime - start < 45 else { exit(1) }
    FileHandle.standardOutput.write(Data("allow\n".utf8))
    exit(0)
  }
}

@main struct ReviewMain {
  static func main() {
    guard
      let data = try? JSONDecoder().decode(
        [String: String].self, from: FileHandle.standardInput.readDataToEndOfFile()),
      data["detail"] != nil
    else { exit(1) }
    let app = NSApplication.shared
    app.setActivationPolicy(.accessory)
    let review = Review(data)
    withExtendedLifetime(review) { app.run() }
  }
}
