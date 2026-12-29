import AppKit

/// Openfall's own pointer: one overlay process for the whole life of the app, so the
/// pointer is always on screen and never jumps between tasks. Engines started by the
/// bar send their pointer events through stderr ("\u{1}overlay {json}"); they arrive here.
final class CursorOverlay: @unchecked Sendable {
  static let shared = CursorOverlay()
  private let lock = NSLock()
  private var process: Process?
  private var input: FileHandle?
  private var receipts = [String: DispatchSemaphore]()
  private var onStop: (() -> Void)?

  var alive: Bool { lock.lock(); defer { lock.unlock() }; return process?.isRunning == true }

  /// Start the overlay if it is not running. After a while the pointer comes out of `from`, if that is there,
  /// and goes to `home`. `stop` runs on the main queue when the person presses Escape twice during a task.
  func start(home: CGPoint?, from: CGPoint? = nil, after: Double = 0, stop: @escaping () -> Void) {
    lock.lock(); defer { lock.unlock() }
    onStop = stop
    if process?.isRunning == true { return }
    guard let dir = Bundle.main.executableURL?.deletingLastPathComponent() else { return }
    let p = Process()
    p.executableURL = dir.appendingPathComponent("openfall-overlay")
    p.arguments = ["--persistent"]
    let inPipe = Pipe(), outPipe = Pipe()
    p.standardInput = inPipe
    p.standardOutput = outPipe
    p.standardError = FileHandle.nullDevice
    _ = fcntl(inPipe.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    var buffer = Data()
    outPipe.fileHandleForReading.readabilityHandler = { [weak self] h in
      let chunk = h.availableData
      if chunk.isEmpty { h.readabilityHandler = nil; return }
      buffer.append(chunk)
      while let nl = buffer.firstIndex(of: 10) {
        let line = String(decoding: buffer[buffer.startIndex..<nl], as: UTF8.self)
        buffer.removeSubrange(buffer.startIndex...nl)
        if line.hasPrefix("marked ") { self?.marked(String(line.dropFirst(7))) }
        if line.trimmingCharacters(in: .whitespaces) == "stop" {
          DispatchQueue.main.async { self?.stopHandler()?() }
        }
      }
    }
    do { try p.run() } catch { return }
    process = p
    input = inPipe.fileHandleForWriting
    if let home {
      let out = from.map { #","from":[\#(Int($0.x)),\#(Int($0.y))],"after":\#(String(format: "%.2f", after))"# } ?? ""
      writeLocked(#"{"ev":"home","at":[\#(Int(home.x)),\#(Int(home.y))]\#(out)}"#)
    }
  }

  private func stopHandler() -> (() -> Void)? {
    lock.lock(); defer { lock.unlock() }
    return onStop
  }

  private func marked(_ id: String) {
    lock.lock(); defer { lock.unlock() }
    receipts.removeValue(forKey: id)?.signal()
  }
  // Called on the pipe reader, never on the main thread.
  func draw(_ json: String) -> Bool {
    guard var event = try? JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any] else { return false }
    let id = UUID().uuidString, ready = DispatchSemaphore(value: 0)
    event["receipt"] = id
    guard let data = try? JSONSerialization.data(withJSONObject: event) else { return false }
    lock.lock()
    guard input != nil, process?.isRunning == true else { lock.unlock(); return false }
    receipts[id] = ready
    writeLocked(String(decoding: data, as: UTF8.self))
    lock.unlock()
    if ready.wait(timeout: .now() + 0.75) == .success { return true }
    marked(id)
    return false
  }
  /// Forward one JSON event line.
  private var labels = [String: String]()
  func tasks(_ jobs: [Work]) {
    lock.lock(); defer { lock.unlock() }
    labels = Dictionary(uniqueKeysWithValues: jobs.map { ($0.id, $0.label) })
  }

  func send(_ json: String, task: String = "") {
    lock.lock(); defer { lock.unlock() }
    if !task.isEmpty {
      guard let label = labels[task] else { return }
      if labels.count > 1 {
        if json.contains(#""ev":"end""#) || json.contains(#""state":"idle""#) { return }
        if json.first == "{", let name = try? JSONEncoder().encode(label) {
          writeLocked("{\"task\":" + String(decoding: name, as: UTF8.self) + "," + json.dropFirst())
          return
        }
      }
    }
    writeLocked(json)
  }

  func state(_ state: String) {
    send(#"{"ev":"state","state":"\#(state)"}"#)
  }

  func look(color: String, size: String, speed: String, sample: Bool) {
    send(#"{"ev":"look","color":"\#(color)","size":"\#(size)","speed":"\#(speed)","sample":\#(sample ? "true" : "false")}"#)
  }

  private func writeLocked(_ json: String) {
    guard let input, process?.isRunning == true else { return }
    do { try input.write(contentsOf: Data((json + "\n").utf8)) } catch { self.input = nil }
  }

  /// It goes, into this place if there is one.
  func shutdown(into nest: CGPoint? = nil) {
    lock.lock(); defer { lock.unlock() }
    if let nest { writeLocked(#"{"ev":"leave","to":[\#(Int(nest.x)),\#(Int(nest.y))]}"#) }
    try? input?.close()
    input = nil
    process = nil
  }
}
