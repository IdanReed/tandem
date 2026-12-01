#if canImport(SwiftUI)
import SwiftUI

struct HelloView: View {
    @ObservedObject var model: HelloViewModel

    var body: some View {
        VStack(spacing: 16) {
            Text("Hello from Rust: \(model.answer)")
                .font(.title)
            Text(model.detail)
                .font(.footnote)
                .foregroundStyle(.secondary)
            Text("App Group: \(model.appGroup)")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
        .multilineTextAlignment(.center)
        .padding()
        .onAppear { model.load() }
    }
}
#endif
