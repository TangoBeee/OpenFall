// Companion to time_window_pixels_and_warm_stream. No frames leave the callback.
import ScreenCaptureKit
import Accelerate

@available(macOS 14, *)
final class Frames: NSObject, SCStreamOutput {
  var times = [UInt64]()
  var skipped = 0
  let done = DispatchSemaphore(value: 0)

  func enough() -> Bool { done.wait(timeout: .now() + 10) == .success }

  func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
    guard times.count < 30, let image = sample.imageBuffer,
      let info = (CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
        as? [[SCStreamFrameInfo: Any]])?.first,
      info[.status] as? Int == SCFrameStatus.complete.rawValue,
      let start = info[.displayTime] as? UInt64 else { return }
    if skipped < 5 { skipped += 1; return }
    guard CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else { return }
    defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
    let w = CVPixelBufferGetWidth(image), h = CVPixelBufferGetHeight(image)
    var src = vImage_Buffer(data: CVPixelBufferGetBaseAddress(image), height: UInt(h), width: UInt(w),
      rowBytes: CVPixelBufferGetBytesPerRow(image))
    let rgb = UnsafeMutableRawPointer.allocate(byteCount: w*h*3, alignment: 64)
    defer { rgb.deallocate() }
    var dst = vImage_Buffer(data: rgb, height: UInt(h), width: UInt(w), rowBytes: w*3)
    guard vImageConvert_BGRA8888toRGB888(&src, &dst, 0) == kvImageNoError else { return }
    let end = mach_absolute_time()
    guard end >= start else { return }
    var scale = mach_timebase_info_data_t()
    mach_timebase_info(&scale)
    times.append((end-start) * UInt64(scale.numer) / UInt64(scale.denom) / 1000)
    if times.count == 30 { done.signal() }
  }
}

if #available(macOS 14, *) {
  Task {
    do {
      let args = CommandLine.arguments
      let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
      guard let win = content.windows.first(where: { $0.windowID == UInt32(args[1]) }) else { exit(1) }
      let config = SCStreamConfiguration()
      config.showsCursor = false
      config.ignoreShadowsSingleWindow = true
      config.width = Int(args[2])!
      config.height = Int(args[3])!
      config.pixelFormat = kCVPixelFormatType_32BGRA
      config.minimumFrameInterval = CMTime(value: 1, timescale: 60)
      let stream = SCStream(filter: SCContentFilter(desktopIndependentWindow: win), configuration: config, delegate: nil)
      let frames = Frames(), queue = DispatchQueue(label: "frames")
      try stream.addStreamOutput(frames, type: .screen, sampleHandlerQueue: queue)
      try await stream.startCapture()
      let enough = frames.enough()
      try await stream.stopCapture()
      guard enough else { print("Need 35 changing frames"); exit(1) }
      let times = queue.sync { frames.times.sorted() }
      print("Warm stream display to RGB median \(times[15]) us, p90 \(times[26]) us")
      exit(0)
    } catch { exit(1) }
  }
  dispatchMain()
} else { exit(1) }
