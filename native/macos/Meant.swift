import Foundation

/// Is a sentence said to the computer, or to someone in the room? A small linear model over
/// hashed pieces of words, trained on open data in 51 languages: what people ask of assistants
/// against what they say to each other (`native/macos/meant`). It takes microseconds and runs on
/// this Mac. What it takes for talk goes nowhere. Only while the person works with Openfall does a
/// sentence in doubt go to their agent, which finds out (`Ear.Moment.together`).
struct Meant {
  static let size = 1 << 18
  static let shared = Meant(Bundle.main.url(forResource: "meant", withExtension: "bin"))
  /// One for a request out of the blue, one for the time after a request, when "the cheaper one"
  /// is one too.
  private var heads: [(scale: Float, bias: Float, weights: [Int8])] = []

  /// The file, for each of the two: scale and bias as 32-bit numbers, then a byte for every piece.
  init(_ url: URL?) {
    let part = 8 + Meant.size
    guard let url, let data = try? Data(contentsOf: url), data.count == 2 * part else { return }
    heads = [0, part].map { at in
      let numbers = [at, at + 4].map { i in data.withUnsafeBytes { Float(bitPattern: UInt32(littleEndian: $0.loadUnaligned(fromByteOffset: i, as: UInt32.self))) } }
      return (numbers[0], numbers[1], data[(at + 8)..<(at + part)].map { Int8(bitPattern: $0) })
    }
  }
  /// 0 (talk) to 1 (a request); nil without the model.
  func score(_ text: String, after: Bool = false) -> Double? {
    let pieces = Meant.pieces(text)
    guard !heads.isEmpty, !pieces.isEmpty else { return nil }
    let (scale, bias, weights) = heads[after ? 1 : 0]
    let sum = pieces.reduce(0) { $0 + Int(weights[Int($1)]) }
    return 1 / (1 + exp(-Double(bias + scale * Float(sum) / Float(pieces.count).squareRoot())))
  }

  /// Words, pairs of words with the start and the end, and runs of two to four letters, which
  /// also work for languages written without spaces. Each is a number below `size`.
  static func pieces(_ text: String) -> [UInt32] {
    // Lower case, all digits alike, anything that is not part of a word a space.
    var plain: [UInt32] = [32]
    for s in text.lowercased().unicodeScalars {
      switch s.properties.generalCategory {
      case .decimalNumber: plain.append(48)
      case .uppercaseLetter, .lowercaseLetter, .titlecaseLetter, .modifierLetter, .otherLetter, .nonspacingMark, .spacingMark, .enclosingMark, .letterNumber, .otherNumber:
        plain.append(s.value)
      default:
        if s == "'" || s == "’" { plain.append(39) } else if plain.last != 32 { plain.append(32) }
      }
    }
    if plain.last != 32 { plain.append(32) }
    guard plain.count > 2 else { return [] }
    var found = Set<UInt32>()
    func add(_ kind: UInt32, _ part: ArraySlice<UInt32>) {
      var h: UInt32 = 2_166_136_261 ^ kind
      for v in part { h = (h ^ v) &* 16_777_619; h ^= h >> 15 }
      found.insert(h & UInt32(size - 1))
    }
    for i in plain.indices {
      for n in 2...4 where i + n <= plain.count { add(UInt32(n), plain[i..<(i + n)]) }
    }
    // Words, given by the spaces around them.
    let gaps = plain.indices.filter { plain[$0] == 32 }
    for (k, start) in gaps.enumerated().dropLast() {
      add(10, plain[start...gaps[k + 1]])
      // The first pair begins with the start of the sentence, the last one ends with its end.
      if k + 2 < gaps.count { add(11, plain[start...gaps[k + 2]]) }
    }
    add(12, plain[0...gaps[1]])
    add(13, plain[gaps[gaps.count - 2]...])
    if gaps.count > 2 { add(14, plain[0...gaps[2]]) }
    return Array(found)
  }
}
