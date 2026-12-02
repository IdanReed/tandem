// UI code exists only where SwiftUI and UIKit do; on Linux this target is
// empty so `swift build`/`swift test` cover the rest of the package.
#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI
import UniformTypeIdentifiers

@main
struct HabitsApp: App {
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @Environment(\.scenePhase) private var phase
    @ObservedObject private var model = AppModel.shared

    var body: some Scene {
        WindowGroup {
            RootView(model: model, core: model.core)
                .onOpenURL { model.open($0) }
                .onReceive(NotificationCenter.default.publisher(for: UIApplication.significantTimeChangeNotification)) { _ in
                    // A new day, a time zone or clock change: the core re-reads the clock.
                    model.foreground()
                }
        }
        // `initial`: a launch straight into the active phase is a resume too
        // (the core runs upstream's onResume work, the automatic backup
        // included, on Foreground).
        .onChange(of: phase, initial: true) { _, phase in
            switch phase {
            case .active: model.foreground()
            case .background: BackgroundRefresh.schedule()
            default: break
            }
        }
    }
}

/// Draws the last route of `ViewModel.stack`: the list at the root, detail,
/// settings and about pushed; edit and the intro as modal screens (iOS
/// presents forms and onboarding modally). Popping or swiping a modal away
/// sends `AppEvent.back`, as Android's back does. The widget picker
/// (`ViewModel.widgetConfig`, not a route) is a sheet over all of it;
/// closing it sends `WidgetEvent.configureCancelled`.
struct RootView: View {
    @ObservedObject var model: AppModel
    @ObservedObject var core: Core

    private var vm: ViewModel { core.view }
    private var theme: ThemeColors { ThemeColors.from(vm.theme) }

    private static let pushed: Set<RouteVm> = [.detail, .settings, .about]

    private var path: Binding<[RouteVm]> {
        Binding(
            get: { vm.stack.dropFirst().filter { RootView.pushed.contains($0) } },
            set: { newPath in
                let current = vm.stack.dropFirst().filter { RootView.pushed.contains($0) }
                for _ in 0..<max(0, current.count - newPath.count) { core.update(.app(.back)) }
            })
    }

    private func presented(_ route: RouteVm) -> Binding<Bool> {
        Binding(
            get: { vm.stack.last == route },
            set: { shown in if !shown && vm.stack.last == route { core.update(.app(.back)) } })
    }

    private var widgetConfigPresented: Binding<Bool> {
        Binding(
            get: { vm.widgetConfig != nil },
            set: { shown in
                if !shown, let config = vm.widgetConfig {
                    core.update(.widget(.configureCancelled(widgetId: config.widgetId)))
                }
            })
    }

    /// The dialog belongs to the topmost modal screen.
    private var dialogHost: DialogHost {
        if vm.widgetConfig != nil { return .widgetConfig }
        if vm.stack.last == .edit { return .edit }
        if vm.historyEditor != nil { return .historyEditor }
        return .root
    }

    var body: some View {
        NavigationStack(path: path) {
            ListScreen(core: core, list: vm.list, sync: vm.sync)
                .navigationDestination(for: RouteVm.self) { route in
                    destination(route)
                }
        }
        .modifier(DialogPresenter(core: core, dialog: vm.dialog, active: dialogHost == .root, theme: theme))
        .sheet(isPresented: presented(.edit)) {
            if let edit = vm.edit {
                EditScreen(core: core, edit: edit)
                    .modifier(DialogPresenter(core: core, dialog: vm.dialog, active: dialogHost == .edit, theme: theme))
                    .themed(vm.theme)
            }
        }
        .sheet(isPresented: widgetConfigPresented) {
            if let config = vm.widgetConfig {
                WidgetConfigScreen(core: core, config: config).themed(vm.theme)
            }
        }
        .fullScreenCover(isPresented: presented(.intro)) {
            if let intro = vm.intro {
                IntroScreen(core: core, intro: intro).themed(vm.theme)
            }
        }
        .sheet(item: $model.share) { item in
            ShareSheet(items: [item.url]).ignoresSafeArea()
        }
        .fileImporter(
            isPresented: $model.pickingFile, allowedContentTypes: [.item], allowsMultipleSelection: false,
            onCompletion: { result in model.filePicked(try? result.get().first) },
            onCancellation: { model.filePicked(nil) })
        // The public backup folder's picker. On its own view: SwiftUI shows
        // only one of several fileImporters attached to the same view.
        .background(
            Color.clear.fileImporter(
                isPresented: $model.pickingFolder, allowedContentTypes: [.folder], allowsMultipleSelection: false,
                onCompletion: { result in model.folderPicked(try? result.get().first) },
                onCancellation: { model.folderPicked(nil) }))
        .overlay(alignment: .bottom) { ToastView(toast: model.toast) }
        .overlay { ConfettiView(burst: model.confetti, theme: theme).allowsHitTesting(false).ignoresSafeArea() }
        .overlay {
            if vm.loading { ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity).background(theme.windowBackground.color) }
        }
        .themed(vm.theme)
    }

    @ViewBuilder
    private func destination(_ route: RouteVm) -> some View {
        switch route {
        case .detail:
            if let detail = vm.detail {
                DetailScreen(core: core, detail: detail, editor: vm.historyEditor, dialog: vm.dialog,
                             dialogActive: dialogHost == .historyEditor)
            }
        case .settings:
            if let settings = vm.settings {
                SettingsScreen(core: core, settings: settings, sync: vm.sync)
            }
        case .about:
            if let about = vm.about { AboutScreen(about: about) }
        default:
            EmptyView()
        }
    }
}

enum DialogHost {
    case root, edit, widgetConfig, historyEditor
}

extension View {
    /// The core's theme: colours, and the matching light/dark appearance for
    /// system controls.
    func themed(_ theme: ThemeVm) -> some View {
        let colors = ThemeColors.from(theme)
        return environment(\.habitsTheme, colors)
            .preferredColorScheme(theme.dark ? .dark : .light)
            .tint(colors.paletteColor(11))
    }
}

// MARK: overlays and system sheets

struct ToastView: View {
    let toast: Toast?

    var body: some View {
        if let toast {
            Text(toast.text)
                .font(.callout)
                .foregroundStyle(Color.white)
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .background(Capsule().fill(Color.black.opacity(0.85)))
                .padding(.bottom, 24)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .id(toast.id)
                .animation(.easeOut, value: toast)
        }
    }
}

struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

/// Upstream's confetti after a check (`showConfetti`): a short burst of
/// palette-coloured squares from the tapped point.
struct ConfettiView: View {
    let burst: ConfettiBurst?
    let theme: ThemeColors

    var body: some View {
        if let burst {
            TimelineView(.animation) { timeline in
                Canvas { context, _ in
                    let t = timeline.date.timeIntervalSince(burst.createdAt)
                    guard t < 1.6 else { return }
                    let base = theme.palette(burst.color)
                    for i in 0..<40 {
                        let seed = Double(i)
                        let angle = seed * 2.399963
                        let speed = 140 + (seed.truncatingRemainder(dividingBy: 7)) * 30
                        let x = burst.origin.x + cos(angle) * speed * t
                        let y = burst.origin.y + sin(angle) * speed * t + 300 * t * t
                        let color = i % 3 == 0 ? theme.palette(Int32(i % 20)) : base
                        context.opacity = max(0, 1 - t / 1.6)
                        context.fill(Path(CGRect(x: x, y: y, width: 6, height: 6)), with: .color(color.color))
                    }
                }
            }
            .id(burst.id)
        }
    }
}

#endif
