#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI

/// Edit habit (`EditVm`), presented modally. Text stays here until Save,
/// which sends every field; the core validates and reports errors in the
/// view model. The fields reset whenever `form_id` changes (a new form).
struct EditScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let edit: EditVm

    @State private var formId: UInt32?
    @State private var name = ""
    @State private var question = ""
    @State private var notes = ""
    @State private var category = ""
    @State private var unit = ""
    @State private var target = ""

    private func send(_ event: EditEvent) {
        core.update(.edit(event))
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack(alignment: .top) {
                        field(edit.name, $name)
                        Button { send(.pickColor) } label: {
                            Circle().fill(theme.paletteColor(edit.color)).frame(width: 30, height: 30)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(edit.colorLabel)
                        .padding(.top, 18)
                    }
                    field(edit.question, $question)
                }
                if edit.unit != nil || edit.target != nil || edit.targetType != nil {
                    Section {
                        if let unit = edit.unit { field(unit, $unit) }
                        if let target = edit.target { field(target, $target, keyboard: .decimalPad) }
                        if let targetType = edit.targetType { picker(targetType) { send(.pickTargetType) } }
                    }
                }
                Section {
                    if let frequency = edit.frequency { picker(frequency) { send(.pickFrequency) } }
                    if let frequency = edit.numericalFrequency { picker(frequency) { send(.pickFrequency) } }
                    picker(edit.reminderTime) { send(.pickReminderTime) }
                    if let days = edit.reminderDays { picker(days) { send(.pickReminderDays) } }
                }
                Section {
                    field(edit.category, $category)
                    field(edit.notes, $notes, multiline: true)
                }
            }
            .scrollContentBackground(.hidden)
            .background(theme.windowBackground.color)
            .navigationTitle(edit.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button { core.update(.app(.back)) } label: { Image(systemName: "xmark") }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(edit.saveLabel) {
                        send(.save(name: name, question: question, notes: notes, category: category, unit: unit, target: target))
                    }
                }
            }
        }
        .onAppear(perform: load)
        .onChange(of: edit.formId) { _, _ in load() }
    }

    private func load() {
        guard formId != edit.formId else { return }
        formId = edit.formId
        name = edit.name.text
        question = edit.question.text
        notes = edit.notes.text
        category = edit.category.text
        unit = edit.unit?.text ?? ""
        target = edit.target?.text ?? ""
    }

    private func field(
        _ vm: TextFieldVm, _ text: Binding<String>, keyboard: UIKeyboardType = .default, multiline: Bool = false
    ) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(vm.label).font(.caption).foregroundStyle(theme.contrast60.color)
            TextField(vm.hint, text: text, axis: multiline ? .vertical : .horizontal)
                .keyboardType(keyboard)
                .lineLimit(multiline ? 2...6 : 1...1)
            if let error = vm.error {
                Text(error).font(.caption).foregroundStyle(Color.red)
            }
        }
    }

    private func picker(_ vm: PickerVm, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            LabeledContent(vm.label, value: vm.value)
        }
        .foregroundStyle(theme.contrast100.color)
    }
}
#endif
