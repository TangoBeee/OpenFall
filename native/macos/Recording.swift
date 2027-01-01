import AppKit
import AVFoundation
@preconcurrency import ScreenCaptureKit

enum RecordingCommand: Equatable {
  struct Start: Equatable {
    var window: Bool
    var seconds: Int
    var microphone: Bool
    var task: String?
  }
  case start(Start), stop, badLength

  static func read(_ input: String) -> Self? {
    guard !input.utf8.contains(0) else { return nil }
    var bytes = [UInt8](repeating: 0, count: input.utf8.count + 1)
    let code = Int(openfall_record(input, &bytes))
    switch code {
    case -1: return .stop
    case -2: return .badLength
    case 1...:
      let task = String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
      return .start(.init(window: code & 1024 != 0, seconds: code & 1023, microphone: code & 2048 != 0,
                          task: task.isEmpty ? nil : task))
    default: return nil
    }
  }
}

struct RecordingWindow: Decodable, Equatable {
  enum Decision: String, Decodable { case allowed, blocked, missing, unavailable }
  let id: CGWindowID
  let decision: Decision
  let pid: pid_t

  init(from decoder: Decoder) throws {
    var values = try decoder.unkeyedContainer()
    id = try values.decode(CGWindowID.self)
    decision = try values.decode(Decision.self)
    pid = try values.decode(pid_t.self)
  }

  static func exclusions(_ decisions: [Self], own: pid_t) -> (Set<pid_t>, Set<CGWindowID>) {
    let apps = Set(decisions.filter { $0.id == 0 && $0.decision != .allowed }.map(\.pid)).union([own])
    // An exception owned by an excluded app would put that window back.
    let windows = Set(decisions.filter { $0.id != 0 && $0.decision != .allowed && !apps.contains($0.pid) }.map(\.id))
    return (apps, windows)
  }
}

private extension RecordingWindow {
  static func visible() -> [[String: Any]] {
    CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
  }
}

private enum RecordingError: LocalizedError {
  case access, missing, blocked, failed, interrupted, microphone
  var errorDescription: String? {
    switch self {
    case .access: return "Allow Screen Recording in System Settings to record."
    case .missing: return "The window or screen is no longer available."
    case .blocked: return "Privacy settings prevent recording this window."
    case .failed: return "Couldn’t save the screen recording."
    case .interrupted: return "Recording ended because window privacy couldn’t be checked."
    case .microphone: return "Allow microphone access to record your voice."
    }
  }
}

private final class RecordingCheck {
  private let process = Process(), output = Pipe(), input = Pipe()
  private var pending = Data()

  init(engine: URL, queue: DispatchQueue, checked: @escaping ([RecordingWindow]?) -> Void) throws {
    process.executableURL = engine
    process.arguments = ["--recording-windows"]
    process.standardOutput = output
    process.standardError = FileHandle.nullDevice
    process.standardInput = input
    try process.run()
    output.fileHandleForReading.readabilityHandler = { [weak self] handle in
      let data = handle.availableData
      queue.async { [weak self] in
        guard let self else { return }
        if data.isEmpty { checked(nil); self.close(); return }
        self.pending.append(data)
        while let end = self.pending.firstIndex(of: 10) {
          let line = self.pending.prefix(upTo: end)
          self.pending.removeSubrange(...end)
          checked(try? JSONDecoder().decode([RecordingWindow].self, from: line))
        }
        if self.pending.count > 1_048_576 { self.close(); checked(nil) }
      }
    }
  }

  func send(_ rows: [[Any]]) throws {
    var data = try JSONSerialization.data(withJSONObject: rows)
    data.append(10)
    try input.fileHandleForWriting.write(contentsOf: data)
  }

  func close() {
    output.fileHandleForReading.readabilityHandler = nil
    if process.isRunning { process.terminate() }
  }

  deinit { close() }
}

struct RecordingSegments {
  private var pending: [(after: Int, data: Data)] = []
  var isEmpty: Bool { pending.isEmpty }

  mutating func hold(_ data: Data, checked: Int) -> Bool {
    guard data.count <= 16_000_000 - pending.reduce(0, { $0 + $1.data.count }) else { return false }
    // The next check may already be underway. Wait for a full check after the fragment.
    pending.append((checked + 2, data))
    return true
  }
  mutating func take(checked: Int) -> Data? {
    guard let next = pending.first, next.after <= checked else { return nil }
    return pending.removeFirst().data
  }
  mutating func discard() { pending.removeAll() }
}

/// The stream and writer live off the bar thread. Only complete MP4 fragments go into the file.
final class ScreenRecording: NSObject, SCStreamOutput, SCStreamDelegate, AVAssetWriterDelegate, AVCaptureAudioDataOutputSampleBufferDelegate {
  typealias Started = () -> Void
  typealias Finished = (URL?, String?) -> Void
  private let queue = DispatchQueue(label: "org.openfall.recording", qos: .userInitiated)
  private let onStart: Started, onFinish: Finished
  private let request: RecordingCommand.Start
  private var check: RecordingCheck?, stream: SCStream?, timer: DispatchSourceTimer?, microphone: AVCaptureSession?
  private var writer: AVAssetWriter?, video: AVAssetWriterInput?, audio: AVAssetWriterInput?, file: FileHandle?, path: URL?
  private var snapshot: SCShareableContent?
  private var displayID: CGDirectDisplayID = 0
  private var target: CGWindowID?, owner: pid_t?
  private var excludedApps = Set<pid_t>(), excludedWindows = Set<CGWindowID>()
  private var paused = true, updating = false
  private var resumeAt = CMTime.invalid, discardThrough = CMTime.invalid
  private var checkedAt = 0.0, firstFrame = 0.0
  private var bytes = 0, fragments = 0, stopped = false, finished = false
  private var checkNumber = 0, writerFinished = false, privacyLost = false, fileClosedForWriting = false
  private var pendingSegments = RecordingSegments()
  private var finishMessage: String?
  private var lastPicture: CMSampleBuffer?, lastVideo = CMTime.invalid
  private var origin = CMTime.invalid
  private let limit = 1_000_000_000

  init(_ request: RecordingCommand.Start, started: @escaping Started, finished: @escaping Finished) {
    self.request = request
    onStart = started
    onFinish = finished
  }

  func start(engine: URL, window: CGWindowID?, display: CGDirectDisplayID) {
    Task {
      do {
        guard CGPreflightScreenCaptureAccess() else { throw RecordingError.access }
        if request.microphone {
          guard await AVCaptureDevice.requestAccess(for: .audio) else { throw RecordingError.microphone }
        }
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        queue.async {
          guard !self.stopped else { return }
          do { try self.prepare(content, engine, window, display) }
          catch { self.end(error.localizedDescription) }
        }
      } catch {
        queue.async { self.end(error.localizedDescription) }
      }
    }
    queue.asyncAfter(deadline: .now() + 15) { [weak self] in
      if let self, self.firstFrame == 0 { self.end("Recording did not start in time.") }
    }
  }

  private func prepare(_ content: SCShareableContent, _ engine: URL, _ window: CGWindowID?, _ display: CGDirectDisplayID) throws {
    displayID = display
    target = window
    if request.window && window == nil { throw RecordingError.missing }
    check = try RecordingCheck(engine: engine, queue: queue) { [weak self] decisions in
      guard let self, !self.finished, !self.privacyLost else { return }
      guard let decisions else { self.losePrivacy(); return }
      self.review(decisions)
    }
    try inspect(content)
  }

  private func inspect(_ content: SCShareableContent) throws {
    snapshot = content
    guard let windows = CGWindowListCopyWindowInfo(.optionAll, kCGNullWindowID) as? [[String: Any]] else {
      suspendFrames()
      refresh()
      return
    }
    let protected = Set(windows.compactMap { row -> CGWindowID? in
      guard row[kCGWindowSharingState as String] as? Int == 0 else { return nil }
      return row[kCGWindowNumber as String] as? CGWindowID
    })
    let blank = [0,0,0,0]
    var rows: [[Any]] = content.applications.map { [0, $0.processID, $0.applicationName, "", blank, true, false] }
    for w in content.windows where target == nil || w.windowID == target {
      guard let app = w.owningApplication else { continue }
      let r = w.frame
      rows.append([w.windowID, app.processID, app.applicationName, w.title ?? "",
                   [r.minX,r.minY,r.width,r.height], !protected.contains(w.windowID), w.windowLayer == 0])
    }
    try check?.send(rows)
  }

  private func refresh() {
    queue.asyncAfter(deadline: .now() + .milliseconds(250)) { [weak self] in
      guard let self, !self.finished, !self.privacyLost else { return }
      Task {
        let content = try? await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        self.queue.async {
          guard !self.finished else { return }
          guard let content else { self.suspendFrames(); self.refresh(); return }
          do { try self.inspect(content) } catch { self.losePrivacy() }
        }
      }
    }
  }

  private func suspendFrames() {
    paused = true
    lastPicture = nil
    pendingSegments.discard()
    if lastVideo.isValid { discardThrough = lastVideo }
  }

  private func review(_ decisions: [RecordingWindow]) {
    guard let content = snapshot else { return }
    snapshot = nil
    defer { refresh() }
    checkedAt = ProcessInfo.processInfo.systemUptime
    let filter: SCContentFilter
    if let target {
      guard let w = content.windows.first(where: { $0.windowID == target }),
            let pid = w.owningApplication?.processID, owner == nil || owner == pid else {
        suspendFrames(); end("Window closed."); return
      }
      owner = pid
      let decision = decisions.first { $0.id == target && $0.pid == pid }?.decision
      guard decision == .allowed else {
        suspendFrames()
        if decision == .blocked { end("Window is private.") }
        return
      }
      filter = SCContentFilter(desktopIndependentWindow: w)
    } else {
      guard let screen = content.displays.first(where: { $0.displayID == displayID }) else {
        end("Screen disconnected."); return
      }
      let (apps, blocked) = RecordingWindow.exclusions(decisions, own: getpid())
      filter = SCContentFilter(display: screen, excludingApplications: content.applications.filter { apps.contains($0.processID) },
                               exceptingWindows: content.windows.filter { blocked.contains($0.windowID) })
      if #available(macOS 14.2, *) { filter.includeMenuBar = true }
      if apps != excludedApps || blocked != excludedWindows {
        if !apps.isSubset(of: excludedApps) || !blocked.isSubset(of: excludedWindows) { suspendFrames() }
        guard !updating else { return }
        excludedApps = apps
        excludedWindows = blocked
        if let stream {
          updating = true
          stream.updateContentFilter(filter) { error in
            self.queue.async {
              self.updating = false
              if error != nil {
                self.suspendFrames()
                self.excludedApps = []
              }
            }
          }
          return
        }
      }
    }
    guard !updating else { return }
    if paused {
      resumeAt = CMClockGetTime(CMClockGetHostTimeClock())
      paused = false
    }
    checkNumber += 1
    flushCheckedSegments()
    if stream == nil && !stopped {
      do { try capture(filter) } catch { end(error.localizedDescription) }
    }
  }

  private func capture(_ filter: SCContentFilter) throws {
    let config = SCStreamConfiguration()
    let size = filter.contentRect.size
    guard size.width > 0, size.height > 0 else { throw RecordingError.missing }
    let scale = min(CGFloat(filter.pointPixelScale), 1920 / max(size.width, size.height))
    config.width = max(2, Int(size.width * scale) & ~1)
    config.height = max(2, Int(size.height * scale) & ~1)
    config.pixelFormat = kCVPixelFormatType_32BGRA
    config.minimumFrameInterval = CMTime(value: 1, timescale: 24)
    config.showsCursor = true
    config.capturesAudio = false
    if #available(macOS 15.0, *), request.microphone { config.captureMicrophone = true }
    try prepareWriter(width: config.width, height: config.height)
    let stream = SCStream(filter: filter, configuration: config, delegate: self)
    self.stream = stream
    try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
    if request.microphone {
      if #available(macOS 15.0, *) { try stream.addStreamOutput(self, type: .microphone, sampleHandlerQueue: queue) }
      else { try startMicrophone() }
    }
    stream.startCapture { [weak self, weak stream] error in
      guard let self else { return }
      self.queue.async {
        if let error { self.end(error.localizedDescription) }
        else if self.stopped { stream?.stopCapture { _ in } }
      }
    }
    let timer = DispatchSource.makeTimerSource(queue: queue)
    timer.schedule(deadline: .now() + .milliseconds(250), repeating: .milliseconds(250), leeway: .milliseconds(30))
    timer.setEventHandler { [weak self] in
      guard let self else { return }
      self.tick()
      // A still window may produce only idle events. Extend its last frame on the same host clock.
      let time = CMClockGetTime(CMClockGetHostTimeClock())
      if let lastPicture = self.lastPicture, time - self.origin - self.lastVideo >= CMTime(value: 1, timescale: 1) {
        self.append(lastPicture, to: self.video, screen: true, at: time)
      }
    }
    self.timer = timer
    timer.resume()
  }

  private func startMicrophone() throws {
    guard let device = AVCaptureDevice.default(for: .audio) else { throw RecordingError.microphone }
    let session = AVCaptureSession()
    let input = try AVCaptureDeviceInput(device: device), output = AVCaptureAudioDataOutput()
    guard session.canAddInput(input), session.canAddOutput(output) else { throw RecordingError.microphone }
    session.addInput(input)
    session.addOutput(output)
    output.setSampleBufferDelegate(self, queue: queue)
    microphone = session
    session.startRunning()
  }

  private func prepareWriter(width: Int, height: Int) throws {
    let fm = FileManager.default
    let folder = try fm.url(for: .moviesDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: "en_US_POSIX")
    formatter.timeZone = .current
    formatter.dateFormat = "yyyy-MM-dd 'at' HH.mm.ss"
    let name = "Screen Recording " + formatter.string(from: Date())
    var index = 1
    while true {
      let path = folder.appendingPathComponent(name + (index == 1 ? "" : " (\(index))") + ".mp4")
      let fd = open(path.path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0o600)
      if fd >= 0 {
        self.path = path
        file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        break
      }
      guard errno == EEXIST else { throw RecordingError.failed }
      index += 1
    }
    // Samples are checked before encoding, and earlier fragments survive an interrupted writer.
    let writer = AVAssetWriter(contentType: .mpeg4Movie)
    self.writer = writer
    writer.delegate = self
    writer.outputFileTypeProfile = .mpeg4AppleHLS
    writer.preferredOutputSegmentInterval = CMTime(seconds: 2, preferredTimescale: 600)
    writer.initialSegmentStartTime = .zero
    let video = AVAssetWriterInput(mediaType: .video, outputSettings: [
      AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: width, AVVideoHeightKey: height,
      AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 8_000_000, AVVideoMaxKeyFrameIntervalKey: 48]
    ])
    video.expectsMediaDataInRealTime = true
    guard writer.canAdd(video) else { throw RecordingError.failed }
    writer.add(video)
    self.video = video
    if request.microphone {
      let audio = AVAssetWriterInput(mediaType: .audio, outputSettings: [
        AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 48_000, AVNumberOfChannelsKey: 1, AVEncoderBitRateKey: 96_000
      ])
      audio.expectsMediaDataInRealTime = true
      guard writer.canAdd(audio) else { throw RecordingError.failed }
      writer.add(audio)
      self.audio = audio
    }
  }

  func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
    if type == .screen {
      guard let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first,
        info[.status] as? Int == SCFrameStatus.complete.rawValue else { return }
      append(sample, to: video, screen: true)
    } else if #available(macOS 15.0, *), type == .microphone { append(sample, to: audio, screen: false) }
  }

  func captureOutput(_ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from connection: AVCaptureConnection) {
    append(sample, to: audio, screen: false)
  }

  private func append(_ sample: CMSampleBuffer, to input: AVAssetWriterInput?, screen: Bool, at hostTime: CMTime? = nil) {
    guard !stopped, let input, let writer, CMSampleBufferDataIsReady(sample) else { return }
    if screen {
      tick()
      guard !stopped else { return }
    }
    guard !paused else { return }
    let time = hostTime ?? CMSampleBufferGetPresentationTimeStamp(sample)
    guard time.isNumeric, time >= resumeAt else { return }
    if !origin.isValid {
      guard screen else { return }
      guard writer.startWriting() else { end(RecordingError.failed.localizedDescription); return }
      origin = time
      writer.startSession(atSourceTime: .zero)
    }
    let pts = time - origin
    guard pts >= .zero, input.isReadyForMoreMediaData, !screen || !lastVideo.isValid || pts > lastVideo else { return }
    let duration = screen ? CMTime(value: 1, timescale: 24) : CMSampleBufferGetDuration(sample)
    var offset = CMSampleTimingInfo(duration: duration, presentationTimeStamp: pts, decodeTimeStamp: .invalid)
    var adjusted: CMSampleBuffer?
    guard CMSampleBufferCreateCopyWithNewTiming(allocator: kCFAllocatorDefault, sampleBuffer: sample,
      sampleTimingEntryCount: 1, sampleTimingArray: &offset, sampleBufferOut: &adjusted) == noErr, let adjusted,
      input.append(adjusted) else { end(RecordingError.failed.localizedDescription); return }
    if screen {
      lastVideo = pts
      if hostTime == nil { lastPicture = sample }
    }
    if firstFrame == 0 {
      firstFrame = ProcessInfo.processInfo.systemUptime
      DispatchQueue.main.async(execute: onStart)
    }
  }

  private func tick() {
    guard !stopped else { return }
    let now = ProcessInfo.processInfo.systemUptime
    if now - checkedAt > 3 { suspendFrames() }
    if firstFrame > 0, now - firstFrame >= Double(request.seconds) { end() }
  }

  func assetWriter(_ writer: AVAssetWriter, didOutputSegmentData data: Data, segmentType: AVAssetSegmentType, segmentReport: AVAssetSegmentReport?) {
    let start = segmentReport?.trackReports.first { $0.mediaType == .video }?.earliestPresentationTimeStamp
    queue.async {
      guard !self.finished, !self.privacyLost, !self.fileClosedForWriting else { return }
      if segmentType == .initialization { self.writeSegment(data, picture: false); return }
      guard segmentType == .separable, !self.paused else { return }
      // The encoder can still be holding the affected fragment.
      if self.discardThrough.isValid && (start == nil || start! <= self.discardThrough) { return }
      if !self.pendingSegments.hold(data, checked: self.checkNumber) { self.losePrivacy() }
    }
  }

  private func writeSegment(_ data: Data, picture: Bool) {
    guard let file else { return }
    guard data.count <= limit - bytes else { closeForWriting(); end(); return }
    do {
      try file.write(contentsOf: data)
      bytes += data.count
      if picture { fragments += 1 }
      if bytes >= limit { closeForWriting(); end() }
    } catch {
      try? file.truncate(atOffset: UInt64(bytes))
      finishMessage = RecordingError.failed.localizedDescription
      closeForWriting()
      end(finishMessage)
    }
  }

  private func closeForWriting() {
    fileClosedForWriting = true
    pendingSegments.discard()
  }

  private func flushCheckedSegments() {
    while let data = pendingSegments.take(checked: checkNumber) { writeSegment(data, picture: true) }
    if writerFinished, pendingSegments.isEmpty { done(finishMessage) }
  }

  private func losePrivacy() {
    privacyLost = true
    pendingSegments.discard()
    finishMessage = RecordingError.interrupted.localizedDescription
    end(finishMessage)
    if writerFinished { done(finishMessage) }
  }

  func stream(_ stream: SCStream, didStopWithError error: Error) {
    queue.async { self.end("Screen capture ended.") }
  }

  func stop() { queue.async { self.end() } }

  private func end(_ message: String? = nil) {
    guard !stopped else { return }
    stopped = true
    finishMessage = message
    timer?.cancel()
    stream?.stopCapture { _ in }
    stream = nil
    if let microphone { DispatchQueue.global(qos: .utility).async { microphone.stopRunning() } }
    microphone = nil
    lastPicture = nil
    guard let writer, writer.status == .writing else { done(message); return }
    if firstFrame > 0 {
      let elapsed = min(Double(request.seconds), ProcessInfo.processInfo.systemUptime - firstFrame)
      writer.endSession(atSourceTime: max(lastVideo + CMTime(value: 1, timescale: 24), CMTime(seconds: elapsed, preferredTimescale: 600)))
    }
    video?.markAsFinished()
    audio?.markAsFinished()
    writer.finishWriting {
      self.queue.async {
        if writer.status != .completed, self.finishMessage == nil {
          self.finishMessage = RecordingError.failed.localizedDescription
        }
        self.writerFinished = true
        self.flushCheckedSegments()
      }
    }
    queue.asyncAfter(deadline: .now() + 5) { [weak self] in
      guard let self, !self.finished else { return }
      self.done(self.finishMessage ?? "The last part of the recording couldn’t be saved.")
    }
  }

  private func done(_ message: String?) {
    guard !finished else { return }
    finished = true
    check?.close()
    check = nil
    pendingSegments.discard()
    try? file?.close()
    file = nil
    if fragments == 0, let path { try? FileManager.default.removeItem(at: path) }
    let saved = fragments > 0 ? path : nil
    DispatchQueue.main.async { self.onFinish(saved, message ?? (saved == nil ? "No video was saved." : nil)) }
  }
}

extension Composer {
  @objc func recordScreenFromMenu() {
    guard Self.attended(), captureID == nil else { return }
    sendRequest("record my screen", spoken: false)
  }

  /// Reached only from final words spoken to the bar or entered in its field.
  func recordingRequest(_ text: String, spoken: Bool) -> Bool {
    guard let command = RecordingCommand.read(text) else {
      var bytes = [UInt8](repeating: 0, count: text.utf8.count + 1)
      guard !unsure, !text.utf8.contains(0), openfall_record(text, &bytes) == -3,
            let engine = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return false }
      field.stringValue = ""
      stopTyping()
      let intent = UUID()
      recordingIntent = intent
      let args = ["--record-intent", agent, model]
      DispatchQueue.global(qos: .userInitiated).async {
        let process = Process(), input = Pipe(), output = Pipe()
        process.executableURL = engine
        process.arguments = args
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        var result = ""
        if (try? process.run()) != nil {
          try? input.fileHandleForWriting.write(contentsOf: Data((text + "\n").utf8))
          try? input.fileHandleForWriting.close()
          result = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        }
        let answer = result
        DispatchQueue.main.async {
          guard self.recordingIntent == intent else { return }
          self.recordingIntent = nil
          if RecordingCommand.read(answer) != nil { _ = self.recordingRequest(answer, spoken: false) }
          else { self.show("I couldn’t tell what to record.") }
        }
      }
      return true
    }
    guard !spoken || !unsure else { return true }
    let hadIntent = recordingIntent != nil
    recordingIntent = nil
    unsure = false
    hearings = []
    field.stringValue = ""
    stopTyping()
    if selection != nil { clearShare() }
    switch command {
    case .stop:
      if screenRecording != nil { stopScreenRecording() }
      else if hadIntent { break }
      else if watchRecorder != nil { stopWatching() }
      else { show("No recording is running.") }
    case .badLength:
      show("Choose a recording length from 1 second to 10 minutes.")
    case .start(let start):
      guard screenRecording == nil else { show("A screen recording is already running."); return true }
      guard start.task == nil || running.count < 3 && (running.isEmpty || running.contains { !$0.cancelled }) else {
        show("Wait for a task to finish before recording a new one."); return true
      }
      guard let engine = Bundle.main.executableURL?.deletingLastPathComponent().appendingPathComponent("openfall") else { return true }
      let window = start.window ? RecordingWindow.visible().first {
        $0[kCGWindowLayer as String] as? Int == 0 && $0[kCGWindowOwnerPID as String] as? pid_t != getpid()
        && ($0[kCGWindowBounds as String] as? [String: CGFloat]).map { ($0["Width"] ?? 0) > 0 && ($0["Height"] ?? 0) > 0 } == true
      }?[kCGWindowNumber as String] as? CGWindowID : nil
      let display = (barScreen?.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value ?? CGMainDisplayID()
      if fed { dropWarm() }
      show("Starting screen recording…")
      let recorder = ScreenRecording(start) { [weak self] in
        guard let self, !self.screenRecordingStopping else { return }
        self.screenRecordingSince = ProcessInfo.processInfo.systemUptime
        self.unhide()
        self.updateRecordingMark()
        let timer = Timer(timeInterval: 1, repeats: true) { [weak self] _ in self?.updateRecordingMark() }
        self.screenRecordingTimer = timer
        RunLoop.main.add(timer, forMode: .common)
        if let text = start.task {
          guard self.running.count < 3, self.running.isEmpty || self.running.contains(where: { !$0.cancelled }) else {
            self.stopScreenRecording()
            self.show("No room for a new task.")
            return
          }
          let job = Work()
          self.screenRecordingTask = job.id
          self.startTask(job, text, spoken)
          if job.run == nil { self.stopScreenRecording() }
        }
      } finished: { [weak self] path, message in
        guard let self else { return }
        self.screenRecordingTimer?.invalidate()
        self.screenRecordingTimer = nil
        self.screenRecording = nil
        self.screenRecordingTask = nil
        self.screenRecordingSince = nil
        self.screenRecordingStopping = false
        self.updateRecordingMark()
        if self.quittingWithRecording {
          NSApp.reply(toApplicationShouldTerminate: true)
          return
        }
        if let path {
          self.lastScreenRecording = (path, self.now)
          if self.away || !Self.attended() { self.screenRecordingNotice = (path, message) }
          else { self.showRecording(path, message) }
        } else if let message { self.show(message) }
      }
      screenRecording = recorder
      recorder.start(engine: engine, window: window, display: display)
    }
    return true
  }

  func finishRecordingTask(_ id: String) {
    guard screenRecordingTask == id else { return }
    DispatchQueue.main.asyncAfter(deadline: .now() + 1) { [weak self] in
      if self?.screenRecordingTask == id { self?.stopScreenRecording() }
    }
  }

  func updateRecordingMark() {
    if let since = screenRecordingSince {
      island.recordMark.title = "● \(max(0, Int(ProcessInfo.processInfo.systemUptime - since)))s"
    }
    island.recordMark.isHidden = screenRecordingSince == nil
    layout()
  }

  @objc func stopScreenRecording() {
    recordingIntent = nil
    guard let screenRecording, !screenRecordingStopping else { return }
    screenRecordingStopping = true
    screenRecording.stop()
  }

  func showRecording(_ path: URL, _ message: String?) {
    notice.say((message.map { $0 + "\n" } ?? "") + "Saved to Movies", for: 25, show: {
      NSWorkspace.shared.activateFileViewerSelecting([path])
    }) { [panel] size in
      NSPoint(x: panel.frame.midX - size.width / 2, y: panel.frame.minY - 8 - size.height)
    }
  }

  func recordingFollowup(_ text: String) -> String? {
    guard let (path, at) = lastScreenRecording else { return nil }
    lastScreenRecording = nil
    guard now - at < 600, RecordingReference.words(text), FileManager.default.fileExists(atPath: path.path),
      let literal = try? JSONEncoder().encode(path.path) else { return nil }
    return text + " (use the screen recording file " + String(decoding: literal, as: UTF8.self) + ")"
  }
}

enum RecordingReference {
  static func words(_ text: String) -> Bool {
    let parts = text.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: ".! "))
      .split(whereSeparator: \.isWhitespace)
    let line = parts.first == "please" ? parts.dropFirst() : parts[...]
    guard line.count >= 2, let verb = line.first, ["send", "share", "put", "move", "copy", "show", "open", "attach"].contains(verb) else { return false }
    let object = line.dropFirst()
    return object.first == "it" || object.starts(with: ["the", "recording"]) || object.starts(with: ["the", "video"])
  }
}
