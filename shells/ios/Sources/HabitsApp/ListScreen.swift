#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI

/// The habit list (`ListVm`): a header of days and a row per habit with its
/// ring and a checkmark or number per day. Days come today first; the
/// newest is drawn on the right (left with `reverse_days`), and a sideways
/// drag scrolls back through the older ones, as upstream.
struct ListScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let list: ListVm
    let sync: SyncVm

    @State private var dayOffset = 0
    @State private var dragStart: Int?
    @State private var editMode: EditMode = .inactive
    @State private var query = ""

    private func send(_ event: ListEvent) {
        core.update(.list(event))
    }

    var body: some View {
        GeometryReader { geo in
            let count = visibleCount(width: geo.size.width)
            let days = shownDays(count)
            VStack(spacing: 0) {
                if !list.rows.isEmpty { header(days) }
                List {
                    if let hint = list.hint {
                        HintCard(hint: hint) { send(.hintDismissed) }
                            .listRowInsets(EdgeInsets(top: 8, leading: 8, bottom: 8, trailing: 8))
                            .listRowBackground(Color.clear)
                    }
                    ForEach(Array(list.rows.enumerated()), id: \.offset) { index, row in
                        rowView(row, days: days)
                            .listRowInsets(EdgeInsets(top: 0, leading: 8, bottom: 0, trailing: 8))
                            .listRowBackground(rowBackground(row))
                            .moveDisabled(!isHabit(row))
                    }
                    .onMove(perform: list.canReorder ? move : nil)
                }
                .listStyle(.plain)
                .scrollContentBackground(.hidden)
                .environment(\.editMode, $editMode)
            }
            .simultaneousGesture(dayDrag(count))
        }
        .background(theme.windowBackground.color)
        .overlay { if let empty = list.empty { EmptyState(empty: empty) } }
        .navigationTitle(list.selection?.title ?? list.title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { toolbar }
        .searchable(text: $query, isPresented: searchPresented, prompt: list.search?.hint ?? "")
        .onChange(of: query) { _, text in
            if list.search != nil, text != list.search?.query { send(.searchChanged(query: text)) }
        }
        .onChange(of: list.search == nil) { _, closed in if closed { query = "" } }
        .onChange(of: list.canReorder) { _, can in if !can { editMode = .inactive } }
    }

    // MARK: days

    private func visibleCount(width: CGFloat) -> Int {
        let available = width - 16 - 150
        return max(1, min(list.days.count, Int(available / Metrics.cellWidth)))
    }

    /// Indices into `list.days` (and every row's `cells`), left to right.
    private func shownDays(_ count: Int) -> [Int] {
        let offset = max(0, min(dayOffset, list.days.count - count))
        let indices = Array(offset..<min(list.days.count, offset + count))
        return list.reverseDays ? indices : indices.reversed()
    }

    private func dayDrag(_ count: Int) -> some Gesture {
        DragGesture(minimumDistance: 24)
            .onChanged { value in
                guard abs(value.translation.width) > abs(value.translation.height) else { return }
                let start = dragStart ?? dayOffset
                dragStart = start
                let steps = Int(value.translation.width / Metrics.cellWidth)
                // Dragging toward the newest side reveals older days.
                let delta = list.reverseDays ? -steps : steps
                dayOffset = max(0, min(list.days.count - count, start + delta))
            }
            .onEnded { _ in dragStart = nil }
    }

    private func header(_ days: [Int]) -> some View {
        HStack(spacing: 0) {
            Spacer(minLength: 0)
            ForEach(days, id: \.self) { i in
                VStack(spacing: 2) {
                    Text(list.days[i].weekday)
                    Text(list.days[i].day)
                }
                .font(.system(size: Metrics.smallerText, weight: .semibold))
                .foregroundStyle(theme.contrast60.color)
                .frame(width: Metrics.cellWidth)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(theme.windowBackground.color)
    }

    // MARK: rows

    private func isHabit(_ row: ListRowVm) -> Bool {
        if case .habit = row { return true }
        return false
    }

    private func rowBackground(_ row: ListRowVm) -> Color {
        guard case .habit(let habit) = row else { return Color.clear }
        return habit.selected ? theme.contrast20.color : theme.cardBackground.color
    }

    @ViewBuilder
    private func rowView(_ row: ListRowVm, days: [Int]) -> some View {
        switch row {
        case .category(let name):
            Text(name)
                .font(.system(size: Metrics.smallText, weight: .semibold))
                .foregroundStyle(theme.contrast60.color)
                .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
                .contentShape(Rectangle())
                .onLongPressGesture { send(.categoryLongPressed(name: name)) }
        case .habit(let habit):
            HStack(spacing: 0) {
                HStack(spacing: 10) {
                    Ring(
                        fraction: (Double(habit.score) * 16).rounded() / 16, color: theme.color(habit.color),
                        track: theme.contrast20.color, lineWidth: 3.5
                    )
                    .frame(width: 22, height: 22)
                    Text(habit.name)
                        .font(.system(size: Metrics.regularText))
                        .foregroundStyle(theme.color(habit.color))
                        .lineLimit(2)
                    Spacer(minLength: 0)
                }
                .frame(maxWidth: .infinity, minHeight: Metrics.rowHeight)
                .contentShape(Rectangle())
                .onTapGesture { send(.habitClicked(uuid: habit.uuid)) }
                .onLongPressGesture { send(.habitLongPressed(uuid: habit.uuid)) }
                ForEach(days, id: \.self) { i in
                    if habit.cells.indices.contains(i) {
                        CellButton(cell: habit.cells[i], uuid: habit.uuid, core: core)
                    }
                }
            }
        }
    }

    private func move(from source: IndexSet, to destination: Int) {
        guard let from = source.first else { return }
        // SwiftUI's destination counts the moved row; the core wants the
        // index the row ends up at.
        let to = destination > from ? destination - 1 : destination
        if to != from { send(.reorder(from: UInt32(from), to: UInt32(to))) }
    }

    // MARK: toolbar

    private var searchPresented: Binding<Bool> {
        Binding(
            get: { list.search != nil },
            set: { open in
                if open && list.search == nil { send(.openSearch) }
                if !open && list.search != nil { send(.closeSearch) }
            })
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        if let selection = list.selection {
            ToolbarItem(placement: .topBarLeading) {
                Button { send(.clearSelection) } label: { Image(systemName: "xmark") }
            }
            ToolbarItemGroup(placement: .topBarTrailing) {
                if selection.canEdit {
                    Button { send(.editSelected) } label: { Image(systemName: "pencil") }
                        .accessibilityLabel(selection.editLabel)
                }
                Menu {
                    Button { send(.changeColorOfSelected) } label: { Label(selection.colorLabel, systemImage: "paintpalette") }
                    Button { send(.categorizeSelected) } label: { Label(selection.categorizeLabel, systemImage: "tag") }
                    if selection.canArchive {
                        Button { send(.archiveSelected) } label: { Label(selection.archiveLabel, systemImage: "archivebox") }
                    }
                    if selection.canUnarchive {
                        Button { send(.unarchiveSelected) } label: {
                            Label(selection.unarchiveLabel, systemImage: "tray.and.arrow.up")
                        }
                    }
                    if selection.canNotify {
                        Button { send(.notifySelected) } label: { Label(selection.notifyLabel, systemImage: "bell") }
                    }
                    Button(role: .destructive) { send(.deleteSelected) } label: {
                        Label(selection.deleteLabel, systemImage: "trash")
                    }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
            }
        } else {
            ToolbarItem(placement: .topBarLeading) {
                SyncBadge(sync: sync) { send(.openSettings) }
            }
            ToolbarItemGroup(placement: .topBarTrailing) {
                if editMode.isEditing {
                    Button(list.menu.reorderDoneLabel) { editMode = .inactive }
                } else {
                    Button { send(.createHabit) } label: { Image(systemName: "plus") }
                        .accessibilityLabel(list.addLabel)
                    Menu {
                        ForEach(list.menu.sort, id: \.kind) { item in
                            Button { sort(item.kind) } label: {
                                if let arrow = item.arrow {
                                    Label(item.label, systemImage: arrow == .up ? "arrow.up" : "arrow.down")
                                } else {
                                    Text(item.label)
                                }
                            }
                        }
                        Divider()
                        check(list.menu.hideArchived) { send(.toggleShowArchived) }
                        check(list.menu.hideCompleted) { send(.toggleShowCompleted) }
                    } label: {
                        Image(systemName: "line.3.horizontal.decrease.circle")
                    }
                    .accessibilityLabel(list.menu.filterLabel)
                    Menu {
                        check(list.menu.nightMode) { send(.toggleNightMode) }
                        if list.canReorder {
                            Button { editMode = .active } label: {
                                Label(list.menu.reorderLabel, systemImage: "arrow.up.arrow.down")
                            }
                        }
                        Button { send(.openSettings) } label: { Label(list.menu.settingsLabel, systemImage: "gearshape") }
                        Button { send(.openHelp) } label: { Label(list.menu.helpLabel, systemImage: "questionmark.circle") }
                        Button { send(.openAbout) } label: { Label(list.menu.aboutLabel, systemImage: "info.circle") }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
        }
    }

    private func check(_ item: CheckItemVm, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if item.checked {
                Label(item.label, systemImage: "checkmark")
            } else {
                Text(item.label)
            }
        }
    }

    private func sort(_ kind: SortKind) {
        switch kind {
        case .manually: send(.sortManually)
        case .byName: send(.sortByName)
        case .byColor: send(.sortByColor)
        case .byScore: send(.sortByScore)
        case .byStatus: send(.sortByStatus)
        }
    }
}

/// A checkmark or number button (`CellVm`, already resolved by the core).
struct CellButton: View {
    @Environment(\.habitsTheme) private var theme
    let cell: CellVm
    let uuid: String
    let core: Core

    var body: some View {
        GeometryReader { geo in
            let color = theme.color(cell.color)
            ZStack(alignment: .topTrailing) {
                VStack(spacing: 0) {
                    switch cell.content {
                    case .glyph(let glyph, let stroked):
                        GlyphView(glyph, stroked: stroked, size: 18, color: color)
                    case .number(let text):
                        Text(text).font(.system(size: Metrics.regularText, weight: .bold)).foregroundStyle(color)
                            .lineLimit(1).minimumScaleFactor(0.6)
                        if !cell.unit.isEmpty {
                            Text(cell.unit).font(.system(size: Metrics.tinyText)).foregroundStyle(color).lineLimit(1)
                        }
                    }
                }
                .frame(width: geo.size.width, height: geo.size.height)
                if cell.hasNotes {
                    Circle().fill(color).frame(width: 5, height: 5).padding(8)
                }
            }
            .contentShape(Rectangle())
            .onTapGesture {
                let center = geo.frame(in: .global)
                core.update(.list(.cellTapped(uuid: uuid, date: cell.date, x: Float(center.midX), y: Float(center.midY))))
            }
            .onLongPressGesture(minimumDuration: 0.4) {
                let center = geo.frame(in: .global)
                core.update(.list(.cellLongPressed(uuid: uuid, date: cell.date, x: Float(center.midX), y: Float(center.midY))))
            }
        }
        .frame(width: Metrics.cellWidth, height: Metrics.rowHeight)
    }
}

struct HintCard: View {
    @Environment(\.habitsTheme) private var theme
    let hint: HintVm
    let dismiss: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(hint.title).font(.headline)
            Text(hint.text).font(.subheadline)
        }
        .foregroundStyle(Color.white)
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 8).fill(theme.paletteColor(11)))
        .onTapGesture(perform: dismiss)
    }
}

struct EmptyState: View {
    @Environment(\.habitsTheme) private var theme
    let empty: EmptyVm

    var body: some View {
        VStack(spacing: 12) {
            Image(systemName: empty.icon == .starHalf ? "star.leadinghalf.filled" : "beach.umbrella")
                .font(.system(size: 48))
            Text(empty.text).multilineTextAlignment(.center)
        }
        .foregroundStyle(theme.contrast60.color)
        .padding(32)
    }
}

/// The sync status (beyond upstream): nothing when signed out, else an icon
/// for the state; tapping it opens Settings, where the account section is.
struct SyncBadge: View {
    @Environment(\.habitsTheme) private var theme
    let sync: SyncVm
    let open: () -> Void

    var body: some View {
        if sync.signedIn {
            Button(action: open) {
                switch sync.state {
                case .syncing: ProgressView()
                case .offline: Image(systemName: "icloud.slash")
                case .error: Image(systemName: "exclamationmark.icloud")
                case .idle, .signedOut, .loading: Image(systemName: sync.pending > 0 ? "arrow.triangle.2.circlepath.icloud" : "checkmark.icloud")
                }
            }
            .accessibilityLabel(sync.label)
        }
    }
}
#endif
