#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI
import WidgetKit

/// Settings (`SettingsVm`): every row is the core's, by key; the account
/// section's status comes from `SyncVm`. iOS adds the list of placed
/// home-screen widgets (the configure step Android's launcher does).
struct SettingsScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let settings: SettingsVm
    let sync: SyncVm
    @State private var placedSlots: [WidgetSlot] = []

    private func tap(_ key: SettingKey) {
        core.update(.settings(.tapped(key: key)))
    }

    var body: some View {
        List {
            ForEach(Array(settings.sections.enumerated()), id: \.offset) { _, section in
                Section {
                    if section.items.contains(where: { [SettingKey.signIn, .signOut, .syncNow].contains($0.key) }) {
                        SyncStatusRow(sync: sync)
                    }
                    ForEach(section.items, id: \.key) { item in row(item) }
                } header: {
                    Text(section.title)
                }
            }
            Section {
                if placedSlots.isEmpty {
                    Text("Add a Habits widget to the home screen, then tap it to choose its habits.")
                        .font(.footnote)
                        .foregroundStyle(theme.contrast60.color)
                }
                ForEach(placedSlots, id: \.widgetId) { slot in
                    Button(slot.title) {
                        core.update(DeepLink.configureWidget(widgetId: slot.widgetId, kind: slot.kind).event)
                    }
                }
            } header: {
                Text("Home screen widgets")
            }
        }
        .navigationTitle(settings.title)
        .onAppear(perform: loadPlacedWidgets)
    }

    private func loadPlacedWidgets() {
        WidgetCenter.shared.getCurrentConfigurations { result in
            let kinds = Set((try? result.get())?.map(\.kind) ?? [])
            let slots = WidgetSlot.all.filter { kinds.contains($0.widgetKitKind) }
            DispatchQueue.main.async { placedSlots = slots }
        }
    }

    @ViewBuilder
    private func row(_ item: SettingItemVm) -> some View {
        switch item.kind {
        case .toggle(let checked):
            Toggle(isOn: Binding(get: { checked }, set: { _ in tap(item.key) })) {
                titled(item)
            }
            .disabled(!item.enabled)
        case .choice(let value):
            Button { tap(item.key) } label: {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.title).foregroundStyle(theme.contrast100.color)
                    }
                    Spacer()
                    Text(value).foregroundStyle(theme.contrast60.color).lineLimit(1)
                }
            }
            .disabled(!item.enabled)
        case .action:
            Button { tap(item.key) } label: { titled(item) }
                .disabled(!item.enabled)
        }
    }

    private func titled(_ item: SettingItemVm) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(item.title).foregroundStyle(theme.contrast100.color)
            if !item.summary.isEmpty {
                Text(item.summary).font(.footnote).foregroundStyle(theme.contrast60.color)
            }
        }
    }
}

/// The account's sync state (beyond upstream).
struct SyncStatusRow: View {
    @Environment(\.habitsTheme) private var theme
    let sync: SyncVm

    var body: some View {
        HStack(spacing: 12) {
            Group {
                switch sync.state {
                case .loading: ProgressView()
                case .signedOut: Image(systemName: "person.crop.circle.badge.xmark")
                case .idle: Image(systemName: "checkmark.icloud")
                case .syncing: ProgressView()
                case .offline: Image(systemName: "icloud.slash")
                case .error: Image(systemName: "exclamationmark.icloud")
                }
            }
            .frame(width: 24)
            VStack(alignment: .leading, spacing: 2) {
                Text(sync.label)
                if let error = sync.error {
                    Text(error).font(.footnote).foregroundStyle(Color.red)
                }
                if let pending = sync.pendingLabel {
                    Text("\(sync.pending)").font(.footnote).foregroundStyle(theme.contrast60.color)
                        .accessibilityLabel(pending)
                }
            }
        }
        .foregroundStyle(theme.contrast100.color)
    }
}

/// Upstream `AboutActivity`.
struct AboutScreen: View {
    @Environment(\.habitsTheme) private var theme
    let about: AboutVm

    var body: some View {
        List {
            Section {
                VStack(spacing: 6) {
                    Text(about.appName).font(.title2.weight(.semibold))
                    Text(about.version).foregroundStyle(theme.contrast60.color)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 12)
            }
            Section {
                ForEach(about.links, id: \.url) { link in
                    if let url = URL(string: link.url) { Link(link.label, destination: url) }
                }
            } header: {
                Text(about.linksTitle)
            }
            Section {
                ForEach(about.developers, id: \.self) { Text($0) }
                if let url = URL(string: about.contributors.url) { Link(about.contributors.label, destination: url) }
            } header: {
                Text(about.developersTitle)
            }
            Section {
                ForEach(about.translators, id: \.language) { group in
                    Text(group.language).font(.footnote.bold()).foregroundStyle(theme.contrast60.color)
                    ForEach(group.names, id: \.self) { Text($0) }
                }
            } header: {
                Text(about.translatorsTitle)
            }
        }
        .navigationTitle(about.title)
    }
}

/// The first-run intro (`IntroVm`): pages with next / done.
struct IntroScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let intro: IntroVm
    @State private var page = 0

    var body: some View {
        VStack {
            TabView(selection: $page) {
                ForEach(Array(intro.pages.enumerated()), id: \.offset) { index, p in
                    VStack(spacing: 16) {
                        Spacer()
                        Text(p.title).font(.largeTitle.weight(.semibold)).multilineTextAlignment(.center)
                        Text(p.description).font(.title3).multilineTextAlignment(.center)
                        Spacer()
                    }
                    .padding(32)
                    .tag(index)
                }
            }
            .tabViewStyle(.page)
            Button(page + 1 < intro.pages.count ? intro.nextLabel : intro.doneLabel) {
                if page + 1 < intro.pages.count {
                    withAnimation { page += 1 }
                } else {
                    core.update(.intro(.done))
                }
            }
            .font(.headline)
            .padding(.bottom, 32)
        }
        .foregroundStyle(Color.white)
        .background(theme.paletteColor(11).ignoresSafeArea())
    }
}

/// A widget slot's habit picker (`WidgetConfigVm`): one habit for a single
/// widget, several for a stack.
struct WidgetConfigScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let config: WidgetConfigVm
    @State private var picked: [String] = []

    var body: some View {
        NavigationStack {
            List {
                if let message = config.picker.emptyMessage {
                    Text(message).foregroundStyle(theme.contrast60.color)
                }
                ForEach(config.picker.items, id: \.uuid) { item in
                    Button {
                        if let i = picked.firstIndex(of: item.uuid) { picked.remove(at: i) } else { picked.append(item.uuid) }
                    } label: {
                        HStack {
                            Text(item.name).foregroundStyle(theme.contrast100.color)
                            Spacer()
                            if picked.contains(item.uuid) { Image(systemName: "checkmark") }
                        }
                    }
                }
            }
            .navigationTitle(WidgetSlot.slot(widgetId: config.widgetId)?.title ?? "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button { core.update(.widget(.configureCancelled(widgetId: config.widgetId))) } label: {
                        Image(systemName: "xmark")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button { save() } label: { Image(systemName: "checkmark") }
                        .disabled(picked.isEmpty)
                }
            }
        }
    }

    /// In the list's order, as the picker shows them.
    private func save() {
        let ordered = config.picker.items.map(\.uuid).filter(picked.contains)
        core.update(.widget(.picked(widgetId: config.widgetId, habits: ordered)))
    }
}
#endif
