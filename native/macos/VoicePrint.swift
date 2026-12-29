import Foundation
import Darwin
import AVFoundation

struct VoicePrint {
  let samples: [[Float]]
  static let retry = "The samples sounded too different. Start again with sentence 1."
  static let uncertain = "Voice match uncertain."
  static let different = "Voice ignored."
  static let unavailable = "Only my voice uses on-device speech. Live audio is unavailable while it’s on."
  private static var path: URL {
    let root = ProcessInfo.processInfo.environment["OPENFALL_HOME"] ?? NSHomeDirectory() + "/Library/Application Support/Openfall"
    return URL(fileURLWithPath: root).appendingPathComponent("voice-print-v1")
  }
  static func load() -> VoicePrint? {
    guard let file = try? FileHandle(forReadingFrom: path) else { return nil }
    defer { try? file.close() }
    guard let data = try? file.read(upToCount: 1025), data.count <= 1024,
      let samples = try? JSONDecoder().decode([[Float]].self, from: data), samples.count == 3,
      samples.allSatisfy({ $0.count == 8 && $0.allSatisfy { (0...1).contains($0) } && abs($0.reduce(0,+) - 1) < 0.01 }),
      consistent(samples)
    else { return nil }
    return VoicePrint(samples: samples)
  }
  func save() -> Bool {
    let url = Self.path
    guard let data = try? JSONEncoder().encode(samples) else { return false }
    do { try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true) }
    catch { return false }
    var next = (url.path + ".XXXXXX").utf8CString
    let (fd, name) = next.withUnsafeMutableBufferPointer {
      let fd = mkstemp($0.baseAddress)
      return (fd, String(cString: $0.baseAddress!))
    }
    guard fd >= 0 else { return false }
    let file = FileHandle(fileDescriptor: fd)
    defer { _ = unlink(name) }
    do { try file.write(contentsOf: data); try file.close() }
    catch { try? file.close(); return false }
    return rename(name, url.path) == 0
  }
  static func remove() -> Bool { unlink(path.path) == 0 || errno == ENOENT }

  static func consistent(_ samples: [[Float]]) -> Bool {
    openfall_voice_consistent(samples.flatMap { $0 }, Int32(samples.count)) != 0
  }
  static func features(_ sound: [Float]) -> ([Float], Int32) {
    let pcm = sound.suffix(128_000).map { Int16(($0.isFinite ? min(1, max(-1, $0)) : 0) * 32767) }
    var bands = [Float](repeating: 0, count: 8)
    let frames = openfall_voice_features(pcm, Int32(pcm.count), &bands)
    return (bands, frames)
  }
  func match(_ bands: [Float], _ frames: Int32) -> Int32 {
    openfall_voice_compare(samples.flatMap { $0 }, bands, frames)
  }
}

/// Samples from dictation into the field, only while a print is in use.
final class VoicePrintCapture {
  private let lock = NSLock()
  private let converter: AVAudioConverter
  private var sound = Sound()
  init?(_ format: AVAudioFormat) {
    guard let converter = AVAudioConverter(from: format, to: Mic.format) else { return nil }
    self.converter = converter
  }
  func add(_ buffer: AVAudioPCMBuffer) {
    let count = AVAudioFrameCount(ceil(Double(buffer.frameLength) * Sound.rate / buffer.format.sampleRate)) + 32
    guard let out = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: count) else { return }
    var used = false
    converter.convert(to: out, error: nil) { _, state in
      state.pointee = used ? .noDataNow : .haveData
      if used { return nil }
      used = true
      return buffer
    }
    guard let samples = out.floatChannelData?[0] else { return }
    lock.lock()
    sound.add(UnsafeBufferPointer(start: samples, count: Int(out.frameLength)))
    sound.forget(before: sound.end - 128_000)
    lock.unlock()
  }
  func features() -> ([Float], Int32) {
    lock.lock()
    let samples = Array(sound.since(sound.end - 128_000))
    lock.unlock()
    return VoicePrint.features(samples)
  }
}

extension Composer {
  @objc func setupVoicePrint() {
    guard voiceTyping == nil else { return }
    guard run == nil, running.isEmpty, live == nil, !recording, !away, captureID == nil, dragHelp == nil, selection == nil else { return }
    if let why = Ear.impossible { show(why); return }
    voiceEnrollment = []
    ear?.enrolling = true
    ear?.drop()
    listenOn()
    rest()
  }
  @objc func cancelVoicePrint() {
    voiceEnrollment = nil
    listenOff("voice setup cancelled")
  }
  @objc func removeVoicePrint() {
    guard VoicePrint.remove() else { show("Could not remove your voice print."); return }
    voicePrint = nil
    ear?.voicePrint = nil
    show("Only my voice is off.")
  }
  func enrollVoice(_ bands: [Float], _ frames: Int32) {
    guard var samples = voiceEnrollment else { return }
    guard frames >= 7 else { show("Could not hear enough of that sentence. Try again."); return }
    samples.append(bands)
    if !VoicePrint.consistent(samples) {
      voiceEnrollment = []
      rest()
      show(VoicePrint.retry)
      return
    }
    if samples.count < 3 {
      voiceEnrollment = samples
      rest()
      return
    }
    voiceEnrollment = nil
    listenOff("voice setup complete")
    let profile = VoicePrint(samples: samples)
    guard profile.save() else { show("Could not save your voice print."); return }
    voicePrint = profile
    show("Only my voice is on.")
  }
}
