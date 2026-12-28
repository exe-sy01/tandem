import SwiftUI
import WebKit

@main
struct TandemRemoteApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
                .preferredColorScheme(.dark)
        }
    }
}

let tandemBackground = Color.black
let tandemAccent = Color.white

/// "192.168.1.20" or "http://192.168.1.20:7878/" become "http://192.168.1.20:7878".
func normalizedAddress(_ raw: String) -> String? {
    var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    if s.isEmpty { return nil }
    if !s.lowercased().hasPrefix("http://") && !s.lowercased().hasPrefix("https://") {
        s = "http://" + s
    }
    guard var c = URLComponents(string: s), let host = c.host, !host.isEmpty else { return nil }
    if c.port == nil { c.port = 7878 }
    c.path = ""
    c.query = nil
    c.fragment = nil
    return c.string
}

struct RootView: View {
    @AppStorage("address") var address = ""
    @State var changing = false

    var body: some View {
        ZStack {
            tandemBackground.ignoresSafeArea()
            if address.isEmpty || changing {
                ConnectView(address: $address, changing: $changing)
            } else {
                RemoteView(address: address) { changing = true }
                    .id(address)
            }
        }
    }
}

struct ConnectView: View {
    @Binding var address: String
    @Binding var changing: Bool
    @State var typed = ""
    @State var checking = false
    @State var problem = ""

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Spacer().frame(height: 32)
                Image(systemName: "circle.circle.fill")
                    .font(.system(size: 44))
                    .foregroundStyle(tandemAccent)
                Text("Connect to Tandem").font(.title.bold())
                Text("On your PC, open Tandem's Settings, then Phone. Switch on \"Control Tandem from your phone\" and type the address it shows.")
                    .foregroundStyle(.secondary)
                TextField("192.168.1.20:7878", text: $typed)
                    .accessibilityLabel("Tandem computer address")
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(12)
                    .background(Color.white.opacity(0.08), in: RoundedRectangle(cornerRadius: 12))
                    .onSubmit(connect)
                if !problem.isEmpty {
                    Text(problem).foregroundStyle(.red).font(.callout)
                }
                Button(action: connect) {
                    HStack {
                        if checking { ProgressView().tint(tandemAccent) }
                        Text(checking ? "Connecting…" : "Connect").bold()
                    }
                    .frame(maxWidth: .infinity)
                    .padding(12)
                    .overlay(RoundedRectangle(cornerRadius: 6).stroke(Color.secondary, lineWidth: 1))
                    .foregroundStyle(tandemAccent)
                }
                .disabled(checking)
                if changing && !address.isEmpty {
                    Button { changing = false } label: {
                        Text("Cancel").frame(maxWidth: .infinity, minHeight: 44)
                    }
                    .tint(tandemAccent)
                }
                Text("Your phone and PC must be on the same network. The first time, iOS asks to let Tandem find devices on your local network: allow it.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                Spacer()
            }
            .padding(24)
            .frame(maxWidth: 600)
        }
        .onAppear { if typed.isEmpty { typed = address.replacingOccurrences(of: "http://", with: "") } }
    }

    func connect() {
        guard let base = normalizedAddress(typed), let url = URL(string: base + "/manifest.json") else {
            problem = "Type the address Tandem shows, such as 192.168.1.20:7878."
            return
        }
        checking = true
        problem = ""
        var req = URLRequest(url: url)
        req.timeoutInterval = 6
        URLSession.shared.dataTask(with: req) { data, resp, err in
            DispatchQueue.main.async {
                checking = false
                let ok = (resp as? HTTPURLResponse)?.statusCode == 200 && (data.map { String(decoding: $0, as: UTF8.self).contains("Tandem") } ?? false)
                if ok {
                    address = base
                    changing = false
                } else if let err = err as NSError?, err.code == NSURLErrorTimedOut || err.code == NSURLErrorCannotConnectToHost {
                    problem = "Tandem did not answer at \(base). Check that phone control is on, that both are on the same Wi-Fi, and that Windows allowed Tandem on private networks."
                } else {
                    problem = "Could not reach Tandem at \(base)."
                }
            }
        }.resume()
    }
}

struct RemoteView: View {
    let address: String
    let change: () -> Void
    @State var failed = false
    @State var reload = 0

    var body: some View {
        ZStack {
            WebView(url: URL(string: address + "/")!, reload: reload, failed: $failed, change: change)
                .ignoresSafeArea()
            if failed {
                ScrollView {
                    VStack(spacing: 16) {
                        Image(systemName: "wifi.exclamationmark").font(.system(size: 40)).foregroundStyle(.secondary)
                        Text("Can't reach Tandem").font(.title3.bold())
                        Text(address).font(.callout.monospaced()).foregroundStyle(.secondary)
                        Button { failed = false; reload += 1 } label: {
                            Text("Try again").frame(minHeight: 44)
                        }
                        .buttonStyle(.bordered).tint(tandemAccent).foregroundStyle(tandemAccent)
                        Button(action: change) { Text("Change address").frame(minHeight: 44) }
                            .tint(tandemAccent)
                    }
                    .padding(24)
                    .frame(maxWidth: .infinity)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(tandemBackground)
            }
        }
    }
}

struct WebView: UIViewRepresentable {
    let url: URL
    let reload: Int
    @Binding var failed: Bool
    let change: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        // The page shows a "Change PC" button when it finds this.
        cfg.userContentController.add(context.coordinator, name: "tandem")
        cfg.websiteDataStore = .default()
        let web = WKWebView(frame: .zero, configuration: cfg)
        web.isOpaque = false
        web.backgroundColor = .black
        web.scrollView.backgroundColor = web.backgroundColor
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.allowsBackForwardNavigationGestures = true
        web.navigationDelegate = context.coordinator
        web.uiDelegate = context.coordinator
        if #available(iOS 16.4, *) { web.isInspectable = true }
        web.load(URLRequest(url: url))
        context.coordinator.loaded = reload
        return web
    }

    func updateUIView(_ web: WKWebView, context: Context) {
        context.coordinator.parent = self
        if context.coordinator.loaded != reload {
            context.coordinator.loaded = reload
            web.load(URLRequest(url: url))
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
        var parent: WebView
        var loaded = 0
        init(_ p: WebView) { parent = p }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            parent.failed = true
        }
        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            parent.failed = false
        }
        func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
            webView.reload()
        }
        /// Links to other sites open in Safari.
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            if let u = action.request.url, action.navigationType == .linkActivated, u.host != parent.url.host || u.port != parent.url.port {
                UIApplication.shared.open(u)
                decisionHandler(.cancel)
                return
            }
            decisionHandler(.allow)
        }
        func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
            if let u = action.request.url { UIApplication.shared.open(u) }
            return nil
        }
        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            if (message.body as? String) == "change" { parent.change() }
        }
    }
}
