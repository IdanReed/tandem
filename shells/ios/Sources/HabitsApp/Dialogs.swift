#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI

/// Presents `ViewModel.dialog` (`DialogVm`) and sends its answer as a
/// `DialogEvent`. Pickers and popups are sheets, questions and text input
/// alerts. Swiping a sheet away is `Dismissed`, carrying the popup's notes
/// as edited (upstream saves them on dismiss). Only the presenter on the
/// topmost screen is `active`.
struct DialogPresenter: ViewModifier {
    let core: Core
    let dialog: DialogVm?
    let active: Bool
    let theme: ThemeColors
    @StateObject private var draft = DialogDraft()

    private func send(_ event: DialogEvent) {
        core.update(.dialog(event))
    }

    private var sheetKind: Binding<DialogKind?> {
        Binding(
            get: {
                guard active, let dialog, let kind = DialogKind(dialog), kind.isSheet else { return nil }
                return kind
            },
            set: { kind in
                // Only the user's swipe sets nil; answers close it by
                // changing the view model.
                if kind == nil, active, dialog != nil { send(.dismissed(notes: draft.hasNotes ? draft.notes : nil)) }
            })
    }

    private func alertShown(_ kind: DialogKind) -> Binding<Bool> {
        // Alerts close themselves after a button, whose action sent the
        // answer (Cancel sends Dismissed); nothing to do on set.
        Binding(get: { active && dialog.flatMap { DialogKind($0) } == kind }, set: { _ in })
    }

    func body(content: Content) -> some View {
        content
            .sheet(item: sheetKind) { _ in
                sheet
                    .environment(\.habitsTheme, theme)
                    .preferredColorScheme(theme.isDark ? .dark : .light)
            }
            // A refused server URL comes back as the same dialog with an
            // error: the alert closed itself after Save, and shows again
            // with the typed text and the reason.
            .alert(textInputTitle, isPresented: alertShown(.textInput)) {
                if case .textInput(_, _, let hint, _, let confirm, let cancel)? = dialog {
                    TextField(hint, text: $draft.text)
                    Button(confirm) { send(.textConfirmed(text: draft.text)) }
                    Button(cancel, role: .cancel) { send(.dismissed(notes: nil)) }
                }
            } message: {
                if case .textInput(_, _, _, let error?, _, _)? = dialog { Text(error) }
            }
            .alert(authServerTitle, isPresented: alertShown(.authServer)) {
                if case .authServer(_, let issuer, let clientId, let confirm, let cancel)? = dialog {
                    TextField(issuer.hint, text: $draft.text)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                    TextField(clientId.hint, text: $draft.notes)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    Button(confirm) { send(.authServerSaved(issuer: draft.text, clientId: draft.notes)) }
                    Button(cancel, role: .cancel) { send(.dismissed(notes: nil)) }
                }
            } message: {
                if case .authServer(_, let issuer, let clientId, _, _)? = dialog {
                    Text("\(issuer.label) · \(clientId.label)")
                }
            }
            .alert(confirmTitle, isPresented: alertShown(.confirm)) {
                if case .confirm(_, _, let confirm, let cancel)? = dialog {
                    Button(confirm, role: .destructive) { send(.confirmed) }
                    Button(cancel, role: .cancel) { send(.dismissed(notes: nil)) }
                }
            } message: {
                if case .confirm(_, let message, _, _)? = dialog { Text(message) }
            }
            .onChange(of: dialog, initial: true) { _, dialog in draft.load(dialog) }
    }

    private var textInputTitle: String {
        if case .textInput(let title, _, _, _, _, _)? = dialog { return title }
        return ""
    }

    private var authServerTitle: String {
        if case .authServer(let title, _, _, _, _)? = dialog { return title }
        return ""
    }

    private var confirmTitle: String {
        if case .confirm(let title, _, _, _)? = dialog { return title }
        return ""
    }

    @ViewBuilder
    private var sheet: some View {
        switch dialog {
        case .habitType(let yesNo, let measurable)?:
            VStack(spacing: 12) {
                choiceCard(yesNo) { send(.habitTypePicked(numerical: false)) }
                choiceCard(measurable) { send(.habitTypePicked(numerical: true)) }
            }
            .padding(20)
            .presentationDetents([.medium])
        case .checkmark(let color, _, let hint, let showSkip, let showUnknown)?:
            CheckmarkPopup(
                color: theme.paletteColor(color), hint: hint, showSkip: showSkip, showUnknown: showUnknown,
                notes: $draft.notes
            ) { choice in send(.checkmarkPicked(choice: choice, notes: draft.notes)) }
        case .number(let color, _, _, let hint, let showSkip, let showUnknown, let saveLabel, let skipLabel)?:
            NumberPopup(
                color: theme.paletteColor(color), hint: hint, showSkip: showSkip, showUnknown: showUnknown,
                saveLabel: saveLabel, skipLabel: skipLabel, value: $draft.text, notes: $draft.notes,
                save: { send(.numberSaved(text: draft.text, notes: draft.notes)) },
                skip: { send(.numberSkipped(notes: draft.notes)) },
                unknown: { send(.numberUnknown(notes: draft.notes)) })
        case .colorPicker(let title, let selected, let count)?:
            ColorPickerSheet(title: title, selected: selected, count: count) { send(.colorPicked(color: $0)) }
        case .frequency(let vm)?:
            FrequencySheet(vm: vm) { choice, fields in
                send(.frequencySaved(
                    choice: choice, everyXDays: fields[0], xTimesPerWeek: fields[1], xTimesPerMonth: fields[2],
                    xTimes: fields[3], yDays: fields[4]))
            }
        case .options(let title, let options, let selected)?:
            NavigationStack {
                List {
                    ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                        Button { send(.optionPicked(index: UInt32(index))) } label: {
                            HStack {
                                Text(option).foregroundStyle(theme.contrast100.color)
                                Spacer()
                                if selected == UInt32(index) { Image(systemName: "checkmark") }
                            }
                        }
                    }
                }
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
            }
            .presentationDetents([.medium, .large])
        case .time(let hour, let minute, let is24Hour, let doneLabel, let clearLabel)?:
            TimeSheet(
                hour: hour, minute: minute, is24Hour: is24Hour, doneLabel: doneLabel, clearLabel: clearLabel,
                done: { send(.timeSet(hour: $0, minute: $1)) }, clear: { send(.timeCleared) })
        case .weekdays(let title, let names, let selected, let confirmLabel, _)?:
            WeekdaysSheet(title: title, names: names, selected: selected, confirmLabel: confirmLabel) {
                send(.weekdaysPicked(days: $0))
            }
        case .snoozePicker(let vm)?:
            VStack(spacing: 0) {
                Text(vm.title).font(.headline).foregroundStyle(theme.paletteColor(vm.color)).padding(16)
                ForEach(Array(vm.options.enumerated()), id: \.offset) { _, option in
                    Button(option.label) { send(.snoozePicked(minutes: option.minutes)) }
                        .frame(maxWidth: .infinity, minHeight: 44)
                    Divider()
                }
            }
            .presentationDetents([.medium])
        default:
            EmptyView()
        }
    }

    private func choiceCard(_ card: ChoiceCardVm, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 6) {
                Text(card.title).font(.headline).foregroundStyle(theme.contrast100.color)
                Text(card.description).font(.subheadline).foregroundStyle(theme.contrast60.color)
                    .multilineTextAlignment(.leading)
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 10).fill(theme.cardBackground.color))
        }
    }
}

/// Which presentation a dialog uses; its identity for the sheet.
enum DialogKind: String, Identifiable {
    case habitType, checkmark, number, colorPicker, textInput, authServer, confirm, frequency, options, time, weekdays
    case snoozePicker

    var id: String { rawValue }

    var isSheet: Bool { self != .textInput && self != .authServer && self != .confirm }

    init?(_ dialog: DialogVm) {
        switch dialog {
        case .habitType: self = .habitType
        case .checkmark: self = .checkmark
        case .number: self = .number
        case .colorPicker: self = .colorPicker
        case .textInput: self = .textInput
        case .authServer: self = .authServer
        case .confirm: self = .confirm
        case .frequency: self = .frequency
        case .options: self = .options
        case .time: self = .time
        case .weekdays: self = .weekdays
        case .snoozePicker: self = .snoozePicker
        }
    }
}

/// Text being typed into the open dialog, reset when another dialog opens.
final class DialogDraft: ObservableObject {
    @Published var text = ""
    @Published var notes = ""
    var hasNotes = false

    func load(_ dialog: DialogVm?) {
        hasNotes = false
        switch dialog {
        case .checkmark(_, let notes, _, _, _)?:
            self.notes = notes
            hasNotes = true
        case .number(_, let value, let notes, _, _, _, _, _)?:
            text = value
            self.notes = notes
            hasNotes = true
        case .textInput(_, let text, _, _, _, _)?:
            self.text = text
        case .authServer(_, let issuer, let clientId, _, _)?:
            // The issuer in `text`, the client id in `notes`.
            text = issuer.text
            notes = clientId.text
        default:
            break
        }
    }
}

// MARK: popups and pickers

/// `CheckmarkDialog`: yes, no, skip, ? and the day's notes. "Done" on the
/// notes keyboard keeps the value and saves the notes.
struct CheckmarkPopup: View {
    @Environment(\.habitsTheme) private var theme
    let color: Color
    let hint: String
    let showSkip: Bool
    let showUnknown: Bool
    @Binding var notes: String
    let pick: (CheckmarkChoice) -> Void

    var body: some View {
        VStack(spacing: 16) {
            HStack(spacing: 24) {
                button(.check, .yes)
                button(.times, .no)
                if showSkip { button(.skipped, .skip) }
                if showUnknown { button(.question, .unknown) }
            }
            TextField(hint, text: $notes, axis: .vertical)
                .lineLimit(1...4)
                .submitLabel(.done)
                .onSubmit { pick(.keepValue) }
                .textFieldStyle(.roundedBorder)
        }
        .padding(20)
        .presentationDetents([.height(200), .medium])
    }

    private func button(_ glyph: Glyph, _ choice: CheckmarkChoice) -> some View {
        Button { pick(choice) } label: {
            GlyphView(glyph, size: 28, color: choice == .yes ? color : theme.contrast60.color)
                .frame(width: 56, height: 56)
                .background(Circle().fill(theme.contrast20.color))
        }
    }
}

/// `NumberDialog`: the day's value and notes.
struct NumberPopup: View {
    @Environment(\.habitsTheme) private var theme
    let color: Color
    let hint: String
    let showSkip: Bool
    let showUnknown: Bool
    let saveLabel: String
    let skipLabel: String
    @Binding var value: String
    @Binding var notes: String
    let save: () -> Void
    let skip: () -> Void
    let unknown: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 16) {
            TextField("", text: $value)
                .keyboardType(.decimalPad)
                .font(.system(size: 34, weight: .bold))
                .multilineTextAlignment(.center)
                .foregroundStyle(color)
                .focused($focused)
            TextField(hint, text: $notes, axis: .vertical).lineLimit(1...4).textFieldStyle(.roundedBorder)
            HStack(spacing: 24) {
                if showSkip {
                    Button(action: skip) { GlyphView(.skipped, size: 22, color: theme.contrast60.color) }
                        .accessibilityLabel(skipLabel)
                }
                if showUnknown {
                    Button(action: unknown) { GlyphView(.question, size: 22, color: theme.contrast60.color) }
                }
                Spacer()
                Button(saveLabel, action: save).buttonStyle(.borderedProminent).tint(color)
            }
        }
        .padding(20)
        .onAppear { focused = true }
        .presentationDetents([.medium])
    }
}

/// `ColorPickerDialog`: the palette.
struct ColorPickerSheet: View {
    @Environment(\.habitsTheme) private var theme
    let title: String
    let selected: Int32
    let count: Int32
    let pick: (Int32) -> Void

    var body: some View {
        VStack(spacing: 16) {
            Text(title).font(.headline)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 5), spacing: 16) {
                ForEach(0..<Int(max(0, count)), id: \.self) { index in
                    Button { pick(Int32(index)) } label: {
                        Circle()
                            .fill(theme.paletteColor(Int32(index)))
                            .frame(width: 44, height: 44)
                            .overlay {
                                if Int32(index) == selected {
                                    Image(systemName: "checkmark").foregroundStyle(Color.white).font(.headline)
                                }
                            }
                    }
                }
            }
        }
        .padding(20)
        .presentationDetents([.medium])
    }
}

/// `FrequencyPickerDialog`: each option's label split around its fields.
struct FrequencySheet: View {
    @Environment(\.habitsTheme) private var theme
    let vm: FrequencyPickerVm
    let save: (FrequencyChoice, [String]) -> Void
    @State private var choice: FrequencyChoice = .everyDay
    /// every x days, x per week, x per month, x times, y days
    @State private var fields = ["", "", "", "", ""]

    var body: some View {
        NavigationStack {
            Form {
                option(.everyDay) { Text(vm.everyDayLabel) }
                option(.everyXDays) { split(vm.everyXDaysLabel, [0]) }
                option(.xTimesPerWeek) { split(vm.xTimesPerWeekLabel, [1]) }
                option(.xTimesPerMonth) { split(vm.xTimesPerMonthLabel, [2]) }
                option(.xTimesPerYDays) { split(vm.xTimesPerYDaysLabel, [3, 4]) }
            }
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button(vm.saveLabel) { save(choice, fields) }
                }
            }
        }
        .onAppear {
            choice = vm.selected
            fields = [vm.everyXDays, vm.xTimesPerWeek, vm.xTimesPerMonth, vm.xTimes, vm.yDays]
        }
        .presentationDetents([.medium, .large])
    }

    private func option<Label: View>(_ value: FrequencyChoice, @ViewBuilder label: () -> Label) -> some View {
        HStack {
            Image(systemName: choice == value ? "largecircle.fill.circle" : "circle")
                .foregroundStyle(choice == value ? Color.accentColor : theme.contrast60.color)
            label()
        }
        .contentShape(Rectangle())
        .onTapGesture { choice = value }
    }

    /// `["Every", "days"]` around one field; three parts around two.
    private func split(_ parts: [String], _ fieldIndices: [Int]) -> some View {
        HStack(spacing: 6) {
            ForEach(Array(parts.enumerated()), id: \.offset) { i, part in
                if !part.isEmpty { Text(part) }
                if i < fieldIndices.count {
                    TextField("", text: $fields[fieldIndices[i]])
                        .keyboardType(.numberPad)
                        .multilineTextAlignment(.center)
                        .frame(width: 44)
                        .textFieldStyle(.roundedBorder)
                }
            }
        }
    }
}

/// The reminder time picker, in the device's clock style.
struct TimeSheet: View {
    let hour: Int32
    let minute: Int32
    let is24Hour: Bool
    let doneLabel: String
    let clearLabel: String
    let done: (Int32, Int32) -> Void
    let clear: () -> Void
    @State private var date = Date()

    var body: some View {
        VStack(spacing: 12) {
            DatePicker("", selection: $date, displayedComponents: .hourAndMinute)
                .datePickerStyle(.wheel)
                .labelsHidden()
                .environment(\.locale, Locale(identifier: is24Hour ? "en_GB" : "en_US"))
            HStack {
                Button(clearLabel, action: clear)
                Spacer()
                Button(doneLabel) {
                    let c = Calendar.current.dateComponents([.hour, .minute], from: date)
                    done(Int32(c.hour ?? 0), Int32(c.minute ?? 0))
                }
                .buttonStyle(.borderedProminent)
            }
        }
        .padding(20)
        .onAppear {
            date = Calendar.current.date(bySettingHour: Int(hour), minute: Int(minute), second: 0, of: Date()) ?? Date()
        }
        .presentationDetents([.medium])
    }
}

/// `WeekdayPickerDialog` (Saturday first, as the core sends them).
struct WeekdaysSheet: View {
    let title: String
    let names: [String]
    let selected: [Bool]
    let confirmLabel: String
    let save: ([Bool]) -> Void
    @State private var days: [Bool] = []

    var body: some View {
        NavigationStack {
            List {
                ForEach(Array(names.enumerated()), id: \.offset) { index, name in
                    if days.indices.contains(index) { Toggle(name, isOn: $days[index]) }
                }
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button { save(days) } label: { Image(systemName: "checkmark") }
                        .accessibilityLabel(confirmLabel)
                }
            }
        }
        .onAppear { days = selected }
        .presentationDetents([.medium, .large])
    }
}
#endif
