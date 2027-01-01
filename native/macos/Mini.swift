import AppKit
import JavaScriptCore
import WebKit

struct MiniPage: Decodable, Equatable {
  let name: String
  let html: String
  let sources: [String]?
}

final class MiniMarkup: NSObject, XMLParserDelegate {
  static let pageLimit = 24 * 1024, notesLimit = 4096
  static let url = URL(string: "openfall-mini://view/page")!
  static let policy = "default-src 'none'; connect-src 'none'; script-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'"
  static let rules = """
    [{"trigger":{"url-filter":".*"},"action":{"type":"block"}},
     {"trigger":{"url-filter":"^openfall-mini://view/page$"},"action":{"type":"ignore-previous-rules"}}]
    """
  static func accepts(_ request: URLRequest) -> Bool { request.httpMethod == "GET" && request.url == url }
  private static let tags: Set<String> = ["h1","h2","p","div","span","strong","em","ul","ol","li","label","input","button","output","section","small","br"]
  private var stack: [String] = [], ids = Set<String>()
  private var root = false, body = false, script = false, invalid = false
  private(set) var markup = "", code = "", inputs = Set<String>(), buttons = Set<String>(), outputs = Set<String>()

  static func parse(_ source: String) -> MiniMarkup? {
    guard source.utf8.count <= pageLimit, !source.contains("<?"), !source.uppercased().contains("<!DOCTYPE"),
          !source.uppercased().contains("<!ENTITY") else { return nil }
    let result = MiniMarkup()
    let parser = XMLParser(data: Data(source.utf8))
    parser.shouldResolveExternalEntities = false
    parser.delegate = result
    guard parser.parse(), !result.invalid, result.root, result.body, result.script,
          !result.code.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return nil }
    return result
  }
  private func reject(_ parser: XMLParser) { invalid = true; parser.abortParsing() }
  private static func escaped(_ text: String) -> String {
    text.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
      .replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
  }
  private static func validID(_ id: String) -> Bool {
    id.range(of: #"^[a-zA-Z][a-zA-Z0-9_-]{0,31}$"#, options: .regularExpression) != nil &&
      !["start","input","tick","constructor","prototype"].contains(id)
  }
  func parser(_ parser: XMLParser, didStartElement tag: String, namespaceURI: String?, qualifiedName: String?, attributes: [String: String]) {
    guard stack.count < 20 else { reject(parser); return }
    defer { stack.append(tag) }
    switch (stack.last, tag) {
    case (nil, "html") where !root && attributes.isEmpty: root = true; return
    case ("html", "body") where !body && attributes.isEmpty: body = true; return
    case ("body", "script") where !script && attributes.isEmpty: script = true; return
    default: break
    }
    guard body, !script, stack.count >= 2, let parent = stack.last,
          !["input","br"].contains(parent), Self.tags.contains(tag) else { reject(parser); return }
    var html = "<" + tag
    for (attribute, value) in attributes.sorted(by: { $0.key < $1.key }) {
      switch (tag, attribute) {
      case (_, "id") where Self.validID(value) && ids.count < 96 && ids.insert(value).inserted: break
      case ("label", "for") where Self.validID(value): break
      case ("input", "type") where ["text","number","checkbox"].contains(value): break
      case ("input", "value") where value.utf8.count <= Self.notesLimit,
           ("input", "placeholder") where value.utf8.count <= Self.notesLimit: break
      default: reject(parser); return
      }
      html += " " + attribute + "=\"" + Self.escaped(value) + "\""
    }
    if ["input", "button", "output"].contains(tag) {
      guard let id = attributes["id"] else { reject(parser); return }
      switch tag {
      case "input":
        inputs.insert(id)
        html += " maxlength=\"4096\" autocomplete=\"off\""
        if attributes["type"] == "checkbox", attributes["value"] == "true" { html += " checked" }
      case "button": buttons.insert(id); html += " type=\"button\""
      default: outputs.insert(id)
      }
    }
    markup += html + ">"
  }
  func parser(_ parser: XMLParser, didEndElement tag: String, namespaceURI: String?, qualifiedName: String?) {
    _ = stack.popLast()
    if Self.tags.contains(tag), !["input","br"].contains(tag) { markup += "</" + tag + ">" }
  }
  func parser(_ parser: XMLParser, foundCharacters text: String) {
    if stack.last == "script" { code += text }
    else if stack.count >= 2 && !script && !["input","br"].contains(stack.last ?? "") { markup += Self.escaped(text) }
    else if !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { reject(parser) }
  }
  func parser(_ parser: XMLParser, foundCDATA block: Data) {
    guard stack.last == "script", let text = String(data: block, encoding: .utf8) else { reject(parser); return }
    code += text
  }
  func document(sources: [String] = []) -> Data {
    let sourceLine = sources.isEmpty ? "" : "<p>Web sources consulted: " + Self.escaped(sources.joined(separator: ", ")) + "</p>"
    return Data("""
      <!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="\(Self.policy)">
      <style>
      :root{color-scheme:light dark;font:15px -apple-system,BlinkMacSystemFont,sans-serif}
      body{margin:22px;line-height:1.45;overflow-wrap:anywhere}
      h1,h2,p{margin:0 0 12px}label{display:inline-block;margin-right:8px}div,section{margin:8px 0}
      input,button{font:inherit;border-radius:7px;padding:5px 8px;margin:3px;max-width:90%}
      output{display:block;white-space:pre-wrap;margin-top:8px}
      </style></head><body><main>\(markup)</main>\(sourceLine)<p id="_mini_status" role="status"></p></body></html>
      """.utf8)
  }
}

/// What a page shows or fills in: words, a number or a tick.
enum MiniValue: Decodable, Equatable {
  case words(String), tick(Bool)
  init(from decoder: Decoder) throws {
    let value = try decoder.singleValueContainer()
    if let tick = try? value.decode(Bool.self) { self = .tick(tick) }
    else if let number = try? value.decode(Double.self) {
      self = .words(number == number.rounded() && abs(number) < 1e15 ? String(Int64(number)) : String(number))
    } else { self = .words(try value.decode(String.self)) }
  }
  var plain: Any { switch self { case .words(let words): return words; case .tick(let tick): return tick } }
  var words: String { switch self { case .words(let words): return words; case .tick(let tick): return tick ? "true" : "false" } }
}

struct MiniResult: Decodable {
  private var text: [String: MiniValue]?
  private var fields: [String: MiniValue]?
  var notes: String?
  var after: Int?

  static func decode(_ data: Data) -> MiniResult? {
    guard data.count <= 36 * 1024, let result = try? JSONDecoder().decode(Self.self, from: data),
          result.notes?.utf8.count ?? 0 <= MiniMarkup.notesLimit,
          (result.text?.count ?? 0) + (result.fields?.count ?? 0) <= 192,
          result.text?.values.reduce(0, { $0 + $1.words.utf8.count }) ?? 0 <= 16 * 1024,
          result.fields?.values.reduce(0, { $0 + $1.words.utf8.count }) ?? 0 <= 16 * 1024,
          result.after.map({ (100...86_400_000).contains($0) }) ?? true else { return nil }
    return result
  }
  /// Only what the page has is shown or filled in; anything else is passed over.
  func shown(_ page: MiniMarkup) -> [String: String] {
    (text ?? [:]).filter { page.outputs.contains($0.key) }.mapValues(\.words)
  }
  func filled(_ page: MiniMarkup) -> [String: Any] {
    (text ?? [:]).merging(fields ?? [:]) { $1 }.filter { page.inputs.contains($0.key) }.mapValues(\.plain)
  }
}

final class MiniJavaScript {
  private let context: JSContext
  private let runner: JSValue

  init?(_ code: String) {
    guard code.utf8.count <= MiniMarkup.pageLimit, let context = JSContext(),
          let runner = context.evaluateScript("""
            ((encode) => (event, fields, notes) => encode(step(event, fields, notes)))(JSON.stringify)
            """) else { return nil }
    context.exceptionHandler = { context, error in context?.exception = error }
    context.evaluateScript(code)
    guard context.exception == nil, context.evaluateScript("typeof step === 'function'")?.toBool() == true else { return nil }
    self.context = context
    self.runner = runner
  }
  func step(_ event: String, fields: [String: Any], notes: String) -> Data? {
    context.exception = nil
    guard let value = runner.call(withArguments: [event, fields, notes]), context.exception == nil,
          value.isString, let json = value.toString(), json.utf8.count <= 36 * 1024 else { return nil }
    let data = Data(json.utf8)
    return MiniResult.decode(data) == nil ? nil : data
  }
  static func serve() {
    guard let line = readLine(), let data = line.data(using: .utf8), data.count <= 48 * 1024,
          let code = try? JSONDecoder().decode(String.self, from: data), let runtime = MiniJavaScript(code) else { return }
    while let line = readLine() {
      guard line.utf8.count <= 96 * 1024, let data = line.data(using: .utf8),
            let call = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let event = call["event"] as? String, let fields = call["fields"] as? [String: Any],
            let notes = call["notes"] as? String, let result = runtime.step(event, fields: fields, notes: notes) else { return }
      // Reframe the result so embedded line breaks cannot create a second reply.
      let line = (try? JSONEncoder().encode(result.base64EncodedString())) ?? Data()
      do { try FileHandle.standardOutput.write(contentsOf: line + Data([10])) } catch { return }
    }
  }
}

private final class MiniScheme: NSObject, WKURLSchemeHandler {
  let document: Data
  init(_ document: Data) { self.document = document }
  func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
    guard MiniMarkup.accepts(task.request) else {
      task.didFailWithError(URLError(.unsupportedURL)); return
    }
    task.didReceive(URLResponse(url: MiniMarkup.url, mimeType: "text/html", expectedContentLength: document.count, textEncodingName: "utf-8"))
    task.didReceive(document)
    task.didFinish()
  }
  func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

private final class MiniWebView: WKWebView {
  override func menu(for event: NSEvent) -> NSMenu? { nil }
  override func rightMouseDown(with event: NSEvent) {}
  override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation { [] }
  override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation { [] }
  override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { false }
}

private final class MiniMessage: NSObject, WKScriptMessageHandler {
  weak var view: MiniWindow?
  func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
    guard message.frameInfo.isMainFrame, message.webView === view?.web else { return }
    view?.event(message.body)
  }
}

final class MiniWindow: NSObject, WKNavigationDelegate, WKUIDelegate, NSWindowDelegate {
  private static let world = WKContentWorld.world(name: "Openfall mini app")
  static let bridge = """
    globalThis.fieldValue = (input) => input.type === 'checkbox' ? input.checked : input.value.slice(0, 4096);
    let initialOutputs;
    globalThis.miniSend = (event, reset = false) => {
      if (event === 'start' && !initialOutputs)
        initialOutputs = Array.from(document.querySelectorAll('output[id]'), output => [output, output.textContent]);
      if (reset)
        for (const [output, text] of initialOutputs) output.textContent = text;
      const fields = Object.create(null);
      for (const input of document.querySelectorAll('input[id]')) {
        if (reset) {
          if (input.type === 'checkbox') input.checked = input.defaultChecked;
          else input.value = input.defaultValue;
        }
        fields[input.id] = fieldValue(input);
      }
      webkit.messageHandlers.mini.postMessage({event, fields});
    };
    document.addEventListener('click', (e) => {
      const b = e.target.closest('button[id]');
      if (b && e.isTrusted) miniSend(b.id);
    });
    document.addEventListener('input', (e) => { if (e.isTrusted) miniSend('input'); });
    """
  let page: MiniPage
  let web: WKWebView
  private let window: NSWindow, markup: MiniMarkup, notesURL: URL
  private let child = Process(), input = Pipe(), output = Pipe()
  private let writer = DispatchQueue(label: "org.openfall.mini.input")
  private var pendingData = Data(), notes = "", lastSaved = ""
  private var events: [(String, [String: Any])] = [], sentFields: [String: Any] = [:]
  private var allowedInitial = false, live = false, busy = false, failed = false
  private var deadline: DispatchWorkItem?, tick: DispatchWorkItem?, delay: Int?
  var ready: ((Bool) -> Void)?
  var closed: (() -> Void)?

  init(page: MiniPage, markup: MiniMarkup, notesURL: URL, rules: WKContentRuleList) {
    self.page = page; self.markup = markup; self.notesURL = notesURL
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.defaultWebpagePreferences.allowsContentJavaScript = false
    config.preferences.isFraudulentWebsiteWarningEnabled = false
    config.setURLSchemeHandler(MiniScheme(markup.document(sources: page.sources ?? [])), forURLScheme: MiniMarkup.url.scheme!)
    config.userContentController.add(rules)
    let proxy = MiniMessage()
    config.userContentController.add(proxy, contentWorld: Self.world, name: "mini")
    config.userContentController.addUserScript(WKUserScript(source: Self.bridge, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: Self.world))
    web = MiniWebView(frame: .zero, configuration: config)
    window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 430),
      styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: true)
    super.init()
    proxy.view = self
    window.title = page.name
    window.isReleasedWhenClosed = false
    window.contentView = web
    window.delegate = self
    web.navigationDelegate = self
    web.uiDelegate = self
    web.allowsLinkPreview = false
  }
  func load() {
    notes = Self.readNotes(notesURL) ?? ""
    lastSaved = notes
    guard let exe = Bundle.main.executableURL, let code = try? JSONEncoder().encode(markup.code) else { fail(); return }
    child.executableURL = exe
    child.arguments = ["--mini-js"]
    child.environment = [:]
    child.standardInput = input
    child.standardOutput = output
    child.standardError = FileHandle.nullDevice
    child.terminationHandler = { [weak self] _ in DispatchQueue.main.async { self?.fail() } }
    output.fileHandleForReading.readabilityHandler = { [weak self] reader in
      let data = reader.availableData
      if data.isEmpty { reader.readabilityHandler = nil }
      else { DispatchQueue.main.async { [weak self] in self?.receive(data) } }
    }
    _ = fcntl(input.fileHandleForWriting.fileDescriptor, F_SETNOSIGPIPE, 1)
    armTimeout(seconds: 5)
    writer.async { [weak self, child] in
      let started = (try? child.run()) != nil
      DispatchQueue.main.async { [weak self] in
        guard let self, !self.failed else { return }
        guard started else { self.fail(); return }
        self.write(code)
        if self.web.load(URLRequest(url: MiniMarkup.url)) == nil { self.fail() }
      }
    }
  }
  func show() {
    let first = !live
    live = true
    if first {
      window.center()
      let saved = Self.readNotes(notesURL) ?? ""
      if saved != lastSaved {
        notes = saved; lastSaved = saved
        sendToView("start", reset: true)
      } else {
        saveNotes()
        scheduleTick()
      }
    }
    window.orderFrontRegardless()
  }
  func close() { stop(); window.close() }
  func windowWillClose(_ notification: Notification) { stop(); closed?() }
  private func stop() {
    failed = true
    deadline?.cancel(); tick?.cancel()
    output.fileHandleForReading.readabilityHandler = nil
    writer.async { [child] in if child.isRunning { child.terminate() } }
  }
  private func fail() {
    guard !failed else { return }
    stop()
    finish(false)
    if live {
      web.callAsyncJavaScript("document.getElementById('_mini_status').textContent = message", arguments: ["message": "The mini app stopped working. Ask Openfall to reopen it."], in: nil, in: Self.world) { _ in }
    }
  }
  private func finish(_ ok: Bool) { let callback = ready; ready = nil; callback?(ok) }
  private func armTimeout(seconds: Double) {
    deadline?.cancel()
    let job = DispatchWorkItem { [weak self] in self?.fail() }
    deadline = job
    DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: job)
  }
  private func write(_ data: Data) {
    let pipe = input
    writer.async { try? pipe.fileHandleForWriting.write(contentsOf: data + Data([10])) }
  }
  private func sendToView(_ event: String, reset: Bool = false) {
    web.callAsyncJavaScript("miniSend(event, reset)", arguments: ["event": event, "reset": reset], in: nil, in: Self.world) { [weak self] result in
      if case .failure = result { self?.fail() }
    }
  }
  func event(_ info: Any) {
    guard !failed, let data = info as? [String: Any], let name = data["event"] as? String,
          markup.buttons.contains(name) || ["start","input","tick"].contains(name),
          let fields = data["fields"] as? [String: Any], Set(fields.keys).isSubset(of: markup.inputs),
          fields.values.allSatisfy({ ($0 as? String).map { $0.utf8.count <= MiniMarkup.notesLimit } ?? ($0 is Bool) }),
          let encoded = try? JSONSerialization.data(withJSONObject: fields), encoded.count <= 32 * 1024 else { return }
    if name == "input", events.last?.0 == name { events.removeLast() }
    if events.count < 16 { events.append((name, fields)) }
    next()
  }
  private func next() {
    guard !failed, !busy, !events.isEmpty else { return }
    let (event, fields) = events.removeFirst()
    guard let data = try? JSONSerialization.data(withJSONObject: ["event":event, "fields":fields, "notes":notes]) else { fail(); return }
    busy = true
    tick?.cancel()
    sentFields = fields
    armTimeout(seconds: 3)
    write(data)
  }
  private func receive(_ data: Data) {
    guard !failed else { return }
    pendingData.append(data)
    guard pendingData.count <= 50 * 1024 else { fail(); return }
    guard let newline = pendingData.firstIndex(of: 10) else { return }
    guard busy, newline == pendingData.count - 1,
          let line = try? JSONDecoder().decode(String.self, from: Data(pendingData.prefix(newline))),
          let bytes = Data(base64Encoded: line), let result = MiniResult.decode(bytes) else { fail(); return }
    pendingData.removeAll()
    let status = """
      for (const [id, value] of Object.entries(text)) {
        const output = document.getElementById(id);
        if (!output || output.tagName !== 'OUTPUT') throw new Error();
        output.textContent = value;
      }
      for (const [id, value] of Object.entries(fields)) {
        const input = document.getElementById(id);
        if (!input || input.tagName !== 'INPUT') throw new Error();
        if (fieldValue(input) !== sent[id]) continue;
        if (input.type === 'checkbox') input.checked = value === true || value === 'true';
        else if (input.value !== String(value)) input.value = String(value).slice(0, 4096);
      }
      """
    web.callAsyncJavaScript(status, arguments: ["text": result.shown(markup), "fields": result.filled(markup), "sent": sentFields], in: nil, in: Self.world) { [weak self] reply in
      guard let self, !self.failed else { return }
      if case .failure = reply { self.fail(); return }
      self.deadline?.cancel()
      if let notes = result.notes { self.notes = notes; if self.live { self.saveNotes() } }
      self.finish(true)
      self.delay = result.after
      self.scheduleTick()
      self.busy = false
      self.next()
    }
  }
  private func scheduleTick() {
    tick?.cancel()
    guard live, let after = delay else { return }
    let job = DispatchWorkItem { [weak self] in self?.sendToView("tick") }
    tick = job
    DispatchQueue.main.asyncAfter(deadline: .now() + Double(after) / 1000, execute: job)
  }
  private static func readNotes(_ url: URL) -> String? {
    guard let reader = try? FileHandle(forReadingFrom: url) else { return nil }
    defer { try? reader.close() }
    guard let data = try? reader.read(upToCount: MiniMarkup.notesLimit + 1), data.count <= MiniMarkup.notesLimit else { return nil }
    return String(data: data, encoding: .utf8)
  }
  private func saveNotes() {
    guard notes != lastSaved else { return }
    do {
      try Data(notes.utf8).write(to: notesURL, options: .atomic)
      lastSaved = notes
    } catch {
      web.callAsyncJavaScript("document.getElementById('_mini_status').textContent = message", arguments: ["message": "Could not save this mini app’s notes."], in: nil, in: Self.world) { _ in }
    }
  }
  func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
    guard !allowedInitial, action.targetFrame?.isMainFrame == true, MiniMarkup.accepts(action.request),
          action.navigationType == .other, !action.shouldPerformDownload else { decisionHandler(.cancel); return }
    allowedInitial = true
    decisionHandler(.allow)
  }
  func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse, decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void) {
    let allowed = response.isForMainFrame && response.response.url == MiniMarkup.url && response.response.mimeType == "text/html" && response.canShowMIMEType
    decisionHandler(allowed ? .allow : .cancel)
  }
  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { sendToView("start") }
  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { fail() }
  func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { fail() }
  func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { fail() }
  func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for navigationAction: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? { nil }
  func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo, completionHandler: @escaping ([URL]?) -> Void) { completionHandler(nil) }
  var canReopen: Bool { live && !failed }
}

final class MiniWindows {
  private struct Wire: Decodable {
    let kind: String, id: String
    let seq: Int?
    let page: MiniPage?
  }
  private var shown: [String: MiniWindow] = [:]
  private var pending: [ObjectIdentifier: (Int, String, MiniWindow)] = [:]
  private var wants: [ObjectIdentifier: Int] = [:]
  private var compiled: WKContentRuleList?

  func wire(_ line: String, from process: Process, input: Pipe) {
    guard line.hasPrefix("\u{1}mini "), let payload = line.dropFirst(6).data(using: .utf8),
          payload.count <= 128 * 1024, let wire = try? JSONDecoder().decode(Wire.self, from: payload),
          wire.id.range(of: #"^(?:[0-9a-f]{2}){1,80}$"#, options: .regularExpression) != nil else { return }
    let owner = ObjectIdentifier(process), id = wire.id
    switch wire.kind {
    case "delete":
      shown.removeValue(forKey: id)?.close()
    case "show":
      guard let (seq, stagedID, window) = pending[owner], seq == wire.seq, id == stagedID else { return }
      pending.removeValue(forKey: owner)
      if let previous = shown[id], previous !== window { previous.close() }
      shown[id] = window
      window.closed = { [weak self, weak window] in
        if self?.shown[id] === window { self?.shown.removeValue(forKey: id) }
      }
      window.show()
    case "preview":
      guard let seq = wire.seq else { return }
      end(process)
      wants[owner] = seq
      let reply: (Bool) -> Void = { ok in
        try? input.fileHandleForWriting.write(contentsOf: Data("\u{1}mini-result \(seq) \(ok ? "ok" : "failed")\n".utf8))
      }
      guard let page = wire.page, let markup = MiniMarkup.parse(page.html), let file = Self.notesFile(id) else { reply(false); return }
      if let window = shown[id], window.page == page, window.canReopen {
        pending[owner] = (seq, id, window)
        reply(true)
        return
      }
      let load: (WKContentRuleList?) -> Void = { [weak self] rules in
        guard let self, self.wants[owner] == seq else { return }
        guard let rules else { reply(false); return }
        self.compiled = rules
        let app = MiniWindow(page: page, markup: markup, notesURL: file, rules: rules)
        self.pending[owner] = (seq, id, app)
        app.ready = reply
        app.load()
      }
      if let compiled { load(compiled) }
      else {
        WKContentRuleListStore.default().compileContentRuleList(forIdentifier: "OpenfallMiniSeal", encodedContentRuleList: MiniMarkup.rules) { rules, _ in
          DispatchQueue.main.async { load(rules) }
        }
      }
    default: break
    }
  }
  func end(_ process: Process) {
    let owner = ObjectIdentifier(process)
    wants.removeValue(forKey: owner)
    if let (_, id, app) = pending.removeValue(forKey: owner), shown[id] !== app { app.close() }
  }
  private static func notesFile(_ id: String) -> URL? {
    let env = ProcessInfo.processInfo.environment
    guard let root = env["OPENFALL_HOME"] ?? env["HOME"].map({ $0 + "/Library/Application Support/Openfall" }) else { return nil }
    return URL(fileURLWithPath: root).appendingPathComponent("mini-apps").appendingPathComponent(id).appendingPathComponent("notes")
  }
}
