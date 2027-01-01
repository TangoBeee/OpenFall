import AppKit

// Register before returning the pipe. Cancellation can arrive even inside Process.run().
final class Launches: @unchecked Sendable {
  static let shared = Launches()
  private let lock = NSLock(), starting = DispatchGroup()
  private var pending = [ObjectIdentifier: Bool]()

  func start(_ p: Process) -> Task<Bool, Never> {
    let key = ObjectIdentifier(p)
    lock.lock()
    pending[key] = false
    starting.enter()
    lock.unlock()
    return Task.detached(priority: .userInitiated) {
      defer { self.starting.leave() }
      let ok = (try? p.run()) != nil
      self.finished(p, ok)
      return ok
    }
  }

  private func finished(_ p: Process, _ ok: Bool) {
    lock.lock(); defer { lock.unlock() }
    if pending.removeValue(forKey: ObjectIdentifier(p)) == true && ok && p.isRunning { p.terminate() }
  }

  func stop(_ p: Process, pendingOnly: Bool = false) {
    lock.lock(); defer { lock.unlock() }
    let key = ObjectIdentifier(p)
    if pending[key] != nil { pending[key] = true }
    else if !pendingOnly && p.isRunning { p.terminate() }
  }

  func drain() { starting.wait() }
}

/// Openfall's own pointer: one overlay process for the whole life of the app, so the
/// pointer is always on screen and never jumps between tasks. Engines started by the
/// bar send their pointer events through stderr ("\u{1}overlay {json}"); they arrive here.
final class CursorOverlay: @unchecked Sendable {
  static let shared = CursorOverlay()
  private let lock = NSLock()
  private var process: Process?
  private var input: FileHandle?
  private var waiting: [String]?
  #if CHECK_UI
  var testTool: URL?
  var testOutput: FileHandle?
  var child: Process? { lock.lock(); defer { lock.unlock() }; return process }
  #endif
  private var receipts = [String: DispatchSemaphore]()
  private var onStop: (() -> Void)?

  var alive: Bool { lock.lock(); defer { lock.unlock() }; return waiting != nil || process?.isRunning == true }

  /// Start the overlay if it is not running. After a while the pointer comes out of `from`, if that is there,
  /// and goes to `home`. `stop` runs on the main queue when the person presses Escape twice during a task.
  func start(home: CGPoint?, from: CGPoint? = nil, after: Double = 0, stop: @escaping () -> Void) {
    lock.lock(); defer { lock.unlock() }
    onStop = stop
    if waiting != nil || process?.isRunning == true { return }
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
    #if CHECK_UI
    if let testTool { p.executableURL = testTool; p.arguments = [] }
    if let testOutput { p.standardOutput = testOutput }
    #endif
    process = p
    waiting = []
    let launch = Launches.shared.start(p)
    Task.detached {
      let ok = await launch.value
      self.connected(p, ok ? inPipe.fileHandleForWriting : nil)
    }
    if let home {
      let out = from.map { #","from":[\#(Int($0.x)),\#(Int($0.y))],"after":\#(String(format: "%.2f", after))"# } ?? ""
      writeLocked(#"{"ev":"home","at":[\#(Int(home.x)),\#(Int(home.y))]\#(out)}"#)
    }
  }

  private func connected(_ p: Process, _ handle: FileHandle?) {
    lock.lock(); defer { lock.unlock() }
    guard process === p else { return }
    let lines = waiting ?? []
    waiting = nil
    input = handle
    for line in lines { writeLocked(line) }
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
    guard waiting != nil || (input != nil && process?.isRunning == true) else { lock.unlock(); return false }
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
    let many = labels.count > 1
    labels = Dictionary(uniqueKeysWithValues: jobs.map { ($0.id, $0.shortLabel) })
    if many || jobs.count > 1 {
      let roster: [[String:Any]] = jobs.count < 2 ? [] : jobs.map {
        ["id":$0.id,"label":$0.shortLabel,"rgb":[$0.tint.redComponent,$0.tint.greenComponent,$0.tint.blueComponent]]
      }
      if let data = try? JSONSerialization.data(withJSONObject: ["ev":"workers","jobs":roster]) {
        writeLocked(String(decoding: data, as: UTF8.self))
      }
    }
  }

  func send(_ json: String, task: String = "") {
    lock.lock(); defer { lock.unlock() }
    if !task.isEmpty {
      guard let label = labels[task] else { return }
      if labels.count > 1 {
        if json.contains(#""ev":"end""#) || json.contains(#""state":"idle""#) { return }
        if json.first == "{", let name = try? JSONEncoder().encode(label) {
          writeLocked("{\"worker\":\"\(task)\",\"task\":" + String(decoding: name, as: UTF8.self) + "," + json.dropFirst())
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
    if waiting != nil { waiting?.append(json); return }
    guard let input, process?.isRunning == true else { return }
    do { try input.write(contentsOf: Data((json + "\n").utf8)) } catch { self.input = nil }
  }

  /// It goes, into this place if there is one.
  func shutdown(into nest: CGPoint? = nil) {
    lock.lock(); defer { lock.unlock() }
    if let nest { writeLocked(#"{"ev":"leave","to":[\#(Int(nest.x)),\#(Int(nest.y))]}"#) }
    if waiting != nil, let process { Launches.shared.stop(process) }
    waiting = nil
    try? input?.close()
    input = nil
    process = nil
  }
}
