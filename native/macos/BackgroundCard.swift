import AppKit
import Foundation

/// Plain-data state for a background web task preview card (mirrors `crates/desktop/src/ui/cards.rs`).
enum BgCardState: Equatable {
  case waiting, running, pausedForUser, done, stopped, blocked
}

struct BgCard: Equatable {
  let id: String
  var title: String
  var step: String
  var url: String = ""
  var frameJPEG: Data? = nil
  var tint: NSColor?
  var cursor: CGPoint?
  var frameHash: UInt64 = 0
  var lastFrameMs: UInt64 = 0
  var state: BgCardState
  var answer: String? = nil
  var sources: [String] = []
  /// No bigger than what there is to see: without a page there is no empty box for one.
  var height: CGFloat { answer != nil ? 176 : frameJPEG != nil ? 240 : 86 }
}

enum BgCardEvent: Equatable {
  case cursor(id: String, point: CGPoint)
  case start(id: String, title: String, step: String)
  case update(id: String, step: String, url: String, frameJPEG: Data?)
  case paused(id: String, url: String)
  case resumed(id: String)
  case gone(id: String)
  case done(id: String, ok: Bool, answer: String, sources: [String])
}

struct BgCardDeck {
  static let minFrameIntervalMs: UInt64 = 400
  var cards: [BgCard] = []

  static func fnv1a(_ data: Data) -> UInt64 {
    var h: UInt64 = 14695981039346656037
    for b in data {
      h ^= UInt64(b)
      h = h &* 1099511628211
    }
    return h
  }

  static func parseWire(_ line: String) -> BgCardEvent? {
    guard line.hasPrefix("\u{1}bg ") else { return nil }
    let rest = line.dropFirst(4)
    guard let sp = rest.firstIndex(of: " ") else { return nil }
    let kind = String(rest[..<sp])
    let jsonStr = String(rest[rest.index(after: sp)...])
    guard let data = jsonStr.data(using: .utf8),
          let v = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
          let id = v["id"] as? String else { return nil }
    switch kind {
    case "cursor":
      guard let x = v["x"] as? Double, let y = v["y"] as? Double else { return nil }
      return .cursor(id: id, point: CGPoint(x: x, y: y))
    case "start":
      return .start(id: id, title: (v["title"] as? String) ?? "Background task", step: (v["step"] as? String) ?? "Starting…")
    case "update":
      let frame = (v["frame"] as? String).flatMap { Data(base64Encoded: $0) }
      return .update(id: id, step: (v["step"] as? String) ?? "", url: (v["url"] as? String) ?? "", frameJPEG: frame)
    case "paused":
      return .paused(id: id, url: (v["url"] as? String) ?? "")
    case "resumed":
      return .resumed(id: id)
    case "gone":
      return .gone(id: id)
    case "done":
      return .done(
        id: id,
        ok: (v["ok"] as? Bool) ?? false,
        answer: (v["answer"] as? String) ?? "",
        sources: (v["sources"] as? [String]) ?? []
      )
    default:
      return nil
    }
  }

  func card(_ id: String) -> BgCard? {
    cards.first { $0.id == id }
  }

  mutating func addWaiting(id: String, title: String) {
    if let i = cards.firstIndex(where: { $0.id == id }) {
      cards[i].title = title
      cards[i].state = .waiting
      cards[i].step = "Waiting in line…"
    } else {
      cards.append(BgCard(id: id, title: title, step: "Waiting in line…", state: .waiting))
    }
  }

  @discardableResult
  mutating func apply(_ event: BgCardEvent, nowMs: UInt64) -> Bool {
    switch event {
    case let .cursor(id, point):
      guard let i = cards.firstIndex(where: { $0.id == id }) else { return false }
      cards[i].cursor = point
      return true
    case let .start(id, title, step):
      if let i = cards.firstIndex(where: { $0.id == id }) {
        cards[i].title = title
        cards[i].step = step
        cards[i].state = .running
        cards[i].answer = nil
      } else {
        cards.append(BgCard(id: id, title: title, step: step, state: .running))
      }
      return true
    case let .update(id, step, url, frameJPEG):
      let i: Int
      if let existing = cards.firstIndex(where: { $0.id == id }) {
        i = existing
      } else {
        cards.append(BgCard(id: id, title: "Background task", step: "", state: .running))
        i = cards.count - 1
      }
      var changed = false
      if !step.isEmpty && cards[i].step != step {
        cards[i].step = step
        changed = true
      }
      if !url.isEmpty && cards[i].url != url {
        cards[i].url = url
        changed = true
      }
      if let data = frameJPEG, !data.isEmpty {
        let h = Self.fnv1a(data)
        let elapsed = nowMs >= cards[i].lastFrameMs ? nowMs - cards[i].lastFrameMs : 0
        if h != cards[i].frameHash && (cards[i].frameJPEG == nil || elapsed >= Self.minFrameIntervalMs) {
          cards[i].frameHash = h
          cards[i].lastFrameMs = nowMs
          cards[i].frameJPEG = data
          changed = true
        }
      }
      return changed
    case let .paused(id, url):
      guard let i = cards.firstIndex(where: { $0.id == id }) else { return false }
      cards[i].state = .pausedForUser
      cards[i].step = "Waiting for you…"
      if !url.isEmpty { cards[i].url = url }
      return true
    case let .resumed(id):
      guard let i = cards.firstIndex(where: { $0.id == id }) else { return false }
      cards[i].state = .running
      cards[i].step = "Continuing…"
      return true
    case let .gone(id):
      guard card(id) != nil else { return false }
      dismiss(id)
      return true
    case let .done(id, ok, answer, sources):
      guard let i = cards.firstIndex(where: { $0.id == id }) else { return false }
      let bot = answer.lowercased().contains("bot check")
      cards[i].state = ok ? .done : (bot ? .blocked : .stopped)
      cards[i].step = ok ? "Done" : (bot ? "Bot check — click to handle" : "Stopped")
      cards[i].answer = answer
      cards[i].sources = sources
      return true
    }
  }

  mutating func markStopped(_ id: String) {
    guard let i = cards.firstIndex(where: { $0.id == id }) else { return }
    cards[i].state = .stopped
    cards[i].step = "Stopped"
  }

  mutating func dismiss(_ id: String) {
    cards.removeAll { $0.id == id }
  }

  /// Stacked lower-right rectangles in Cocoa coordinates (origin at bottom-left of `visible`).
  func layoutRects(in visible: NSRect, width: CGFloat = 280, margin: CGFloat = 16, gap: CGFloat = 10) -> [(String, NSRect)] {
    let x = max(visible.minX + margin, visible.maxX - width - margin)
    var y = visible.minY + margin
    var out: [(String, NSRect)] = []
    for card in cards {
      let height = card.height
      if y + height > visible.maxY - margin { break }
      out.append((card.id, NSRect(x: x, y: y, width: width, height: height)))
      y += height + gap
    }
    return out
  }
}

/// Floating non-focusing preview panel for one background web task.
final class BgCardPanel: NSPanel {
  override var canBecomeKey: Bool { false }
  override var canBecomeMain: Bool { false }

  private let cursor = NSView(frame: NSRect(x: 0,y: 0,width: 10,height: 10))
  private let titleLabel = NSTextField(labelWithString: "")
  private let stepLabel = NSTextField(labelWithString: "")
  private let previewImage = NSImageView()
  private let answerLabel = NSTextField(wrappingLabelWithString: "")
  private let actionButton = NSButton(title: "Open", target: nil, action: nil)
  private let stopButton = NSButton(title: "Stop", target: nil, action: nil)
  private var cardId = ""
  private var currentUrl = ""
  private var currentState: BgCardState = .running
  var onStop: ((String) -> Void)?
  var onTakeOver: ((String, String) -> Void)?
  var onGiveBack: ((String) -> Void)?
  var onDismiss: ((String) -> Void)?

  init() {
    super.init(
      contentRect: NSRect(x: 0, y: 0, width: 280, height: 176),
      styleMask: [.borderless, .nonactivatingPanel],
      backing: .buffered,
      defer: false
    )
    level = .floating
    isOpaque = false
    backgroundColor = .clear
    hasShadow = true
    hidesOnDeactivate = false
    collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
    sharingType = ProcessInfo.processInfo.environment["OPENFALL_OVERLAY_IN_CAPTURES"] == "1" ? .readOnly : .none

    let root = NSVisualEffectView(frame: NSRect(x: 0, y: 0, width: 280, height: 176))
    root.material = .hudWindow
    root.blendingMode = .behindWindow
    root.state = .active
    root.wantsLayer = true
    root.layer?.cornerRadius = 12
    root.layer?.masksToBounds = true
    contentView = root

    titleLabel.font = .systemFont(ofSize: 12, weight: .semibold)
    titleLabel.lineBreakMode = .byTruncatingTail
    titleLabel.frame = NSRect(x: 10, y: 150, width: 200, height: 18)

    stopButton.bezelStyle = .rounded
    stopButton.controlSize = .small
    stopButton.frame = NSRect(x: 216, y: 147, width: 54, height: 22)
    stopButton.target = self
    stopButton.action = #selector(stopClicked)

    stepLabel.font = .systemFont(ofSize: 11)
    stepLabel.textColor = .secondaryLabelColor
    stepLabel.lineBreakMode = .byTruncatingTail
    stepLabel.frame = NSRect(x: 10, y: 130, width: 260, height: 16)

    previewImage.imageScaling = .scaleProportionallyUpOrDown
    previewImage.wantsLayer = true
    previewImage.layer?.cornerRadius = 6
    previewImage.layer?.masksToBounds = true
    previewImage.layer?.backgroundColor = NSColor.black.withAlphaComponent(0.06).cgColor
    previewImage.addSubview(cursor)
    cursor.wantsLayer = true
    cursor.layer?.cornerRadius = 5
    cursor.layer?.borderWidth = 1.5
    cursor.layer?.borderColor = NSColor.black.cgColor
    cursor.isHidden = true
    previewImage.frame = NSRect(x: 10, y: 36, width: 260, height: 90)

    answerLabel.font = .systemFont(ofSize: 11)
    answerLabel.maximumNumberOfLines = 5
    answerLabel.frame = NSRect(x: 10, y: 36, width: 260, height: 90)
    answerLabel.isHidden = true

    actionButton.bezelStyle = .rounded
    actionButton.controlSize = .small
    actionButton.frame = NSRect(x: 10, y: 8, width: 110, height: 22)
    actionButton.target = self
    actionButton.action = #selector(actionClicked)

    // The head stays at the top, and what is between it and the button takes the rest.
    for v in [titleLabel, stopButton, stepLabel] { v.autoresizingMask = .minYMargin }
    for v in [previewImage, answerLabel] { v.autoresizingMask = .height }
    for v in [titleLabel, stopButton, stepLabel, previewImage, answerLabel, actionButton] {
      root.addSubview(v)
    }
  }

  func update(_ card: BgCard) {
    cardId = card.id
    currentUrl = card.url
    currentState = card.state
    titleLabel.stringValue = card.title
    titleLabel.drawsBackground = card.tint != nil
    titleLabel.backgroundColor = card.tint
    titleLabel.textColor = card.tint == nil ? .labelColor : .black
    cursor.isHidden = true
    stepLabel.stringValue = card.step
    if let data = card.frameJPEG, let img = NSImage(data: data) {
      previewImage.image = img
      if let p = card.cursor, let tint = card.tint, img.size.width > 0, img.size.height > 0 {
        let box = previewImage.bounds
        let scale = min(box.width/img.size.width, box.height/img.size.height)
        cursor.setFrameOrigin(CGPoint(x: box.midX + (p.x-0.5)*scale*img.size.width-5,
                                      y: box.midY + (previewImage.isFlipped ? p.y-0.5 : 0.5-p.y)*scale*img.size.height-5))
        cursor.layer?.backgroundColor = tint.cgColor
        cursor.isHidden = false
      }
    }
    if let ans = card.answer {
      let srcLine = card.sources.isEmpty ? "" : "\n" + card.sources.joined(separator: "\n")
      answerLabel.stringValue = Bubble.words(ans) + srcLine
      answerLabel.isHidden = false
      previewImage.isHidden = true
    } else {
      answerLabel.isHidden = true
      previewImage.isHidden = card.frameJPEG == nil
    }
    switch card.state {
    case .running, .waiting:
      stopButton.title = "Stop"
      actionButton.title = "Open page"
      actionButton.isHidden = card.url.isEmpty
    case .pausedForUser:
      stopButton.title = "Stop"
      actionButton.title = "Give back"
      actionButton.isHidden = false
    case .done, .stopped, .blocked:
      stopButton.title = "Close"
      actionButton.title = "Open page"
      actionButton.isHidden = card.url.isEmpty
    }
  }

  @objc private func stopClicked() {
    switch currentState {
    case .running, .waiting, .pausedForUser:
      onStop?(cardId)
    case .done, .stopped, .blocked:
      onDismiss?(cardId)
    }
  }

  @objc private func actionClicked() {
    if currentState == .pausedForUser {
      onGiveBack?(cardId)
    } else if !currentUrl.isEmpty {
      onTakeOver?(cardId, currentUrl)
    }
  }
}

final class BgCardController {
  var deck = BgCardDeck()
  private var panels: [String: BgCardPanel] = [:]
  private let onStop: (String) -> Void
  private let onTakeOver: (String, String) -> Void
  private let onGiveBack: (String) -> Void
  private let clockMs: () -> UInt64
  /// A task works in front: what is finished steps aside until it is over, and the rest lets its clicks through.
  private(set) var aside = false

  init(
    onStop: @escaping (String) -> Void,
    onTakeOver: @escaping (String, String) -> Void,
    onGiveBack: @escaping (String) -> Void,
    clockMs: @escaping () -> UInt64 = { UInt64(ProcessInfo.processInfo.systemUptime * 1000) }
  ) {
    self.onStop = onStop
    self.onTakeOver = onTakeOver
    self.onGiveBack = onGiveBack
    self.clockMs = clockMs
  }

  func addWaiting(id: String, title: String) {
    deck.addWaiting(id: id, title: title)
    syncPanels()
  }

  @discardableResult
  func handleWire(_ line: String, worker: Work? = nil) -> Bool {
    guard let ev = BgCardDeck.parseWire(line) else { return false }
    let changed = deck.apply(ev, nowMs: clockMs())
    if let worker, let i = deck.cards.firstIndex(where: { $0.id == worker.id }) {
      deck.cards[i].title = worker.shortLabel
      deck.cards[i].tint = worker.tint
    }
    if changed { syncPanels() }
    return changed
  }

  func markStopped(_ id: String) {
    deck.markStopped(id)
    syncPanels()
  }

  /// The task is over without a last word (stopped, or it crashed): its card never stays "running".
  func ended(_ id: String) {
    guard let state = deck.card(id)?.state, [.waiting, .running, .pausedForUser].contains(state) else { return }
    markStopped(id)
  }

  func dismiss(_ id: String) {
    deck.dismiss(id)
    syncPanels()
  }

  func stepAside(_ on: Bool) {
    guard aside != on else { return }
    aside = on
    syncPanels()
  }
  /// Work in progress stays in sight. What is finished is a window like any other, and covers nothing for long.
  static func level(_ state: BgCardState, aside: Bool) -> NSWindow.Level {
    let over = [.done, .stopped, .blocked].contains(state)
    return over ? .normal : aside ? .screenSaver : .floating
  }

  func closeAll() {
    deck.cards.removeAll()
    syncPanels()
  }

  private func syncPanels() {
    #if !CHECK_UI
    let screen = NSScreen.main?.visibleFrame ?? NSScreen.screens.first?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1280, height: 800)
    let rects = deck.layoutRects(in: screen)
    let shown = rects.filter { id, _ in !aside || ![.done, .stopped, .blocked].contains(deck.card(id)?.state) }
    let activeIds = Set(shown.map(\.0))
    for (id, panel) in panels where !activeIds.contains(id) {
      panel.orderOut(nil)
      panels.removeValue(forKey: id)
    }
    for (id, rect) in shown {
      guard let card = deck.card(id) else { continue }
      let panel = panels[id] ?? {
        let p = BgCardPanel()
        p.onStop = { [weak self] cid in self?.onStop(cid) }
        p.onTakeOver = { [weak self] cid, url in self?.onTakeOver(cid, url) }
        p.onGiveBack = { [weak self] cid in self?.onGiveBack(cid) }
        p.onDismiss = { [weak self] cid in self?.dismiss(cid) }
        panels[id] = p
        return p
      }()
      panel.setFrame(rect, display: false)
      panel.update(card)
      panel.level = Self.level(card.state, aside: aside)
      panel.ignoresMouseEvents = aside
      panel.display()
      if !panel.isVisible { panel.orderFrontRegardless() }
    }
    #endif
  }
}
