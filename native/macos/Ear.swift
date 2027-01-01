import AVFoundation
import Speech

/// Turns the sound of one sentence into words.
protocol Writer: AnyObject {
  func add(_ sound: AVAudioPCMBuffer)
  /// No more sound: its last words are wanted now.
  func end()
  func cancel()
}

/// Listens until told to stop and hands over one finished sentence at a time. Speech is turned
/// into words on this Mac. The microphone stays open between sentences, and what it gives is kept
/// until the sentence is over, so nothing is lost while Openfall works, while a sentence is being
/// finished, or when speech recognition has to start again.
final class Ear {
  /// Words so far in the current sentence, each time they change.
  var voicePrint: VoicePrint?
  var enrolling = false
  var onVoiceSample: ([Float], Int32) -> Void = { _, _ in }
  var onVoiceNotice: (String) -> Void = { _ in }
  var onVoiceStart: () -> Void = {}
  private var voiceAudio: [Float] = []
  private var checksVoice: Bool { voicePrint != nil || enrolling }

  var onWords: (String) -> Void = { _ in }
  /// What the second engine heard at a pause, which for one short word is sooner than the first, and
  /// how sure it was.
  var onPause: (String, Double?) -> Void = { _, _ in }
  /// A pause after only "open …": act on it now, more may follow.
  var onOpening: (String) -> Void = { _ in }
  /// A finished sentence, other ways it may have been meant, and how sure recognition was of its
  /// words, where that is known.
  var onSaid: (String, [String], Double?) -> Void = { _, _, _ in }
  /// Why nothing can be heard just now, while it keeps trying; nil when all is well again.
  var onTrouble: (String?) -> Void = { _ in }
  /// How loud the voice is, from 0 to 1, with every piece of sound. A room that is never quiet is
  /// no voice.
  var onLevel: (Double) -> Void = { _ in }
  /// Names it should expect: what the window in front shows.
  var typingHints: [String]?
  var names: [String] = [] { didSet { if names != oldValue { known = nil; if text.isEmpty, timer != nil, !closing, now - voiceAt > 1 { renew() } } } }
  /// The same and all the others it knows, by their sound.
  private var known: [Vocabulary.Name]?
  func learned() { known = nil }
  /// While a question is open: are these words all of an answer to it? Then nobody waits for more.
  var whole: (String) -> Bool = { _ in false }
  /// Take the Mac's own sound out of what the microphone hears.
  var cancelling = false { didSet { mic?.cancelling = cancelling } }

  /// What writes the words down, how finished a voice sounds, a second opinion on the words, and
  /// the time: the checks put their own here.
  var writer: (_ hints: [String], _ fresh: Bool, _ punctuation: Bool, _ told: @escaping (_ words: String?, _ others: [String], _ final: Bool, _ failed: Bool) -> Void) -> Writer? = Dictation.init
  lazy var finished: ([Float]) -> Double? = { [voice = Turn()] in voice.finished($0) }
  lazy var hearAgain: ([Float], @escaping (Heard) -> Void) -> Bool = { [second = Second()] in second.hear($0, $1) }
  /// Seconds without any sound from the microphone, and how to put a new one in its place.
  lazy var deaf: () -> Double = { [weak self] in self?.mic?.deaf ?? 0 }
  lazy var renewMic: () -> Void = { [weak self] in self?.openMic() }
  static var clock = { ProcessInfo.processInfo.systemUptime }
  static var lowPower = { ProcessInfo.processInfo.isLowPowerModeEnabled }

  private var mic: Mic?
  /// When the microphone was last replaced, when it is the next time, and the wait after that.
  private var newAt = -Double.infinity, renewAt = Double.infinity, renewEvery = 15.0
  private let lock = NSLock()
  /// The one that gets the sound, and the one whose last words are awaited.
  private var writing: Writer?, ending: Writer?
  /// The next one is made anew from the ground up.
  private var fresh = false
  private var sound = Sound()
  /// The last sample of the piece before, on the microphone's thread.
  private var before: Float = 0
  /// The first sample of this sentence, and where a voice began in it.
  private var from = 0, voiceFrom = 0
  private var timer: Timer?
  /// Current timer cadence and tolerance, exposed for wake-up checks.
  private(set) var timerInterval = 0.0
  private(set) var timerTolerance = 0.0
  /// Waiting in silence: no active speech, partial words, closing, or pending retry.
  var idle: Bool { text.isEmpty && spokeAt == 0 && !closing && retryAt == 0 && !owed }
  private var awake: NSObjectProtocol?
  private var turn = UUID()
  private var failures = 0, retryAt = 0.0
  /// So many seconds of recognition without a word before it is started afresh.
  private var doubt = 8.0
  private var trouble: String?
  private var began = 0.0, closedAt = 0.0
  private(set) var text = ""
  private(set) var closing = false
  private var opened = ""
  private var others: [String] = []
  /// The voice itself said so.
  var sureOfEnd: Bool { pause.finished >= 0.8 }
  /// At this moment the voice paused: what the second engine heard up to there ("" while it
  /// works), with its names put right, how sure it was, and how finished the voice sounded.
  private var pause: (upTo: Double, heard: String, plain: String, sure: Double?, finished: Double) = (0, "", "", nil, 0)
  /// The second engine is at work. And the first one has given its last words meanwhile.
  private var working = false, waiting = false
  /// The end of the voice in the sentence that is being finished.
  private var voiceEnd = 0.0
  /// When the voice of this sentence was first heard, and for how long since.
  private var spokeAt = 0.0, spoken = 0.0
  /// What the voice said about the end of the sentence, and for which words.
  var judged: (text: String, finished: Double?) = ("", nil)
  var wordsAt = 0.0, voiceAt = 0.0, room: Float = 0.002
  /// The share of the last quarter of a minute with sound in it.
  private(set) var busy = 0.0
  private var now: Double { Ear.clock() }

  /// Why listening can never work here, whatever happens later.
  static var impossible: String? {
    Dictation.best()?.supportsOnDeviceRecognition == true ? nil : "On-device dictation is unavailable for this language."
  }

  /// Without `mic`, sound comes only through `take`.
  func start(mic: Bool = true) {
    // Otherwise the system slows an app down that nobody has looked at for a while.
    awake = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "Listening")
    // Both take a moment to load: before the first sentence, not after it.
    if mic { openMic() }
    _ = finished
    _ = hearAgain
    renewAt = now + renewEvery
    begin()
    installTimer(fast: !idle)
  }
  /// Fast 100 ms ticks only while speaking, transcribing, closing, or retrying; slow coalesced ticks while waiting.
  private func installTimer(fast: Bool) {
    let saving = Ear.lowPower()
    let interval = fast ? 0.1 : saving ? 4.0 : 2.0
    let tolerance = fast ? 0.02 : saving ? 2.0 : 1.0
    guard timer == nil || interval != timerInterval else { return }
    timer?.invalidate()
    let next = Timer(timeInterval: interval, repeats: true) { [weak self] _ in self?.tick() }
    next.tolerance = tolerance
    // Also while a menu is open.
    RunLoop.main.add(next, forMode: .common)
    timer = next
    timerInterval = interval
    timerTolerance = tolerance
  }
  private func schedule() {
    guard timer != nil else { return }
    installTimer(fast: !idle)
  }
  private func openMic() {
    mic?.close()
    let mic = Mic()
    mic.onSound = { [weak self, weak mic] in if let self, let mic, self.mic === mic { self.take($0) } }
    mic.cancelling = cancelling
    self.mic = mic
    mic.open()
  }
  func stop() {
    timer?.invalidate()
    timer = nil
    timerInterval = 0
    timerTolerance = 0
    if let awake { ProcessInfo.processInfo.endActivity(awake) }
    awake = nil
    turn = UUID()
    mic?.close()
    mic = nil
    lock.lock()
    let last = [writing, ending]
    writing = nil; sound = Sound(); from = 0; voiceFrom = 0
    lock.unlock()
    ending = nil
    last.forEach { $0?.cancel() }
  }
  private var quietUntil = 0.0
  func skipCue(until end: Double) {
    lock.lock()
    quietUntil = end
    lock.unlock()
  }
  /// Sound from the microphone, on its own thread: 16 kHz, one channel.
  func take(_ buffer: AVAudioPCMBuffer) {
    guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return }
    let new = UnsafeBufferPointer(start: samples, count: Int(buffer.frameLength))
    lock.lock()
    if now < quietUntil { lock.unlock(); return }
    sound.add(new)
    writing?.add(buffer)
    lock.unlock()
    // Without the low sounds: a fan is mostly those, a voice is not.
    var sum: Float = 0
    for s in new { let high = s - 0.95 * before; before = s; sum += high * high }
    let level = (sum / Float(new.count)).squareRoot(), seconds = Double(new.count) / Sound.rate
    DispatchQueue.main.async { self.hear(level, seconds) }
  }
  /// The sound of this sentence from a sample on, or its last eight seconds.
  func sentence(from start: Int? = nil) -> [Float] {
    lock.lock()
    defer { lock.unlock() }
    return Array(sound.since(max(from, start ?? sound.end - Int(8 * Sound.rate))))
  }

  /// A new sentence. What was said since the last one ended goes in first.
  private func begin() {
    turn = UUID()
    let current = turn
    text = ""; head = ""; latest = ""; opened = ""; judged = ("", nil); closing = false; began = now; wordsAt = now; retryAt = 0
    voiceAudio = []
    others = []; pause = (0, "", "", nil, 0); spokeAt = 0; spoken = 0; working = false; waiting = false
    lock.lock()
    let last = [writing, ending]
    writing = nil
    lock.unlock()
    ending = nil
    last.forEach { $0?.cancel() }
    if enrolling {
      lock.lock(); sound.forget(before: from); lock.unlock()
      schedule()
      return
    }
    let next = writer(Vocabulary.hints((typingHints ?? []) + names), fresh, typingHints != nil) { [weak self] words, others, final, failed in
      guard let self, self.turn == current else { return }
      self.others = others
      self.receive(words, final: final, failed: failed)
    }
    fresh = false
    guard let next else { retry(); return }
    lock.lock()
    sound.forget(before: from)
    if let missed = Sound.buffer(sound.since(from)) { next.add(missed) }
    writing = next
    lock.unlock()
    schedule()
  }
  /// Hear the last seconds again with a fresh recognition.
  private func again(from seconds: Double) {
    lock.lock(); from = max(from, sound.end - Int(seconds * Sound.rate)); lock.unlock()
    begin()
  }
  /// Start over in a quiet moment. A voice that has no words yet is heard again from its start.
  private func renew() {
    let last = Int((spokeAt > 0 ? 8 : 1) * Sound.rate)
    // It heard a voice and wrote nothing: with a new connection.
    if spokeAt > 0 { fresh = true }
    lock.lock(); from = max(from, sound.end - last, spokeAt > 0 ? voiceFrom : 0); lock.unlock()
    begin()
  }
  /// Recognition ended without words. Silence does that, which is normal; when it keeps happening
  /// something is wrong, and it is tried again more slowly, but never given up.
  private func retry() {
    // From here on the sound is only kept, for the next recognition; this one has had its say.
    lock.lock(); writing = nil; lock.unlock()
    turn = UUID()
    owed = now - began <= 5 && (owed || spokeAt > 0)
    failures = now - began > 5 ? 1 : failures + 1
    // The service behind it may have been restarted: ask for a new connection.
    fresh = failures > 2
    retryAt = now + min(5, 0.1 * pow(2, Double(min(failures, 6))))
    schedule()
  }
  /// Forget the current sentence and listen on.
  func drop(keeping: Double = 0) { lock.lock(); from = max(from, sound.end - Int(keeping * Sound.rate)); lock.unlock(); begin() }

  func receive(_ words: String?, final: Bool, failed: Bool) {
    if let words, !words.isEmpty, head + words != text {
      let old = Self.words(latest), new = Set(Self.words(words))
      if Self.startsOver, voiceAt - wordsAt > 0.8, old.filter(new.contains).count * 2 < old.count { head = text + " " }
      latest = words
      let words = head + words
      text = words
      wordsAt = now
      failures = 0
      owed = false
      doubt = 8
      schedule()
      if !closing && !final && !checksVoice { onWords(words) }
    }
    guard final || failed else { return }
    if text.isEmpty || failed && !final && !closing && !repeated { repeated = !text.isEmpty; retry() }
    // The other one is nearly there, and hears better.
    else if closing, working, now - closedAt < 0.5 { waiting = true } else { deliver() }
  }
  /// Before macOS 26, recognition may begin a new transcript after a pause in the sentence. What
  /// it had written by then, and its newest transcript.
  static var startsOver = { if #available(macOS 26, *) { false } else { true } }()
  private var head = "", latest = ""
  /// Recognition broke off in the middle of the words and hears the sentence once more.
  private var repeated = false
  /// It broke off before the first word: where the voice began still counts.
  private var owed = false
  private func deliver() {
    repeated = false
    let first = text.trimmingCharacters(in: .whitespacesAndNewlines)
    // The second engine gets far fewer words wrong. When it heard all of the sentence, that is the
    // sentence; and else it is still worth knowing.
    let whole = (typingHints == nil || first.isEmpty) && !pause.heard.isEmpty && (closing ? voiceEnd : voiceAt) - pause.upTo <= 0.25
    let said = whole ? pause.heard : first, sure = whole ? pause.sure : nil
    let also = Self.different(said, [pause.heard, pause.plain, first].filter { !$0.isEmpty } + others)
    if checksVoice {
      let sound = closing ? voiceAudio : sentence(from: voiceFrom)
      let (bands, frames) = VoicePrint.features(sound)
      if closing { begin() } else { drop() }
      if enrolling { onVoiceSample(bands, frames); return }
      if let match = voicePrint?.match(bands, frames), !said.isEmpty {
        if match < 0 { onVoiceNotice(VoicePrint.different); return }
        if match == 0 {
          onSaid(said, also, sure)
          onVoiceNotice(VoicePrint.uncertain)
          return
        }
      }
    } else if closing { begin() } else { drop() }
    if !said.isEmpty { onSaid(said, also, sure) }
  }
  /// The voice paused or the sentence is over: the second engine hears it from its start.
  private func hearOnceMore() {
    let upTo = voiceAt, current = turn
    pause = (upTo, "", "", nil, finished(sentence()) ?? 0)
    // Nobody gives an order that long: it is a film, and hearing all of it at every pause is work.
    let said = sentence(from: voiceFrom)
    guard Double(said.count) < 20 * Sound.rate else { return }
    working = hearAgain(said) { [weak self] heard in
      guard let self, self.turn == current, self.pause.upTo == upTo else { return }
      self.working = false
      let known = self.known ?? Vocabulary.names(self.names)
      self.known = known
      self.pause.heard = Vocabulary.mended(heard, told: self.text, names: known)
      self.pause.plain = heard.text
      self.pause.sure = heard.sure
      if self.waiting { self.deliver() } else if !self.closing, !self.checksVoice, !heard.text.isEmpty { self.onPause(self.pause.heard, heard.sure) }
    }
  }
  /// Follow the room's quiet level down at once and up slowly, an eighth in a second; a voice
  /// stands well above it.
  private(set) var receivedSound = false
  func hear(_ level: Float, _ seconds: Double) {
    if level > 0 { receivedSound = true }
    room = min(level, room * Float(1 + seconds / 8) + Float(seconds / 5000))
    let least = max(room * 3, 0.0012), loud = level > least
    busy += ((loud ? 1 : 0) - busy) * min(1, seconds / 15)
    onLevel(loud && busy < 0.8 ? min(1, 0.2 + log2(Double(level / least)) / 5) : 0)
    guard loud else { return }
    voiceAt = now
    spoken += seconds
    if spokeAt == 0 {
      spokeAt = now
      // The voice began a little before it was loud.
      if !owed { lock.lock(); voiceFrom = sound.end - Int(0.8 * Sound.rate); lock.unlock() }
      if voicePrint != nil, !enrolling { onVoiceStart() }
      schedule()
    }
  }
  func tick() {
    let silence = deaf(), nothingYet = silence > now - newAt - 0.5
    // The microphone starts itself again. Should it hang while doing so, another one takes its
    // place: after a quarter of a minute, then less and less often, but without an end.
    if silence < 1, !nothingYet { renewEvery = 15; renewAt = now + 15 } else if now >= renewAt {
      renewEvery = min(renewEvery * 2, 600)
      newAt = now
      renewAt = now + renewEvery
      renewMic()
    }
    let why = silence > 4 || nothingYet ? "Waiting for the microphone…" : failures > 1 && Dictation.why != nil ? Dictation.why : failures > 6 ? "Waiting for speech recognition…" : nil
    if why != trouble { trouble = why; onTrouble(why) }
    if retryAt > 0 {
      guard now >= retryAt else { return }
      if spokeAt > 0 || owed { lock.lock(); from = max(from, voiceFrom); lock.unlock(); begin() } else { again(from: 0.5) }
    }
    if closing {
      // The final words are late: use what was heard.
      if now - closedAt > (waiting ? 0.5 : wordsAt < voiceEnd + 0.15 ? 2 : 0.7) { deliver() }
      return
    }
    if enrolling {
      if spokeAt > 0, now - voiceAt >= 0.7 || now - spokeAt >= 8 { deliver() }
      return
    }
    // The voice paused. Words follow it by a moment, which is time enough for a second hearing.
    if spokeAt > 0, now - voiceAt >= 0.15, voiceAt - pause.upTo > 0.25 { hearOnceMore() }
    if pause.upTo == voiceAt, !pause.heard.isEmpty, now - voiceAt >= (pause.finished >= 0.5 ? 0.5 : 0.9), whole(pause.heard) {
      if text.isEmpty { receive(pause.heard, final: false, failed: false) }
      close()
      return
    }
    if text.isEmpty {
      if pause.upTo == voiceAt, !pause.heard.isEmpty, now - voiceAt > 0.5 {
        // The first engine missed it, as it does with a single short word; the second did not.
        receive(pause.heard, final: false, failed: false)
      } else if spoken > doubt / 2 && now - began > doubt || doubt == 8 && spoken > 0.5 && now - voiceAt > 2.5 {
        // A voice for seconds and not one word: this recognition may be dead, or it is music.
        doubt = min(doubt * 2, 60)
        fresh = true
        again(from: 8)
      } else if now - began > 50, now - voiceAt > 1 || now - began > 70 {
        // One recognition is not meant to run for hours: start over, best in a quiet moment.
        renew()
      }
      return
    }
    // The voice itself says the sentence is over: written words lag behind it, and closing brings
    // the last of them at once. What was said must not ask for more.
    let heard = pause.heard.isEmpty ? text : pause.heard
    if pause.upTo == voiceAt, pause.finished >= 0.8, now - voiceAt >= 0.45, Self.words(text).count >= 3,
      !Self.unfinished(heard, pause.finished), !Self.bareOpen(heard) { close(); return }
    let quiet = now - wordsAt
    if quiet >= 0.35, opened != text, Self.bareOpen(text), !Self.unfinished(text), nothingFollows(quiet) {
      opened = text
      if !checksVoice { onOpening(text.trimmingCharacters(in: CharacterSet(charactersIn: ".?! "))) }
    }
    if quiet >= 0.2, now - voiceAt >= 0.2, judged.text != text {
      judged = (text, finished(sentence()))
    }
    let patience = Self.patience(text, judged.text == text ? judged.finished : nil)
    guard quiet >= patience else { return }
    // Words can lag behind the voice. Steady noise must not hold the request forever.
    if now - voiceAt < min(0.4, patience) && quiet < patience + 2 { return }
    close()
  }
  /// Written words lag behind the voice, and "open chess" may go on with "dot com". So the voice has
  /// to pause as well, and the second engine must have heard no more than that; without one, or in a
  /// room that is never quiet, a longer moment tells.
  private func nothingFollows(_ quiet: Double) -> Bool {
    let paused = now - voiceAt
    if paused >= 0.2, pause.upTo == voiceAt, !pause.heard.isEmpty { return Self.words(pause.heard).count <= Self.words(text).count && Self.bareOpen(pause.heard) }
    return paused >= 0.7 || quiet >= 1.5
  }
  /// No more sound for this sentence: its final words come next.
  func finishTyping() { if !closing { close() } }
  func deliverTyping() { if closing { deliver() } }
  private func close() {
    // In a room that is never quiet there was no pause to hear it at.
    if spokeAt > 0, voiceAt - pause.upTo > 0.25 { hearOnceMore() }
    closing = true
    closedAt = now
    voiceEnd = voiceAt
    schedule()
    if checksVoice { voiceAudio = sentence(from: voiceFrom) }
    lock.lock()
    from = sound.end
    ending = writing
    writing = nil
    lock.unlock()
    ending?.end()
    // The better one has all of it: nothing to wait for.
    if !working, let sure = pause.sure, sure >= Moment.clear, !pause.heard.isEmpty, !text.isEmpty, voiceEnd - pause.upTo <= 0.25 { deliver() }
  }
}

/// The sound of the current sentence, at most half a minute. In memory only.
struct Sound {
  static let rate = 16_000.0
  private var samples: [Float] = []
  /// Samples are counted from the first one ever; this many are gone.
  private var gone = 0
  var end: Int { gone + samples.count }
  mutating func add(_ new: UnsafeBufferPointer<Float>) {
    samples.append(contentsOf: new)
    if samples.count > Int(35 * Sound.rate) { forget(before: end - Int(30 * Sound.rate)) }
  }
  mutating func forget(before n: Int) {
    let old = min(max(0, n - gone), samples.count)
    samples.removeFirst(old)
    gone += old
  }
  func since(_ n: Int) -> ArraySlice<Float> { samples[min(max(0, n - gone), samples.count)...] }
  static func buffer(_ samples: ArraySlice<Float>) -> AVAudioPCMBuffer? {
    guard !samples.isEmpty, let b = AVAudioPCMBuffer(pcmFormat: Mic.format, frameCapacity: AVAudioFrameCount(samples.count)) else { return nil }
    b.frameLength = b.frameCapacity
    samples.withUnsafeBufferPointer { b.floatChannelData![0].update(from: $0.baseAddress!, count: samples.count) }
    return b
  }
}
