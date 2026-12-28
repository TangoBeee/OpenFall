import AVFoundation
import CoreAudio
import IOKit.pwr_mgt

/// The microphone, kept open until closed on purpose. It is read straight from the device: when a
/// call begins or ends an audio engine stops and takes a second to build again, while the device
/// itself goes on after a tenth. Whatever else interrupts it, it opens again by itself, as often as
/// it takes. All of this happens off the main thread, so a busy bar does not make it deaf.
final class Mic {
  /// What it hands over, on a thread of its own: 16 kHz, one channel.
  static let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: 16_000, channels: 1, interleaved: false)!
  var onSound: (AVAudioPCMBuffer) -> Void = { _ in }
  /// Take what the Mac itself plays out of the sound, so that a song neither drowns the person nor
  /// gives orders. Other apps record very quietly and playback is a little softer meanwhile.
  var cancelling = false {
    didSet { if cancelling != oldValue { control.async { [weak self, cancelling] in self?.wanted = cancelling; self?.failed = 0; self?.look() } } }
  }
  /// It really does so just now.
  var cancels: Bool { lock.lock(); defer { lock.unlock() }; return now - cleanAt < 0.3 }
  /// Seconds without any sound from the microphone.
  var deaf: Double { lock.lock(); defer { lock.unlock() }; return isOpen ? now - max(signalAt, clearAt) : 0 }

  private let control = DispatchQueue(label: "org.openfall.microphone"), flow = DispatchQueue(label: "org.openfall.sound", qos: .userInteractive)
  private let lock = NSLock()
  private var now: Double { ProcessInfo.processInfo.systemUptime }
  // Shared, behind the lock: when sound came, when it was more than a row of zeros, when it came
  // without the Mac's own sound; and the rate of the device.
  private var isOpen = false, soundAt = 0.0, signalAt = 0.0, cleanAt = 0.0, rate = 0.0
  /// The same as `signalAt`, for the sound without the Mac's own: that can be all zeros too.
  private var clearAt = 0.0
  // Used on `control` only.
  private var timer: DispatchSourceTimer?
  private var pollRate = 0.0
  private var device = AudioObjectID(0), reader: AudioDeviceIOProcID?, silent = AudioObjectID(0)
  private var openedAt = 0.0, lookedAt = 0.0, pause = 0.2
  private var engine: AVAudioEngine?, changes: NSObjectProtocol?
  private var wanted = false, failed = 0, engineAt = 0.0, tryAt = 0.0
  // Used on `flow` only.
  private var converter: AVAudioConverter?
  private var plain = Loudness(), clean = Loudness(), channels = 0

  /// How often it looks after itself: a microphone that has gone quiet is noticed within half a
  /// second, or words are lost.
  static func pollInterval(healthy: Bool, lowPower: Bool) -> (interval: Double, leeway: Double) {
    if !healthy { return (0.1, 0.02) }
    return lowPower ? (0.5, 0.1) : (0.25, 0.05)
  }
  private func scheduleWatchdog(healthy: Bool) {
    guard let timer else { return }
    let spec = Self.pollInterval(healthy: healthy, lowPower: Ear.lowPower())
    guard spec.interval != pollRate else { return }
    pollRate = spec.interval
    timer.schedule(deadline: .now() + spec.interval, repeating: spec.interval, leeway: .milliseconds(Int(spec.leeway * 1000)))
  }

  func open() {
    lock.lock(); isOpen = true; signalAt = now; lock.unlock()
    control.async { [self] in
      guard timer == nil else { return }
      read()
      let timer = DispatchSource.makeTimerSource(queue: control)
      timer.setEventHandler { [weak self] in self?.look() }
      self.timer = timer
      pollRate = 0
      scheduleWatchdog(healthy: false)
      timer.resume()
    }
  }
  func close() {
    lock.lock(); isOpen = false; lock.unlock()
    control.async { [self] in
      timer?.cancel()
      timer = nil
      pollRate = 0
      stopReading()
      stopCancelling()
    }
  }

  /// Ten times a second: is it still alive, is it still the right microphone?
  private func look() {
    guard timer != nil else { return }
    lock.lock()
    let still = now - max(soundAt, openedAt), mute = now - max(signalAt, clearAt, openedAt), clean = now - max(cleanAt, engineAt)
    let zeros = now - max(clearAt, engineAt), signal = now - signalAt
    lock.unlock()
    if still > 0.4 || now - lookedAt > 1 {
      lookedAt = now
      let best = Self.best(silent)
      if best != device { pause = 0.2; read() } else if best != 0 { note(Self.rate(best)) }
    }
    if reader == nil ? now - openedAt > pause : still > 1 + pause || mute > 3 + pause {
      // The Mac's own microphone is switched off under a closed lid: then the chosen one. When that
      // is silent too, both get their turn, for the lid may be open again.
      if mute > 3 { silent = device != Self.chosen ? device : 0 }
      pause = min(pause * 2, 5)
      read()
    } else if mute < 0.5, now - openedAt > 1 { pause = 0.2 }

    if engine != nil, !wanted || Self.useless(clean: clean, zeros: zeros, signal: signal) {
      // Nothing came of it: hearing a song is better than hearing nothing.
      if wanted { failed += 1; tryAt = now + 5 }
      stopCancelling()
    } else if engine == nil, wanted, failed < 3, now >= tryAt { startCancelling() } else if engine != nil, clean < 0.5, now - engineAt > 30 { failed = 0 }
    let healthy = reader != nil && still <= 0.4 && mute <= 0.5 && (engine != nil) == wanted
    scheduleWatchdog(healthy: healthy)
  }

  /// Taking the Mac's own sound out has left nothing: no pieces for `clean` seconds, or only zeros
  /// for long while the microphone itself has given sound a moment ago.
  static func useless(clean: Double, zeros: Double, signal: Double) -> Bool { clean > 2 || zeros > 10 && signal < 1 }

  // MARK: The device

  private func read() {
    stopReading()
    openedAt = now
    device = Self.best(silent)
    let rate = Self.rate(device)
    guard device != 0, rate > 0 else { return }
    note(rate)
    // About 24 pieces a second: enough to follow a voice, and the Mac sleeps in between.
    var frames = UInt32(1 << Int(log2(rate / 24).rounded())), at = Self.address(kAudioDevicePropertyBufferFrameSize)
    AudioObjectSetPropertyData(device, &at, 0, nil, UInt32(MemoryLayout<UInt32>.size), &frames)
    AudioDeviceCreateIOProcIDWithBlock(&reader, device, flow) { [weak self] _, input, _, _, _ in self?.take(input) }
    if reader != nil, AudioDeviceStart(device, reader) != noErr { stopReading() }
  }
  private func stopReading() {
    guard let reader else { return }
    AudioDeviceStop(device, reader)
    AudioDeviceDestroyIOProcID(device, reader)
    self.reader = nil
  }
  private func note(_ rate: Double) { lock.lock(); self.rate = rate; lock.unlock() }

  private static func address(_ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain)
  }
  private static func rate(_ device: AudioObjectID) -> Double {
    var at = address(kAudioDevicePropertyNominalSampleRate), rate = 0.0, size = UInt32(MemoryLayout<Double>.size)
    return AudioObjectGetPropertyData(device, &at, 0, nil, &size, &rate) == noErr ? rate : 0
  }
  /// The microphone chosen in System Settings.
  static var hasInput: Bool { chosen != 0 && !SoundUse.list(chosen, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput).isEmpty }
  private static var chosen: AudioObjectID { SoundUse.number(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultInputDevice) }
  /// The chosen one. But an open microphone in Bluetooth headphones makes all music sound like a
  /// phone call: then the Mac's own, unless that one is `silent`.
  private static func best(_ silent: AudioObjectID) -> AudioObjectID {
    let chosen = chosen
    guard [kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE].contains(SoundUse.number(chosen, kAudioDevicePropertyTransportType)) else { return chosen }
    return SoundUse.list(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDevices).first {
      $0 != silent && SoundUse.number($0, kAudioDevicePropertyTransportType) == kAudioDeviceTransportTypeBuiltIn && !SoundUse.list($0, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput).isEmpty
    } ?? chosen
  }

  // MARK: Without the Mac's own sound

  /// The device is read all along: its sound is used until this one starts, and again when it stops.
  private func startCancelling() {
    let engine = AVAudioEngine(), node = engine.inputNode
    engineAt = now
    guard (try? node.setVoiceProcessingEnabled(true)) != nil, node.outputFormat(forBus: 0).sampleRate > 0 else { failed += 1; tryAt = now + 5; return }
    node.voiceProcessingOtherAudioDuckingConfiguration = .init(enableAdvancedDucking: false, duckingLevel: .min)
    node.installTap(onBus: 0, bufferSize: 2048, format: nil) { [weak self] buffer, _ in self?.flow.sync { self?.take(clean: buffer) } }
    do { try engine.start() } catch {
      node.removeTap(onBus: 0)
      failed += 1
      tryAt = now + 5
      return
    }
    self.engine = engine
    // Another microphone or loudspeaker: it has stopped and is built anew for that one.
    changes = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil) { [weak self] _ in
      self?.control.async { [weak self] in
        guard let self, self.engine === engine, !engine.isRunning else { return }
        // Again and again within seconds: something here does not get along with it.
        if self.now - self.engineAt < 5 { self.failed += 1 }
        self.stopCancelling()
        self.tryAt = self.now + 0.3
      }
    }
  }
  private func stopCancelling() {
    if let changes { NotificationCenter.default.removeObserver(changes) }
    changes = nil
    engine?.inputNode.removeTap(onBus: 0)
    engine?.stop()
    engine = nil
    lock.lock(); cleanAt = 0; lock.unlock()
  }

  // MARK: The sound

  private func take(_ input: UnsafePointer<AudioBufferList>) {
    let parts = UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input))
    guard let first = parts.first, first.mNumberChannels > 0 else { return }
    let frames = Int(first.mDataByteSize) / 4 / Int(first.mNumberChannels)
    lock.lock()
    let rate = rate, cleaned = now - cleanAt < 0.3
    lock.unlock()
    guard let one = Self.empty(rate, frames), let to = one.floatChannelData?[0] else { return }
    to.update(repeating: 0, count: frames)
    var count = 0
    for part in parts {
      let n = Int(part.mNumberChannels)
      guard n > 0, let data = part.mData?.assumingMemoryBound(to: Float.self), Int(part.mDataByteSize) / 4 / n == frames else { continue }
      count += n
      for c in 0..<n { for i in 0..<frames { to[i] += data[i * n + c] } }
    }
    // An interface with many sockets has a microphone in one of them: adding up keeps its loudness.
    if count > 1 { for i in 0..<frames { to[i] /= 2 } }
    // The number of channels changes when another app's call begins or ends, and with it the level.
    if count != channels { channels = count; plain = Loudness() }
    let (level, top) = Loudness.measure(to, frames)
    lock.lock()
    soundAt = now
    if top > 0 { signalAt = soundAt }
    lock.unlock()
    plain.note(level, top, Double(frames) / rate)
    guard !cleaned else { return }
    give(one, louder: plain.quiet > 0.0002 || plain.peak > 0.02 ? 1 : min(200, 0.003 / plain.quiet, 0.5 / max(plain.peak, 1e-6)))
  }
  private func take(clean buffer: AVAudioPCMBuffer) {
    let frames = Int(buffer.frameLength)
    // All its channels are the same.
    guard let from = buffer.floatChannelData?[0], let one = Self.empty(buffer.format.sampleRate, frames), let to = one.floatChannelData?[0] else { return }
    for i in 0..<frames { to[i] = from[i * buffer.stride] }
    let (level, top) = Loudness.measure(to, frames)
    lock.lock()
    cleanAt = now
    if top > 0 { clearAt = cleanAt }
    lock.unlock()
    clean.note(level, top, Double(frames) / buffer.format.sampleRate)
    // A voice may come out softer. What is left of the room stays as low as a quiet room is.
    give(one, louder: max(1, min(30, 0.3 / max(clean.peak, 1e-6), 0.002 / clean.quiet)))
  }
  private static func empty(_ rate: Double, _ frames: Int) -> AVAudioPCMBuffer? {
    guard frames > 0, let mono = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: rate, channels: 1, interleaved: false) else { return nil }
    let one = AVAudioPCMBuffer(pcmFormat: mono, frameCapacity: AVAudioFrameCount(frames))
    one?.frameLength = AVAudioFrameCount(frames)
    return one
  }
  private func give(_ one: AVAudioPCMBuffer, louder: Float) {
    if louder > 1.2, let to = one.floatChannelData?[0] { for i in 0..<Int(one.frameLength) { to[i] = max(-1, min(1, to[i] * louder)) } }
    if converter?.inputFormat != one.format { converter = AVAudioConverter(from: one.format, to: Mic.format) }
    let room = AVAudioFrameCount(Double(one.frameLength) * Mic.format.sampleRate / one.format.sampleRate) + 32
    guard let converter, let out = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: room) else { return }
    var given = false
    converter.convert(to: out, error: nil) { _, status in
      if given { status.pointee = .noDataNow; return nil }
      given = true
      status.pointee = .haveData
      return one
    }
    if out.frameLength > 0 { onSound(out) }
  }
}

/// How loud one source of sound is. While another app is in a call, the system gives everyone else
/// a microphone about 40 dB quieter; this tells that from a quiet room.
struct Loudness {
  /// The level when nobody speaks, and the loudest lately.
  private(set) var quiet: Float = 0.003, peak: Float = 0
  static func measure(_ samples: UnsafePointer<Float>, _ count: Int) -> (level: Float, top: Float) {
    var sum: Float = 0, top: Float = 0
    for i in 0..<count { sum += samples[i] * samples[i]; top = max(top, abs(samples[i])) }
    return ((sum / Float(max(1, count))).squareRoot(), top)
  }
  mutating func note(_ level: Float, _ top: Float, _ seconds: Double) {
    if level > 0 { quiet = min(max(level, 1e-6), quiet * Float(exp(seconds / 5))) }
    peak = max(top, peak * Float(exp(-seconds / 10)))
  }
}

/// What other programs do with sound right now.
struct SoundUse: Equatable {
  /// Programs with an open way to the loudspeakers (not to headphones). Many of them are silent:
  /// a web page keeps it open for its next beep.
  var aloud: Set<pid_t> = []
  /// Those of them that say they play something: they keep the Mac awake for it.
  var playing: Set<pid_t> = []
  /// Another program records: a call, a meeting, a voice note.
  var call = false

  private static var inputs: [AudioObjectID] {
    list(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDevices).filter {
      !list($0, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput).isEmpty
    }
  }

  static var busyForTask: Bool {
    #if !CHECK_UI
    // Older systems cannot distinguish our own input from another recorder.
    // Defer automatic work conservatively without muting normal voice requests.
    if #unavailable(macOS 14.2) {
      return inputs.contains { number($0, kAudioDevicePropertyDeviceIsRunningSomewhere) != 0 }
    }
    #endif
    return now().call
  }

  static func watchCall(_ changed: @escaping () -> Void) -> () -> Void {
    var remove = [() -> Void]()
    func watch(_ id: AudioObjectID, _ selector: AudioObjectPropertySelector) {
      var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
      let listener: AudioObjectPropertyListenerBlock = { _, _ in changed() }
      if AudioObjectAddPropertyListenerBlock(id, &address, .main, listener) == noErr {
        remove.append { AudioObjectRemovePropertyListenerBlock(id, &address, .main, listener) }
      }
    }
    let system = AudioObjectID(kAudioObjectSystemObject)
    if #available(macOS 14.2, *) {
      watch(system, kAudioHardwarePropertyProcessObjectList)
      for id in list(system, kAudioHardwarePropertyProcessObjectList) { watch(id, kAudioProcessPropertyIsRunningInput) }
    } else {
      watch(system, kAudioHardwarePropertyDevices)
      for id in inputs { watch(id, kAudioDevicePropertyDeviceIsRunningSomewhere) }
    }
    return { for cancel in remove { cancel() } }
  }

  static var now = read
  private static func read() -> SoundUse {
    var use = SoundUse()
    guard #available(macOS 14.2, *) else { return use }
    let me = ProcessInfo.processInfo.processIdentifier
    var web = Set<pid_t>()
    for process in list(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyProcessObjectList) {
      let plays = number(process, kAudioProcessPropertyIsRunningOutput) != 0, records = number(process, kAudioProcessPropertyIsRunningInput) != 0
      guard plays || records else { continue }
      let pid = pid_t(bitPattern: number(process, kAudioProcessPropertyPID)), id = text(process, kAudioProcessPropertyBundleID)
      // The Mac's own listeners and its alert sounds are neither a call nor a song.
      guard pid != me, !["com.apple.CoreSpeech", "com.apple.siri", "com.apple.assistant", "com.apple.audio", "com.apple.systemsound"].contains(where: id.hasPrefix) else { continue }
      if plays { use.aloud.insert(pid) }
      if plays, id.hasPrefix("com.apple.WebKit") { web.insert(pid) }
      if records { use.call = true }
    }
    if !use.aloud.isEmpty, !loudspeakers { use.aloud = [] }
    if !use.aloud.isEmpty {
      let awake = awake
      use.playing = use.aloud.filter { pid in
        // A browser plays in a helper: it is the browser itself, or its window, that says so.
        var at = pid
        for _ in 0..<4 where at > 1 { if awake[at] != nil { return true }; at = parent(at) }
        return web.contains(pid) && awake.values.contains { $0.contains("WebCore") }
      }
    }
    return use
  }
  /// Programs that keep the Mac awake themselves, and what for.
  private static var awake: [pid_t: String] {
    var found: Unmanaged<CFDictionary>?
    guard IOPMCopyAssertionsByProcess(&found) == kIOReturnSuccess, let all = found?.takeRetainedValue() as? [NSNumber: [[String: Any]]] else { return [:] }
    var names: [pid_t: String] = [:]
    for (pid, notes) in all {
      let sleep = notes.filter { ["NoIdleSleepAssertion", "NoDisplaySleepAssertion", "PreventUserIdleSystemSleep", "PreventUserIdleDisplaySleep"].contains($0["AssertType"] as? String ?? "") }
      if !sleep.isEmpty { names[pid.int32Value] = sleep.map { $0["AssertName"] as? String ?? "" }.joined(separator: " ") }
    }
    return names
  }
  private static func parent(_ pid: pid_t) -> pid_t {
    var info = proc_bsdinfo(), size = Int32(MemoryLayout<proc_bsdinfo>.size)
    size = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size)
    return size > 0 ? pid_t(info.pbi_ppid) : 0
  }
  private static var player: AudioObjectID { AudioObjectID(number(AudioObjectID(kAudioObjectSystemObject), kAudioHardwarePropertyDefaultOutputDevice)) }
  /// Nothing that is played now can be heard.
  static var muted: Bool {
    #if CHECK_UI
    false
    #else
    number(player, kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput) != 0 || number(player, kAudioHardwareServiceDeviceProperty_VirtualMainVolume, kAudioObjectPropertyScopeOutput, orElse: 1) == 0
    #endif
  }
  /// So many seconds later than it was played something is still heard, by way of the air.
  static var late: Double {
    switch number(player, kAudioDevicePropertyTransportType) {
    case kAudioDeviceTransportTypeAirPlay: 2.2
    case kAudioDeviceTransportTypeBluetooth, kAudioDeviceTransportTypeBluetoothLE: 0.3
    default: 0
    }
  }
  /// Would something played now be heard in the room?
  private static var loudspeakers: Bool {
    if muted { return false }
    let device = player
    switch number(device, kAudioDevicePropertyTransportType) {
    case kAudioDeviceTransportTypeBuiltIn:
      // The headphone socket belongs to the same device.
      return number(device, kAudioDevicePropertyDataSource, kAudioObjectPropertyScopeOutput) != 0x6864_706E  // 'hdpn'
    case kAudioDeviceTransportTypeHDMI, kAudioDeviceTransportTypeDisplayPort: return true
    default: return false
    }
  }
  static func number(_ object: AudioObjectID, _ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal, orElse: UInt32 = 0) -> UInt32 {
    var at = AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain)
    var value: UInt32 = 0, size = UInt32(MemoryLayout<UInt32>.size)
    return AudioObjectGetPropertyData(object, &at, 0, nil, &size, &value) == noErr ? value : orElse
  }
  private static func text(_ object: AudioObjectID, _ what: AudioObjectPropertySelector) -> String {
    var at = AudioObjectPropertyAddress(mSelector: what, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    var value: Unmanaged<CFString>?, size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
    return AudioObjectGetPropertyData(object, &at, 0, nil, &size, &value) == noErr ? value?.takeRetainedValue() as String? ?? "" : ""
  }
  static func list(_ object: AudioObjectID, _ what: AudioObjectPropertySelector, _ scope: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal) -> [AudioObjectID] {
    var at = AudioObjectPropertyAddress(mSelector: what, mScope: scope, mElement: kAudioObjectPropertyElementMain)
    var size: UInt32 = 0
    guard AudioObjectGetPropertyDataSize(object, &at, 0, nil, &size) == noErr else { return [] }
    var values = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
    return AudioObjectGetPropertyData(object, &at, 0, nil, &size, &values) == noErr ? values : []
  }
}
