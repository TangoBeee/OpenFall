import AVFoundation
import CoreML

/// Judges from the voice itself whether a sentence is over: tone and pace differ between a pause
/// to think and an end. Works on the last seconds of sound, on this Mac, in 23 languages.
final class Turn {
  private static let window = 128_000  // 8 s at 16 kHz
  private var model: MLModel?
  private let lock = NSLock()

  init(_ url: URL? = Bundle.main.url(forResource: "smart_turn", withExtension: "mlmodelc")) {
    guard let url else { return }
    // Loading takes most of a second. Until then pauses alone decide.
    DispatchQueue.global(qos: .userInitiated).async { [weak self] in
      let config = MLModelConfiguration()
      config.computeUnits = .cpuAndNeuralEngine
      let model = try? MLModel(contentsOf: url, configuration: config)
      self?.lock.lock()
      self?.model = model
      self?.lock.unlock()
    }
  }
  var ready: Bool { lock.lock(); defer { lock.unlock() }; return model != nil }

  /// 0 (more is coming) to 1 (finished); nil when it cannot tell. Takes a few milliseconds.
  /// `sound`: the sentence so far, 16 kHz, one channel.
  func finished(_ sound: [Float]) -> Double? {
    lock.lock()
    let model = self.model
    lock.unlock()
    let tail = sound.suffix(Turn.window)
    // Less than half a second of sound says nothing.
    guard let model, tail.count > 8000,
      let input = try? MLMultiArray(shape: [1, NSNumber(value: Turn.window)], dataType: .float32) else { return nil }
    let into = input.dataPointer.bindMemory(to: Float.self, capacity: Turn.window)
    into.update(repeating: 0, count: Turn.window - tail.count)
    tail.withUnsafeBufferPointer { (into + (Turn.window - tail.count)).update(from: $0.baseAddress!, count: tail.count) }
    guard let features = try? MLDictionaryFeatureProvider(dictionary: ["audio": input]),
      let out = try? model.prediction(from: features).featureValue(for: "probability")?.multiArrayValue, out.count > 0 else { return nil }
    return out[0].doubleValue
  }
}
